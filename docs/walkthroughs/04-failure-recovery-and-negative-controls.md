# Walkthrough 04: Failure Modes, Tamper Detection, and Recovery Paths

This walkthrough covers real failure bugs caught and fixed during development as well as the semantic negative-control failure paths built into `hg-verify`.

## Case 1: Reversal Trap at Shortcut Landing (`4x2` Exhaustive State Graph Catch)
**Symptom**: Running exhaustive BFS across reachable tiny states (`hg-analysis/src/state_graph.rs`) on `4x2` flagged 3 dead ends even when `verify_monotone_body_order` returned `Ok`.
**Root Cause**: Under `RejectReverseWhenLenGt1`, taking an inward jump to a cell `c` whose outgoing Hamiltonian cycle edge `cycle.dir_at(c)` points directly back (`d.opposite()`) leaves the monotone rank array ordered `[rank(tail) < rank(head)]`, yet forces the next pure-cycle step to collide because `DenseSim` rejects the 180-degree reversal edge `pure_dir` and marches straight along `current_dir`.
**Fix**: Added `if sim.body.len() >= 2 && cycle.dir_at(next_c) == d.opposite() { continue; }` inside `choose_certified_shortcut_dir` (`crates/hg-cycle/src/shortcut.rs`) and enforced the reversal-free manifold check in `state_graph.rs`. Verified `0` Hamiltonian dead ends across all 5 tiny state-space test boards.

## Case 2: SwapFreePool Permutation Drift Across Checkpoint Restores
**Symptom**: Replaying an `HGDELT01` action trace from a restored `HGCKPT01` mid-run snapshot caused immediate food-spawn divergence on the next food consumption even though occupancy arrays, RNG 4-word state, and body cells matched identically.
**Root Cause**: `SwapFreePool::remove` / `insert` maintains an internal swapped permutation `free_cells[0..free_count]`. Rebuilding `free_pool` in linear index scan order `(0..N)` altered `free_cells[u]` returned by `rng.uniform_u32(free_count)`.
**Fix & Recovery**: Encoded the exact `free_pool_cells` array via zigzag-delta varints (`crates/hg-replay/src/format.rs`) and restored it deterministically with `DenseSim::with_initial_body_empty` + `restore_exact_order`. Added `diff_binary_checkpoints` (`crates/hg-replay/src/snapshot_diff_bin.rs`) to pinpoint first index permutation mismatches explicitly.

## Case 3: IEEE-754 Digest Precision Loss in JSON Rollups
**Symptom**: Validating replayed `u64` digests serialized as numeric JSON values matched inconsistently in the lower 11 bits.
**Fix**: Standardized on lowercase 16-character hexadecimal strings (`end_digest_hex`, `final_digest_hex`, `digest_hex`) across Rust and TypeScript (`crates/hg-replay/src/json.rs`, `web/src/sim/canonical_hash_web.ts`).

## Case 4: Eight Re-Signed Semantic Negative Controls
When running `hamilton-grid neg-controls`, `crates/hg-verify/src/neg_controls.rs` clones a valid bundle into scratch storage, mutates one semantic invariant per case, **recomputes valid `manifest.sha256.json` hashes**, and asserts that `verify_bundle` rejects every tampered bundle:
1. `neg_01_altered_food_placement`: Alter initial food coordinate in checkpoint (`HGCKPT01`) and recompute valid hashes/manifest -> rejected with `FoodRngMismatch`.
2. `neg_02_replay_splice`: Mutate an action inside compressed `HGDELT01` stream and recompute CRC32C + manifest -> rejected with `ReplayDigestMismatch`.
3. `neg_03_fake_progress_inflation`: Inflate simulated tick counts in `full_fill_witness.json` and recompute manifest -> rejected with `RollupAccountingMismatch`.
4. `neg_04_omitted_failure_rollup`: Flip a workload record to failed while omitting it from rollup summary and recomputing manifest -> rejected with `OmittedFailureInRollup`.
5. `neg_05_topology_spec_mismatch`: Change declared topology in `bundle_summary.json` relative to verified witness and recompute manifest -> rejected with `TopologySpecMismatch`.
6. `neg_06_missing_required_artifact`: Delete `final_checkpoint.hgckpt` and regenerate manifest without it -> rejected with `MissingRequiredArtifact`.
7. `neg_07_corrupted_checkpoint_crc`: Bit-flip `final_checkpoint.hgckpt` payload while preserving valid SHA-256 manifest -> rejected with `CorruptedCheckpoint`.
8. `neg_08_final_occupancy_shortfall`: Truncate final body by 1 cell across checkpoint and witness while preserving valid CRC and manifest -> rejected with `FinalOccupancyMismatch`.
