# Hamilton Grid (`SimSpecV1`)

Hamilton Grid is a zero-dependency Rust simulation engine and TypeScript/WebGL2 browser workstation for certified Hamiltonian cycle routing, safe shortcutting, deterministic compressed trajectory auditing, infinite procedural arenas, and differential verification up to `1000 x 1000` (`1,000,000` cells).

## Prerelease Status and Honest Gate Accounting

This release is published as a prerelease (`v0.9.0-rc.1`). The historical prerelease recorded passing scoped Gates 1, 2, 4, and 5 and a continuous 60-second pilot soak. The cumulative raw tick count is not a count of independently reconciled ticks, and the legacy swap-index and cycle-rank batch food samplers are not necessarily exact replay equivalents. **Gate 3 (24-hour / 86,400-second continuous real-time wall-clock soak duration) remains open** because a 24-hour real-time run cannot complete inside an interactive build session; full reproduction on a dedicated runner host is available via `make soak-24h`.

| Gate | Scope | Status | Observed Evidence |
| --- | --- | --- | --- |
| **Gate 1** | Cycle certificates, tiny exhaustive state walks, PRNG uniformity, triple-engine parity | **Passed** | `cycle_test_report.json` (`60.0 ms`), `0` dead ends on reversal-free monotone manifold |
| **Gate 2** | `1000 x 1000` full-board fill witness + representative/adversarial workloads | **Passed** | `1,000,000 / 1,000,000` cells (`VictoryFullBoard`, `61,065,315` raw ticks, `242,561,366,879` batched ticks, `3.32 s`, `105,000,000` cumulative raw ticks) |
| **Gate 3** | Uninterrupted zero-growth soak (`EndlessNoGrowth` + `TotalTokenAvoid`) | **Open (Pilot Verified)** | `60.01 s` monotonic dual-clock pilot soak passed (`0` deaths, `0` resets); `86,400 s` full duration pending `make soak-24h` |
| **Gate 4** | Independent `DenseSim` + `OracleSim` verification & 8 re-signed negative controls | **Passed** | `39` manifest files (`root=bd52ee5...`), `66,004` oracle-replayed ticks, `8/8` tampered bundles rejected |
| **Gate 5** | Live Chrome WebGL2 / WebWorker Playwright E2E suite | **Passed** | `0` console/page/HTTP errors across `1000x1000`, manual WASD/Step, Topology Lab, Heatmap, InfiniteArena |

See full machine-synced numbers in [docs/results.md](docs/results.md) and [STATUS.md](STATUS.md).

### Native canonical-comb replay pilot

The opt-in native `canonical_comb_v1` food rule selects free cells in canonical comb order after the Snake head, independently of the swap-pool permutation. Existing default rule and browser behavior are unchanged. The bounded native check runs each raw step through the independent scalar oracle, independently selects each new food from the oracle's occupied cells, compares optimized batch endpoints, and round-trips checkpoints:

```sh
cargo run --release -p hg-cli -- canonical-check --width 8 --height 8 --seed 71 --out evidence/canonical_check.json
```

The command supports bounded dimensions 2–24, at least one even, and up to 2,000,000 actual raw ticks. It reports actual audited raw ticks separately from skipped batch ticks. This pilot does not certify the historical million-cell witness, full raw reconciliation target, browser implementation of the new profile, or 24-hour soak.


### Native canonical-index selection benchmark

The native canonical profile maintains a compact bit-packed free-rank index
synchronized with occupancy mutations. The memory report includes the
word bits and their Fenwick population tree; legacy sampling allocates neither.

```sh
cargo run --release -p hg-cli -- canonical-index-bench --width 1000 --height 1000 --queries 32 --seed 71 --out evidence/canonical_index_bench.json
```

Three deterministic synthetic occupancies (nominal 1/8, 4/8 and 7/8 occupied)
use identical head-relative ordinal inputs for indexed and literal scan
selection. The report includes exact match counts, index bytes, actual
examined cells and measured selection nanoseconds. Dimensions are bounded to
2-1000, at least one even, with 1-128 queries per profile. This is a native
selection microbenchmark, not measured raw game tick throughput or full-fill
acceptance.

### Independently checked raw movement windows

```sh
cargo run --release -p hg-cli -- canonical-window-check --width 1000 --height 1000 --ticks 50000 --seed 71 --out evidence/canonical_window_check.json
```

This separate native workload builds a literal recreational game cycle and
runs real raw movement at three occupancy levels for legacy and indexed
profiles. Food remains outside the checked window. Each step independently
checks the expected head, vacated tail, counters and occupancy, and the final
body and entire board are reconciled. Timing includes these checks, and the
report distinguishes requested from actual bounded ticks. It is not a
full-fill, growth benchmark or an estimate of unaudited engine throughput.

## Visual Showcase

### 1000 x 1000 Showcase & Live Telemetry (WebGL2 + Canvas2D Overlays)
![1000x1000 WebGL2 Showcase](docs/captures/01_1000x1000_showcase.png)

### Zoomed Coordinate Inspector & Infinite Non-Finite Arena (`64 x 64` Biomes)
![Zoomed Inspector](docs/captures/02_zoomed_inspector.png)
![Infinite Arena & Panels](docs/captures/04_infinite_arena_and_panels.png)

### Responsive Mobile Layout & Fail-Closed Parity Rejection
![Responsive Mobile View](docs/captures/05_responsive_mobile.png)

## System Architecture

![Hamilton Grid Architecture](docs/diagrams/rendered/01-system-architecture.png)

Hamilton Grid strictly separates concerns across eight pure-Rust `std` crates and a zero-dependency browser workspace:

- **`crates/hg-core`**: Bit-exact `SimSpecV1` rules, `DenseSim` (preallocated `SwapFreePool` + `DenseBodyRing` + `CellKind`), `SparseSim`, `FenwickSim`, independent scalar reference `OracleSim`, word-aligned `BitGrid` set ops, `HGBITP01` 3-bit tiles, `HGRLE01` action codec, online Welford trajectory moments, and sequential hash-chained audit logs.
- **`crates/hg-cycle`**: Five Hamiltonian cycle generators (`CombHorizontal`, `CombVertical`, `ConcentricSpiral`, `BlockQuadItai`, `TorusStrip`), `CycleTable` certificates, exhaustive tiny-space reachability checks, `choose_certified_shortcut_dir` (monotone rank + headroom + reversal-free guard), $O(1)$ `ContiguousBatchRunner`, `2x2` blocked cycles, Tarjan biconnected bridge detector, parity corner eviction repair, and `2x2` plaquette turn surgery.
- **`crates/hg-replay`**: FIPS 180-4 SHA-256, CRC32C, `HGLZ01` lossless compression, `HGCKPT01` checkpoints (zigzag-delta varint `SwapFreePool` permutation), `HGDELT01` action traces, `HGSTRM01` seekable stream recordings, `HGAIDX01` window DB, domain-separated SHA-256 Merkle audit trees, and deterministic TAR archival.
- **`crates/hg-arena`**: Unbounded `(i64, i64)` `InfiniteArena` partitioned into `64 x 64` chunks across 5 deterministic region-hash biomes (`OpenPlains`, `RuinedPillars`, `CrystalFields`, `MazeCorridors`, `HazardBelts`) backed by a RAM-bounded LRU `HGCHNK01` cache, bounded-horizon A*, and 2-agent competitive Voronoi duel.
- **`crates/hg-analysis`**: Exhaustive tiny state-graph BFS analyzer, spatial heatmap Shannon entropy & Gini profiler, log-log OLS $T(N)$ scaling-law regression, topology solvability catalog, spectral corridor & Pareto shortcut sweeps, PRNG autocorrelation/Wald-Wolfowitz tests, and turn-saving comparisons.
- **`crates/hg-verify`**: Independent bundle verifier replaying checkpoints/deltas through both `DenseSim` and `OracleSim`, 8 re-signed semantic negative controls, non-parametric Theil-Sen / Mann-Kendall soak drift monitor, and deterministic edge fuzz harness.
- **`crates/hg-web-bridge`** & **`crates/hg-cli`**: `HGTILE01` streaming sessions, OpenMetrics `/metrics`, typed bridge command router, health SLO checks, pure-Rust HTTP/1.1 + RFC 6455 WebSocket server, and unified `hamilton-grid` binary.
- **`web/`**: Off-thread ES-module Web Worker paired with `R8UI` integer texture WebGL2 shaders, Canvas2D vector overlays, cursor cell probe, Topology Lab, Heatmap Legend, InfiniteArena HUD, $T(N)$ Scaling Explorer, and Tournament / Turn Surgery controls.

## Quick Start

```bash
# Check toolchain (rustc, cargo, tsc, node, python3, graphviz dot)
make doctor

# Build optimized native Rust binary + WebGL2/TypeScript browser bundle
make build

# Run full workspace unit & verification test suite
make test

# Launch interactive browser UI + live Rust REST/WebSocket bridge on http://127.0.0.1:8787
make demo
```

### Verification and Benchmark Commands

```bash
# Cycle proofs + tiny exhaustive state walks
make cycle-test

# 1000 x 1000 full-fill showcase witness (separating raw ticks vs proven batched ticks)
make full-fill

# Throughput & occupancy-bucket benchmarks
make bench

# Complete acceptance bundle (60s pilot soak) + independent verifier + 8 negative controls
./target/release/hamilton-grid acceptance --out-dir evidence/acceptance_bundle --soak-secs 60
./target/release/hamilton-grid verify --bundle evidence/acceptance_bundle --out evidence/verification_report.json
./target/release/hamilton-grid neg-controls --bundle evidence/acceptance_bundle --out evidence/neg_controls_report.json

# Dedicated 24-hour no-growth Gate 3 soak on continuous runner host
make soak-24h
```

## Key Technical Decisions, Tradeoffs, and Limitations

- **Zero External Dependencies**: All cryptography, compression, JSON parsing, TAR bundling, and WebGL/Worker UI are implemented in pure `std` Rust and TypeScript (`docs/adr/0001`). This guarantees offline reproducibility and minimal attack surface, at the cost of bespoke serialization modules owned inside the repo.
- **Honest Raw vs Batched Accounting**: Large-grid fills past initial growth transition from cell-by-cell shortcutting (`raw_ticks`) through `flush_to_contiguous_cycle` into mathematically proven pure-cycle skipping (`ContiguousBatchRunner`, tracked strictly as `batched_ticks`) before executing the dense `999,500 -> 1,000,000` tail cleanly step-by-step (`docs/adr/0005`). Raw and batched counts are never conflated.
- **Topology Limitations and Fail-Closed Integrity**: Bounded odd-by-odd rectangular grids have bipartite checkerboard imbalance (`|Even - Odd| = 1`) and admit no closed Hamiltonian cycle. Rather than falling back silently, both Rust and browser analyzers reject cycle-certified modes with explicit parity diagnostics, offering either `TorusWrap`, `TailSafeAStar`, or minimal corner parity eviction (`hamilton-grid repair-parity`, `docs/adr/0012`).
- **Software WebGL Frame Rates**: Under headless CPU software rasterization (`SwiftShader`), rendering dense `1000 x 1000` viewports runs around ~2-13 FPS while native headless throughput reaches `35.7M` low-mid and `8.6M` high-occupancy raw ticks/sec. Explicit immediate snapshots on manual step/WASD actions avoid polling latency spikes.

## Documentation Map

- Architecture & Dataflow: [docs/architecture.md](docs/architecture.md)
- Formal Rules & `SimSpecV1`: [docs/domain-spec.md](docs/domain-spec.md)
- Formats, Commands & REST Registry: [docs/registry.md](docs/registry.md)
- Preregistered Verification Plan: [docs/experiment-plan.md](docs/experiment-plan.md)
- Operational Runbook & Recovery: [docs/runbook.md](docs/runbook.md)
- Clean Checkout Reproduction: [docs/reproduction.md](docs/reproduction.md)
- Verified Acceptance Metrics: [docs/results.md](docs/results.md)
- Architecture Decision Records (12 ADRs): [docs/adr/README.md](docs/adr/README.md)
- Source-Linked Walkthroughs: [docs/walkthroughs/](docs/walkthroughs/)
- Rendered Architecture & Proof Diagrams: [docs/diagrams/](docs/diagrams/)


## Standalone mathematical study

The [exact finite domino tiling study](studies/domino/README.md) counts and
ranks tilings of bounded abstract rectangles, computes exact edge support, verifies detached certificates
with an independent cell-wise frontier oracle, and includes a dependency-free
native Rust CLI. It is separate from the simulation and its existing gates.

### Exact canonical full-fill witness

```sh
cargo run --release -p hg-cli -- canonical-full-fill --width 1000 --height 1000 --seed 71 --out /tmp/canonical-full-fill.json
```

The opt-in canonical comb profile checks every actual native batch food event
against an independent literal cycle, turn prefix and integer RNG model. Four
preregistered occupancy checkpoints (initial, halfway, 64 cells from full, and
one cell from full) additionally run bounded physical DenseSim probes, compare
the endpoints and round-trip a checkpoint. The final materialized board is
checked cell by cell and replayed through a checkpoint. The report separates the
actual batch-event count, modeled skipped movement/ticks, and the physical raw
probe count; these are not interchangeable. This witness does not satisfy the
100-million independently simulated raw ticks or the 24-hour real-time soak
gate. Wall-clock timing applies only to this invocation including verification.

For an actual no-batch native trajectory from seed 71:
```sh
cargo run --release -p hg-cli -- canonical-raw-campaign --width 1000 --height 1000 --seed 71 --ticks 100000000 --out /tmp/canonical-raw.json
```
Each real DenseSim step is independently reconciled against the literal cycle
and RNG model, including food growth and touched occupancy. Six preregistered
checkpoints scan the entire board, round-trip, and continue from restored native
state. A natural early victory reports fewer raw ticks rather than claiming the
requested count. This measures game simulation plus the independent checker,
not real-time rendering or the 24-hour no-growth acceptance gate.

For mid-, high-, and near-full occupancy growing native continuations:
```sh
cargo run --release -p hg-cli -- canonical-growth-windows --width 1000 --height 1000 --seed 71 --ticks 10000000 --out /tmp/canonical-growth-windows.json
```
The batch preparation is separately audited and excluded from the physical
denominator. Each independent window starts at a restored checkpoint, verifies
each movement, growth, RNG transition and touched occupancy, and scans and
restores the complete state every two million physical steps and at completion.
Near-full victory may occur before the per-window limit. The report gives
separate starting and ending modeled ticks, observed raw movement and memory
and wall-clock measurements; this is not a real-time no-growth soak.

### Browser worker runtime regression checks

After installing the local TypeScript dependency with `npm --prefix web install`,
run `make web-test` (also included in `make test`) or `npm --prefix web test`.
The deterministic runtime suite tests the compiled engine and worker message
handler: reinitializing an endless episode must move the fresh body, and requested
steps, terminal no-ops, and truncated worker bursts must not inflate actual TPS.
Checkpoint restoration clears the prior timing window and pending replay.

For a separate real-browser Worker probe, install Playwright and its Chromium
browser, then use `npm --prefix web run test:browser`. An existing installation
may be selected with `HG_PLAYWRIGHT_MODULE` and `HG_CHROME_BIN`. The browser
probe checks a real worker and ordinary browser timing; it is distinct from
the deterministic Node runtime suite and the hosted TypeScript check.

Dense checkpoint replacement validates the finite grid, current counters,
random-generator state, adjacent body and complete disjoint occupancy before
committing a reconstructed episode. A failed restore retains the active state;
the UI announces a successful restore only after the worker acknowledges it.
This is structural validation of the stored state, not a cryptographic replay
certificate or independent proof of its full history.
