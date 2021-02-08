# Operational Runbook

## Prerequisites and Diagnostics
- Verify local environment before running suites:
  ```bash
  make doctor
  ```
- Expected tools: `cargo` / `rustc`, `python3`, `dot` (Graphviz, needed for `make docs`), `tsc` & `node` (needed for browser build and Playwright checks).

## Common Operational Workflows

| Goal | Command | Expected Duration |
| --- | --- | --- |
| Build Rust release binary + TypeScript UI | `make build` | ~15-30s (clean) |
| Run full Rust unit & verification suite | `make test` | ~2-5s |
| Certify cycles + tiny exhaustive state walks | `make cycle-test` | ~0.2s |
| Execute `1000 x 1000` full-fill witness | `make full-fill` | ~8-15s |
| Run throughput & occupancy-bucket benchmark | `make bench` | ~3-6s |
| Run real-time no-growth pilot soak (`120s`) | `make soak` | ~120s |
| Run 24-hour Gate 3 soak on dedicated host | `make soak-24h` | 24h (`86400s`) |
| Build full acceptance bundle (`60s` pilot soak) | `./target/release/hamilton-grid acceptance --out-dir evidence/acceptance_bundle --soak-secs 60` | ~80s |
| Verify bundle independently (Oracle + SHA-256) | `make verify` | ~2-4s |
| Execute 8 re-signed semantic negative controls | `make neg-controls` | ~2-4s |
| Launch interactive WebGL2 showcase + API bridge | `make demo` | Interactive (`http://127.0.0.1:8787`) |
| Render all 12 `.dot` architecture diagrams | `make docs` | ~1-2s |

## Troubleshooting and Recovery
- **Browser UI fails to connect to `/api/evidence` or `/ws`**: Ensure you started `make demo` (`hamilton-grid serve`) rather than opening `web/index.html` over `file://`. Web Workers and ES module imports require HTTP origin serving.
- **24-hour soak interrupted mid-run**: Inspect `evidence/soak_24h/soak_report.json` and `heartbeats` entries using `hg-verify::audit_soak_report_trends` to distinguish OS preemption from engine resets. Restart with fresh timestamped `--out-dir` so monotonic windows never mix across runs.
- **`verify` reports `ReplayDigestMismatch` after checkpoint restore**: Inspect checkpoint differences using `hamilton-grid diff-ckpt --a ckpt1.hgckpt --b ckpt2.hgckpt` to isolate body segment vs `SwapFreePool` ordering vs RNG word divergence.
