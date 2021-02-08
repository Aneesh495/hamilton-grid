# Preregistered Verification & Experiment Plan

Every verification gate below defines explicit pass criteria measured against independently replayed artifacts. No claim is accepted without deterministic artifact reproduction.

## Gate 1: Mathematical and Core Engine Certification
- **Cycle Certificates**: Verify bijection, 4-adjacency, and modular closure across `CombHorizontal`, `CombVertical`, `ConcentricSpiral`, `BlockQuadItai`, `TorusStrip`, `HilbertLocalized`, and `1000 x 1000` (`1,000,000` cells).
- **Exhaustive State Walks**: Exhaustively walk reachable tiny state graphs (`2x2`, `2x4`, `4x2`, `3x4`, `3x3 torus`) verifying `hamiltonian_dead_ends == 0` on the reversal-free monotone manifold and `VictoryFullBoard` reachability.
- **Triple-Engine Differential Parity**: Audit `DenseSim` vs `OracleSim` vs `FenwickSim` across `SplitMix64`, `Pcg32`, and `Xoroshiro256PlusPlus` on both `BoundedWall` and `TorusWrap`, including same-tick tail chases and reversal rejections.
- **RNG Equidistribution**: Check chi-squared uniformity ($df = 99$), lag-1..8 autocorrelation (`max |r| < 0.05`), bit balance, and Wald-Wolfowitz runs test across all three PRNGs.

## Gate 2: Full-Scale `1000 x 1000` Showcase and Workloads
- **1,000,000-Cell Witness**: Execute `1000 x 1000` fill cleanly to `VictoryFullBoard` (`len = 1,000,000`) recording `>= 100,000,000` cumulative genuine raw ticks across Phase 1 + Phase 3 + workloads, separating `raw_ticks` from proven `batched_ticks`, and exporting the final `999,500 -> 1,000,000` dense tail trace for independent Oracle verification.
- **Scaling & Pattern Matrices**: Measure empirical $T(N)$ power-law fits across sizes (`12..64`) and compare turn savings before vs after `2x2` plaquette surgery.
- **Preregistered Workload Battery**: Execute bounded even/odd, torus odd-by-odd, blocked `2x2` spans, `InfiniteArena`, and adversarial far-corner / opposite-cycle food placement suites.

## Gate 3: Uninterrupted Zero-Growth Soak Reliability
- **Target Scope**: Dual-clock (`Instant` monotonic + UTC) execution of `EndlessNoGrowth` and `TotalTokenAvoid` verifying `deaths == 0`, `resets == 0`, bounded preallocated memory, and non-degrading throughput (`Theil-Sen` & `Mann-Kendall` trend audit).
- **Honest Release Boundary**: Automated interactive sessions execute a genuine `60s`–`120s` pilot soak while documenting the `86400s` (24-hour) continuous run via `make soak-24h`. Until a dedicated runner completes 86,400 wall-clock seconds continuously, Gate 3 remains honestly flagged open in `bundle_summary.json`, `docs/results.md`, `STATUS.md`, and the GitHub prerelease notes.

## Gate 4: Independent Verification and Semantic Negative Controls
- Run `verify_bundle` recomputing every SHA-256 hash, restoring `HGCKPT01` checkpoints (including exact `SwapFreePool` permutations), replaying windows identically through `DenseSim` + `OracleSim`, and asserting arithmetic conservation (`raw + batched == total`, `passed + failed + timed_out == attempted`).
- Execute all 8 re-signed semantic negative controls confirming every subtle semantic tamper fails closed.

## Gate 5: Real Browser UI Verification
- Drive live Chrome via Playwright (`web/tests/e2e_verify.mjs`) against `hamilton-grid serve`: verify `1000x1000` worker load, zero console/page/HTTP errors, manual Step & Arrow steering, zoomed coordinate cursor probing, Topology Lab, Heatmap Legend, InfiniteArena HUD, odd-by-odd rejection banner, REST API 200s, and responsive mobile layout.
