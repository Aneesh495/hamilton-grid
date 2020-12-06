//! Cross-pattern experimental comparison runner benchmarking all 5 cycle
//! geometries on full fills with geometry, turn-reduction, and speedup metrics.

use hg_core::{DenseSim, SimConfig, TerminalReason, TopologyKind};
use hg_cycle::{
    choose_certified_shortcut_dir, measure_cycle_geometry, optimize_cycle_turns,
    ContiguousBatchRunner, CyclePattern, CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct PatternMatrixRow {
    pub pattern: String,
    pub wrap: bool,
    pub initial_turns: u64,
    pub optimized_turns: u64,
    pub mean_corridor_len: f64,
    pub pure_batch_ticks: u64,
    pub shortcut_ticks: u64,
    pub speedup_vs_pure: f64,
    pub wall_ms: f64,
    pub victory: bool,
}

impl PatternMatrixRow {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("pattern", JsonValue::String(self.pattern.clone())),
            ("wrap", JsonValue::Bool(self.wrap)),
            ("initial_turns", JsonValue::Number(self.initial_turns as f64)),
            (
                "optimized_turns",
                JsonValue::Number(self.optimized_turns as f64),
            ),
            (
                "mean_corridor_len",
                JsonValue::Number(self.mean_corridor_len),
            ),
            (
                "pure_batch_ticks",
                JsonValue::Number(self.pure_batch_ticks as f64),
            ),
            (
                "shortcut_ticks",
                JsonValue::Number(self.shortcut_ticks as f64),
            ),
            ("speedup_vs_pure", JsonValue::Number(self.speedup_vs_pure)),
            ("wall_ms", JsonValue::Number(self.wall_ms)),
            ("victory", JsonValue::Bool(self.victory)),
        ])
    }
}

pub fn run_cross_pattern_benchmark(dim: u32, seed: u64) -> Result<Vec<PatternMatrixRow>, String> {
    let patterns = [
        (CyclePattern::CombHorizontal, false),
        (CyclePattern::CombVertical, false),
        (CyclePattern::ConcentricSpiral, false),
        (CyclePattern::BlockQuadItai, false),
        (CyclePattern::TorusStrip, true),
    ];

    let mut rows = Vec::with_capacity(patterns.len());
    let sc_cfg = ShortcutConfig::default();

    for (pat, wrap) in patterns {
        let cycle = CycleTable::build(dim, dim, wrap, pat).map_err(|e| format!("{:?}", e))?;
        let geom = measure_cycle_geometry(&cycle);
        let (_, opt_rep) = optimize_cycle_turns(&cycle, 3).map_err(|e| format!("{:?}", e))?;

        let (ib, id) = cycle.aligned_initial_body(3);
        let mut pure_cfg = SimConfig::standard_board(dim, dim, seed);
        if wrap {
            pure_cfg.topology = TopologyKind::TorusWrap;
        }
        pure_cfg.max_ticks = Some(((dim as u64) * (dim as u64)).saturating_mul(256));
        let pure_sim = DenseSim::with_initial_body(pure_cfg, &ib, id, false)
            .map_err(|e| format!("{:?}", e))?;
        let mut runner = ContiguousBatchRunner::from_contiguous_sim(&pure_sim, &cycle)?;
        while runner.terminal.is_none() {
            runner.advance_to_next_food(&cycle)?;
        }

        let t0 = Instant::now();
        let mut sc_sim_cfg = SimConfig::standard_board(dim, dim, seed);
        if wrap {
            sc_sim_cfg.topology = TopologyKind::TorusWrap;
        }
        sc_sim_cfg.max_ticks = Some(((dim as u64) * (dim as u64)).saturating_mul(256));
        let mut sc_sim = DenseSim::with_initial_body(sc_sim_cfg, &ib, id, false)
            .map_err(|e| format!("{:?}", e))?;
        while sc_sim.terminal.is_none() {
            let d = choose_certified_shortcut_dir(&sc_sim, &cycle, &sc_cfg).dir;
            sc_sim.step_with_cycle_ranks(d, Some(&cycle.rank));
        }
        let wall_ms = t0.elapsed().as_secs_f64() * 1000.0;

        rows.push(PatternMatrixRow {
            pattern: pat.as_str().to_string(),
            wrap,
            initial_turns: geom.total_turns,
            optimized_turns: opt_rep.final_turns,
            mean_corridor_len: geom.mean_corridor_len,
            pure_batch_ticks: runner.tick,
            shortcut_ticks: sc_sim.tick,
            speedup_vs_pure: runner.tick as f64 / sc_sim.tick.max(1) as f64,
            wall_ms,
            victory: sc_sim.terminal == Some(TerminalReason::VictoryFullBoard),
        });
    }

    Ok(rows)
}

pub fn pattern_matrix_to_csv(rows: &[PatternMatrixRow]) -> String {
    let mut out = String::from(
        "pattern,wrap,initial_turns,optimized_turns,mean_corridor_len,pure_batch_ticks,shortcut_ticks,speedup_vs_pure,wall_ms,victory\n",
    );
    for r in rows {
        out.push_str(&format!(
            "{},{},{},{},{:.2},{},{},{:.3},{:.3},{}\n",
            r.pattern,
            r.wrap,
            r.initial_turns,
            r.optimized_turns,
            r.mean_corridor_len,
            r.pure_batch_ticks,
            r.shortcut_ticks,
            r.speedup_vs_pure,
            r.wall_ms,
            r.victory
        ));
    }
    out
}
