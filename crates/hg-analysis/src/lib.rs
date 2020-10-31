//! Topological state-graph verification, shortcut heatmap analytics,
//! scaling-law curve fitting, and topology matrix cataloging for Hamilton Grid.

pub mod state_graph;
pub mod shortcut_heatmap;

pub use shortcut_heatmap::{profile_simulation_heatmap, HeatmapProfile, HotspotRegion};
pub use state_graph::{
    analyze_tiny_state_graph, audit_tiny_board_suite, CompactBoardState, StateGraphMetrics,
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
            assert!(rep.victory_states > 0, "expected reachable victory state on {}x{}", rep.width, rep.height);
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
}
