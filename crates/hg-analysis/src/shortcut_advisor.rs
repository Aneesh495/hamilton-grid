//! Pareto hyperparameter sweep over `ShortcutConfig` tuning `pure_cycle_cutoff_bps`,
//! `max_jump_pct`, and `base_headroom` for optimal tick vs turn minimization.

use hg_core::{DenseSim, SimConfig, TerminalReason};
use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct AdvisorCandidate {
    pub pure_cycle_cutoff_bps: u32,
    pub max_jump_pct: u32,
    pub base_headroom: u32,
    pub total_ticks: u64,
    pub total_turns: u64,
    pub shortcuts_taken: u64,
    pub victory: bool,
    pub pareto_optimal: bool,
}

impl AdvisorCandidate {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            (
                "pure_cycle_cutoff_bps",
                JsonValue::Number(self.pure_cycle_cutoff_bps as f64),
            ),
            ("max_jump_pct", JsonValue::Number(self.max_jump_pct as f64)),
            ("base_headroom", JsonValue::Number(self.base_headroom as f64)),
            ("total_ticks", JsonValue::Number(self.total_ticks as f64)),
            ("total_turns", JsonValue::Number(self.total_turns as f64)),
            (
                "shortcuts_taken",
                JsonValue::Number(self.shortcuts_taken as f64),
            ),
            ("victory", JsonValue::Bool(self.victory)),
            ("pareto_optimal", JsonValue::Bool(self.pareto_optimal)),
        ])
    }
}

pub fn sweep_shortcut_pareto_frontier(
    width: u32,
    height: u32,
    seed: u64,
    pattern: CyclePattern,
) -> Result<Vec<AdvisorCandidate>, String> {
    let cycle = CycleTable::build(width, height, false, pattern).map_err(|e| format!("{:?}", e))?;
    let (init_body, init_dir) = cycle.aligned_initial_body(3);
    let total_cells = (width as u64) * (height as u64);

    let cutoffs = [8000u32, 9000, 9400];
    let jump_pcts = [50u32, 75, 90];
    let headrooms = [2u32, 4];

    let mut results = Vec::new();
    for &cutoff in &cutoffs {
        for &jump_pct in &jump_pcts {
            for &headroom in &headrooms {
                let mut cfg = SimConfig::standard_board(width, height, seed);
                cfg.max_ticks = Some(total_cells * total_cells * 2);
                let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, false)
                    .map_err(|e| format!("{:?}", e))?;
                let sc = ShortcutConfig {
                    pure_cycle_cutoff_bps: cutoff,
                    base_headroom: headroom,
                    max_jump_pct: jump_pct,
                    minimize_turns: true,
                };
                let mut shortcuts = 0u64;
                while sim.terminal.is_none() {
                    let d = choose_certified_shortcut_dir(&sim, &cycle, &sc);
                    if d.is_shortcut {
                        shortcuts += 1;
                    }
                    sim.step_with_cycle_ranks(d.dir, Some(&cycle.rank));
                }
                results.push(AdvisorCandidate {
                    pure_cycle_cutoff_bps: cutoff,
                    max_jump_pct: jump_pct,
                    base_headroom: headroom,
                    total_ticks: sim.tick,
                    total_turns: sim.turns,
                    shortcuts_taken: shortcuts,
                    victory: sim.terminal == Some(TerminalReason::VictoryFullBoard),
                    pareto_optimal: false,
                });
            }
        }
    }

    // Mark Pareto non-dominated candidates minimizing (total_ticks, total_turns)
    let len = results.len();
    for i in 0..len {
        if !results[i].victory {
            continue;
        }
        let mut dominated = false;
        for j in 0..len {
            if i == j || !results[j].victory {
                continue;
            }
            if results[j].total_ticks <= results[i].total_ticks
                && results[j].total_turns <= results[i].total_turns
                && (results[j].total_ticks < results[i].total_ticks
                    || results[j].total_turns < results[i].total_turns)
            {
                dominated = true;
                break;
            }
        }
        results[i].pareto_optimal = !dominated;
    }

    results.sort_by_key(|c| (c.total_ticks, c.total_turns));
    Ok(results)
}
