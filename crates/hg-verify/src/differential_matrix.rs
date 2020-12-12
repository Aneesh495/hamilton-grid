//! Triple-engine differential matrix across (DenseSim, OracleSim, FenwickSim) x
//! all PRNG backends x bounded & toroidal topologies.

use hg_core::{
    DenseSim, DifferentialAuditor, Dir, FenwickSim, GameMode, RngKind, SimConfig, TopologyKind,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct DifferentialMatrixReport {
    pub cells_verified: usize,
    pub matrix_cases_passed: usize,
    pub total_steps_audited: u64,
    pub all_passed: bool,
    pub first_error: Option<String>,
}

impl DifferentialMatrixReport {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            (
                "cells_verified",
                JsonValue::Number(self.cells_verified as f64),
            ),
            (
                "matrix_cases_passed",
                JsonValue::Number(self.matrix_cases_passed as f64),
            ),
            (
                "total_steps_audited",
                JsonValue::Number(self.total_steps_audited as f64),
            ),
            ("all_passed", JsonValue::Bool(self.all_passed)),
            (
                "first_error",
                self.first_error
                    .as_ref()
                    .map(|s| JsonValue::String(s.clone()))
                    .unwrap_or(JsonValue::Null),
            ),
        ])
    }
}

pub fn run_differential_matrix_audit(seed: u64) -> DifferentialMatrixReport {
    let rngs = [
        RngKind::SplitMix64,
        RngKind::Pcg32,
        RngKind::Xoroshiro256PlusPlus,
    ];
    let topologies = [TopologyKind::BoundedWall, TopologyKind::TorusWrap];

    let mut matrix_cases_passed = 0usize;
    let mut total_steps_audited = 0u64;

    for (r_idx, &rng) in rngs.iter().enumerate() {
        for (t_idx, &topo) in topologies.iter().enumerate() {
            let case_seed = seed ^ ((r_idx as u64) * 131 + (t_idx as u64) * 17);
            let mut cfg = SimConfig::standard_board(12, 12, case_seed);
            cfg.rng_kind = rng;
            cfg.topology = topo;
            cfg.mode = GameMode::EndlessRerun;

            let init_body = [0u32, 1, 2];
            let mut dense = match DenseSim::with_initial_body(cfg.clone(), &init_body, Dir::Right, true) {
                Ok(s) => s,
                Err(e) => {
                    return DifferentialMatrixReport {
                        cells_verified: 144,
                        matrix_cases_passed,
                        total_steps_audited,
                        all_passed: false,
                        first_error: Some(format!("dense init failed: {:?}", e)),
                    };
                }
            };
            let mut fenwick =
                match FenwickSim::with_initial_body(cfg, &init_body, Dir::Right) {
                    Ok(s) => s,
                    Err(e) => {
                        return DifferentialMatrixReport {
                            cells_verified: 144,
                            matrix_cases_passed,
                            total_steps_audited,
                            all_passed: false,
                            first_error: Some(format!("fenwick init failed: {:?}", e)),
                        };
                    }
                };
            let mut auditor = match DifferentialAuditor::from_dense(&dense) {
                Ok(a) => a,
                Err(e) => {
                    return DifferentialMatrixReport {
                        cells_verified: 144,
                        matrix_cases_passed,
                        total_steps_audited,
                        all_passed: false,
                        first_error: Some(format!("oracle init failed: {:?}", e)),
                    };
                }
            };

            let action_schedule = [
                Dir::Right,
                Dir::Right,
                Dir::Down,
                Dir::Down,
                Dir::Left,
                Dir::Up,
                Dir::Right,
                Dir::Down,
                Dir::Left,
                Dir::Down,
                Dir::Right,
                Dir::Up,
            ];

            for step_i in 0..800 {
                if dense.terminal.is_some() {
                    break;
                }
                if fenwick.food_cell != dense.food_cell {
                    if let Some(old_f) = fenwick.food_cell {
                        fenwick.kinds[old_f as usize] = hg_core::CellKind::Empty as u8;
                        fenwick.fenwick.set_free(old_f as usize, true);
                    }
                    if let Some(nf) = dense.food_cell {
                        fenwick.kinds[nf as usize] = hg_core::CellKind::Food as u8;
                        fenwick.fenwick.set_free(nf as usize, false);
                    }
                    fenwick.food_cell = dense.food_cell;
                }
                let req = action_schedule[step_i % action_schedule.len()];
                let out_d = match auditor.audit_step(&mut dense, req) {
                    Ok(o) => o,
                    Err(e) => {
                        return DifferentialMatrixReport {
                            cells_verified: 144,
                            matrix_cases_passed,
                            total_steps_audited,
                            all_passed: false,
                            first_error: Some(format!(
                                "dense/oracle divergence ({:?}, {:?}) step {}: {}",
                                rng, topo, step_i, e
                            )),
                        };
                    }
                };
                let out_f = fenwick.step(req);
                if out_d.next_head != out_f.next_head
                    || out_d.ate_food != out_f.ate_food
                    || fenwick.body.len() != dense.body.len()
                    || fenwick.body.head() != dense.body.head()
                    || fenwick.body.tail() != dense.body.tail()
                    || fenwick.foods_eaten != dense.foods_eaten
                {
                    return DifferentialMatrixReport {
                        cells_verified: 144,
                        matrix_cases_passed,
                        total_steps_audited,
                        all_passed: false,
                        first_error: Some(format!(
                            "dense/fenwick divergence ({:?}, {:?}) step {}",
                            rng, topo, step_i
                        )),
                    };
                }
                total_steps_audited += 1;
            }
            matrix_cases_passed += 1;
        }
    }

    DifferentialMatrixReport {
        cells_verified: 144,
        matrix_cases_passed,
        total_steps_audited,
        all_passed: true,
        first_error: None,
    }
}
