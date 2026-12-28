//! Bounded native recreational-game canonical spawn and replay acceptance.
//! Counts actual per-step scalar oracle calls separately from batch ticks.

use hg_core::{DenseSim, DifferentialAuditor, GridPos, SimConfig, SpawnRule, TerminalReason};
use hg_cycle::{ContiguousBatchRunner, CyclePattern, CycleTable};
use hg_replay::{json_obj, write_atomic_bytes, CheckpointData, JsonValue};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
struct Counts {
    raw_ticks: u64,
    exact_batch_endpoints: u64,
    spawn_controls: u64,
    replay_controls: u64,
    batch_skipped_ticks: u64,
    final_length: u64,
}

fn verify(width: u32, height: u32, seed: u64, max_ticks: u64) -> Result<Counts, String> {
    if !(2..=24).contains(&width) || !(2..=24).contains(&height)
        || (width % 2 == 1 && height % 2 == 1)
        || !(1..=2_000_000).contains(&max_ticks)
    {
        return Err("canonical-check requires 2..24 bounded grid dimensions, at least one even, and 1..2000000 raw ticks".into());
    }
    let cycle = CycleTable::build(width, height, false, CyclePattern::CombHorizontal)
        .map_err(|e| e.to_string())?;
    let (initial, dir) = cycle.aligned_initial_body(3);
    let mut config = SimConfig::standard_board(width, height, seed);
    config.spawn_rule = SpawnRule::CanonicalCombV1;
    let mut raw = DenseSim::with_initial_body(config.clone(), &initial, dir, false)
        .map_err(|e| e.to_string())?;
    let mut oracle = DifferentialAuditor::from_dense(&raw).map_err(|e| e.to_string())?;
    let mut batch = ContiguousBatchRunner::from_contiguous_sim(&raw, &cycle)?;
    let mut counts = Counts {
        raw_ticks: 0, exact_batch_endpoints: 0, spawn_controls: 0,
        replay_controls: 0, batch_skipped_ticks: 0, final_length: 0,
    };
    while raw.terminal.is_none() {
        let (skipped, ate) = batch.advance_to_next_food(&cycle)?;
        if !ate || counts.raw_ticks + skipped + 1 > max_ticks {
            return Err("bounded independent raw tick budget exhausted".into());
        }
        counts.batch_skipped_ticks += skipped;
        for _ in 0..=skipped {
            let mut expected_rng = raw.rng.clone();
            let head = raw.body.head().ok_or("missing game head")?;
            let direction = cycle.dir_at(head);
            let out = oracle.audit_step(&mut raw, direction)?;
            counts.raw_ticks += 1;
            if out.ate_food {
                // Independently enumerate free cells from the scalar oracle's
                // body set, not from the optimized simulator's swap pool.
                let head = raw.body.head().ok_or("missing post-step game head")?;
                let rank = cycle.cycle.iter().position(|&cell| cell == head)
                    .ok_or("head absent from literal cycle")?;
                let free: Vec<u32> = (1..cycle.len())
                    .map(|offset| cycle.cycle[(rank + offset) % cycle.len()])
                    .filter(|&cell| !oracle.oracle.snake_set.contains(
                        &GridPos::from_index(cell, width).to_world()))
                    .collect();
                let expected = if free.is_empty() { None } else {
                    Some(free[expected_rng.uniform_u32(free.len() as u32) as usize])
                };
                if raw.food_cell != expected || raw.rng != expected_rng {
                    return Err(format!("independent canonical spawn mismatch at raw tick {}", raw.tick));
                }
                counts.spawn_controls += 1;
            }
        }
        let materialized = batch.materialize_dense_sim(config.clone(), &cycle, false)?;
        let mut expected = raw.snapshot();
        expected.raw_ticks = materialized.raw_ticks;
        expected.batched_ticks = materialized.batched_ticks;
        if materialized.snapshot() != expected {
            return Err(format!("canonical batch state mismatch at raw tick {}", raw.tick));
        }
        counts.exact_batch_endpoints += 1;
        let checkpoint = CheckpointData::from_dense(&materialized);
        let restored = CheckpointData::decode_bytes(&checkpoint.encode_bytes())?.restore_dense(false)?;
        if restored.snapshot() != materialized.snapshot() {
            return Err(format!("canonical checkpoint mismatch at raw tick {}", raw.tick));
        }
        counts.replay_controls += 1;
    }
    if raw.terminal != Some(TerminalReason::VictoryFullBoard)
        || raw.body.len() != cycle.len() || oracle.steps_audited != counts.raw_ticks
    {
        return Err("canonical-check did not independently verify a complete fill".into());
    }
    counts.final_length = raw.body.len() as u64;
    Ok(counts)
}

pub fn run(width: u32, height: u32, seed: u64, max_ticks: u64, out: &Path) -> Result<(), String> {
    let counts = verify(width, height, seed, max_ticks)?;
    let report = json_obj(vec![
        ("format", JsonValue::String("canonical_comb_check_v1".into())),
        ("spawn_rule", JsonValue::String("canonical_comb_v1".into())),
        ("width", JsonValue::Number(width as f64)),
        ("height", JsonValue::Number(height as f64)),
        ("seed_decimal", JsonValue::String(seed.to_string())),
        ("independently_audited_raw_ticks", JsonValue::Number(counts.raw_ticks as f64)),
        ("batch_skipped_ticks", JsonValue::Number(counts.batch_skipped_ticks as f64)),
        ("exact_batch_endpoints", JsonValue::Number(counts.exact_batch_endpoints as f64)),
        ("independent_spawn_controls", JsonValue::Number(counts.spawn_controls as f64)),
        ("checkpoint_roundtrips", JsonValue::Number(counts.replay_controls as f64)),
        ("final_length", JsonValue::Number(counts.final_length as f64)),
        ("terminal", JsonValue::String("victory_full_board".into())),
    ]);
    write_atomic_bytes(out, report.to_pretty_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_check_uses_actual_raw_oracle_and_batch_checkpoint_controls() {
        for (width, height) in [(6, 4), (4, 5), (3, 4)] {
            let counts = verify(width, height, 71, 20_000).unwrap();
            assert!(counts.raw_ticks > counts.spawn_controls);
            assert_eq!(counts.spawn_controls, (width * height - 3) as u64);
            assert_eq!(counts.exact_batch_endpoints, counts.spawn_controls);
            assert_eq!(counts.replay_controls, counts.spawn_controls);
            assert_eq!(counts.final_length, (width * height) as u64);
        }
        assert!(verify(5, 5, 71, 20_000).is_err());
        assert!(verify(6, 4, 71, 1).is_err());
    }
}


/// An offline synthetic selection benchmark, not a full-game throughput claim.
pub fn run_index_bench(width: u32, height: u32, queries: u32, seed: u64, out: &Path) -> Result<(), String> {
    let rows = hg_core::comb_spawn::benchmark_canonical_index(width, height, queries, seed)?;
    let results = rows.into_iter().map(|r| json_obj(vec![
        ("occupied_eighths", JsonValue::Number(r.occupied_eighths as f64)),
        ("free_cells", JsonValue::Number(r.free_cells as f64)),
        ("index_bytes", JsonValue::Number(r.index_bytes as f64)),
        ("queries", JsonValue::Number(r.queries as f64)),
        ("exact_matches", JsonValue::Number(r.matched as f64)),
        ("literal_cells_examined", JsonValue::Number(r.literal_cells_examined as f64)),
        ("indexed_ns_decimal", JsonValue::String(r.indexed_ns.to_string())),
        ("literal_scan_ns_decimal", JsonValue::String(r.literal_scan_ns.to_string())),
    ])).collect();
    let report = json_obj(vec![
        ("format", JsonValue::String("canonical_index_bench_v1".into())),
        ("scope", JsonValue::String("synthetic native rank selection only".into())),
        ("width", JsonValue::Number(width as f64)),
        ("height", JsonValue::Number(height as f64)),
        ("seed_decimal", JsonValue::String(seed.to_string())),
        ("profiles", JsonValue::Array(results)),
    ]);
    write_atomic_bytes(out, report.to_pretty_string().as_bytes())
}
