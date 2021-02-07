# ADR-0011: Deterministic Hash Biomes and Bounded LRU Chunk Cache for InfiniteArena

## Status
Accepted

## Context
Supporting a truly unbounded `(i64, i64)` playing arena without RAM growth requires chunked streaming terrain generation where revisited coordinates yield identical obstacles, pickups, and hazards even after chunks have been evicted from RAM.

## Decision
`hg-arena` partitions world coordinates into `64 x 64` chunks (`ARENA_CHUNK_DIM = 64`), selects one of five terrain biomes (`OpenPlains`, `RuinedPillars`, `CrystalFields`, `MazeCorridors`, `HazardBelts`) via deterministic `hash2d` region hashing, and manages resident chunks through `ArenaChunkCache` with a strict bounded LRU capacity (default 64 chunks, < 4 MiB total RAM) and binary `HGCHNK01` serialization (`crates/hg-arena/src/chunk_cache.rs`). Navigation combines BFS flood-fill free-space validation with bounded-horizon A* search (`choose_arena_astar_dir`). The browser UI mirrors exact biome hashing in `web/src/sim/sparse_arena.ts`.

## Consequences
- Memory remains strictly constant regardless of how far the agent explores across `(i64, i64)` space.
- Because `InfiniteArena` contains arbitrary procedurally placed obstacles without global parity guarantees, it uses best-effort survival search rather than claiming a global Hamiltonian cycle proof.
