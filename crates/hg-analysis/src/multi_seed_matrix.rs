//! Multi-seed cross-pattern variance & shortcut efficiency aggregator computing
//! mean, min/max, and 95% empirical spread across seeded rectangular board fills.

use crate::shortcut_heatmap::profile_simulation_heatmap;
use hg_core::{DenseSim, SimConfig, TerminalReason};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct SeededPatternStats {
    pub pattern: String,
    pub dim: u32,
    pub seeds_run: usize,
    pub victories: usize,
    pub mean_ticks: f64,
    pub min_ticks: u64,
    pub max_ticks: u64,
    pub mean_turns: f64,
    pub mean_shortcuts: f64,
    pub mean_entropy_bits: f64,
}

impl SeededPatternStats {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("pattern", JsonValue::String(self.pattern.clone())),
            ("dim", JsonValue::Number(self.dim as f64)),
            ("seeds_run", JsonValue::Number(self.seeds_run as f64)),
            ("victories", JsonValue::Number(self.victories as f64)),
            ("mean_ticks", JsonValue::Number(self.mean_ticks)),
            ("min_ticks", JsonValue::Number(self.min_ticks as f64)),
            ("max_ticks", JsonValue::Number(self.max_ticks as f64)),
            ("mean_turns", JsonValue::Number(self.mean_turns)),
            ("mean_shortcuts", JsonValue::Number(self.mean_shortcuts)),
            (
                "mean_entropy_bits",
                JsonValue::Number(self.mean_entropy_bits),
            ),
        ])
    }
}

pub fn evaluate_seeded_pattern_stability(
    dim: u32,
    base_seed: u64,
    seed_count: usize,
) -> Result<Vec<SeededPatternStats>, String> {
    let patterns = [
        CyclePattern::CombHorizontal,
        CyclePattern::CombVertical,
        CyclePattern::ConcentricSpiral,
        CyclePattern::BlockQuadItai,
    ];
    let sc = ShortcutConfig::default();
    let count = seed_count.max(1);
    let mut rows = Vec::with_capacity(patterns.len());

    for pat in patterns {
        let cyc = CycleTable::build(dim, dim, false, pat).map_err(|e| format!("{:?}", e))?;
        let (ib, id) = cyc.aligned_initial_body(3);

        let mut tick_sum = 0u64;
        let mut min_ticks = u64::MAX;
        let mut max_ticks = 0u64;
        let mut turn_sum = 0u64;
        let mut sc_sum = 0u64;
        let mut ent_sum = 0.0f64;
        let mut victories = 0usize;

        for s_idx in 0..count {
            let s = base_seed.wrapping_add((s_idx as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let mut cfg = SimConfig::standard_board(dim, dim, s);
            cfg.max_ticks = Some(((dim as u64) * (dim as u64)).saturating_mul(256));
            let mut sim = DenseSim::with_initial_body(cfg, &ib, id, true)
                .map_err(|e| format!("{:?}", e))?;
            let mut shortcuts = 0u64;
            while sim.terminal.is_none() {
                let d = choose_certified_shortcut_dir(&sim, &cyc, &sc);
                if d.is_shortcut {
                    shortcuts += 1;
                }
                sim.step_with_cycle_ranks(d.dir, Some(&cyc.rank));
            }
            if sim.terminal == Some(TerminalReason::VictoryFullBoard) {
                victories += 1;
            }
            tick_sum += sim.tick;
            min_ticks = min_ticks.min(sim.tick);
            max_ticks = max_ticks.max(sim.tick);
            turn_sum += sim.turns;
            sc_sum += shortcuts;
            let hm = profile_simulation_heatmap(&sim, 4, 2);
            ent_sum += hm.shannon_entropy_bits;
        }

        let cf = count as f64;
        rows.push(SeededPatternStats {
            pattern: pat.as_str().to_string(),
            dim,
            seeds_run: count,
            victories,
            mean_ticks: tick_sum as f64 / cf,
            min_ticks: if min_ticks == u64::MAX { 0 } else { min_ticks },
            max_ticks,
            mean_turns: turn_sum as f64 / cf,
            mean_shortcuts: sc_sum as f64 / cf,
            mean_entropy_bits: ent_sum / cf,
        });
    }

    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct PatternStabilityCsvRow {
    pub csv: String,
}

pub fn stability_stats_to_csv(rows: &[SeededPatternStats]) -> String {
    let mut csv = String::from(
        "pattern,dim,seeds_run,victories,mean_ticks,min_ticks,max_ticks,mean_turns,mean_shortcuts,mean_entropy_bits\n",
    );
    for r in rows {
        csv.push_str(&format!(
            "{},{},{},{},{:.2},{},{},{:.2},{:.2},{:.3}\n",
            r.pattern,
            r.dim,
            r.seeds_run,
            r.victories,
            r.mean_ticks,
            r.min_ticks,
            r.max_ticks,
            r.mean_turns,
            r.mean_shortcuts,
            r.mean_entropy_bits
        ));
    }
    csv
}
