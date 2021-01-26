//! End-to-end turn-saving benchmark auditing pre-surgery vs 2x2-plaquette-optimized
//! cycles across fill trajectories, verifying bend reduction and victory preservation.

use hg_core::{DenseSim, SimConfig, TerminalReason, TopologyKind};
use hg_cycle::{
    choose_certified_shortcut_dir, measure_cycle_geometry, optimize_cycle_turns, CyclePattern,
    CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct TurnSavingAuditRow {
    pub pattern: String,
    pub dim: u32,
    pub raw_cycle_turns: u64,
    pub opt_cycle_turns: u64,
    pub raw_fill_turns: u64,
    pub opt_fill_turns: u64,
    pub raw_fill_ticks: u64,
    pub opt_fill_ticks: u64,
    pub opt_max_corridor: u32,
    pub both_victorious: bool,
}

impl TurnSavingAuditRow {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("pattern", JsonValue::String(self.pattern.clone())),
            ("dim", JsonValue::Number(self.dim as f64)),
            (
                "raw_cycle_turns",
                JsonValue::Number(self.raw_cycle_turns as f64),
            ),
            (
                "opt_cycle_turns",
                JsonValue::Number(self.opt_cycle_turns as f64),
            ),
            (
                "raw_fill_turns",
                JsonValue::Number(self.raw_fill_turns as f64),
            ),
            (
                "opt_fill_turns",
                JsonValue::Number(self.opt_fill_turns as f64),
            ),
            (
                "raw_fill_ticks",
                JsonValue::Number(self.raw_fill_ticks as f64),
            ),
            (
                "opt_fill_ticks",
                JsonValue::Number(self.opt_fill_ticks as f64),
            ),
            (
                "opt_max_corridor",
                JsonValue::Number(self.opt_max_corridor as f64),
            ),
            ("both_victorious", JsonValue::Bool(self.both_victorious)),
        ])
    }
}

pub fn benchmark_turn_saving_fills(dim: u32, seed: u64) -> Result<Vec<TurnSavingAuditRow>, String> {
    let patterns = [
        (CyclePattern::CombHorizontal, false),
        (CyclePattern::CombVertical, false),
        (CyclePattern::ConcentricSpiral, false),
        (CyclePattern::BlockQuadItai, false),
        (CyclePattern::TorusStrip, true),
    ];

    let mut out = Vec::with_capacity(patterns.len());
    for (pat, wrap) in patterns {
        let raw_cyc = CycleTable::build(dim, dim, wrap, pat).map_err(|e| format!("{:?}", e))?;
        let raw_geom = measure_cycle_geometry(&raw_cyc);
        let (opt_cyc, _) = optimize_cycle_turns(&raw_cyc, 4).map_err(|e| format!("{:?}", e))?;
        let opt_geom = measure_cycle_geometry(&opt_cyc);

        let (raw_ticks, raw_turns, raw_ok) = run_single_fill(&raw_cyc, dim, wrap, seed)?;
        let (opt_ticks, opt_turns, opt_ok) = run_single_fill(&opt_cyc, dim, wrap, seed)?;

        out.push(TurnSavingAuditRow {
            pattern: pat.as_str().to_string(),
            dim,
            raw_cycle_turns: raw_geom.total_turns,
            opt_cycle_turns: opt_geom.total_turns,
            raw_fill_turns: raw_turns,
            opt_fill_turns: opt_turns,
            raw_fill_ticks: raw_ticks,
            opt_fill_ticks: opt_ticks,
            opt_max_corridor: opt_geom.max_corridor_len,
            both_victorious: raw_ok && opt_ok,
        });
    }
    Ok(out)
}

fn run_single_fill(
    cycle: &CycleTable,
    dim: u32,
    wrap: bool,
    seed: u64,
) -> Result<(u64, u64, bool), String> {
    let (ib, id) = cycle.aligned_initial_body(3);
    let mut cfg = SimConfig::standard_board(dim, dim, seed);
    if wrap {
        cfg.topology = TopologyKind::TorusWrap;
    }
    cfg.max_ticks = Some(((dim as u64) * (dim as u64)).saturating_mul(256));
    let mut sim =
        DenseSim::with_initial_body(cfg, &ib, id, false).map_err(|e| format!("{:?}", e))?;
    let sc = ShortcutConfig::default();
    while sim.terminal.is_none() {
        let d = choose_certified_shortcut_dir(&sim, cycle, &sc).dir;
        sim.step_with_cycle_ranks(d, Some(&cycle.rank));
    }
    Ok((
        sim.tick,
        sim.turns,
        sim.terminal == Some(TerminalReason::VictoryFullBoard),
    ))
}

pub fn summarize_turn_savings_csv(rows: &[TurnSavingAuditRow]) -> String {
    let mut csv = String::from(
        "pattern,dim,raw_cycle_turns,opt_cycle_turns,raw_fill_turns,opt_fill_turns,raw_fill_ticks,opt_fill_ticks,opt_max_corridor,both_victorious\n",
    );
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            r.pattern,
            r.dim,
            r.raw_cycle_turns,
            r.opt_cycle_turns,
            r.raw_fill_turns,
            r.opt_fill_turns,
            r.raw_fill_ticks,
            r.opt_fill_ticks,
            r.opt_max_corridor,
            r.both_victorious
        ));
    }
    csv
}
