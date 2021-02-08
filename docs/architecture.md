# Hamilton Grid Architecture

Hamilton Grid is structured as an eight-crate pure-Rust workspace paired with a zero-dependency TypeScript/WebGL2 browser engine. All simulation math, compression, cryptography, network serving, verification, and UI rendering share `SimSpecV1` bit-level semantics.

## Workspace Crates and Boundaries

| Crate | Responsibility | Key Modules |
| --- | --- | --- |
| `crates/hg-core` | Core `SimSpecV1` rules, `DenseSim`, `SparseSim`, `FenwickSim`, `OracleSim`, `SwapFreePool`, `BitGrid`, bitgrid set ops, `HGBITP01`/`HGRLE01` codecs, Welford telemetry, hash-chained audit trail | `spec.rs`, `occupancy.rs`, `engine.rs`, `oracle.rs`, `batch.rs`, `bitplane_codec.rs`, `bitgrid_ops.rs` |
| `crates/hg-cycle` | Five Hamiltonian cycle builders (`CombHorizontal`, `CombVertical`, `ConcentricSpiral`, `BlockQuadItai`, `TorusStrip`), certificate verification, exhaustive tiny walks, certified shortcuts, $O(1)$ `ContiguousBatchRunner`, `2x2` blocked cycles, BCC bridges, `2x2` plaquette turn surgery, D4 dihedral symmetry | `builder.rs`, `checker.rs`, `shortcut.rs`, `batch_fill.rs`, `graph_solver.rs`, `turn_optimizer.rs`, `bridge_detector.rs`, `parity_repair.rs` |
| `crates/hg-replay` | Pure-Rust SHA-256 & CRC32C, `HGCKPT01` checkpoints with exact `SwapFreePool` zigzag-delta permutations, `HGDELT01`/`HGLZ01` delta segments, `HGSTRM01` stream index, `HGAIDX01` window DB, SHA-256 Merkle audit tree, `tar` bundler | `crypto.rs`, `format.rs`, `codec.rs`, `merkle_audit.rs`, `snapshot_diff_bin.rs`, `evidence.rs`, `archive_tar.rs` |
| `crates/hg-arena` | Infinite non-finite arena (`ARENA_CHUNK_DIM = 64`), 5 deterministic region-hash biomes, LRU chunk cache (`HGCHNK01`), bounded-horizon A* navigator, 2-agent competitive Voronoi duel | `biome.rs`, `chunk_cache.rs`, `nav_planner.rs`, `arena_runner.rs`, `arena_duel.rs` |
| `crates/hg-analysis` | Exact tiny state-graph BFS analyzer, spatial heatmap Shannon entropy / Gini profiler, log-log $T(N)$ scaling OLS fitter, topology catalog, spectral corridor & Pareto sweep, PRNG deep autocorrelation/Wald-Wolfowitz tests | `state_graph.rs`, `shortcut_heatmap.rs`, `scaling_laws.rs`, `topology_catalog.rs`, `cycle_spectral.rs`, `rng_autocorr.rs` |
| `crates/hg-verify` | Independent bundle verifier replaying `HGCKPT01` + `HGDELT01` through `DenseSim` and `OracleSim`, 8 re-signed semantic negative controls, Theil-Sen / Mann-Kendall soak drift monitor, deterministic fuzz harness | `verifier.rs`, `neg_controls.rs`, `cross_check.rs`, `replay_fuzz_harness.rs`, `soak_drift_monitor.rs` |
| `crates/hg-web-bridge` | Live `HGTILE01` streaming session, OpenMetrics exporter, typed WS/REST command router, session SLO evaluator, arena viewport extractor | `tile_session.rs`, `replay_streamer.rs`, `command_router.rs`, `prom_alerts.rs`, `metrics_prom.rs` |
| `crates/hg-cli` | Single binary `hamilton-grid` unifying benchmarks, full-fill witness, soak runner, acceptance orchestrator, HTTP/WS server, analyzer, Merkle prover, and docs sync | `cli.rs`, `full_fill.rs`, `acceptance.rs`, `server.rs`, `analyze_cmd.rs`, `merkle_cmd.rs` |

## Architecture Diagrams

- System Crate & Browser DAG: [01-system-architecture.dot](diagrams/01-system-architecture.dot) ([SVG](diagrams/rendered/01-system-architecture.svg))
- Three-Phase 1000x1000 Full-Fill Flow: [04-two-phase-full-fill.dot](diagrams/04-two-phase-full-fill.dot) ([SVG](diagrams/rendered/04-two-phase-full-fill.svg))
- Replay Formats & Merkle Binding: [05-replay-storage-formats.dot](diagrams/05-replay-storage-formats.dot) ([SVG](diagrams/rendered/05-replay-storage-formats.svg))
- WebGL2 + WebWorker Pipeline: [06-browser-webgl-worker-pipeline.dot](diagrams/06-browser-webgl-worker-pipeline.dot) ([SVG](diagrams/rendered/06-browser-webgl-worker-pipeline.svg))

Look further into design tradeoffs in [docs/adr/README.md](adr/README.md).
