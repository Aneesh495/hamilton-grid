# Verified Acceptance Results

The following historical results are taken from the actual
[Dec. 28 exact-main hosted validation](https://github.com/Aneesh495/hamilton-grid/actions/runs/52310682840)
at commit `89191e2e1dccfb35794d0b1887f11e4eeb692d6f`. The
`original-gate2-evidence` artifact contains the acceptance bundle, manifest,
detached verifier and negative-control reports. These are measured values
on that runner, not performance guarantees or a new result for every commit.

## 1000x1000 Full-Fill Witness and Independent Raw Campaign

- Final Occupancy: 1,000,000 / 1,000,000 (`victory_full_board`)
- Physical Raw Simulated Ticks in the full-fill run: 61,066,939
- Mathematically Batched Pure-Cycle Equivalent Ticks: 242,573,803,269
- Full-fill wall time: 5.21 seconds
- Separate canonical seed-71 campaign: 100,000,000 physical steps independently
  reconciled, zero batched steps, 204 food events, six checkpoint round trips
- Detached acceptance verifier: passed, all 9 semantic negative controls passed
- Full actual acceptance command: 48.59 seconds

The separate physical campaign is counted once. It is not the sum of raw,
modeled batched, or unrelated workload counters.

## Native throughput and browser profile

The Linux x86_64 host reported an Intel Xeon 6975P-C with four logical cores;
RAM capacity was unavailable. Engine memory accounting for a million-cell
board was 34,250,008 bytes, not a host RSS measurement.

| Measurement | Observed |
| :--- | :--- |
| Low-mid occupancy raw throughput | 26,081,277 ticks/s |
| High occupancy raw throughput | 31,926,108 ticks/s |
| Modeled batched equivalent throughput | 55,612,141 ticks/s |
| Real million-cell Chromium watch, software WebGL (SwiftShader) | 7 draws in 1.5025 s (4.66 draws/s) |
| Browser render-loop HUD in same watch | 5.8 FPS |
| Acknowledged manual input-to-draw samples | 486.1, 523.2, 335.3 ms |

The browser numbers are from a short software-renderer profile. They are not
GPU timing or claims of smooth 60 FPS. Worker-post to receive includes
dispatch/queue time; measured WebGL CPU API calls exclude GPU completion.

## Gate 3 No-Growth Soak Observation

This acceptance run used a one-second pilot: 251 real steps per variant, zero
deaths, and an explicitly false 24-hour gate. Later source changes retain
durable heartbeat checkpoint pairs and prevent an interrupted observation
from becoming a full-duration claim. No stitched or accelerated run satisfies
the actual uninterrupted 24-hour requirement.

Run a fresh observation using `make soak SOAK_DIR=evidence/pilot-new` or
`make soak-24h SOAK_24H_DIR=evidence/continuous-new`. Recheck relocated
evidence using `hamilton-grid soak-audit --dir DIR`. An internally consistent
report does not independently attest the wall clock; an actual sustained host
and complete observation remain necessary.

## Evidence index

| Requirement | Raw evidence | Status |
| :--- | :--- | :--- |
| G1 cycle and oracle | `cycle_test_report.json` | passed |
| G2 million-cell fill | `full_fill_witness.json` | passed |
| G2 independently replayed physical campaign | `canonical_raw_campaign.json` | passed |
| G3 uninterrupted 24-hour soak | `soak/soak_report.json` | open |
| G4 benchmark and negative controls | `bench_report.json`, `verification_report.json`, `neg_controls_report.json` | passed |
