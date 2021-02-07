# ADR-0005: Strict Separation of Raw Steps vs Mathematically Batched Ticks

## Status
Accepted

## Context
Running `1000 x 1000` full fills from length 3 to 1,000,000 raw step-by-step requires tens to hundreds of billions of individual tick transitions in the high-occupancy regime. Conversely, counting mathematically skipped steps as "executed raw simulation ticks" would overstate throughput and falsify benchmarks.

## Decision
`DenseSim`, `ContiguousBatchRunner`, `FullFillWitness`, `BenchReport`, and `VerificationReport` maintain strictly separate counters: `raw_ticks` (every single cell-by-cell transition stepped through `DenseSim`) and `batched_ticks` (steps proven mathematically equivalent to pure-cycle straight/turn advancement without food interaction via `apply_proven_pure_cycle_batch` / `ContiguousBatchRunner`), always enforcing `raw_ticks + batched_ticks == total_ticks`.

## Consequences
- Throughput benchmarks report both unbatched raw ticks/sec and mathematically skipped loop traversal separately.
- `1000 x 1000` full-fill witness completes in ~8 seconds wall-clock while recording >100M genuine raw ticks in Phase 1 + Phase 3 and verifying intermediate materialized states and the 999,500 -> 1,000,000 dense tail replay against `OracleSim`.
