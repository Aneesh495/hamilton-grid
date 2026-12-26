//! Topological state-graph verification, shortcut heatmap analytics,
//! scaling-law curve fitting, and topology matrix cataloging for Hamilton Grid.

pub mod batch_materializer_audit;
pub mod corridor_bottleneck;
pub mod corridor_width_map;
pub mod cycle_spectral;
pub mod domino_study;
pub mod hazard_avoidance_study;
pub mod multi_seed_matrix;
pub mod rng_autocorr;
pub mod scaling_laws;
pub mod shortcut_advisor;
pub mod shortcut_heatmap;
pub mod state_graph;
pub mod topology_catalog;
pub mod turn_saving_audit;
pub mod workload_matrix;

pub use batch_materializer_audit::{audit_batch_materialization_milestones, BatchMilestoneAudit};
pub use corridor_bottleneck::{analyze_corridor_bottlenecks, BottleneckProfile};
pub use corridor_width_map::{compute_obstacle_clearance_map, ClearanceMapSummary};
pub use cycle_spectral::{analyze_cycle_spectral_and_jumps, CycleSpectralProfile};
pub use hazard_avoidance_study::{run_hazard_avoidance_study, HazardAvoidanceTrial};
pub use multi_seed_matrix::{
    evaluate_seeded_pattern_stability, stability_stats_to_csv, SeededPatternStats,
};
pub use rng_autocorr::{
    audit_all_rng_deep_diagnostics, evaluate_rng_deep_diagnostics, RngDeepDiagnostics,
};
pub use scaling_laws::{
    fit_power_law_ols, run_scaling_law_benchmark, PowerLawFit, ScalingReport, ScalingSample,
};
pub use shortcut_advisor::{sweep_shortcut_pareto_frontier, AdvisorCandidate};
pub use shortcut_heatmap::{profile_simulation_heatmap, HeatmapProfile, HotspotRegion};
pub use state_graph::{
    analyze_tiny_state_graph, audit_tiny_board_suite, CompactBoardState, StateGraphMetrics,
};
pub use topology_catalog::{
    build_default_topology_catalog, catalog_to_csv, catalog_to_json, TopologyCatalogEntry,
};
pub use turn_saving_audit::{
    benchmark_turn_saving_fills, summarize_turn_savings_csv, TurnSavingAuditRow,
};
pub use workload_matrix::{pattern_matrix_to_csv, run_cross_pattern_benchmark, PatternMatrixRow};

#[cfg(test)]
mod tests {
    use super::*;
    use hg_core::{DenseSim, SimConfig};
    use hg_cycle::{choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig};

    #[test]
    fn test_state_graph_and_heatmap_profiler() {
        let suite = audit_tiny_board_suite().unwrap();
        assert_eq!(suite.len(), 5);
        for rep in &suite {
            assert_eq!(
                rep.hamiltonian_dead_ends, 0,
                "board {}x{} wrap={} had hamiltonian dead ends",
                rep.width, rep.height, rep.wrap
            );
            assert!(
                rep.victory_states > 0,
                "expected reachable victory state on {}x{}",
                rep.width,
                rep.height
            );
        }

        let cycle = CycleTable::build(32, 32, false, CyclePattern::CombHorizontal).unwrap();
        let (body, dir) = cycle.aligned_initial_body(3);
        let cfg = SimConfig::standard_board(32, 32, 777);
        let mut sim = DenseSim::with_initial_body(cfg, &body, dir, true).unwrap();
        let sc = ShortcutConfig::default();
        for _ in 0..400 {
            if sim.terminal.is_some() {
                break;
            }
            let d = choose_certified_shortcut_dir(&sim, &cycle, &sc).dir;
            sim.step_with_cycle_ranks(d, Some(&cycle.rank));
        }
        let prof = profile_simulation_heatmap(&sim, 8, 4);
        assert!(prof.total_visits >= 400);
        assert!(prof.shannon_entropy_bits > 0.0);
        assert!(!prof.top_hotspots.is_empty());
    }

    #[test]
    fn test_scaling_laws_and_topology_catalog() {
        let scaling =
            run_scaling_law_benchmark(&[12, 16, 24, 32], 20261213, CyclePattern::CombHorizontal)
                .unwrap();
        assert_eq!(scaling.samples.len(), 4);
        for s in &scaling.samples {
            assert!(s.victory, "dim {} should finish full board", s.dim);
            assert!(s.speedup_ratio > 1.0);
        }
        assert!(scaling.pure_fit.exponent_b > 1.5);
        assert!(scaling.shortcut_fit.r_squared > 0.85);
        assert!(scaling.to_csv().contains("ticks_per_cell_shortcut"));

        let catalog = build_default_topology_catalog();
        assert_eq!(catalog.len(), 10);
        for entry in &catalog {
            assert!(
                entry.invariant_matched,
                "topology case {} failed invariant: expected {} got {}",
                entry.name,
                entry.expected_status,
                entry.topology_report.solvability.as_str()
            );
        }
        assert!(catalog_to_csv(&catalog).contains("bounded_5x5_odd_odd_path_only"));

        let c16 = CycleTable::build(16, 16, false, CyclePattern::CombHorizontal).unwrap();
        let spec = analyze_cycle_spectral_and_jumps(&c16, 2026, 400).unwrap();
        assert!(spec.straight_continuation_prob > 0.5);
        assert!(spec.longest_corridor >= 8);

        let pareto = sweep_shortcut_pareto_frontier(12, 12, 2026, CyclePattern::CombHorizontal).unwrap();
        assert!(!pareto.is_empty());
        assert!(pareto.iter().any(|p| p.pareto_optimal));

        let pat_rows = run_cross_pattern_benchmark(12, 2026).unwrap();
        assert_eq!(pat_rows.len(), 5);
        assert!(pat_rows.iter().all(|r| r.victory));
        assert!(pattern_matrix_to_csv(&pat_rows).contains("block_quad_itai"));

        let rngs = audit_all_rng_deep_diagnostics(2026);
        assert_eq!(rngs.len(), 3);
        assert!(rngs.iter().all(|r| r.passed));

        let haz = run_hazard_avoidance_study(2026).unwrap();
        assert_eq!(haz.len(), 5);
        assert!(haz.iter().all(|t| t.viable && t.deaths == 0));

        let milestones = audit_batch_materialization_milestones(20, 2026).unwrap();
        assert_eq!(milestones.len(), 5);
        assert!(milestones.iter().all(|m| m.invariant_ok && m.next_food_raw_match_ok));

        let bn = analyze_corridor_bottlenecks(8, 8, false, &[false; 64]);
        assert_eq!(bn.playable_cells, 64);
        assert_eq!(bn.narrowest_row_gap, 8);

        let (_dist, csum) = compute_obstacle_clearance_map(10, 10, false, &[false; 100]);
        assert!(csum.max_clearance >= 5);
        assert!(csum.wide_plaza_cells > 0);

        let ts_rows = benchmark_turn_saving_fills(12, 2026).unwrap();
        assert_eq!(ts_rows.len(), 5);
        assert!(ts_rows.iter().all(|r| r.both_victorious && r.opt_cycle_turns <= r.raw_cycle_turns));
        assert!(summarize_turn_savings_csv(&ts_rows).contains("block_quad_itai"));

        let stab = evaluate_seeded_pattern_stability(12, 2026, 2).unwrap();
        assert_eq!(stab.len(), 4);
        assert!(stab.iter().all(|r| r.victories == 2));
        assert!(stability_stats_to_csv(&stab).contains("concentric_spiral"));
    }
}
