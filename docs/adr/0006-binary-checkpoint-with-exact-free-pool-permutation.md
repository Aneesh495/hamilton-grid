# ADR-0006: Lossless HGCKPT01 Format Preserving Exact SwapFreePool Permutation

## Status
Accepted

## Context
When restoring a mid-run checkpoint to replay subsequent delta traces cleanly, restoring only occupied snake/food/obstacle bitmasks leaves `SwapFreePool`'s internal `free_cells` array in scan order `(0..N)`, NOT the post-swap permutation produced by earlier food consumptions and snake movements. This causes `sample_uniform(rng)` on the very next food spawn to select a different cell and diverge on digest checks.

## Decision
`HGCKPT01` (`crates/hg-replay/src/format.rs`) stores the exact ordered `free_pool_cells` sequence compressed via zigzag-delta varints wrapped in `HGLZ01` lossless compression, and restores via `DenseSim::with_initial_body_empty` + `restore_exact_order(&self.free_pool_cells)`. Binary integrity is protected by trailing CRC32C checksums, and checkpoint comparison (`diff_binary_checkpoints`) explicitly verifies both multiset and index-order equality.

## Consequences
- Checkpoints restore to identical RNG outputs and bit-exact 64-bit `fast_digest()` values across arbitrary tick gaps and process restarts.
- Negative control tampering tests can isolate free-pool permutation tampering independently of body geometry.
