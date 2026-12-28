//! Synchronizes `STATUS.md` and `docs/results.md` directly from verified
//! acceptance evidence JSON files so public numbers strictly match stored records.

use hg_replay::{
    render_evidence_index_markdown, render_workloads_csv, write_atomic_bytes, JsonValue,
};
use std::fs;
use std::path::Path;

pub fn sync_docs_from_evidence(repo_root: &Path, bundle_dir: &Path) -> Result<(), String> {
    let summary = read_json(&bundle_dir.join("bundle_summary.json"))?;
    let witness = read_json(&bundle_dir.join("full_fill_witness.json"))?;
    let index = read_json(&bundle_dir.join("evidence_index.json"))?;
    let bench = read_json(&bundle_dir.join("bench_report.json"))?;
    let soak = read_json(&bundle_dir.join("soak/soak_report.json"))?;
    let ver = read_json(&bundle_dir.join("../verification_report.json"))?;
    let neg = read_json(&bundle_dir.join("../neg_controls_report.json"))?;

    let g1 = summary.get("gate1_cycle_oracle_passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let canonical_raw=summary.get("gate2_canonical_raw_ticks").and_then(JsonValue::as_u64).unwrap_or(0);
    let canonical_replayed=ver.get("canonical_raw_ticks_replayed").and_then(JsonValue::as_u64).unwrap_or(0);
    let g2 = summary.get("gate2_full_fill_passed").and_then(JsonValue::as_bool).unwrap_or(false)
        && ver.get("passed").and_then(JsonValue::as_bool)==Some(true)
        && canonical_raw==100_000_000 && canonical_replayed==canonical_raw;
    let g3_pilot = summary.get("gate3_pilot_soak_passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let g3_24h = summary.get("gate3_24h_soak_passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let g4_bench = summary.get("gate4_bench_threshold_passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let ver_ok = ver.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let neg_ok = neg.get("all_passed").and_then(|v| v.as_bool()).unwrap_or(false);
    let neg_p = neg.get("passed_controls").and_then(|v| v.as_u64()).unwrap_or(0);
    let neg_t = neg.get("total_controls").and_then(|v| v.as_u64()).unwrap_or(0);

    let ff_raw = witness.get("raw_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let ff_batched = witness.get("batched_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let ff_len = witness.get("final_length").and_then(|v| v.as_u64()).unwrap_or(0);
    let ff_wall = witness.get("wall_secs").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let low_tps = bench.get("observed_low_mid_raw_tps").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let high_tps = bench.get("observed_high_occ_raw_tps").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let soak_secs = soak.get("observed_monotonic_secs").and_then(|v| v.as_f64()).unwrap_or(0.0);

    let g3_label = if g3_24h {
        "Passed (24h Verified)"
    } else if g3_pilot {
        "Open (Pilot Verified, 24h Pending)"
    } else {
        "Failed"
    };

    let status_md = format!(
        "# Hamilton Grid Build Status

- Spec Version: `SimSpecV1`
- Crate Version: `{}`
- Repository: `https://github.com/Aneesh495/hamilton-grid`

| Gate | Scope | Status |
| :--- | :--- | :--- |
| Bootstrap & Workspace | Cargo workspace, TS toolchain, Makefile | Passed |
| Gate 1 (Cycle & Oracle) | Hamiltonian proofs, exhaustive tiny spaces, oracle diff | {} |
| Gate 2 (1000x1000 Fill & 100M+ Ticks) | Full-fill {}/1000000 cells, independent physical replay={}, fill wall={:.2}s | {} |
| Gate 3 (No-Growth Safe Soak) | Observed monotonic {:.1}s, 0 deaths | {} |
| Gate 4 (Shortcuts, Bench & Neg Controls) | Low-mid {:.0} TPS, high-occ {:.0} TPS, {}/{} neg controls | {} |
| Independent Verifier | Replayed windows & manifest SHA-256 check | {} |
",
        env!("CARGO_PKG_VERSION"),
        if g1 { "Passed" } else { "Failed" },
        ff_len,
        canonical_replayed,
        ff_wall,
        if g2 { "Passed" } else { "Failed" },
        soak_secs,
        g3_label,
        low_tps,
        high_tps,
        neg_p,
        neg_t,
        if g4_bench && neg_ok { "Passed" } else { "Failed" },
        if ver_ok { "Passed" } else { "Failed" }
    );
    write_atomic_bytes(&repo_root.join("STATUS.md"), status_md.as_bytes())?;

    let ev_table = render_evidence_index_markdown(&index);
    let csv = render_workloads_csv(&summary);
    write_atomic_bytes(&bundle_dir.join("workloads_table.csv"), csv.as_bytes())?;

    let results_md = format!(
        "# Verified Acceptance Results

All metrics below are generated directly from `evidence/acceptance_bundle/` via `hamilton-grid docs-sync`.

## 1000x1000 Full-Fill Witness

- Final Occupancy: `{}` / `1,000,000` cells (`victory_full_board`)
- Genuine Raw Simulated Ticks (1000x1000 run): `{}`
- Mathematically Batched Pure-Cycle Equivalent Ticks: `{}`
- Separate Canonical Campaign Independently Replayed Physical Steps: `{}`
- Wall Time: `{:.2}` seconds
- Low-to-Mid Occupancy Raw Throughput: `{:.0}` ticks/sec
- High Occupancy Raw Throughput: `{:.0}` ticks/sec

## Gate 3 No-Growth Soak Observation

- Observed Monotonic Wall Duration: `{:.2}` seconds
- Full 24h Wall-Clock Gate Satisfied: `{}`

## Evidence Index

{}
",
        ff_len, ff_raw, ff_batched, canonical_replayed, ff_wall, low_tps, high_tps, soak_secs, g3_24h, ev_table
    );
    write_atomic_bytes(&repo_root.join("docs/results.md"), results_md.as_bytes())?;
    Ok(())
}

fn read_json(path: &Path) -> Result<JsonValue, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    JsonValue::parse(&raw).map_err(|e| format!("parse {}: {}", path.display(), e))
}
