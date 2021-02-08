# Reproducibility Guide

Hamilton Grid produces deterministic results across platforms given identical versions, flags, and seeds. Wall-clock timings and throughput (TPS/FPS) depend on host hardware, recorded dynamically inside `HardwareProfile` during acceptance runs.

## Step-by-Step Clean Checkout Reproduction

1. **Clone and inspect revision**:
   ```bash
   git clone https://github.com/Aneesh495/hamilton-grid.git
   cd hamilton-grid
   ```

2. **Clean build and unit verification**:
   ```bash
   make build
   make test
   ```

3. **Run mathematical, adversarial, and analysis suites**:
   ```bash
   ./target/release/hamilton-grid cycle-test --out evidence/cycle_test_report.json
   ./target/release/hamilton-grid adversarial-suite --out evidence/adversarial_suite.json --seed 20261213
   ./target/release/hamilton-grid e2e-harness --out evidence/e2e_harness.json
   ./target/release/hamilton-grid analyze --out-dir evidence/analysis --seed 20261213
   ./target/release/hamilton-grid provenance-audit --out evidence/provenance_audit.json --seed 20261213
   ```

4. **Generate verified acceptance bundle and test semantic tamper rejection**:
   ```bash
   ./target/release/hamilton-grid acceptance --out-dir evidence/acceptance_bundle --soak-secs 60
   ./target/release/hamilton-grid verify --bundle evidence/acceptance_bundle --out evidence/verification_report.json
   ./target/release/hamilton-grid neg-controls --bundle evidence/acceptance_bundle --out evidence/neg_controls_report.json
   ./target/release/hamilton-grid merkle-prove --bundle evidence/acceptance_bundle --out evidence/merkle_proofs.json
   ```

5. **Run browser Playwright verification**:
   ```bash
   ./target/release/hamilton-grid golden-vectors --out evidence/golden_vectors.json
   ./target/release/hamilton-grid serve --host 127.0.0.1 --port 8787 --web-dir web --evidence-dir evidence &
   SRV_PID=$!
   node web/tests/e2e_verify.mjs
   kill $SRV_PID
   ```

6. **Verify documentation consistency**:
   ```bash
   make docs
   python3 scripts/lint_docs.py
   ```

## Full 24-Hour Soak Reproduction (Dedicated Host)
```bash
./target/release/hamilton-grid soak --duration-secs 86400 --seed 20261213 --out-dir evidence/soak_24h
```
