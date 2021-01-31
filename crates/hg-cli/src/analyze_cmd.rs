use hg_analysis::{
    audit_all_rng_deep_diagnostics, audit_tiny_board_suite, benchmark_turn_saving_fills,
    build_default_topology_catalog, catalog_to_csv, catalog_to_json,
    evaluate_seeded_pattern_stability, profile_simulation_heatmap, run_cross_pattern_benchmark,
    run_hazard_avoidance_study, run_scaling_law_benchmark, stability_stats_to_csv,
    summarize_turn_savings_csv,
};
use hg_core::{DenseSim, SimConfig};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, write_atomic_bytes, JsonValue};
use std::path::Path;

pub fn run_analyze(out_dir: &Path, seed: u64) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("mkdir {}: {}", out_dir.display(), e))?;

    let state_graphs = audit_tiny_board_suite()?;
    let scaling = run_scaling_law_benchmark(&[12, 16, 24, 32, 48, 64], seed, CyclePattern::CombHorizontal)?;
    let catalog = build_default_topology_catalog();

    // Run a 128x128 shortcut fill up to 25,000 ticks with heatmap enabled for spatial distribution telemetry.
    let hm_cycle = CycleTable::build(128, 128, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (init_body, init_dir) = hm_cycle.aligned_initial_body(3);
    let hm_cfg = SimConfig::standard_board(128, 128, seed ^ 0x55aa);
    let mut hm_sim =
        DenseSim::with_initial_body(hm_cfg, &init_body, init_dir, true).map_err(|e| format!("{:?}", e))?;
    let sc_cfg = ShortcutConfig::default();
    for _ in 0..25_000 {
        if hm_sim.terminal.is_some() {
            break;
        }
        let d = choose_certified_shortcut_dir(&hm_sim, &hm_cycle, &sc_cfg).dir;
        hm_sim.step_with_cycle_ranks(d, Some(&hm_cycle.rank));
    }
    let heatmap_prof = profile_simulation_heatmap(&hm_sim, 16, 8);
    let pattern_rows = run_cross_pattern_benchmark(16, seed)?;
    let turn_savings = benchmark_turn_saving_fills(16, seed)?;
    let seed_stability = evaluate_seeded_pattern_stability(16, seed, 4)?;
    let rng_diag = audit_all_rng_deep_diagnostics(seed);
    let hazard_study = run_hazard_avoidance_study(seed)?;

    let report = json_obj(vec![
        ("seed", JsonValue::Number(seed as f64)),
        (
            "tiny_state_graphs",
            JsonValue::Array(state_graphs.iter().map(|g| g.to_json()).collect()),
        ),
        ("scaling_laws", scaling.to_json()),
        ("topology_catalog", catalog_to_json(&catalog)),
        ("spatial_heatmap_128x128", heatmap_prof.to_json()),
        (
            "pattern_matrix_16x16",
            JsonValue::Array(pattern_rows.iter().map(|r| r.to_json()).collect()),
        ),
        (
            "turn_savings_16x16",
            JsonValue::Array(turn_savings.iter().map(|r| r.to_json()).collect()),
        ),
        (
            "seed_stability_16x16",
            JsonValue::Array(seed_stability.iter().map(|r| r.to_json()).collect()),
        ),
        (
            "rng_deep_diagnostics",
            JsonValue::Array(rng_diag.iter().map(|r| r.to_json()).collect()),
        ),
        (
            "hazard_corridor_study",
            JsonValue::Array(hazard_study.iter().map(|r| r.to_json()).collect()),
        ),
    ]);

    write_atomic_bytes(
        &out_dir.join("analysis_report.json"),
        report.to_pretty_string().as_bytes(),
    )?;
    write_atomic_bytes(&out_dir.join("scaling_laws.csv"), scaling.to_csv().as_bytes())?;
    write_atomic_bytes(
        &out_dir.join("topology_catalog.csv"),
        catalog_to_csv(&catalog).as_bytes(),
    )?;
    write_atomic_bytes(
        &out_dir.join("turn_savings.csv"),
        summarize_turn_savings_csv(&turn_savings).as_bytes(),
    )?;
    write_atomic_bytes(
        &out_dir.join("pattern_stability.csv"),
        stability_stats_to_csv(&seed_stability).as_bytes(),
    )?;

    println!(
        "analysis complete: {} state graphs (0 dead ends), scaling shortcut slope={:.3} R2={:.4}, topology={}/{}, heatmap H={:.2} bits Gini={:.3}",
        state_graphs.len(),
        scaling.shortcut_fit.exponent_b,
        scaling.shortcut_fit.r_squared,
        catalog.iter().filter(|e| e.invariant_matched).count(),
        catalog.len(),
        heatmap_prof.shannon_entropy_bits,
        heatmap_prof.gini_coefficient
    );
    Ok(())
}
