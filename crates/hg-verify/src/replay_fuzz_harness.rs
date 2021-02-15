//! Deterministic edge-case & PRNG boundary fuzzing harness testing tiny grids,
//! same-tick tail vacate chases, opposite-direction reversals, and torus boundaries
//! step-by-step against the independent `OracleSim` reference semantics.

use hg_core::{
    DenseSim, DeterministicRng, DifferentialAuditor, Dir, GameMode, GridPos, RngKind, SimConfig,
    TopologyKind,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct FuzzHarnessSummary {
    pub cases_run: usize,
    pub total_steps_fuzzed: u64,
    pub tail_chases_verified: u64,
    pub reversals_rejected_cleanly: u64,
    pub passed: bool,
    pub first_failure: Option<String>,
}

impl FuzzHarnessSummary {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("cases_run", JsonValue::Number(self.cases_run as f64)),
            (
                "total_steps_fuzzed",
                JsonValue::Number(self.total_steps_fuzzed as f64),
            ),
            (
                "tail_chases_verified",
                JsonValue::Number(self.tail_chases_verified as f64),
            ),
            (
                "reversals_rejected_cleanly",
                JsonValue::Number(self.reversals_rejected_cleanly as f64),
            ),
            ("passed", JsonValue::Bool(self.passed)),
            (
                "first_failure",
                self.first_failure
                    .as_ref()
                    .map(|s| JsonValue::String(s.clone()))
                    .unwrap_or(JsonValue::Null),
            ),
        ])
    }
}

pub fn run_deterministic_fuzz_harness(seed: u64) -> FuzzHarnessSummary {
    let grids = [
        (2u32, 2u32, TopologyKind::BoundedWall),
        (2, 4, TopologyKind::BoundedWall),
        (3, 3, TopologyKind::TorusWrap),
        (6, 6, TopologyKind::BoundedWall),
        (7, 5, TopologyKind::TorusWrap),
        (8, 8, TopologyKind::BoundedWall),
    ];

    let mut total_steps_fuzzed = 0u64;
    let mut tail_chases_verified = 0u64;
    let mut reversals_rejected_cleanly = 0u64;

    for (idx, &(w, h, topo)) in grids.iter().enumerate() {
        let mut rng = DeterministicRng::new(
            RngKind::SplitMix64,
            seed.wrapping_add((idx as u64).wrapping_mul(7919)),
        );
        let mut cfg = SimConfig::standard_board(w, h, seed ^ (idx as u64));
        cfg.topology = topo;
        cfg.mode = GameMode::EndlessRerun;

        let init_body = [0u32, 1];
        let mut sim = match DenseSim::with_initial_body(cfg, &init_body, Dir::Right, false) {
            Ok(s) => s,
            Err(e) => {
                return FuzzHarnessSummary {
                    cases_run: idx,
                    total_steps_fuzzed,
                    tail_chases_verified,
                    reversals_rejected_cleanly,
                    passed: false,
                    first_failure: Some(format!("init {}x{} failed: {:?}", w, h, e)),
                };
            }
        };
        let mut auditor = match DifferentialAuditor::from_dense(&sim) {
            Ok(a) => a,
            Err(e) => {
                return FuzzHarnessSummary {
                    cases_run: idx,
                    total_steps_fuzzed,
                    tail_chases_verified,
                    reversals_rejected_cleanly,
                    passed: false,
                    first_failure: Some(format!("oracle init failed: {:?}", e)),
                };
            }
        };

        for _ in 0..600 {
            if sim.terminal.is_some() {
                break;
            }
            let req = Dir::ALL[(rng.uniform_u32(4)) as usize];
            let old_tail = sim.body.tail();
            let was_reverse = sim.body.len() > 1 && req == sim.current_dir.opposite();
            match auditor.audit_step(&mut sim, req) {
                Ok(out) => {
                    total_steps_fuzzed += 1;
                    if was_reverse && out.dir != req {
                        reversals_rejected_cleanly += 1;
                    }
                    if !out.ate_food
                        && out.terminal.is_none()
                        && out.next_head.x >= 0
                        && out.next_head.y >= 0
                    {
                        let nh_idx =
                            GridPos::new(out.next_head.x as u32, out.next_head.y as u32)
                                .to_index(w);
                        if Some(nh_idx) == old_tail {
                            tail_chases_verified += 1;
                        }
                    }
                }
                Err(e) => {
                    return FuzzHarnessSummary {
                        cases_run: idx,
                        total_steps_fuzzed,
                        tail_chases_verified,
                        reversals_rejected_cleanly,
                        passed: false,
                        first_failure: Some(e),
                    };
                }
            }
        }
    }

    FuzzHarnessSummary {
        cases_run: grids.len(),
        total_steps_fuzzed,
        tail_chases_verified,
        reversals_rejected_cleanly,
        passed: true,
        first_failure: None,
    }
}
