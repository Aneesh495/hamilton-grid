# ADR-0008: Differential Oracle Verification and Re-Signed Semantic Negative Controls

## Status
Accepted

## Context
Relying solely on `manifest.sha256.json` verifies file bytes did not change after generation, NOT that the simulation semantics, accounting totals, or claims were truthful when generated.

## Decision
- `hg-core::OracleSim` implements an independent, unoptimized scalar/set specification of grid stepping, boundary wrap, obstacle/self collision, and same-tick tail vacate semantics. `DifferentialAuditor` and `hg-verify::verify_bundle` check `DenseSim` against `OracleSim` directly on replayed windows.
- `hg-verify::neg_controls` applies 8 distinct semantic corruptions (bad `HGDELT01` action, corrupted `end_digest_hex`, wrong tick count, tampered `SwapFreePool` food cell, corrupted body length, wrong `final_digest_hex`, inconsistent `raw+batched` rollup, and tampered summary flags) AND re-signs `manifest.sha256.json` with valid SHA-256 hashes before passing each corrupted bundle to `verify_bundle`. Every control MUST be actively rejected for semantic reasons, not mere hash mismatch.

## Consequences
- Verifier passes only when trajectories replay bit-for-bit identically through independent rules AND all 8 semantic tampering scenarios fail closed.
