//! Hamiltonian cycle construction, topological verification, safe shortcutting,
//! parity/obstacle graph solvers, and competitive fallback routing policies.

pub mod adversarial_gen;
pub mod avoid_corridor;
pub mod batch_fill;
pub mod bridge_detector;
pub mod builder;
pub mod checker;
pub mod competitive;
pub mod cycle_isomorphism;
pub mod cycle_metrics;
pub mod cycle_repair;
pub mod graph_solver;
pub mod heuristics;
pub mod hilbert_cycle;
pub mod parity_repair;
pub mod path_rejoin;
pub mod proof_export;
pub mod shortcut;
pub mod shortcut_verifier;
pub mod spatial_router;
pub mod turn_optimizer;
pub mod workload;

pub use adversarial_gen::{build_adversarial_fixtures, AdversarialFixture};
pub use avoid_corridor::{
    build_certified_perimeter_avoid_sim, default_certified_avoid_cycle,
    prove_token_avoid_corridor_viability, AvoidanceViabilityProof, CertifiedAvoidanceRing,
};
pub use batch_fill::{
    audit_contiguous_batch_endpoint, flush_to_contiguous_cycle, is_body_contiguous_on_cycle,
    verify_contiguous_batch_against_raw, BatchEndpointAudit, ContiguousBatchRunner,
};
pub use bridge_detector::{analyze_biconnectivity_and_bridges, BiconnectedReport};
pub use builder::{CycleBuildError, CyclePattern, CycleTable};
pub use checker::{
    exhaustive_tiny_state_walk, verify_cycle_certificate, verify_monotone_body_order,
    CycleCertificate, ExhaustiveAuditReport,
};
pub use competitive::{
    choose_tail_safe_astar_dir, choose_token_avoid_dir, select_policy_dir, PolicyKind,
};
pub use cycle_isomorphism::{
    apply_dihedral_symmetry, canonical_dihedral_cycle_digest, DihedralSymmetry,
};
pub use cycle_metrics::{measure_cycle_geometry, CycleGeometryMetrics};
pub use cycle_repair::{
    build_cycle_around_2x2_obstacles, count_cycle_total_turns, BlockedCycleResult,
};
pub use turn_optimizer::{optimize_cycle_turns, TurnOptimizationReport};
pub use graph_solver::{analyze_graph_topology, GraphSolvability, GraphTopologyReport};
pub use heuristics::{
    choose_voronoi_territory_dir, evaluate_competitive_strategies, StrategyScorecard,
};
pub use hilbert_cycle::build_hilbert_localized_cycle;
pub use parity_repair::{compute_minimal_parity_repair, describe_repair_coords, ParityRepairPlan};
pub use path_rejoin::{check_cycle_alignment_and_rejoin, RejoinStatus};
pub use proof_export::{export_cycle_dot, render_cycle_svg};
pub use shortcut::{
    choose_certified_shortcut_dir, verify_shortcut_transition, ShortcutConfig, ShortcutDecision,
};
pub use shortcut_verifier::{audit_shortcut_invariants_on_adversarial_suite, ShortcutAuditReport};
pub use spatial_router::{analyze_block_locality, torus_aware_manhattan, BlockLocalityStats};
pub use workload::{
    build_certified_token_avoid_sim, preregistered_workloads, PreregisteredWorkload,
};

pub const CYCLE_ENGINE_VERSION: &str = "CycleCertV1";

#[cfg(test)]
mod tests {
    use super::*;
    use hg_core::{DenseSim, DifferentialAuditor, SimConfig, TerminalReason};

    #[test]
    fn test_all_cycle_patterns_and_1000x1000_certificate() {
        for pat in [
            CyclePattern::CombHorizontal,
            CyclePattern::CombVertical,
            CyclePattern::ConcentricSpiral,
            CyclePattern::BlockQuadItai,
            CyclePattern::TorusStrip,
        ] {
            let tbl = CycleTable::build(16, 12, true, pat).unwrap();
            let cert = verify_cycle_certificate(&tbl);
            assert!(cert.valid, "{:?} failed: {:?}", pat, cert.errors);
        }

        // Odd-by-odd torus must succeed with TorusStrip, and fail without wrap
        assert!(CycleTable::build(15, 15, false, CyclePattern::CombHorizontal).is_err());
        let odd_torus = CycleTable::build(7, 5, true, CyclePattern::TorusStrip).unwrap();
        let odd_cert = verify_cycle_certificate(&odd_torus);
        assert!(odd_cert.valid, "{:?}", odd_cert.errors);

        // Full 1000x1000 certificate verification
        let big = CycleTable::build(1000, 1000, false, CyclePattern::CombHorizontal).unwrap();
        let big_cert = verify_cycle_certificate(&big);
        assert!(big_cert.valid, "{:?}", big_cert.errors);
        assert_eq!(big_cert.total_cells, 1_000_000);
    }

    #[test]
    fn test_exhaustive_tiny_state_walks() {
        let r22 = exhaustive_tiny_state_walk(2, 2, false, 10_000);
        assert!(r22.passed, "2x2 failed: {:?}", r22.failure_reason);
        assert!(r22.victories_reached > 0);
        assert!(r22.full_board_no_spawn_verified > 0);

        let r24 = exhaustive_tiny_state_walk(2, 4, false, 100_000);
        assert!(r24.passed, "2x4 failed: {:?}", r24.failure_reason);
        assert!(r24.victories_reached > 0);
        assert!(r24.full_board_no_spawn_verified > 0);

        // Explicit boundary fixture for same-tick tail vacate on 4x2 loop:
        // body fills 2x2 sub-loop [0, 1, 5, 4] in EndlessNoGrowth mode -> moving onto tail 0 vacates 0!
        let mut cfg_loop = SimConfig::no_growth_board(4, 2, 11, 0);
        cfg_loop.non_growth_pickup_count = 0;
        let mut loop_sim = DenseSim::with_initial_body(cfg_loop, &[0, 1, 5, 4], hg_core::Dir::Left, false).unwrap();
        let out = loop_sim.step(hg_core::Dir::Up);
        assert_eq!(out.terminal, None);
        assert_eq!(out.vacated_tail, Some(hg_core::WorldPos::new(0, 0)));
        assert_eq!(loop_sim.body.head(), Some(0));
    }

    #[test]
    fn test_graph_topology_parity_and_blocked_solver() {
        // 5x5 no-wrap: bipartite imbalance forbids cycle, allows path
        let blocked_empty = vec![false; 25];
        let rep = analyze_graph_topology(5, 5, false, &blocked_empty, Some(0));
        assert_eq!(rep.bipartite_even_count, 13);
        assert_eq!(rep.bipartite_odd_count, 12);
        assert_eq!(rep.solvability, GraphSolvability::CertifiedPathOnly);
        assert!(rep.witness_path.is_some());

        // 15x15 no-wrap: proven no Hamiltonian cycle
        let blocked_15 = vec![false; 225];
        let rep15 = analyze_graph_topology(15, 15, false, &blocked_15, None);
        assert!(matches!(rep15.solvability, GraphSolvability::UnsolvableProven { .. }));

        // 4x4 with a blocked corner creating a dead-end or parity imbalance
        let mut blocked_4x4 = vec![false; 16];
        blocked_4x4[0] = true; // removes parity-0 cell -> even=7, odd=8
        let rep_b = analyze_graph_topology(4, 4, false, &blocked_4x4, Some(1));
        assert_eq!(rep_b.solvability, GraphSolvability::CertifiedPathOnly);
    }

    #[test]
    fn test_certified_shortcut_full_fills_with_invariant_and_oracle_audit() {
        for (w, h, pat) in [
            (12, 12, CyclePattern::CombHorizontal),
            (20, 20, CyclePattern::BlockQuadItai),
            (30, 30, CyclePattern::ConcentricSpiral),
        ] {
            let cycle = CycleTable::build(w, h, false, pat).unwrap();
            let (init_body, init_dir) = cycle.aligned_initial_body(3);
            let cfg = SimConfig::standard_board(w, h, 1024 + w as u64);
            let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, true).unwrap();
            let mut auditor = if w <= 12 {
                Some(DifferentialAuditor::from_dense(&sim).unwrap())
            } else {
                None
            };
            let sc_cfg = ShortcutConfig {
                pure_cycle_cutoff_bps: 9600,
                base_headroom: 3,
                max_jump_pct: 85,
                minimize_turns: true,
            };

            let mut steps = 0u64;
            while sim.terminal.is_none() && steps < 1_000_000 {
                let prev_head = sim.body.head().unwrap();
                let prev_tail = sim.body.tail().unwrap();
                let dec = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg);
                let next_will_grow = sim.pending_growth > 0 || sim.food_cell == Some(dec.next_cell);
                verify_shortcut_transition(
                    prev_head,
                    prev_tail,
                    dec.next_cell,
                    &cycle,
                    next_will_grow,
                    sim.body.len(),
                )
                .unwrap();

                if let Some(aud) = auditor.as_mut() {
                    aud.audit_step(&mut sim, dec.dir).unwrap();
                } else {
                    sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
                }
                if sim.terminal.is_none() {
                    let body = sim.body.to_vec_tail_to_head();
                    verify_monotone_body_order(&body, &cycle.rank, sim.pending_growth).unwrap();
                }
                steps += 1;
            }
            assert_eq!(
                sim.terminal,
                Some(TerminalReason::VictoryFullBoard),
                "{}x{} {:?} did not fill board in {} steps (len={})",
                w,
                h,
                pat,
                steps,
                sim.body.len()
            );
            assert_eq!(sim.body.len(), (w * h) as usize);
        }
    }

    #[test]
    fn test_token_avoid_no_growth_certified_run() {
        let (mut sim, cycle) = build_certified_token_avoid_sim(16, 16, 5, 10, 888).unwrap();
        assert_eq!(sim.hazard_cells.len(), 9); // 3x3 interior grid of 4-spaced tokens on 16x16
        for _ in 0..20_000 {
            let d = choose_token_avoid_dir(&sim, Some(&cycle));
            let out = sim.step(d);
            assert_eq!(out.terminal, None, "hit hazard or self at tick {}", sim.tick);
        }
        assert_eq!(sim.body.len(), 5);
    }

    #[test]
    fn test_contiguous_batch_runner_matches_raw_step_and_turns() {
        let cycle = CycleTable::build(16, 16, false, CyclePattern::CombHorizontal).unwrap();
        let (ib, id) = cycle.aligned_initial_body(4);
        let cfg = SimConfig::standard_board(16, 16, 31415);
        let sim = DenseSim::with_initial_body(cfg, &ib, id, false).unwrap();
        assert!(is_body_contiguous_on_cycle(&sim, &cycle));

        let skipped = verify_contiguous_batch_against_raw(&sim, &cycle).unwrap();
        assert!(skipped >= 1, "expected skip >= 1, got {}", skipped);

        // Full 16x16 batch fill to VictoryFullBoard
        let mut runner = ContiguousBatchRunner::from_contiguous_sim(&sim, &cycle).unwrap();
        while runner.terminal.is_none() {
            runner.advance_to_next_food(&cycle).unwrap();
        }
        assert_eq!(runner.terminal, Some(TerminalReason::VictoryFullBoard));
        assert_eq!(runner.len, 256);
        let mat = runner
            .materialize_dense_sim(SimConfig::standard_board(16, 16, 31415), &cycle, true)
            .unwrap();
        assert_eq!(mat.body.len(), 256);
        assert_eq!(mat.terminal, Some(TerminalReason::VictoryFullBoard));
    }

    #[test]
    fn test_2x2_blocked_cycle_and_voronoi_heuristics() {
        let blk = build_cycle_around_2x2_obstacles(12, 12, &[(2, 2), (3, 3)]).unwrap();
        assert!(blk.valid);
        assert_eq!(blk.playable_count, 136);

        let cards = evaluate_competitive_strategies(12, 12, 42, 3_000);
        assert_eq!(cards.len(), 3);
        assert!(cards.iter().all(|c| c.foods_eaten > 5));

        let c8 = CycleTable::build(8, 8, false, CyclePattern::BlockQuadItai).unwrap();
        assert!(count_cycle_total_turns(&c8) > 0);
        let svg = render_cycle_svg(&c8, 20);
        assert!(svg.contains("<svg") && svg.contains("valid=true"));
    }

    #[test]
    fn test_hilbert_cycle_shortcut_audit_rejoin_and_avoid_corridor() {
        let hilb = build_hilbert_localized_cycle(16, 16).unwrap();
        let hcert = verify_cycle_certificate(&hilb);
        assert!(hcert.valid, "{:?}", hcert.errors);

        let sc_rep = audit_shortcut_invariants_on_adversarial_suite();
        assert!(sc_rep.passed, "shortcut audit failed: {:?}", sc_rep.failure_reason);

        let (ib, id) = hilb.aligned_initial_body(3);
        let sim = DenseSim::with_initial_body(SimConfig::standard_board(16, 16, 7), &ib, id, false).unwrap();
        assert_eq!(check_cycle_alignment_and_rejoin(&sim, &hilb), RejoinStatus::AlreadyMonotone);

        let av = prove_token_avoid_corridor_viability(16, 16, 6, 12, 42, 5_000).unwrap();
        assert!(av.viable);
        assert_eq!(av.deaths_observed, 0);
    }

    #[test]
    fn test_turn_optimizer_and_geometry_metrics() {
        let raw = CycleTable::build(16, 16, false, CyclePattern::BlockQuadItai).unwrap();
        let before_geom = measure_cycle_geometry(&raw);
        let (opt, rep) = optimize_cycle_turns(&raw, 4).unwrap();
        let cert = verify_cycle_certificate(&opt);
        assert!(cert.valid, "{:?}", cert.errors);
        let after_geom = measure_cycle_geometry(&opt);
        assert!(after_geom.total_turns <= before_geom.total_turns);
        assert!(rep.initial_turns >= rep.final_turns);
        assert!(after_geom.to_json_string().contains("turns_per_1000_cells"));

        let loc = analyze_block_locality(&opt, 4);
        assert!(loc.locality_ratio > 0.3);
        let plan = compute_minimal_parity_repair(5, 5, false, &[]);
        assert!(plan.parity_restored);
        assert_eq!(plan.evicted_cells.len(), 1);
        assert_eq!(describe_repair_coords(&plan).len(), 1);

        let mut bridge_mask = vec![false; 36];
        for y in 0..6usize {
            if y != 2 {
                bridge_mask[y * 6 + 3] = true;
            }
        }
        let bcc = analyze_biconnectivity_and_bridges(6, 6, false, &bridge_mask);
        assert!(!bcc.is_2_connected);
        assert!(!bcc.articulation_vertices.is_empty());
        assert!(!bcc.recommended_unblock_cells.is_empty());

        let base = CycleTable::build(12, 12, false, CyclePattern::CombHorizontal).unwrap();
        let rot = apply_dihedral_symmetry(&base, DihedralSymmetry::Rot90).unwrap();
        assert!(verify_cycle_certificate(&rot).valid);
        assert_eq!(
            canonical_dihedral_cycle_digest(&base).unwrap(),
            canonical_dihedral_cycle_digest(&rot).unwrap()
        );
    }
}
