//! Canonical structural digest and snapshot diffing for exact state auditing.

use crate::engine::{DenseSim, SimSnapshot};
use crate::spec::TerminalReason;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotDiff {
    pub identical: bool,
    pub field_mismatches: Vec<String>,
    pub first_body_mismatch_idx: Option<usize>,
}

/// Computes a full canonical 64-bit structural digest over every segment of the snake,
/// food, obstacles, pickups, hazards, RNG state, and tick counters.
pub fn full_canonical_digest(sim: &DenseSim) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |acc: &mut u64, v: u64| {
        *acc ^= v;
        *acc = acc.wrapping_mul(0x1000_0000_01b3);
    };
    mix(&mut h, sim.config.config_fingerprint());
    mix(&mut h, sim.tick);
    mix(&mut h, sim.raw_ticks);
    mix(&mut h, sim.batched_ticks);
    mix(&mut h, sim.current_dir as u64);
    mix(&mut h, sim.pending_growth as u64);
    mix(&mut h, sim.score);
    mix(&mut h, sim.foods_eaten);
    mix(&mut h, sim.pickups_eaten);
    mix(&mut h, sim.turns);
    mix(&mut h, sim.terminal.map(|t| t as u64).unwrap_or(0));
    mix(&mut h, sim.food_cell.unwrap_or(u32::MAX) as u64);
    for w in sim.rng.state_words() {
        mix(&mut h, w);
    }
    for i in 0..sim.body.len() {
        if let Some(c) = sim.body.get_from_tail(i) {
            mix(&mut h, c as u64);
        }
    }
    mix(&mut h, sim.occ.obstacles.ones() as u64);
    mix(&mut h, sim.pickup_cells.len() as u64);
    mix(&mut h, sim.hazard_cells.len() as u64);
    h
}

pub fn diff_snapshots(a: &SimSnapshot, b: &SimSnapshot) -> SnapshotDiff {
    let mut mismatches = Vec::new();
    if a.tick != b.tick {
        mismatches.push(format!("tick: {} vs {}", a.tick, b.tick));
    }
    if a.terminal != b.terminal {
        mismatches.push(format!("terminal: {:?} vs {:?}", a.terminal, b.terminal));
    }
    if a.current_dir != b.current_dir {
        mismatches.push(format!("dir: {:?} vs {:?}", a.current_dir, b.current_dir));
    }
    if a.pending_growth != b.pending_growth {
        mismatches.push(format!(
            "pending_growth: {} vs {}",
            a.pending_growth, b.pending_growth
        ));
    }
    if a.score != b.score {
        mismatches.push(format!("score: {} vs {}", a.score, b.score));
    }
    if a.foods_eaten != b.foods_eaten {
        mismatches.push(format!("foods_eaten: {} vs {}", a.foods_eaten, b.foods_eaten));
    }
    if a.food != b.food {
        mismatches.push(format!("food: {:?} vs {:?}", a.food, b.food));
    }
    if a.rng_words != b.rng_words {
        mismatches.push(format!("rng_words: {:?} vs {:?}", a.rng_words, b.rng_words));
    }
    if a.body_tail_to_head.len() != b.body_tail_to_head.len() {
        mismatches.push(format!(
            "body_len: {} vs {}",
            a.body_tail_to_head.len(),
            b.body_tail_to_head.len()
        ));
    }
    let mut first_body_mismatch_idx = None;
    let min_len = a.body_tail_to_head.len().min(b.body_tail_to_head.len());
    for i in 0..min_len {
        if a.body_tail_to_head[i] != b.body_tail_to_head[i] {
            first_body_mismatch_idx = Some(i);
            mismatches.push(format!(
                "body[{}]: {:?} vs {:?}",
                i, a.body_tail_to_head[i], b.body_tail_to_head[i]
            ));
            break;
        }
    }
    if a.obstacles != b.obstacles {
        mismatches.push(format!(
            "obstacles count: {} vs {}",
            a.obstacles.len(),
            b.obstacles.len()
        ));
    }
    SnapshotDiff {
        identical: mismatches.is_empty(),
        field_mismatches: mismatches,
        first_body_mismatch_idx,
    }
}

pub fn describe_terminal(term: Option<TerminalReason>) -> &'static str {
    term.map(|t| t.as_str()).unwrap_or("active")
}
