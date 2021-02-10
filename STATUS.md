# Hamilton Grid Build Status

- Spec Version: `SimSpecV1`
- Crate Version: `0.9.0`
- Repository: `https://github.com/Aneesh495/hamilton-grid`

| Gate | Scope | Status |
| :--- | :--- | :--- |
| Bootstrap & Workspace | Cargo workspace, TS toolchain, Makefile | Passed |
| Gate 1 (Cycle & Oracle) | Hamiltonian proofs, exhaustive tiny spaces, oracle diff | Passed |
| Gate 2 (1000x1000 Fill & 100M+ Ticks) | Full-fill 1000000/1000000 cells, raw_ticks=61065315, wall=3.32s | Passed |
| Gate 3 (No-Growth Safe Soak) | Observed monotonic 60.0s, 0 deaths | Open (Pilot Verified, 24h Pending) |
| Gate 4 (Shortcuts, Bench & Neg Controls) | Low-mid 35768066 TPS, high-occ 8637476 TPS, 8/8 neg controls | Passed |
| Independent Verifier | Replayed windows & manifest SHA-256 check | Passed |
