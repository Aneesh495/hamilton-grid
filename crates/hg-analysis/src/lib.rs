//! Topological state-graph verification, shortcut heatmap analytics,
//! scaling-law curve fitting, and topology matrix cataloging for Hamilton Grid.

pub mod scaling_laws;
pub mod shortcut_heatmap;
pub mod state_graph;
pub mod topology_catalog;

pub use scaling_laws::{
    fit_power_law_ols, run_scaling_law_benchmark, PowerLawFit, ScalingReport, ScalingSample,
};
pub use shortcut_heatmap::{profile_simulation_heatmap, HeatmapProfile, HotspotRegion};
pub use state_graph::{
    analyze_tiny_state_graph, audit_tiny_board_suite, CompactBoardState, StateGraphMetrics,
};
pub use topology_catalog::{
    build_default_topology_catalog, catalog_to_csv, catalog_to_json, TopologyCatalogEntry,
};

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
    }
}
