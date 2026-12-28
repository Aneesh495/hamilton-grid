//! Core simulation semantics, deterministic RNG, compact occupancy, body ring,
//! scalar reference oracle, and certified pure-cycle batching for Hamilton Grid.

pub mod arena_gen;
pub mod ascii_art;
pub mod batch;
pub mod bitgrid_ops;
pub mod bitplane_codec;
pub mod body_ring;
pub mod canonical_diff_log;
pub mod canonical_hash;
pub mod coords;
pub mod comb_spawn;
pub mod dense_rle_codec;
pub mod engine;
pub mod fenwick_sim;
pub mod invariant_trace;
pub mod metrics;
pub mod occupancy;
pub mod oracle;
pub mod parallel_sweep;
pub mod replay_log;
pub mod rng;
pub mod spatial_index;
pub mod spec;
pub mod topology_rules;
pub mod trajectory_stats;

pub use arena_gen::{
    generate_connected_obstacles, infinite_chunk_obstacle, repair_obstacle_connectivity,
    ArenaBiome, ConnectivityRepairReport,
};
pub use ascii_art::{render_cycle_direction_glyphs, render_grid_window, AsciiStyle};
pub use batch::{
    apply_proven_pure_cycle_batch, compute_proven_pure_cycle_skip, verify_batch_equivalence,
    BatchSkipProof,
};
pub use bitgrid_ops::{
    bitgrid_difference, bitgrid_intersect, bitgrid_union, bitgrid_xor, dilate_4_connected,
    row_popcount_histogram, segment_foreground_components, ComponentSegmentation,
};
pub use bitplane_codec::{
    decode_occupancy_bitplane, encode_occupancy_bitplane, pack_3bit_cells, unpack_3bit_cells,
    BitplaneStats,
};
pub use body_ring::{DenseBodyRing, SparseBodyRing};
pub use canonical_diff_log::{ChainedStateLink, HashChainedAuditTrail};
pub use canonical_hash::{describe_terminal, diff_snapshots, full_canonical_digest, SnapshotDiff};
pub use comb_spawn::{canonical_comb_cell, canonical_comb_rank};
pub use coords::{are_adjacent, dir_between_indices, step_index, Dir, GridPos, WorldPos};
pub use dense_rle_codec::{decode_dirs_rle, encode_dirs_rle, RleEncodeStats};
pub use engine::{DenseSim, SimSnapshot, SparseSim, StepOutcome};
pub use fenwick_sim::FenwickSim;
pub use invariant_trace::{AuditEpochRecord, InvariantAuditLedger};
pub use metrics::RunTelemetryTracker;
pub use occupancy::{
    BitGrid, CellKind, DenseOccupancy, FenwickFreeSet, SparseChunkMap, SwapFreePool,
};
pub use oracle::{DifferentialAuditor, OracleSim};
pub use parallel_sweep::{run_parallel_sweep, summarize_sweep, SweepOutcome, SweepTask};
pub use replay_log::{BoundedEventRing, EventKind, SimEvent};
pub use rng::{check_uniformity, DeterministicRng, Pcg32, SplitMix64, UniformityReport, Xoroshiro256PlusPlus};
pub use spatial_index::{DirtyTileCoord, SpatialMipmapPyramid};
pub use spec::{
    GameMode, MemoryAccounting, ObstaclePreset, ReversalPolicy, RngKind, SimConfig, SpawnRule,
    SpecError, TailVacateRule, TerminalReason, TopologyKind, SIM_SPEC_TAG, SIM_SPEC_VERSION,
};
pub use topology_rules::{PatrolHazard, PatrolSchedule};
pub use trajectory_stats::{TrajectoryStatsTracker, WelfordMoments};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rng_uniformity_and_determinism() {
        for kind in [
            RngKind::SplitMix64,
            RngKind::Pcg32,
            RngKind::Xoroshiro256PlusPlus,
        ] {
            let mut r1 = DeterministicRng::new(kind, 42);
            let mut r2 = DeterministicRng::new(kind, 42);
            for _ in 0..256 {
                assert_eq!(r1.next_u64(), r2.next_u64());
            }
            let report = check_uniformity(&mut r1, 100, 100_000);
            assert!(
                report.passed,
                "{:?} uniformity failed: chi2={} max_rel={}",
                kind, report.chi_squared, report.max_rel_dev
            );
        }
    }

    #[test]
    fn test_swap_pool_fenwick_and_bitgrid_equivalence() {
        let mut pool = SwapFreePool::new(64);
        let mut fenwick = FenwickFreeSet::new(64);
        let mut bits = BitGrid::new(64);

        let remove_order = [0u32, 63, 17, 32, 5, 19, 44, 62];
        for &c in &remove_order {
            assert!(pool.remove(c));
            fenwick.set_free(c as usize, false);
            assert!(bits.set(c));
            assert_eq!(pool.free_count(), fenwick.free_count());
            assert_eq!(pool.free_count(), bits.zeros());
            pool.verify_bijection().unwrap();
        }
        assert!(pool.insert(17));
        fenwick.set_free(17, true);
        assert!(bits.clear(17));
        assert_eq!(pool.free_count(), fenwick.free_count());
        assert_eq!(pool.free_count(), bits.zeros());

        for k in 0..fenwick.free_count() {
            let f_cell = fenwick.select(k).unwrap();
            let b_cell = bits.select_kth_zero(k).unwrap();
            assert_eq!(f_cell, b_cell);
            assert!(pool.is_free(f_cell));
        }
    }

    #[test]
    fn test_same_tick_tail_vacate_and_full_board_victory() {
        let cfg = SimConfig::standard_board(2, 2, 77);
        let mut sim = DenseSim::with_initial_body(cfg, &[2, 3, 1], Dir::Up, true).unwrap();
        assert_eq!(sim.food_cell, Some(0));
        let mut auditor = DifferentialAuditor::from_dense(&sim).unwrap();

        let out = auditor.audit_step(&mut sim, Dir::Left).unwrap();
        assert!(out.ate_food);
        assert_eq!(out.spawned_food, None);
        assert_eq!(out.terminal, Some(TerminalReason::VictoryFullBoard));
        assert_eq!(sim.food_cell, None);
        assert_eq!(sim.occ.free_pool.free_count(), 0);
    }

    #[test]
    fn test_tail_chase_same_tick_vacate_legal() {
        let cfg = SimConfig::standard_board(3, 3, 123);
        let mut sim = DenseSim::with_initial_body(cfg, &[0, 1, 4, 3], Dir::Left, false).unwrap();
        assert_ne!(sim.food_cell, Some(0));
        let mut auditor = DifferentialAuditor::from_dense(&sim).unwrap();
        let out = auditor.audit_step(&mut sim, Dir::Up).unwrap();
        assert_eq!(out.terminal, None);
        assert_eq!(sim.body.head(), Some(0));
        assert_eq!(sim.body.tail(), Some(1));
    }

    #[test]
    fn test_oracle_differential_random_walks_and_torus() {
        for (topo, mode) in [
            (TopologyKind::BoundedWall, GameMode::FiniteStandard),
            (TopologyKind::TorusWrap, GameMode::EndlessNoGrowth),
            (TopologyKind::BlockedGraph, GameMode::TotalTokenAvoid),
        ] {
            let mut cfg = SimConfig::standard_board(12, 10, 999);
            cfg.topology = topo;
            cfg.mode = mode;
            if mode == GameMode::TotalTokenAvoid {
                cfg.hazard_token_count = 6;
                cfg.growth_per_food = 0;
            }
            if topo == TopologyKind::BlockedGraph {
                cfg.obstacle_preset = ObstaclePreset::SymmetricPillars;
            }
            let mut sim = DenseSim::new(cfg).unwrap();
            let mut auditor = DifferentialAuditor::from_dense(&sim).unwrap();
            let mut rng = DeterministicRng::new(RngKind::SplitMix64, 555);
            for _ in 0..400 {
                if sim.terminal.is_some() {
                    break;
                }
                let d = Dir::from_u8(rng.uniform_u32(4) as u8).unwrap();
                auditor.audit_step(&mut sim, d).unwrap();
            }
        }
    }

    #[test]
    fn test_pure_cycle_batch_skip_equivalence() {
        let cycle: Vec<u32> = vec![
            0, 1, 2, 3, 7, 6, 5, 4, 8, 9, 10, 11, 15, 14, 13, 12,
        ];
        let mut rank = vec![0u32; 16];
        for (i, &c) in cycle.iter().enumerate() {
            rank[c as usize] = i as u32;
        }
        let cfg = SimConfig::standard_board(4, 4, 42);
        let mut sim = DenseSim::with_initial_body(cfg, &[0, 1, 2], Dir::Right, true).unwrap();
        if let Some(old_f) = sim.food_cell {
            sim.occ.clear_item(old_f);
        }
        sim.occ.place_item(15, CellKind::Food);
        sim.food_cell = Some(15);

        let skip = compute_proven_pure_cycle_skip(&sim, &cycle, &rank, 100);
        assert!(skip >= 4, "expected skip >= 4, got {}", skip);
        let start_clone = sim.clone();
        let proof = apply_proven_pure_cycle_batch(&mut sim, &cycle, &rank, skip).unwrap();
        assert_eq!(proof.steps, skip);
        verify_batch_equivalence(&start_clone, &sim, &cycle, &rank, skip, &[1, skip / 2, skip])
            .unwrap();
    }

    #[test]
    fn test_infinite_sparse_arena() {
        let mut cfg = SimConfig::infinite_arena(101);
        cfg.chunk_lru_cap = 16;
        let mut sim = SparseSim::new(cfg).unwrap();
        for i in 0..500 {
            let d = if i % 40 == 39 { Dir::Down } else { Dir::Right };
            let out = sim.step(d);
            assert_eq!(out.terminal, None);
        }
        assert_eq!(sim.tick, 500);
    }

    #[test]
    fn test_spatial_mipmap_connectivity_repair_and_canonical_diff() {
        let mut occ = DenseOccupancy::new(32, 32, true);
        let rep = generate_connected_obstacles(&mut occ, false, ArenaBiome::RoomCorridors, 0, 42, 0);
        assert_eq!(rep.final_components, 1);

        let mut pyr = SpatialMipmapPyramid::new(32, 32);
        occ.mark_snake(0, CellKind::Head);
        pyr.rebuild_from_occupancy(&occ);
        assert_eq!(pyr.level1_kinds[0], CellKind::Head as u8);
        let tiles = pyr.drain_dirty_tiles(4);
        assert_eq!(tiles.len(), 1);

        let sim1 = DenseSim::new(SimConfig::standard_board(16, 16, 123)).unwrap();
        let mut sim2 = sim1.clone();
        assert!(diff_snapshots(&sim1.snapshot(), &sim2.snapshot()).identical);
        assert_eq!(full_canonical_digest(&sim1), full_canonical_digest(&sim2));
        sim2.step(Dir::Right);
        assert!(!diff_snapshots(&sim1.snapshot(), &sim2.snapshot()).identical);
    }

    #[test]
    fn test_fenwick_sim_parallel_sweep_patrol_and_event_ring() {
        let mut fsim = FenwickSim::with_initial_body(
            SimConfig::standard_board(8, 8, 55),
            &[0, 1, 2],
            Dir::Right,
        )
        .unwrap();
        let mut ring = BoundedEventRing::new(32);
        for _ in 0..50 {
            let prev = fsim.current_dir;
            let out = fsim.step(Dir::Right);
            ring.record_step(&out, prev);
            if out.terminal.is_some() {
                break;
            }
        }
        assert!(ring.total_recorded() >= 1);

        let tasks: Vec<SweepTask> = (0..4u64)
            .map(|s| SweepTask {
                task_id: format!("t{}", s),
                config: SimConfig::standard_board(12, 12, 100 + s),
                max_ticks: 500,
            })
            .collect();
        let outs = run_parallel_sweep(&tasks, 2, |s| s.current_dir);
        let (_, errs, ticks, _) = summarize_sweep(&outs);
        assert_eq!(errs, 0);
        assert!(ticks > 0);

        let mut psim = DenseSim::new(SimConfig::no_growth_board(12, 12, 77, 0)).unwrap();
        let mut sched = PatrolSchedule::new(2);
        assert!(sched.add_horizontal_patrol(&mut psim, 2, 1, 10, 3, Dir::Right));
        for _ in 0..10 {
            psim.step(Dir::Right);
            sched.advance_if_due(&mut psim);
        }
        assert_eq!(psim.hazard_cells.len(), 1);
    }

    #[test]
    fn test_bitplane_3bit_codec_and_invariant_ledger() {
        let mut sim = DenseSim::new(SimConfig::standard_board(48, 48, 888)).unwrap();
        let mut ledger = InvariantAuditLedger::new(16);
        for _ in 0..15 {
            sim.step(Dir::Right);
            ledger.audit_and_record(&sim).unwrap();
        }
        assert_eq!(ledger.violations(), 0);
        assert_eq!(ledger.total_audits(), 15);

        let (encoded, stats) = encode_occupancy_bitplane(&sim.occ);
        assert!(stats.compression_ratio < 0.25);
        let (w, h, decoded) = decode_occupancy_bitplane(&encoded).unwrap();
        assert_eq!((w, h), (48, 48));
        assert_eq!(decoded, sim.occ.kinds);

        let mut g1 = BitGrid::new(64);
        g1.set(9);
        g1.set(10);
        let mut g2 = BitGrid::new(64);
        g2.set(10);
        g2.set(50);
        let u = bitgrid_union(&g1, &g2).unwrap();
        assert_eq!(u.ones(), 3);
        let inter = bitgrid_intersect(&g1, &g2).unwrap();
        assert_eq!(inter.ones(), 1);
        let seg = segment_foreground_components(&u, 8, 8, false).unwrap();
        assert_eq!(seg.component_count, 2);

        let mut mom = WelfordMoments::new();
        for x in [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0] {
            mom.push(x);
        }
        assert!((mom.mean() - 5.0).abs() < 1e-9);
        assert!((mom.std_dev() - 2.138089935).abs() < 1e-5);

        let art = render_grid_window(&sim, 0, 0, 12, 12, AsciiStyle::UnicodeBox);
        assert!(art.contains("┌") && art.contains("tick=15"));
        let glyphs = render_cycle_direction_glyphs(2, 2, &[1, 2, 0, 3]);
        assert!(glyphs.contains('→'));

        let mut chain = HashChainedAuditTrail::new(42);
        chain.record(&sim);
        sim.step(Dir::Down);
        chain.record(&sim);
        assert_eq!(chain.verify_chain(42).unwrap(), 2);

        let mut dirs = vec![Dir::Right; 120];
        dirs.extend_from_slice(&[Dir::Down; 15]);
        let (rle, rstats) = encode_dirs_rle(&dirs);
        assert!(rstats.bits_per_action < 1.5);
        assert_eq!(decode_dirs_rle(&rle).unwrap(), dirs);
    }

    #[test]
    fn test_no_growth_pickup_replacement_is_replayed_by_scalar_oracle() {
        let mut cfg = SimConfig::no_growth_board(4, 4, 71, 0);
        cfg.non_growth_pickup_count = 1;
        cfg.initial_length = 3;
        let cycle = [0, 1, 2, 3, 7, 6, 5, 9, 10, 11, 15, 14, 13, 12, 8, 4];
        let mut sim = DenseSim::with_initial_body_empty(cfg, &cycle[..3], Dir::Right, false).unwrap();
        sim.occ.place_item(3, CellKind::Pickup);
        sim.pickup_cells.push(3);
        let mut audit = DifferentialAuditor::from_dense(&sim).unwrap();
        for step in 0..512 {
            let head = cycle[(2+step) % cycle.len()];
            let next = cycle[(3+step) % cycle.len()];
            let dir = GridPos::from_index(head, 4).to_world().direction_to(
                GridPos::from_index(next, 4).to_world(), 4, 4, TopologyKind::BoundedWall).unwrap();
            let out = audit.audit_step(&mut sim, dir).unwrap();
            assert_eq!(out.terminal, None);
            assert_eq!(sim.body.len(), 3);
            assert_eq!(sim.pickup_cells.len(), 1);
            let actual: std::collections::BTreeSet<_> = sim.pickup_cells.iter()
                .map(|&cell| GridPos::from_index(cell,4).to_world()).collect();
            assert_eq!(audit.oracle.pickups, actual, "replacement must be replayed independently");
            assert_eq!(audit.oracle.pickups_eaten, sim.pickups_eaten);
        }
        assert!(sim.pickups_eaten > 20);
        assert_eq!(audit.steps_audited, 512);
        assert_eq!(sim.raw_ticks, 512);
        eprintln!("pickup scalar parity: {} actual ticks, {} pickups, fixed length {}",
            sim.raw_ticks, sim.pickups_eaten, sim.body.len());
    }

    #[test]
    fn test_scalar_rejects_impossible_pickup_observations() {
        let mut cfg = SimConfig::no_growth_board(4, 4, 71, 0);
        cfg.non_growth_pickup_count = 1;
        cfg.initial_length = 3;
        let mut sim = DenseSim::with_initial_body_empty(cfg, &[0,1,2], Dir::Right, false).unwrap();
        sim.occ.place_item(3, CellKind::Pickup);
        sim.pickup_cells.push(3);
        let start = OracleSim::from_snapshot(&sim.snapshot()).unwrap();
        for replacement in [None, Some(WorldPos::new(3,0)), Some(WorldPos::new(4,0)),
            Some(WorldPos::new(1,0))] {
            let mut oracle = start.clone();
            assert!(oracle.step_with_observed_items(Dir::Right, None, replacement).is_err());
        }
        let mut oracle = start.clone();
        let out = oracle.step_with_observed_items(Dir::Right, None, Some(WorldPos::new(0,0))).unwrap();
        assert!(out.ate_pickup);
        assert_eq!(oracle.pickups_eaten, 1);
        assert!(oracle.pickups.contains(&WorldPos::new(0,0)), "vacated tail is now free");
        let mut oracle = start.clone();
        assert!(oracle.step_with_observed_items(Dir::Down, None, Some(WorldPos::new(0,3))).is_err());
    }
}
