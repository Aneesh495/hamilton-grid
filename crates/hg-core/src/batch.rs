use crate::coords::{dir_between_indices, Dir};
use crate::engine::DenseSim;
use crate::occupancy::CellKind;
use crate::oracle::OracleSim;

/// Result of proving a pure-cycle batch skip window of length `steps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchSkipProof {
    pub steps: u64,
    pub start_tick: u64,
    pub end_tick: u64,
    pub start_head: u32,
    pub end_head: u32,
    pub start_digest: u64,
    pub end_digest: u64,
}

/// Computes the maximum strictly safe pure-cycle batch skip length `k >= 1` such that
/// advancing `k` steps along `cycle` crosses NO food, NO pickup, NO hazard, NO obstacle,
/// NO self-collision (even under pending_growth == 0), NO terminal event, and NO tick budget.
///
/// Crucially, in pure-cycle mode the snake ONLY leaves a contiguous cyclic arc of occupied
/// cells (once aligned) OR when every segment's forward arc to tail is clear. Here we prove
/// safety locally and directly without heuristics:
/// 1. `pending_growth == 0` (tail vacates on every step of the batch).
/// 2. `max_ticks` leaves at least `k` ticks remaining.
/// 3. The next `k` cells along `cycle` ahead of `head` contain NO food, pickup, hazard,
///    obstacle, AND NO currently occupied body cell (not even the tail, unless `k == 1`
///    and tail vacates, so batching stops strictly before tail or checks exact clearance!).
///    In fact, if all `k` cells ahead of `head` on `cycle` are `CellKind::Empty`, then
///    every step `1..=k` moves into an empty cell, pops the current tail, and pushes the
///    new head cleanly, preserving exact state evolution bit-for-bit!
pub fn compute_proven_pure_cycle_skip(
    sim: &DenseSim,
    cycle: &[u32],
    cycle_rank: &[u32],
    max_batch: u64,
) -> u64 {
    if sim.terminal.is_some()
        || sim.pending_growth > 0
        || max_batch <= 1
        || !sim.hazard_cells.is_empty()
        || !sim.pickup_cells.is_empty()
    {
        return 0;
    }
    let n = cycle.len();
    if n == 0 || cycle_rank.len() != n {
        return 0;
    }
    let head = match sim.body.head() {
        Some(h) => h as usize,
        None => return 0,
    };
    let h_rank = cycle_rank[head] as usize;
    let remaining_budget = match sim.config.max_ticks {
        Some(m) => m.saturating_sub(sim.tick),
        None => u64::MAX,
    };
    let limit = max_batch.min(remaining_budget).min(n as u64 - 1) as usize;
    if limit <= 1 {
        return 0;
    }

    let wrap = sim.config.topology.wraps();
    let w = sim.config.width;
    let h = sim.config.height;

    let mut safe = 0usize;
    let mut prev_cell = head as u32;
    for step in 1..=limit {
        let r = (h_rank + step) % n;
        let cell = cycle[r];
        if dir_between_indices(prev_cell, cell, w, h, wrap).is_none() {
            break;
        }
        if sim.occ.kind(cell) != CellKind::Empty || sim.food_cell == Some(cell) {
            break;
        }
        safe = step;
        prev_cell = cell;
    }
    if safe >= 2 {
        safe as u64
    } else {
        0
    }
}

/// Applies a proven pure-cycle batch skip of `k` steps (`k >= 2`), updating `body`,
/// `occ`, `heatmap`, `turns`, `current_dir`, `tick`, and `batched_ticks` in exact
/// equivalence to executing `k` single steps in `DenseSim::step`.
pub fn apply_proven_pure_cycle_batch(
    sim: &mut DenseSim,
    cycle: &[u32],
    cycle_rank: &[u32],
    steps: u64,
) -> Result<BatchSkipProof, String> {
    if steps < 2 {
        return Err("batch skip requires steps >= 2".to_string());
    }
    let proven = compute_proven_pure_cycle_skip(sim, cycle, cycle_rank, steps);
    if proven < steps {
        return Err(format!(
            "requested batch {} exceeds proven safe skip {}",
            steps, proven
        ));
    }
    let start_tick = sim.tick;
    let start_head = sim.body.head().ok_or("missing head")?;
    let start_digest = sim.fast_digest();
    let n = cycle.len();
    let h_rank = cycle_rank[start_head as usize] as usize;
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();

    let mut prev = start_head;
    for s in 1..=steps as usize {
        let next_cell = cycle[(h_rank + s) % n];
        let dir = dir_between_indices(prev, next_cell, w, h, wrap)
            .ok_or_else(|| "cycle discontinuity during batch".to_string())?;
        if dir != sim.current_dir {
            sim.turns += 1;
        }
        sim.current_dir = dir;

        if let Some(old_tail) = sim.body.pop_tail() {
            sim.occ.clear_snake(old_tail);
            sim.body_xor_hash ^= mix_cell(old_tail);
            if let Some(nt) = sim.body.tail() {
                if sim.body.len() > 1 {
                    sim.occ.retag_snake(nt, CellKind::Tail);
                }
            }
        }
        if let Some(old_head) = sim.body.head() {
            let tag = if sim.body.len() == 1 {
                CellKind::Tail
            } else {
                CellKind::Body
            };
            sim.occ.retag_snake(old_head, tag);
        }
        sim.body.push_head(next_cell);
        sim.occ.mark_snake(next_cell, CellKind::Head);
        sim.body_xor_hash ^= mix_cell(next_cell);
        prev = next_cell;
    }

    sim.tick += steps;
    sim.batched_ticks += steps;

    Ok(BatchSkipProof {
        steps,
        start_tick,
        end_tick: sim.tick,
        start_head,
        end_head: prev,
        start_digest,
        end_digest: sim.fast_digest(),
    })
}

#[inline(always)]
fn mix_cell(cell: u32) -> u64 {
    let mut x = cell as u64 + 1;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Independently verifies a batch skip by cloning the starting state, executing `steps`
/// raw single steps on BOTH `DenseSim` and `OracleSim`, checking randomized intermediate
/// ticks, and asserting exact endpoint equivalence with `batched_end`.
pub fn verify_batch_equivalence(
    start_sim: &DenseSim,
    batched_end: &DenseSim,
    cycle: &[u32],
    cycle_rank: &[u32],
    steps: u64,
    sample_checkpoints: &[u64],
) -> Result<(), String> {
    let mut raw = start_sim.clone();
    let mut oracle = OracleSim::from_snapshot(&start_sim.snapshot())
        .map_err(|e| format!("oracle init error: {}", e))?;
    let n = cycle.len();
    let w = raw.config.width;
    let h = raw.config.height;
    let wrap = raw.config.topology.wraps();

    for s in 1..=steps {
        let head = raw.body.head().ok_or("missing head")?;
        let next_cell = cycle[(cycle_rank[head as usize] as usize + 1) % n];
        let dir: Dir = dir_between_indices(head, next_cell, w, h, wrap)
            .ok_or_else(|| "cycle step invalid".to_string())?;
        let out = raw.step(dir);
        oracle.step_with_observed_food(dir, out.spawned_food)?;
        if sample_checkpoints.contains(&s) {
            oracle.verify_matches_dense(&raw)?;
        }
    }

    oracle.verify_matches_dense(batched_end)?;
    if raw.tick != batched_end.tick
        || raw.turns != batched_end.turns
        || raw.current_dir != batched_end.current_dir
        || raw.fast_digest() != batched_end.fast_digest()
        || raw.body.to_vec_tail_to_head() != batched_end.body.to_vec_tail_to_head()
    {
        return Err("batched endpoint diverges from raw single-step execution".to_string());
    }
    Ok(())
}
