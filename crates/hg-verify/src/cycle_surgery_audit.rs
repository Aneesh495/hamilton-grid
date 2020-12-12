//! Exhaustive verification of 2x2 plaquette turn optimization and
//! blocked-2x2 obstacle cycle surgery across patterns and rectangular grids.

use hg_core::{DenseSim, SimConfig, TerminalReason, TopologyKind};
use hg_cycle::{
    build_cycle_around_2x2_obstacles, choose_certified_shortcut_dir, optimize_cycle_turns,
    verify_cycle_certificate, CyclePattern, ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct CycleSurgeryAuditReport {
    pub patterns_tested: usize,
    pub blocked_cases_tested: usize,
    pub total_turns_eliminated: u64,
    pub post_surgery_full_fills_ok: usize,
    pub passed: bool,
    pub failure_detail: Option<String>,
}

impl CycleSurgeryAuditReport {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            (
                "patterns_tested",
                JsonValue::Number(self.patterns_tested as f64),
            ),
            (
                "blocked_cases_tested",
                JsonValue::Number(self.blocked_cases_tested as f64),
            ),
            (
                "total_turns_eliminated",
                JsonValue::Number(self.total_turns_eliminated as f64),
            ),
            (
                "post_surgery_full_fills_ok",
                JsonValue::Number(self.post_surgery_full_fills_ok as f64),
            ),
            ("passed", JsonValue::Bool(self.passed)),
            (
                "failure_detail",
                self.failure_detail
                    .as_ref()
                    .map(|s| JsonValue::String(s.clone()))
                    .unwrap_or(JsonValue::Null),
            ),
        ])
    }
}

pub fn run_cycle_surgery_audit(seed: u64) -> CycleSurgeryAuditReport {
    let cases = [
        (CyclePattern::CombHorizontal, 12, 12, false),
        (CyclePattern::CombVertical, 12, 16, false),
        (CyclePattern::ConcentricSpiral, 16, 16, false),
        (CyclePattern::BlockQuadItai, 16, 16, false),
        (CyclePattern::TorusStrip, 12, 12, true),
    ];

    let mut patterns_tested = 0usize;
    let mut total_turns_eliminated = 0u64;
    let mut post_surgery_full_fills_ok = 0usize;
    let sc_cfg = ShortcutConfig::default();

    for (pat, w, h, wrap) in cases {
        let tbl = match hg_cycle::CycleTable::build(w, h, wrap, pat) {
            Ok(t) => t,
            Err(e) => {
                return CycleSurgeryAuditReport {
                    patterns_tested,
                    blocked_cases_tested: 0,
                    total_turns_eliminated,
                    post_surgery_full_fills_ok,
                    passed: false,
                    failure_detail: Some(format!("build {:?} failed: {:?}", pat, e)),
                };
            }
        };

        let (opt, opt_rep) = match optimize_cycle_turns(&tbl, 4) {
            Ok(x) => x,
            Err(e) => {
                return CycleSurgeryAuditReport {
                    patterns_tested,
                    blocked_cases_tested: 0,
                    total_turns_eliminated,
                    post_surgery_full_fills_ok,
                    passed: false,
                    failure_detail: Some(format!("optimize {:?} failed: {:?}", pat, e)),
                };
            }
        };

        let cert = verify_cycle_certificate(&opt);
        if !cert.valid {
            return CycleSurgeryAuditReport {
                patterns_tested,
                blocked_cases_tested: 0,
                total_turns_eliminated,
                post_surgery_full_fills_ok,
                passed: false,
                failure_detail: Some(format!(
                    "post-surgery {:?} failed certificate: {:?}",
                    pat, cert.errors
                )),
            };
        }

        patterns_tested += 1;
        total_turns_eliminated += opt_rep.turns_reduced;

        // Run a real full fill over the post-surgery optimized cycle!
        let (ib, id) = opt.aligned_initial_body(3);
        let mut cfg = SimConfig::standard_board(w, h, seed ^ (patterns_tested as u64));
        if wrap {
            cfg.topology = TopologyKind::TorusWrap;
        }
        cfg.max_ticks = Some(((w as u64) * (h as u64)).saturating_mul(256));
        let mut sim = match DenseSim::with_initial_body(cfg, &ib, id, false) {
            Ok(s) => s,
            Err(e) => {
                return CycleSurgeryAuditReport {
                    patterns_tested,
                    blocked_cases_tested: 0,
                    total_turns_eliminated,
                    post_surgery_full_fills_ok,
                    passed: false,
                    failure_detail: Some(format!("init {:?} failed: {:?}", pat, e)),
                };
            }
        };

        while sim.terminal.is_none() {
            let d = choose_certified_shortcut_dir(&sim, &opt, &sc_cfg).dir;
            sim.step_with_cycle_ranks(d, Some(&opt.rank));
        }
        if sim.terminal != Some(TerminalReason::VictoryFullBoard) {
            return CycleSurgeryAuditReport {
                patterns_tested,
                blocked_cases_tested: 0,
                total_turns_eliminated,
                post_surgery_full_fills_ok,
                passed: false,
                failure_detail: Some(format!(
                    "post-surgery fill {:?} failed: {:?}",
                    pat, sim.terminal
                )),
            };
        }
        post_surgery_full_fills_ok += 1;
    }

    let blocked_configs: &[&[(u32, u32)]] = &[&[(1, 1)], &[(2, 2), (4, 4)], &[(1, 3), (3, 1), (3, 3)]];
    let mut blocked_cases_tested = 0usize;
    for &obs in blocked_configs {
        match build_cycle_around_2x2_obstacles(12, 12, obs) {
            Ok(res) if res.valid && res.cycle.len() == res.playable_count => {
                blocked_cases_tested += 1;
            }
            Ok(res) => {
                return CycleSurgeryAuditReport {
                    patterns_tested,
                    blocked_cases_tested,
                    total_turns_eliminated,
                    post_surgery_full_fills_ok,
                    passed: false,
                    failure_detail: Some(format!("invalid blocked 2x2 cycle: len={}", res.cycle.len())),
                };
            }
            Err(e) => {
                return CycleSurgeryAuditReport {
                    patterns_tested,
                    blocked_cases_tested,
                    total_turns_eliminated,
                    post_surgery_full_fills_ok,
                    passed: false,
                    failure_detail: Some(format!("blocked 2x2 build error: {}", e)),
                };
            }
        }
    }

    CycleSurgeryAuditReport {
        patterns_tested,
        blocked_cases_tested,
        total_turns_eliminated,
        post_surgery_full_fills_ok,
        passed: true,
        failure_detail: None,
    }
}
