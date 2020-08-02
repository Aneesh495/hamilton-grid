//! Native headless throughput benchmark across occupancy buckets, raw vs batched
//! cycle evaluation, scalar oracle overhead, and competitive strategy comparison.

use hg_core::{
    apply_proven_pure_cycle_batch, compute_proven_pure_cycle_skip, verify_batch_equivalence,
    DenseSim, OracleSim, SimConfig,
};
use hg_cycle::{
    choose_certified_shortcut_dir, choose_tail_safe_astar_dir, CyclePattern, CycleTable,
    ShortcutConfig,
};
use hg_replay::{json_obj, write_atomic_bytes, HardwareProfile, JsonValue};
use hg_verify::OccupancyBucketMetrics;
use std::path::Path;
use std::time::Instant;

pub fn run_bench(repo_root: &Path, out_path: &Path, seed: u64) -> Result<JsonValue, String> {
    let hw = HardwareProfile::detect(repo_root);
    let cycle = CycleTable::build(1000, 1000, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();

    // Predeclared benchmark thresholds
    let target_low_mid_tps = 1_000_000.0f64;

    let buckets_spec = [
        ("occ_00_to_25", 0.0, 25.0, 50_000usize, 5_000_000u64),
        ("occ_25_to_50", 25.0, 50.0, 350_000usize, 5_000_000u64),
        ("occ_50_to_75", 50.0, 75.0, 625_000usize, 5_000_000u64),
        ("occ_75_to_95", 75.0, 95.0, 850_000usize, 5_000_000u64),
        ("occ_95_to_100", 95.0, 100.0, 985_000usize, 5_000_000u64),
    ];

    let mut raw_bucket_json = Vec::new();
    let mut low_mid_raw_tps = 0.0f64;
    let mut high_occ_raw_tps = 0.0f64;

    for (label, min_p, max_p, init_len, ticks_to_run) in buckets_spec {
        let (init_body, init_dir) = cycle.aligned_initial_body(init_len as u32);
        let cfg = SimConfig::standard_board(1000, 1000, seed + init_len as u64);
        let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, false)
            .map_err(|e| format!("{}", e))?;

        let start = Instant::now();
        for _ in 0..ticks_to_run {
            if sim.terminal.is_some() {
                break;
            }
            let dec = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg);
            sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
        }
        let elapsed_ns = start.elapsed().as_nanos().max(1) as u64;
        let tps = (sim.raw_ticks as f64) * 1e9 / (elapsed_ns as f64);
        if init_len <= 350_000 {
            low_mid_raw_tps = low_mid_raw_tps.max(tps);
        }
        if init_len >= 950_000 {
            high_occ_raw_tps = tps;
        }
        let metric = OccupancyBucketMetrics {
            label: label.to_string(),
            min_occ_pct: min_p,
            max_occ_pct: max_p,
            raw_ticks: sim.raw_ticks,
            batched_ticks: 0,
            wall_ns: elapsed_ns,
            raw_tps: tps,
            effective_tps: tps,
        };
        raw_bucket_json.push(metric.to_json());
    }

    // Batched equivalent throughput measurement on 1000x1000 + randomized intermediate state verification
    let (init_body, init_dir) = cycle.aligned_initial_body(10_000);
    let batch_cfg = SimConfig::standard_board(1000, 1000, seed + 1);
    let mut batch_sim = DenseSim::with_initial_body(batch_cfg, &init_body, init_dir, false)
        .map_err(|e| format!("{}", e))?;
    // Place food far ahead so clean batch skip spans hundreds of thousands of steps
    if let Some(old_f) = batch_sim.food_cell {
        batch_sim.occ.clear_item(old_f);
    }
    let far_food = cycle.cycle[900_000];
    batch_sim.occ.place_item(far_food, hg_core::CellKind::Food);
    batch_sim.food_cell = Some(far_food);

    let batch_verify_snap = batch_sim.clone();
    let skip_sample = compute_proven_pure_cycle_skip(&batch_sim, &cycle.cycle, &cycle.rank, 50_000);
    apply_proven_pure_cycle_batch(&mut batch_sim, &cycle.cycle, &cycle.rank, skip_sample)?;
    verify_batch_equivalence(
        &batch_verify_snap,
        &batch_sim,
        &cycle.cycle,
        &cycle.rank,
        skip_sample,
        &[1, skip_sample / 3, (2 * skip_sample) / 3, skip_sample],
    )?;

    // Measure sustained batched equivalent throughput over 200M equivalent steps
    let b_start = Instant::now();
    let mut total_equiv_steps = 0u64;
    for _ in 0..500 {
        let s = compute_proven_pure_cycle_skip(&batch_sim, &cycle.cycle, &cycle.rank, 500_000);
        if s >= 2 {
            apply_proven_pure_cycle_batch(&mut batch_sim, &cycle.cycle, &cycle.rank, s)?;
            total_equiv_steps += s;
        } else {
            let d = cycle.dir_at(batch_sim.body.head().unwrap());
            batch_sim.step(d);
            total_equiv_steps += 1;
            if batch_sim.terminal.is_some() {
                break;
            }
        }
    }
    let b_ns = b_start.elapsed().as_nanos().max(1) as u64;
    let batched_equiv_tps = (total_equiv_steps as f64) * 1e9 / (b_ns as f64);

    // Scalar Oracle baseline throughput on 64x64
    let mut o_dense = DenseSim::new(SimConfig::standard_board(64, 64, seed)).unwrap();
    let mut oracle = OracleSim::from_snapshot(&o_dense.snapshot()).unwrap();
    let o_start = Instant::now();
    let o_steps = 50_000u64;
    for _ in 0..o_steps {
        if o_dense.terminal.is_some() {
            break;
        }
        let d = choose_tail_safe_astar_dir(&o_dense);
        let out = o_dense.step(d);
        oracle.step_with_observed_food(d, out.spawned_food)?;
    }
    let o_ns = o_start.elapsed().as_nanos().max(1) as u64;
    let oracle_tps = (oracle.tick as f64) * 1e9 / (o_ns as f64);

    // Strategy comparison on 32x32 (PureCycle vs CertifiedShortcut vs TailSafeAStar)
    let strat_32 = benchmark_strategies_32x32(seed)?;

    let report = json_obj(vec![
        ("hardware", hw.to_json()),
        ("target_low_mid_tps", JsonValue::Number(target_low_mid_tps)),
        ("observed_low_mid_raw_tps", JsonValue::Number(low_mid_raw_tps)),
        ("observed_high_occ_raw_tps", JsonValue::Number(high_occ_raw_tps)),
        (
            "low_mid_threshold_passed",
            JsonValue::Bool(low_mid_raw_tps >= target_low_mid_tps),
        ),
        ("occupancy_buckets_1000x1000", JsonValue::Array(raw_bucket_json)),
        (
            "batched_pure_cycle_bench",
            json_obj(vec![
                ("equivalent_steps", JsonValue::Number(total_equiv_steps as f64)),
                ("wall_ns", JsonValue::Number(b_ns as f64)),
                ("equivalent_tps", JsonValue::Number(batched_equiv_tps)),
                ("verified_skip_sample_steps", JsonValue::Number(skip_sample as f64)),
            ]),
        ),
        (
            "scalar_oracle_64x64_tps",
            JsonValue::Number(oracle_tps),
        ),
        ("strategy_comparison_32x32", strat_32),
    ]);

    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!(
        "bench: low-mid raw TPS={:.0}, high-occ raw TPS={:.0}, batched equiv TPS={:.0}",
        low_mid_raw_tps, high_occ_raw_tps, batched_equiv_tps
    );
    Ok(report)
}

fn benchmark_strategies_32x32(seed: u64) -> Result<JsonValue, String> {
    let cycle = CycleTable::build(32, 32, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();

    let mut rows = Vec::new();
    for name in ["pure_cycle", "certified_shortcut", "tail_safe_astar"] {
        let (ib, id) = cycle.aligned_initial_body(3);
        let mut sim = DenseSim::with_initial_body(SimConfig::standard_board(32, 32, seed), &ib, id, false)
            .map_err(|e| format!("{}", e))?;
        let t0 = Instant::now();
        let cap = 250_000u64;
        while sim.terminal.is_none() && sim.tick < cap {
            let d = match name {
                "pure_cycle" => cycle.dir_at(sim.body.head().unwrap()),
                "certified_shortcut" => choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg).dir,
                _ => choose_tail_safe_astar_dir(&sim),
            };
            sim.step_with_cycle_ranks(d, Some(&cycle.rank));
        }
        let ns = t0.elapsed().as_nanos().max(1) as u64;
        rows.push(json_obj(vec![
            ("strategy", JsonValue::String(name.to_string())),
            ("ticks", JsonValue::Number(sim.tick as f64)),
            ("final_length", JsonValue::Number(sim.body.len() as f64)),
            ("foods_eaten", JsonValue::Number(sim.foods_eaten as f64)),
            (
                "terminal",
                JsonValue::String(
                    sim.terminal
                        .map(|t| t.as_str().to_string())
                        .unwrap_or_else(|| "running".to_string()),
                ),
            ),
            ("tps", JsonValue::Number((sim.tick as f64) * 1e9 / (ns as f64))),
        ]));
    }
    Ok(JsonValue::Array(rows))
}
