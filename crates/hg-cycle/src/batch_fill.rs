//! Proven O(1) contiguous pure-cycle batching for scaling finite Hamiltonian full-fills
//! (including 1000x1000 = 1,000,000 cells) while tracking raw vs batched ticks strictly
//! separately and verifying batch endpoints against raw single-step `DenseSim`.

use crate::builder::CycleTable;
use hg_core::{
    dir_between_indices, CellKind, DenseSim, DeterministicRng, Dir, GameMode, TerminalReason,
};

pub fn is_body_contiguous_on_cycle(sim: &DenseSim, cycle: &CycleTable) -> bool {
    let len = sim.body.len();
    if len == 0 || len > cycle.len() {
        return false;
    }
    if sim.pending_growth > 0 {
        return false;
    }
    let n = cycle.len();
    let tail = sim.body.tail().unwrap();
    let head = sim.body.head().unwrap();
    let rt = cycle.rank[tail as usize] as usize;
    let rh = cycle.rank[head as usize] as usize;
    if (rt + len - 1) % n != rh {
        return false;
    }
    // Verify current_dir matches incoming direction into head (when len >= 2)
    if len >= 2 {
        let neck = sim.body.neck().unwrap();
        if dir_between_indices(neck, head, cycle.width, cycle.height, cycle.wrap)
            != Some(sim.current_dir)
        {
            return false;
        }
    }
    // Check every segment matches contiguous rank
    for i in 0..len {
        if sim.body.get_from_tail(i) != Some(cycle.cycle[(rt + i) % n]) {
            return false;
        }
    }
    true
}

/// Walks pure cycle steps on `sim` until the snake body is 100% contiguous along `cycle`
/// (taking at most `sim.body.len() + 2` raw steps) or until `VictoryFullBoard`.
pub fn flush_to_contiguous_cycle(sim: &mut DenseSim, cycle: &CycleTable) -> Result<(), String> {
    if sim.terminal.is_some() {
        return Ok(());
    }
    let max_flush = sim.body.len() + 16;
    for _ in 0..max_flush {
        if is_body_contiguous_on_cycle(sim, cycle) || sim.terminal.is_some() {
            return Ok(());
        }
        let head = sim.body.head().ok_or("missing head")?;
        let d = cycle.dir_at(head);
        let out = sim.step_with_cycle_ranks(d, Some(&cycle.rank));
        if let Some(term) = out.terminal {
            if term == TerminalReason::VictoryFullBoard {
                return Ok(());
            }
            return Err(format!("unexpected terminal {:?} while flushing cycle", term));
        }
    }
    if is_body_contiguous_on_cycle(sim, cycle) {
        Ok(())
    } else {
        Err("failed to reach contiguous body on cycle within body.len() steps".to_string())
    }
}

/// Represents a proven contiguous-on-cycle snake state with O(1) pure-cycle batch skipping.
#[derive(Debug, Clone)]
pub struct ContiguousBatchRunner {
    pub r_tail: usize,
    pub r_head: usize,
    pub len: usize,
    pub food_rank: Option<usize>,
    pub tick: u64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub turns: u64,
    pub foods_eaten: u64,
    pub score: u64,
    pub resets: u64,
    pub rng: DeterministicRng,
    pub terminal: Option<TerminalReason>,
}

impl ContiguousBatchRunner {
    pub fn from_contiguous_sim(sim: &DenseSim, cycle: &CycleTable) -> Result<Self, String> {
        if !is_body_contiguous_on_cycle(sim, cycle) {
            return Err("simulation body is not contiguous on cycle".to_string());
        }
        if sim.config.mode != GameMode::FiniteStandard || sim.config.growth_per_food != 1 {
            return Err("ContiguousBatchRunner requires FiniteStandard with growth_per_food=1".to_string());
        }
        if !sim.hazard_cells.is_empty() || !sim.pickup_cells.is_empty() || sim.occ.obstacles.ones() > 0 {
            return Err("ContiguousBatchRunner requires obstacle-free, hazard-free board".to_string());
        }
        let tail = sim.body.tail().ok_or("empty body")?;
        let head = sim.body.head().ok_or("empty body")?;
        let food_rank = sim.food_cell.map(|c| cycle.rank[c as usize] as usize);
        Ok(Self {
            r_tail: cycle.rank[tail as usize] as usize,
            r_head: cycle.rank[head as usize] as usize,
            len: sim.body.len(),
            food_rank,
            tick: sim.tick,
            raw_ticks: sim.raw_ticks,
            batched_ticks: sim.batched_ticks,
            turns: sim.turns,
            foods_eaten: sim.foods_eaten,
            score: sim.score,
            resets: sim.resets,
            rng: sim.rng.clone(),
            terminal: sim.terminal,
        })
    }

    /// Advances up to the next food consumption (one proven batch skip + one food-eat step).
    /// Returns `(batched_steps_skipped, ate_food)`!
    pub fn advance_to_next_food(&mut self, cycle: &CycleTable) -> Result<(u64, bool), String> {
        if self.terminal.is_some() {
            return Ok((0, false));
        }
        let n = cycle.len();
        let f_rank = match self.food_rank {
            Some(r) => r,
            None => {
                if self.len >= n {
                    self.terminal = Some(TerminalReason::VictoryFullBoard);
                }
                return Ok((0, false));
            }
        };

        let dist_to_food = (f_rank + n - self.r_head) % n;
        if dist_to_food == 0 || dist_to_food > n - self.len {
            return Err(format!(
                "invalid food_rank {} relative to r_head={} len={} n={}",
                f_rank, self.r_head, self.len, n
            ));
        }

        let skip = (dist_to_food - 1) as u64;
        if skip > 0 {
            self.turns += cycle.turns_for_steps(self.r_head, skip);
            self.r_head = (self.r_head + skip as usize) % n;
            self.r_tail = (self.r_tail + skip as usize) % n;
            self.tick += skip;
            self.batched_ticks += skip;
        }

        // Now execute the 1 raw step onto food at f_rank!
        self.turns += cycle.turns_for_steps(self.r_head, 1);
        self.r_head = f_rank;
        // Tail does NOT vacate because growth_per_food == 1
        self.len += 1;
        self.foods_eaten += 1;
        self.score += 1;
        self.tick += 1;
        self.raw_ticks += 1;

        if self.len >= n {
            self.food_rank = None;
            self.terminal = Some(TerminalReason::VictoryFullBoard);
        } else {
            let free_count = (n - self.len) as u32;
            let u = self.rng.uniform_u32(free_count) as usize;
            self.food_rank = Some((self.r_head + 1 + u) % n);
        }

        Ok((skip, true))
    }

    /// Materializes a full `DenseSim` matching the runner's exact state (preserving
    /// body, food, RNG state, tick counters, and turn count).
    pub fn materialize_dense_sim(
        &self,
        base_config: hg_core::SimConfig,
        cycle: &CycleTable,
        track_heatmap: bool,
    ) -> Result<DenseSim, String> {
        let n = cycle.len();
        let mut body_cells = Vec::with_capacity(self.len);
        for i in 0..self.len {
            body_cells.push(cycle.cycle[(self.r_tail + i) % n]);
        }
        let dir = if self.len >= 2 {
            let prev = body_cells[self.len - 2];
            let head = body_cells[self.len - 1];
            dir_between_indices(prev, head, cycle.width, cycle.height, cycle.wrap)
                .unwrap_or(Dir::Right)
        } else {
            cycle.dir_at(body_cells[0])
        };

        let mut sim = DenseSim::with_initial_body_empty(base_config, &body_cells, dir, track_heatmap)
            .map_err(|e| format!("{}", e))?;
        if let Some(fr) = self.food_rank {
            let f_cell = cycle.cycle[fr];
            sim.occ.place_item(f_cell, CellKind::Food);
            sim.food_cell = Some(f_cell);
        }
        sim.rng = self.rng.clone();
        sim.tick = self.tick;
        sim.raw_ticks = self.raw_ticks;
        sim.batched_ticks = self.batched_ticks;
        sim.turns = self.turns;
        sim.foods_eaten = self.foods_eaten;
        sim.score = self.score;
        sim.resets = self.resets;
        sim.terminal = self.terminal;
        Ok(sim)
    }
}

/// Separates verified movement/growth from exact replay state after the next
/// food spawn. Equal probability distributions are not equal deterministic
/// sequences when their free-cell order differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchEndpointAudit {
    pub skipped: u64,
    pub raw_next_food: Option<u32>,
    pub batched_next_food: Option<u32>,
    pub rng_matches: bool,
    pub free_pool_order_matches: bool,
}

impl BatchEndpointAudit {
    pub fn exact_replay_match(&self) -> bool {
        self.raw_next_food == self.batched_next_food
            && self.rng_matches && self.free_pool_order_matches
    }
}

/// Real raw traversal through one food arrival. Reject geometry, growth,
/// score or counter disagreement. Report post-spawn identity independently:
/// the batched cycle-rank sampler and raw swap-index sampler need not agree.
pub fn audit_contiguous_batch_endpoint(
    start_sim: &DenseSim,
    cycle: &CycleTable,
) -> Result<BatchEndpointAudit, String> {
    let mut runner = ContiguousBatchRunner::from_contiguous_sim(start_sim, cycle)?;
    let (skipped, ate) = runner.advance_to_next_food(cycle)?;
    if !ate {
        return Err("no food arrival available for endpoint audit".to_string());
    }
    let mut raw = start_sim.clone();
    for _ in 0..(skipped + 1) {
        let head = raw.body.head().ok_or("missing head")?;
        let d = cycle.dir_at(head);
        raw.step_with_cycle_ranks(d, Some(&cycle.rank));
    }
    let materialized = runner.materialize_dense_sim(start_sim.config.clone(), cycle, false)?;
    if raw.tick != runner.tick
        || raw.turns != runner.turns
        || raw.body.to_vec_tail_to_head() != materialized.body.to_vec_tail_to_head()
        || raw.foods_eaten != runner.foods_eaten
        || raw.score != runner.score
        || raw.terminal != runner.terminal
        || raw.current_dir != materialized.current_dir
        || raw.pending_growth != materialized.pending_growth
        || raw.resets != runner.resets
        || raw.raw_ticks != runner.raw_ticks + skipped
        || raw.batched_ticks + skipped != runner.batched_ticks
    {
        return Err(format!(
            "batch vs raw movement, growth or counter mismatch at tick {}", raw.tick
        ));
    }
    Ok(BatchEndpointAudit {
        skipped,
        raw_next_food: raw.food_cell,
        batched_next_food: materialized.food_cell,
        rng_matches: raw.rng == materialized.rng,
        // Pool order is future-relevant: it maps the next uniform RNG draw
        // to a cell. A reconstructed occupancy mask alone is insufficient.
        free_pool_order_matches: raw.occ.free_pool.free_slice()
            == materialized.occ.free_pool.free_slice(),
    })
}

/// Verified movement and growth to one food arrival, not post-spawn replay
/// identity. Use `audit_contiguous_batch_endpoint` for the full distinction.
pub fn verify_contiguous_batch_against_raw(
    start_sim: &DenseSim,
    cycle: &CycleTable,
) -> Result<u64, String> {
    if start_sim.terminal.is_some() {
        return Ok(0);
    }
    Ok(audit_contiguous_batch_endpoint(start_sim, cycle)?.skipped)
}

#[cfg(test)]
mod endpoint_audit_tests {
    use super::*;
    use crate::CyclePattern;
    use hg_core::SimConfig;

    #[test]
    fn rank_and_swap_index_food_are_not_always_exact_replay_equivalent() {
        let cycle = CycleTable::build(6, 4, false, CyclePattern::CombHorizontal).unwrap();
        let (body, dir) = cycle.aligned_initial_body(3);
        let mut spawn_differences = 0;
        let mut ordering_differences = 0;
        for seed in 0..64 {
            let sim = DenseSim::with_initial_body(SimConfig::standard_board(6, 4, seed),
                &body, dir, false).unwrap();
            let audit = audit_contiguous_batch_endpoint(&sim, &cycle).unwrap();
            assert!(audit.rng_matches);
            if audit.raw_next_food != audit.batched_next_food {
                spawn_differences += 1;
                assert!(!audit.exact_replay_match());
            }
            if !audit.free_pool_order_matches {
                ordering_differences += 1;
                assert!(!audit.exact_replay_match());
            }
        }
        assert!(spawn_differences > 0, "same random index can select different free cells");
        assert!(ordering_differences > 0, "occupancy reconstruction can reorder the free pool");
    }

    #[test]
    fn final_food_has_exact_terminal_endpoint_and_no_pool_order_gap() {
        let cycle = CycleTable::build(4, 4, false, CyclePattern::CombHorizontal).unwrap();
        let (body, dir) = cycle.aligned_initial_body(15);
        let sim = DenseSim::with_initial_body(SimConfig::standard_board(4, 4, 7),
            &body, dir, false).unwrap();
        let audit = audit_contiguous_batch_endpoint(&sim, &cycle).unwrap();
        assert_eq!(audit.raw_next_food, None);
        assert_eq!(audit.batched_next_food, None);
        assert!(audit.exact_replay_match());
    }
}
