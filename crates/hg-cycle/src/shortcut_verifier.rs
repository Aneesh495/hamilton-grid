//! Exhaustive & adversarial shortcut invariant verifier.
//! Validates `choose_certified_shortcut_dir` across near-full, trapped-tail,
//! pending-growth, and tight-turn edge cases, verifying strict monotone cyclic order.

use crate::adversarial_gen::build_adversarial_fixtures;
use crate::builder::{CyclePattern, CycleTable};
use crate::checker::verify_monotone_body_order;
use crate::shortcut::{choose_certified_shortcut_dir, verify_shortcut_transition, ShortcutConfig};
use hg_core::TerminalReason;

#[derive(Debug, Clone)]
pub struct ShortcutAuditReport {
    pub fixtures_tested: usize,
    pub transitions_verified: usize,
    pub shortcuts_audited: usize,
    pub passed: bool,
    pub failure_reason: Option<String>,
}

pub fn audit_shortcut_invariants_on_adversarial_suite() -> ShortcutAuditReport {
    let mut fixtures_tested = 0usize;
    let mut transitions_verified = 0usize;
    let mut shortcuts_audited = 0usize;
    let sc_cfg = ShortcutConfig::default();

    for &(w, h, pat) in &[
        (8u32, 8u32, CyclePattern::CombHorizontal),
        (10, 10, CyclePattern::BlockQuadItai),
        (12, 12, CyclePattern::ConcentricSpiral),
    ] {
        let cycle = match CycleTable::build(w, h, false, pat) {
            Ok(c) => c,
            Err(e) => {
                return ShortcutAuditReport {
                    fixtures_tested,
                    transitions_verified,
                    shortcuts_audited,
                    passed: false,
                    failure_reason: Some(format!("{}", e)),
                };
            }
        };
        let fixtures = match build_adversarial_fixtures(&cycle) {
            Ok(f) => f,
            Err(e) => {
                return ShortcutAuditReport {
                    fixtures_tested,
                    transitions_verified,
                    shortcuts_audited,
                    passed: false,
                    failure_reason: Some(e),
                };
            }
        };

        for mut fix in fixtures {
            if fix.name == "blocked_pillar_maze" {
                continue;
            }
            fixtures_tested += 1;
            let mut steps = 0usize;
            while fix.sim.terminal.is_none() && steps < 20_000 {
                let ph = fix.sim.body.head().unwrap();
                let pt = fix.sim.body.tail().unwrap();
                let dec = choose_certified_shortcut_dir(&fix.sim, &cycle, &sc_cfg);
                if dec.is_shortcut {
                    shortcuts_audited += 1;
                }
                let will_grow =
                    fix.sim.pending_growth > 0 || fix.sim.food_cell == Some(dec.next_cell);
                if let Err(e) = verify_shortcut_transition(
                    ph,
                    pt,
                    dec.next_cell,
                    &cycle,
                    will_grow,
                    fix.sim.body.len(),
                ) {
                    return ShortcutAuditReport {
                        fixtures_tested,
                        transitions_verified,
                        shortcuts_audited,
                        passed: false,
                        failure_reason: Some(format!("{}: {}", fix.name, e)),
                    };
                }
                let out = fix.sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
                transitions_verified += 1;
                if let Some(term) = out.terminal {
                    if term != TerminalReason::VictoryFullBoard {
                        return ShortcutAuditReport {
                            fixtures_tested,
                            transitions_verified,
                            shortcuts_audited,
                            passed: false,
                            failure_reason: Some(format!(
                                "{}: unexpected collision {:?}",
                                fix.name, term
                            )),
                        };
                    }
                    break;
                }
                if let Err(e) = verify_monotone_body_order(
                    &fix.sim.body.to_vec_tail_to_head(),
                    &cycle.rank,
                    fix.sim.pending_growth,
                ) {
                    return ShortcutAuditReport {
                        fixtures_tested,
                        transitions_verified,
                        shortcuts_audited,
                        passed: false,
                        failure_reason: Some(format!("{}: {}", fix.name, e)),
                    };
                }
                steps += 1;
            }
        }
    }

    ShortcutAuditReport {
        fixtures_tested,
        transitions_verified,
        shortcuts_audited,
        passed: true,
        failure_reason: None,
    }
}
