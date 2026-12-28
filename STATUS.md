# Hamilton Grid Build Status

- Spec Version: `SimSpecV1`
- Crate Version: `0.9.0`
- Repository: `https://github.com/Aneesh495/hamilton-grid`
- Evidence baseline: [exact Dec. 28 native and browser run](https://github.com/Aneesh495/hamilton-grid/actions/runs/52310682840) at `89191e2e1dccfb35794d0b1887f11e4eeb692d6f`

| Gate | Scope | Status |
| :--- | :--- | :--- |
| Bootstrap & Workspace | Cargo workspace, TS toolchain, Makefile | Passed |
| Gate 1 (Cycle & Oracle) | Hamiltonian proofs, tiny spaces, oracle differential tests | Passed |
| Gate 2 (1000x1000 Fill & 100M+ Ticks) | 1,000,000 cells with sampled exact replay and separate 100,000,000 independent physical ticks | Passed |
| Gate 3 (No-Growth Safe Soak) | Short pilot observed; actual uninterrupted 24 hours not yet established | Open |
| Gate 4 (Shortcuts, Bench & Neg Controls) | Low-mid 26,081,277 raw TPS; high-occ 31,926,108 raw TPS; 9/9 negative controls | Passed on this native runner |
| Gate 5 (Browser and manual/watch) | Real Chromium and software WebGL input, drawing and million-cell watch profile | Functional tests passed; performance measurements in results |
| Independent Verifier | Manifest, replay windows and independent physical campaign | Passed |

The v2 soak evidence now retains numbered heartbeat checkpoint pairs and an
atomic completion marker. This strengthens the audit, but it cannot replace
the uninterrupted 24-hour observation. See [verified results](docs/results.md).
