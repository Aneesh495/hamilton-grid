# Component, Schema, and Endpoint Registry

## Binary Wire Formats (`crates/hg-core`, `crates/hg-replay`, `crates/hg-arena`)

| Magic Header | Module | Purpose | Integrity Mechanism |
| --- | --- | --- | --- |
| `HGCKPT01` | `hg-replay/src/format.rs` | Full snapshot + exact `SwapFreePool` zigzag-delta varint permutation | Trailing CRC32C + `HGLZ01` payload |
| `HGDELT01` | `hg-replay/src/format.rs` | Packed 2-bit `Dir` action trace (`start_tick`, `start_digest`, `end_digest`) | Trailing CRC32C + `HGLZ01` payload |
| `HGLZ01\0\0` | `hg-replay/src/codec.rs` | Deterministic LZ-style backreference + literal lossless byte compressor | Exact length header + bounds checks |
| `HGTILE01` | `hg-replay/src/stream_protocol.rs` | Viewport dirty tile diff + optional L2 minimap snapshot for live browser sync | Embedded CRC32C |
| `HGSTRM01` | `hg-replay/src/stream_recorder.rs` | Multi-frame indexed recording with `O(log K)` binary-search tick seek | Per-frame + container CRC32C |
| `HGAIDX01` | `hg-replay/src/audit_index_db.rs` | Flat tick-window index storing `(window_id, start_tick, end_tick, digests)` | Trailing CRC32C |
| `HGBITP01` | `hg-core/src/bitplane_codec.rs`, `web/src/sim/bitplane_codec.ts` | 3-bit-per-cell occupancy + `16x16` uniform-tile elision | Strict tile tag & size checks |
| `HGDX01\0\0` | `hg-replay/src/snapshot_compress.rs` | Sparse occupancy diff `[cell_u32, kind_u8]` patch between two states | Trailing CRC32C |
| `HGRLE01\0` | `crates/hg-core/src/dense_rle_codec.rs` | Corridor run-length action encoder | FNV-32a checksum trailer |
| `HGCHNK01` | `crates/hg-arena/src/chunk_cache.rs` | Persistent `64x64` procedural arena chunk snapshot | Binary field validation |

## CLI Subcommands (`hamilton-grid`)

| Command | Key Flags | Primary Output |
| --- | --- | --- |
| `doctor` | (none) | Host OS, toolchain, Graphviz, and workspace sanity report |
| `cycle-test` | `--out PATH` | 5-pattern certificate audit, exhaustive tiny walks, 1000x1000 build timing |
| `full-fill` | `--width N --height N --seed S --pattern P --out-dir DIR` | Full-board fill witness + representative/adversarial workloads + PNG |
| `bench` | `--out PATH --seed S` | Occupancy-bucket raw TPS + memory residency + latency quantiles |
| `soak` | `--duration-secs N --seed S --out-dir DIR` | Dual-clock uninterrupted no-growth & token-avoid soak logs |
| `acceptance` | `--out-dir DIR --soak-secs N` | Complete Gate 1-4 artifact bundle + SHA-256 manifest + PNGs |
| `verify` | `--bundle DIR --out PATH` | Independent replay + Oracle differential check + rollup audit |
| `neg-controls` | `--bundle DIR --out PATH` | 8 semantic mutations re-signed and confirmed rejected |
| `serve` | `--host ADDR --port P --web-dir DIR --evidence-dir DIR` | Live WebGL2 UI server + REST API + RFC 6455 WebSocket |
| `analyze` | `--out-dir DIR --seed S` | Tiny state graphs, $T(N)$ OLS scaling, topology catalog, heatmap stats |
| `adversarial-suite` | `--out PATH --seed S` | Shortcut invariants, RNG deep diagnostics, hazard survivability, fuzz |
| `campaign` | `--out PATH --seeds N` | Parallel multi-seed sweep across patterns & dimensions |
| `e2e-harness` | `--out PATH` | Combined oracle + binary diff + indexed stream + arena smoke suite |
| `merkle-prove` | `--bundle DIR --out PATH` | SHA-256 Merkle tree root & per-file inclusion proofs |
| `compare-bundles` | `--a DIR --b DIR` | Manifest diff, witness digest comparison, Merkle root match |
| `repair-parity` | `--width N --height M [--wrap]` | Computes minimal corner eviction plan restoring bipartite parity |
| `provenance-audit` | `--out PATH --seed S` | Hardware/binary provenance + hash-chained digest log + fuzz harness |
| `docs-sync` | `--bundle DIR` | Renders machine-verified summary markdown directly from bundle JSON |

## HTTP Bridge Endpoints (`crates/hg-cli/src/server.rs`)
- `GET /api/status`, `GET /api/health`, `GET /api/health-slo`, `GET /metrics`
- `GET /api/state?x=..&y=..&w=..&h=..`, `POST /api/step`
- `GET /api/certificate?w=..&h=..&wrap=..&pattern=..`
- `GET /api/topology-lab?w=..&h=..&wrap=..&bx=..&by=..`
- `GET /api/arena-probe?seed=..&ticks=..`
- `GET /api/duel?w=..&h=..&seed=..&ticks=..`, `GET /api/bitplane`, `GET /api/turn-optimize`, `GET /api/biome-census`
- `GET /api/analysis-summary`, `GET /api/evidence`, `GET /api/dense-tail-replay`, `WS /ws`
