//! Unbounded procedural multi-biome InfiniteArena simulation, LRU chunk cache,
//! binary chunk persistence (`HGCHNK01`), and bounded-horizon A* navigation.

pub mod arena_duel;
pub mod arena_runner;
pub mod biome;
pub mod biome_telemetry;
pub mod chunk_cache;
pub mod nav_astar_diagnostics;
pub mod nav_planner;

pub use arena_duel::{run_competitive_duel, AgentMetrics, DuelOutcomeReport};
pub use arena_runner::{run_infinite_arena_session, InfiniteArenaSummary};
pub use biome::{hash2d, ArenaBiomeKind, ProceduralArenaSpec, ARENA_CHUNK_DIM};
pub use biome_telemetry::{sample_biome_census, BiomeCensusRow};
pub use chunk_cache::{ArenaChunk, ArenaChunkCache};
pub use nav_astar_diagnostics::{benchmark_arena_nav_across_biomes, ArenaNavBenchmarkRow};
pub use nav_planner::choose_arena_astar_dir;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chunk_serialization_and_infinite_arena_bounded_ram() {
        let spec = ProceduralArenaSpec::default();
        let ch = ArenaChunk::generate(3, -2, &spec, 10);
        let bytes = ch.encode_bytes();
        let dec = ArenaChunk::decode_bytes(&bytes, &spec).unwrap();
        assert_eq!(dec.cells, ch.cells);
        assert_eq!(dec.biome, ch.biome);

        let sum = run_infinite_arena_session(20261213, 2_500, 32);
        assert!(sum.ticks_executed > 500);
        assert!(sum.foods_eaten >= 10);
        assert!(sum.peak_resident_bytes < 4 * 1024 * 1024);

        let duel = run_competitive_duel(16, 16, 2026, 600).unwrap();
        assert!(duel.total_ticks > 20);
        let census = sample_biome_census(20261213, 2);
        assert!(!census.is_empty());
        assert!(census.iter().all(|r| r.traversable_pct > 50.0));

        let nav_rows = benchmark_arena_nav_across_biomes(2026);
        assert_eq!(nav_rows.len(), 5);
        assert!(nav_rows.iter().all(|r| r.steps_survived > 20));
    }
}
