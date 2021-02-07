# ADR-0010: Dual-Clock No-Growth Soak Observer and Prerelease Open-Gate Policy

## Status
Accepted

## Context
Gate 3 specifies a 24-hour (`86400s`) uninterrupted real-time soak test in zero-growth modes (`EndlessNoGrowth`, `TotalTokenAvoid`) verifying 0 resets, 0 deaths, and stable memory/throughput. A 24-hour continuous wall-clock run exceeds an interactive build session and cannot ethically be accelerated, compressed, or faked via synthetic timestamps.

## Decision
`hg-cli::soak` implements genuine real-time wall-clock and monotonic (`Instant`) dual-clock execution with preallocated zero-growth buffers, periodic heartbeat capture, and non-parametric `Theil-Sen` + `Mann-Kendall` drift verification (`hg-verify::soak_drift_monitor` & `soak_drift_audit_cli`). During automated acceptance in interactive sessions, a genuine `60s` pilot soak (`make soak-24h` exposes the full 86400s recipe for dedicated runners) is executed. `bundle_summary.json`, `docs/results.md`, `STATUS.md`, and the published GitHub Release (`v0.9.0-rc.1` prerelease) mark Gate 3 24h duration explicitly as Open / Pilot-Verified.

## Consequences
- Zero fabricated long-run claims; the release accurately reflects what ran and what remains for a 24-hour runner host.
