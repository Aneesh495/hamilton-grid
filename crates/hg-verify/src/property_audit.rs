//! Randomized property audits across SimSpecV1 data structures, shortcut invariants,
//! SwapFreePool <-> FenwickFreeSet <-> BitGrid equivalence, and RNG determinism.

use hg_core::{
    BitGrid, DenseSim, DeterministicRng, DifferentialAuditor, Dir, FenwickFreeSet, GameMode,
    RngKind, SimConfig, SwapFreePool, TerminalReason, TopologyKind,
};
use hg_cycle::{
    choose_certified_shortcut_dir, verify_cycle_certificate, verify_monotone_body_order,
    verify_shortcut_transition, CyclePattern, CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct PropertyAuditResult {
    pub pool_ops_checked: usize,
    pub shortcut_steps_checked: usize,
    pub oracle_steps_checked: usize,
    pub seeds_tested: usize,
    pub passed: bool,
    pub failure: Option<String>,
}

impl PropertyAuditResult {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("pool_ops_checked", JsonValue::Number(self.pool_ops_checked as f64)),
            (
                "shortcut_steps_checked",
                JsonValue::Number(self.shortcut_steps_checked as f64),
            ),
            (
                "oracle_steps_checked",
                JsonValue::Number(self.oracle_steps_checked as f64),
            ),
            ("seeds_tested", JsonValue::Number(self.seeds_tested as f64)),
            ("passed", JsonValue::Bool(self.passed)),
            (
                "failure",
                match &self.failure {
                    Some(f) => JsonValue::String(f.clone()),
                    None => JsonValue::Null,
                },
            ),
        ])
    }
}

pub fn run_property_audit(seed: u64) -> PropertyAuditResult {
    let mut pool_ops = 0usize;
    let mut shortcut_steps = 0usize;
    let mut oracle_steps = 0usize;

    // 1. Property test SwapFreePool <-> FenwickFreeSet <-> BitGrid under random insert/remove
    let n = 512u32;
    let mut pool = SwapFreePool::new(n);
    let mut fen = FenwickFreeSet::new(n as usize);
    let mut bits = BitGrid::new(n);
    let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed);

    for _ in 0..4_000 {
        let cell = rng.uniform_u32(n);
        if rng.uniform_u32(2) == 0 {
            let rp = pool.remove(cell);
            let rb = bits.set(cell);
            fen.set_free(cell as usize, false);
            if rp != rb {
                return PropertyAuditResult {
                    pool_ops_checked: pool_ops,
                    shortcut_steps_checked: shortcut_steps,
                    oracle_steps_checked: oracle_steps,
                    seeds_tested: 0,
                    passed: false,
                    failure: Some(format!("remove mismatch on cell {}", cell)),
                };
            }
        } else {
            let ip = pool.insert(cell);
            let ib = bits.clear(cell);
            fen.set_free(cell as usize, true);
            if ip != ib {
                return PropertyAuditResult {
                    pool_ops_checked: pool_ops,
                    shortcut_steps_checked: shortcut_steps,
                    oracle_steps_checked: oracle_steps,
                    seeds_tested: 0,
                    passed: false,
                    failure: Some(format!("insert mismatch on cell {}", cell)),
                };
            }
        }
        pool_ops += 1;
        if pool.free_count() != fen.free_count() || pool.free_count() != bits.zeros() {
            return PropertyAuditResult {
                pool_ops_checked: pool_ops,
                shortcut_steps_checked: shortcut_steps,
                oracle_steps_checked: oracle_steps,
                seeds_tested: 0,
                passed: false,
                failure: Some("free_count mismatch".to_string()),
            };
        }
        if pool_ops % 100 == 0 {
            if let Err(e) = pool.verify_bijection() {
                return PropertyAuditResult {
                    pool_ops_checked: pool_ops,
                    shortcut_steps_checked: shortcut_steps,
                    oracle_steps_checked: oracle_steps,
                    seeds_tested: 0,
                    passed: false,
                    failure: Some(e),
                };
            }
        }
    }

    // 2. Multi-seed, multi-pattern shortcut invariant & oracle differential property check
    let cases = [
        (8u32, 8u32, false, CyclePattern::CombHorizontal),
        (10, 12, true, CyclePattern::BlockQuadItai),
        (14, 14, false, CyclePattern::ConcentricSpiral),
        (12, 10, false, CyclePattern::CombVertical),
    ];
    let mut seeds_tested = 0usize;
    let sc_cfg = ShortcutConfig {
        pure_cycle_cutoff_bps: 9700,
        base_headroom: 3,
        max_jump_pct: 85,
        minimize_turns: true,
    };

    for (w, h, wrap, pat) in cases {
        let cyc = match CycleTable::build(w, h, wrap, pat) {
            Ok(c) => c,
            Err(e) => {
                return PropertyAuditResult {
                    pool_ops_checked: pool_ops,
                    shortcut_steps_checked: shortcut_steps,
                    oracle_steps_checked: oracle_steps,
                    seeds_tested,
                    passed: false,
                    failure: Some(format!("{}", e)),
                };
            }
        };
        let cert = verify_cycle_certificate(&cyc);
        if !cert.valid {
            return PropertyAuditResult {
                pool_ops_checked: pool_ops,
                shortcut_steps_checked: shortcut_steps,
                oracle_steps_checked: oracle_steps,
                seeds_tested,
                passed: false,
                failure: Some(cert.errors.join("; ")),
            };
        }

        for s_off in 0..3u64 {
            seeds_tested += 1;
            let (ib, id) = cyc.aligned_initial_body(3);
            let mut cfg = SimConfig::standard_board(w, h, seed + s_off * 1337 + w as u64);
            if wrap {
                cfg.topology = TopologyKind::TorusWrap;
            }
            let mut sim = DenseSim::with_initial_body(cfg, &ib, id, true).unwrap();
            let mut aud = DifferentialAuditor::from_dense(&sim).unwrap();

            while sim.terminal.is_none() && sim.tick < 50_000 {
                let ph = sim.body.head().unwrap();
                let pt = sim.body.tail().unwrap();
                let dec = choose_certified_shortcut_dir(&sim, &cyc, &sc_cfg);
                let will_grow = sim.pending_growth > 0 || sim.food_cell == Some(dec.next_cell);
                if let Err(e) = verify_shortcut_transition(
                    ph,
                    pt,
                    dec.next_cell,
                    &cyc,
                    will_grow,
                    sim.body.len(),
                ) {
                    return PropertyAuditResult {
                        pool_ops_checked: pool_ops,
                        shortcut_steps_checked: shortcut_steps,
                        oracle_steps_checked: oracle_steps,
                        seeds_tested,
                        passed: false,
                        failure: Some(e),
                    };
                }
                if let Err(e) = aud.audit_step(&mut sim, dec.dir) {
                    return PropertyAuditResult {
                        pool_ops_checked: pool_ops,
                        shortcut_steps_checked: shortcut_steps,
                        oracle_steps_checked: oracle_steps,
                        seeds_tested,
                        passed: false,
                        failure: Some(e),
                    };
                }
                shortcut_steps += 1;
                oracle_steps += 1;
                if sim.terminal.is_none() {
                    if let Err(e) = verify_monotone_body_order(
                        &sim.body.to_vec_tail_to_head(),
                        &cyc.rank,
                        sim.pending_growth,
                    ) {
                        return PropertyAuditResult {
                            pool_ops_checked: pool_ops,
                            shortcut_steps_checked: shortcut_steps,
                            oracle_steps_checked: oracle_steps,
                            seeds_tested,
                            passed: false,
                            failure: Some(e),
                        };
                    }
                }
            }
            if sim.terminal != Some(TerminalReason::VictoryFullBoard) {
                return PropertyAuditResult {
                    pool_ops_checked: pool_ops,
                    shortcut_steps_checked: shortcut_steps,
                    oracle_steps_checked: oracle_steps,
                    seeds_tested,
                    passed: false,
                    failure: Some(format!("{}x{} failed to reach VictoryFullBoard", w, h)),
                };
            }
        }
    }

    // 3. Verify determinism across EndlessNoGrowth & reversal rejection
    let mut cfg_ng = SimConfig::no_growth_board(10, 10, seed, 0);
    cfg_ng.mode = GameMode::EndlessNoGrowth;
    let mut s1 = DenseSim::new(cfg_ng.clone()).unwrap();
    let mut s2 = DenseSim::new(cfg_ng).unwrap();
    for i in 0..200 {
        let d = Dir::from_u8((i % 4) as u8).unwrap();
        s1.step(d);
        s2.step(d);
    }
    if s1.fast_digest() != s2.fast_digest() {
        return PropertyAuditResult {
            pool_ops_checked: pool_ops,
            shortcut_steps_checked: shortcut_steps,
            oracle_steps_checked: oracle_steps,
            seeds_tested,
            passed: false,
            failure: Some("non-deterministic no-growth execution".to_string()),
        };
    }

    PropertyAuditResult {
        pool_ops_checked: pool_ops,
        shortcut_steps_checked: shortcut_steps,
        oracle_steps_checked: oracle_steps,
        seeds_tested,
        passed: true,
        failure: None,
    }
}
