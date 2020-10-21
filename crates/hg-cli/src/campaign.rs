//! Multi-seed parallel acceptance campaign runner (`campaign` subcommand).
//! Executes multi-seed full-fill, cycle-pattern, and non-growth avoidance sweeps
//! across CPU threads using `hg_core::run_parallel_sweep`, reporting exact seeds,
//! timeouts, hardware profile, and cross-engine parity results.

use hg_core::{
    run_parallel_sweep, summarize_sweep, GameMode, RngKind, SimConfig, SweepTask, TopologyKind,
};
use hg_cycle::{
    choose_certified_shortcut_dir, choose_tail_safe_astar_dir, CyclePattern, CycleTable,
    ShortcutConfig,
};
use hg_replay::{json_obj, write_atomic_bytes, HardwareProfile, JsonValue};
use hg_verify::run_cross_engine_parity_audit;
use std::path::Path;
use std::time::Instant;

pub fn run_campaign(repo_root: &Path, out_path: &Path, seeds: usize) -> Result<JsonValue, String> {
    let t0 = Instant::now();
    let hw = HardwareProfile::detect(repo_root);
    let workers = (hw.logical_cores as usize).max(2).min(8);

    // 1. Multi-seed 24x24 certified shortcut full-fill sweep
    let cyc24 = CycleTable::build(24, 24, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{}", e))?;
    let sc_cfg = ShortcutConfig::default();
    let mut tasks_24 = Vec::new();
    for s in 0..seeds.max(3) {
        let mut cfg = SimConfig::standard_board(24, 24, 202600 + (s as u64) * 7919);
        cfg.rng_kind = match s % 3 {
            0 => RngKind::Xoroshiro256PlusPlus,
            1 => RngKind::Pcg32,
            _ => RngKind::SplitMix64,
        };
        tasks_24.push(SweepTask {
            task_id: format!("ff_24x24_seed_{}", s),
            config: cfg,
            max_ticks: 2_000_000,
        });
    }

    let outcomes_24 = run_parallel_sweep(&tasks_24, workers, |sim| {
        choose_certified_shortcut_dir(sim, &cyc24, &sc_cfg).dir
    });
    let (v24, e24, t24, _) = summarize_sweep(&outcomes_24);

    // 2. Multi-seed 15x15 odd blocked graph fallback sweep (TailSafeAStar)
    let mut tasks_15 = Vec::new();
    for s in 0..seeds.max(3) {
        let mut cfg = SimConfig::standard_board(15, 15, 7000 + (s as u64) * 313);
        cfg.topology = TopologyKind::BlockedGraph;
        cfg.mode = GameMode::EndlessNoGrowth;
        cfg.growth_per_food = 0;
        tasks_15.push(SweepTask {
            task_id: format!("blocked_15x15_seed_{}", s),
            config: cfg,
            max_ticks: 5_000,
        });
    }
    let outcomes_15 = run_parallel_sweep(&tasks_15, workers, |sim| choose_tail_safe_astar_dir(sim));
    let (_, e15, t15, _) = summarize_sweep(&outcomes_15);

    // 3. Cross-engine parity audit
    let cc = run_cross_engine_parity_audit(20261213);

    let rows_24: Vec<JsonValue> = outcomes_24
        .iter()
        .map(|o| {
            json_obj(vec![
                ("task_id", JsonValue::String(o.task_id.clone())),
                ("seed", JsonValue::Number(o.seed as f64)),
                ("ticks", JsonValue::Number(o.ticks as f64)),
                ("final_len", JsonValue::Number(o.final_len as f64)),
                ("foods_eaten", JsonValue::Number(o.foods_eaten as f64)),
                (
                    "terminal",
                    JsonValue::String(
                        o.terminal
                            .map(|t| t.as_str().to_string())
                            .unwrap_or_else(|| "budget".to_string()),
                    ),
                ),
            ])
        })
        .collect();

    let report = json_obj(vec![
        ("hardware", hw.to_json()),
        ("workers_used", JsonValue::Number(workers as f64)),
        ("wall_secs", JsonValue::Number(t0.elapsed().as_secs_f64())),
        ("sweep_24x24_victories", JsonValue::Number(v24 as f64)),
        ("sweep_24x24_total", JsonValue::Number(outcomes_24.len() as f64)),
        ("sweep_24x24_ticks", JsonValue::Number(t24 as f64)),
        ("sweep_15x15_ticks", JsonValue::Number(t15 as f64)),
        ("errors", JsonValue::Number((e24 + e15) as f64)),
        (
            "cross_engine_parity",
            json_obj(vec![
                ("steps_checked", JsonValue::Number(cc.steps_checked as f64)),
                ("dense_vs_fenwick_ok", JsonValue::Bool(cc.dense_vs_fenwick_ok)),
                ("dense_vs_oracle_ok", JsonValue::Bool(cc.dense_vs_oracle_ok)),
                ("hilbert_fill_ok", JsonValue::Bool(cc.hilbert_shortcut_fill_ok)),
                ("detail", JsonValue::String(cc.detail)),
            ]),
        ),
        ("runs_24x24", JsonValue::Array(rows_24)),
    ]);

    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!(
        "campaign complete: 24x24={}/{}, parity={}",
        v24,
        outcomes_24.len(),
        cc.dense_vs_fenwick_ok && cc.dense_vs_oracle_ok
    );
    Ok(report)
}
