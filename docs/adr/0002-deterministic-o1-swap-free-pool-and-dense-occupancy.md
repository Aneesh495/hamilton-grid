# ADR-0002: O(1) SwapFreePool and Dual Dense/Sparse Occupancy Architecture

## Status
Accepted

## Context
Spawning food on a nearly full `1000 x 1000` grid cannot scan `O(N)` cells or retry rejection sampling when only a handful of cells remain free. Conversely, an unbounded InfiniteArena cannot preallocate `O(W * H)` flat arrays.

## Decision
- Bounded simulations (`DenseSim` in `crates/hg-core/src/occupancy.rs`) combine a compact `1 byte/cell` `CellKind` vector, a preallocated `DenseBodyRing`, and `SwapFreePool`: a bijective array `free_cells` paired with `pos_in_free` (`u32`) supporting $O(1)$ insertion, removal, and uniform random spawn in a single swap-pop without collisions.
- `FenwickFreeSet` provides an alternative canonical-order $O(\log N)$ Fenwick tree free-cell sampler used in parity verification (`crates/hg-verify/src/cross_check.rs`).
- Unbounded `InfiniteArena` (`SparseSim`, `hg-arena`) uses `SparseBodyRing`, `BTreeSet<WorldPos>`, and chunked `64x64` LRU storage.

## Consequences
- `1000 x 1000` `DenseSim` achieves 19M+ raw ticks/sec low-mid occupancy and 24M+ raw ticks/sec high-occupancy throughput in ~16 MiB preallocated memory without heap allocation inside the tick loop.
- Checkpoints MUST serialize the exact `free_cells` permutation order (see ADR-0006) so restored food spawns stay deterministic.
