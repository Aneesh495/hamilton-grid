# Verified Acceptance Results

All metrics below are generated directly from `evidence/acceptance_bundle/` via `hamilton-grid docs-sync`.

## 1000x1000 Full-Fill Witness

- Final Occupancy: `1000000` / `1,000,000` cells (`victory_full_board`)
- Genuine Raw Simulated Ticks (1000x1000 run): `61065315`
- Mathematically Batched Pure-Cycle Equivalent Ticks: `242561366879`
- Wall Time: `3.32` seconds
- Low-to-Mid Occupancy Raw Throughput: `35768066` ticks/sec
- High Occupancy Raw Throughput: `8637476` ticks/sec

## Gate 3 No-Growth Soak Observation

- Observed Monotonic Wall Duration: `60.01` seconds
- Full 24h Wall-Clock Gate Satisfied: `false`

## Evidence Index

| Requirement | Implementation | Test / Command | Raw Evidence | Observed Outcome | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `G1-CYCLE-ORACLE` | `crates/hg-cycle/src/{builder,checker,graph_solver}.rs` | `cargo test -p hg-cycle && hamilton-grid cycle-test` | `cycle_test_report.json` | passed=true | **passed** |
| `G2-1000x1000-FILL` | `crates/hg-cli/src/full_fill.rs` | `hamilton-grid full-fill --width 1000 --height 1000` | `full_fill_witness.json` | len=1000000/1000000, raw_ticks=61065315, wall=3.32s, raw_tps=18419735 | **passed** |
| `G3-NOGROWTH-SOAK-24H` | `crates/hg-cli/src/soak.rs` | `make soak-24h (pilot: make soak)` | `soak/soak_report.json` | pilot_secs=60, pilot_zero_death=true, full_24h_satisfied=false | **unverified** |
| `G4-SHORTCUT-BENCH-NEG` | `crates/hg-verify/src/{verifier,neg_controls}.rs` | `hamilton-grid verify && hamilton-grid neg-controls` | `bench_report.json` | bench_threshold_passed=true | **passed** |

