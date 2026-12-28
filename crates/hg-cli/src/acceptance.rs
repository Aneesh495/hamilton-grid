//! Acceptance orchestrator: executes Gate 1 (cycle-test), Gate 2 (1000x1000 full-fill
//! + workloads + >= 100M ticks), Gate 3 (real-time no-growth pilot soak with honest
//! 24h status), Gate 4 (benchmarks + oracle audit), builds the Evidence Index and
//! SHA-256 manifest so `verify` and `neg-controls` run against genuine outputs.

use crate::bench::run_bench;
use crate::cycle_test::run_cycle_test;
use crate::full_fill::run_full_fill_and_workloads_with_spawn;
use crate::inspect_cmd::run_export_cycle_diagram;
use crate::profile_report::run_profile_charts;
use crate::soak::run_soak;
use hg_core::TerminalReason;
use hg_cycle::CyclePattern;
use hg_replay::{
    json_obj, write_atomic_bytes, write_bundle_manifest, EvidenceItem, GateStatus, HardwareProfile,
    JsonValue,
};
use hg_verify::{run_all_semantic_negative_controls, verify_bundle};
use std::path::Path;
use std::time::Instant;

pub fn run_acceptance(
    out_dir: &Path,
    soak_secs: u64,
) -> Result<(), String> {
    let t0 = Instant::now();
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("cannot create {}: {}", out_dir.display(), e))?;
    let hw = HardwareProfile::detect();
    write_atomic_bytes(
        &out_dir.join("hardware_profile.json"),
        hw.to_json().to_pretty_string().as_bytes(),
    )?;

    // Gate 1: cycle-test
    let cycle_rep = run_cycle_test(&out_dir.join("cycle_test_report.json"))?;
    let gate1_ok = cycle_rep.get("passed").and_then(|v| v.as_bool()).unwrap_or(false);

    // Gate 2: 1000x1000 full-fill witness + workloads + >= 100M ticks
    let (ff, workload_rows, workload_auditor_raw_ticks) = run_full_fill_and_workloads_with_spawn(
        1000,
        1000,
        20261213,
        CyclePattern::CombHorizontal,
        out_dir,
        Some(hg_core::SpawnRule::CanonicalCombV1),
    )?;
    let gate2_full_board_witness = ff.terminal == Some(TerminalReason::VictoryFullBoard)
        && ff.final_length == 1_000_000;
    let gate2_sampled_replay_match = ff.batch_exact_replay_samples > 0
        && ff.batch_replay_mismatch_samples == 0;
    // Separate preregistered seed-71 campaign: count only actual physical
    // steps checked by the independent cycle/integer-state model, never
    // add unrelated workload counts or modeled batch movement.
    let independently_reconciled_raw_ticks=hg_verify::canonical_fill::run_raw_counted(
        1000,1000,71,100_000_000,&out_dir.join("canonical_raw_campaign.json"))?;
    let gate2_ok = qualify_original_gate2(gate2_full_board_witness, gate2_sampled_replay_match,
        independently_reconciled_raw_ticks);

    // Gate 3: real-time no-growth pilot soak (honestly distinguish pilot vs 24h wall-clock)
    let soak_dir = out_dir.join("soak");
    run_soak(soak_secs, 20261213, &soak_dir)?;
    let soak_audit = hg_verify::audit_soak_directory(&soak_dir);
    write_atomic_bytes(
        &soak_dir.join("soak_audit.json"),
        soak_audit.to_json().to_pretty_string().as_bytes(),
    )?;
    let soak_pilot_ok = soak_audit.passed;
    let soak_24h_ok = soak_pilot_ok && soak_audit.full_24h_satisfied;

    // Gate 4 (bench): throughput + occupancy buckets + batched equivalence
    let bench_rep = run_bench(&out_dir.join("bench_report.json"), 20261213)?;
    let _ = run_profile_charts(&bench_rep, &out_dir.join("charts"), 20261213)?;
    let _ = run_export_cycle_diagram(
        16,
        16,
        false,
        CyclePattern::BlockQuadItai,
        &out_dir.join("charts/sample_16x16_itai.svg"),
        &out_dir.join("charts/sample_16x16_itai.dot"),
    );
    let bench_ok = bench_rep
        .get("low_mid_threshold_passed")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    // Rollup workload counts honestly
    let attempted = workload_rows.len() as u64;
    let mut passed_cnt = 0u64;
    let mut failed_cnt = 0u64;
    let mut timeout_cnt = 0u64;
    for w in &workload_rows {
        match w.get("status").and_then(|v| v.as_str()).unwrap_or("failed") {
            "passed" => passed_cnt += 1,
            "timed_out" => timeout_cnt += 1,
            _ => failed_cnt += 1,
        }
    }

    let bundle_summary = json_obj(vec![
        ("spec_version", JsonValue::String(hg_core::SIM_SPEC_TAG.to_string())),
        ("board_width", JsonValue::Number(ff.width as f64)),
        ("board_height", JsonValue::Number(ff.height as f64)),
        ("topology", JsonValue::String("bounded_wall".to_string())),
        ("workloads_attempted", JsonValue::Number(attempted as f64)),
        ("workloads_passed", JsonValue::Number(passed_cnt as f64)),
        ("workloads_failed", JsonValue::Number(failed_cnt as f64)),
        ("workloads_timed_out", JsonValue::Number(timeout_cnt as f64)),
        ("all_workloads_passed", JsonValue::Bool(failed_cnt == 0 && timeout_cnt == 0)),
        ("workload_results", JsonValue::Array(workload_rows)),
        ("gate1_cycle_oracle_passed", JsonValue::Bool(gate1_ok)),
        ("gate2_full_fill_witness_completed", JsonValue::Bool(gate2_full_board_witness)),
        ("gate2_sampled_exact_replay_passed", JsonValue::Bool(gate2_sampled_replay_match)),
        ("gate2_independently_reconciled_raw_ticks", JsonValue::Number(independently_reconciled_raw_ticks as f64)),
        ("gate2_canonical_raw_ticks", JsonValue::Number(independently_reconciled_raw_ticks as f64)),
        ("gate2_workload_auditor_raw_ticks", JsonValue::Number(workload_auditor_raw_ticks as f64)),
        ("gate2_full_fill_passed", JsonValue::Bool(gate2_ok)),
        ("gate3_pilot_soak_passed", JsonValue::Bool(soak_pilot_ok)),
        ("gate3_24h_soak_passed", JsonValue::Bool(soak_24h_ok)),
        ("gate4_bench_threshold_passed", JsonValue::Bool(bench_ok)),
        ("acceptance_wall_secs", JsonValue::Number(t0.elapsed().as_secs_f64())),
    ]);
    write_atomic_bytes(
        &out_dir.join("bundle_summary.json"),
        bundle_summary.to_pretty_string().as_bytes(),
    )?;

    // Build Evidence Index linking every requirement to implementation, tests, raw evidence, and status
    let evidence_items = vec![
        EvidenceItem {
            requirement_id: "G1-CYCLE-ORACLE".to_string(),
            description: "Cycle construction, exhaustive tiny state walks, parity/blocked solver, RNG uniformity, scalar oracle differential audit".to_string(),
            implementation_ref: "crates/hg-cycle/src/{builder,checker,graph_solver}.rs".to_string(),
            test_ref: "cargo test -p hg-cycle && hamilton-grid cycle-test".to_string(),
            raw_evidence_path: "cycle_test_report.json".to_string(),
            observed_outcome: format!("passed={}", gate1_ok),
            status: if gate1_ok { GateStatus::Passed } else { GateStatus::Failed },
            proof_classification: "exact_proof_and_exhaustive_audit".to_string(),
        },
        EvidenceItem {
            requirement_id: "G2-1000x1000-FILL".to_string(),
            description: "1000x1000 full-fill witness (1,000,000 occupied cells), small/medium fills, representative and adversarial workloads".to_string(),
            implementation_ref: "crates/hg-cli/src/full_fill.rs".to_string(),
            test_ref: "hamilton-grid full-fill --width 1000 --height 1000".to_string(),
            raw_evidence_path: "full_fill_witness.json".to_string(),
            observed_outcome: format!(
                "len={}/1000000, raw_ticks={}, wall={:.2}s, raw_tps={:.0}, exact_replay_samples={}, replay_mismatches={}, independent_raw_ticks={}",
                ff.final_length, ff.raw_ticks, ff.wall_secs, ff.raw_tps, ff.batch_exact_replay_samples,
                ff.batch_replay_mismatch_samples, workload_auditor_raw_ticks
            ),
            status: if gate2_ok { GateStatus::Passed } else if gate2_full_board_witness { GateStatus::Unverified } else { GateStatus::Failed },
            proof_classification: if gate2_ok { "measured_witness_with_required_reconciliation".to_string() } else { "full_board_witness_original_reconciliation_gate_unverified".to_string() },
        },
        EvidenceItem {
            requirement_id: "G2-CANONICAL-RAW".to_string(),
            description: "Preregistered seed-71 native physical campaign, independent state reconciliation and detached rerun".to_string(),
            implementation_ref: "crates/hg-verify/src/canonical_fill.rs".to_string(),
            test_ref: "cargo test -p hg-verify --release && hamilton-grid acceptance".to_string(),
            raw_evidence_path: "canonical_raw_campaign.json".to_string(),
            observed_outcome: format!("actual_independent_raw_ticks={}", independently_reconciled_raw_ticks),
            status: if independently_reconciled_raw_ticks >= 100_000_000 { GateStatus::Passed } else { GateStatus::Unverified },
            proof_classification: "independent_physical_replay_no_batches".to_string(),
        },
        EvidenceItem {
            requirement_id: "G3-NOGROWTH-SOAK-24H".to_string(),
            description: "24-hour uninterrupted real-time no-growth safe mode (collection + zero-contact token-avoidance) with exact observer clocks".to_string(),
            implementation_ref: "crates/hg-cli/src/soak.rs".to_string(),
            test_ref: "make soak-24h (pilot: make soak)".to_string(),
            raw_evidence_path: "soak/soak_report.json".to_string(),
            observed_outcome: format!(
                "pilot_secs={}, pilot_zero_death={}, full_24h_satisfied={}",
                soak_secs, soak_pilot_ok, soak_24h_ok
            ),
            status: if soak_24h_ok { GateStatus::Passed } else { GateStatus::Unverified },
            proof_classification: if soak_24h_ok {
                "measured_24h_wall_clock".to_string()
            } else {
                "pilot_measured_24h_wall_clock_open".to_string()
            },
        },
        EvidenceItem {
            requirement_id: "G4-SHORTCUT-BENCH-NEG".to_string(),
            description: "Shortcut invariant proof, occupancy-bucket throughput >= 1M TPS low-mid, 6 semantic negative controls".to_string(),
            implementation_ref: "crates/hg-verify/src/{verifier,neg_controls}.rs".to_string(),
            test_ref: "hamilton-grid verify && hamilton-grid neg-controls".to_string(),
            raw_evidence_path: "bench_report.json".to_string(),
            observed_outcome: format!("bench_threshold_passed={}", bench_ok),
            status: if bench_ok { GateStatus::Passed } else { GateStatus::Failed },
            proof_classification: "measured_benchmark_and_negative_controls".to_string(),
        },
    ];

    let idx_json = json_obj(vec![(
        "items",
        JsonValue::Array(evidence_items.iter().map(|i| i.to_json()).collect()),
    )]);
    write_atomic_bytes(
        &out_dir.join("evidence_index.json"),
        idx_json.to_pretty_string().as_bytes(),
    )?;

    // Write manifest BEFORE running verify_bundle & neg_controls
    write_bundle_manifest(out_dir)?;

    let ver_rep = verify_bundle(out_dir);
    write_atomic_bytes(
        &out_dir.join("../verification_report.json"),
        ver_rep.to_json().to_pretty_string().as_bytes(),
    )?;
    if !ver_rep.passed {
        return Err(format!("acceptance verification failed: {:?}", ver_rep.failures));
    }

    let scratch = out_dir.join("../neg_scratch");
    let neg_rep = run_all_semantic_negative_controls(out_dir, &scratch)?;
    let _ = std::fs::remove_dir_all(&scratch);
    write_atomic_bytes(
        &out_dir.join("../neg_controls_report.json"),
        neg_rep.to_json().to_pretty_string().as_bytes(),
    )?;
    if !neg_rep.all_passed {
        return Err("one or more semantic negative controls failed".to_string());
    }

    println!(
        "acceptance complete in {:.2}s: verifier_passed={}, neg_controls={}/{}, gate3_24h_open={}",
        t0.elapsed().as_secs_f64(),
        ver_rep.passed,
        neg_rep.passed_controls,
        neg_rep.total_controls,
        !soak_24h_ok
    );
    Ok(())
}


fn qualify_original_gate2(full_board: bool, sampled_replay: bool, independently_reconciled_ticks: u64) -> bool {
    full_board && sampled_replay && independently_reconciled_ticks >= 100_000_000
}

#[cfg(test)]
mod gate2_evidence_tests {
    use super::*;

    #[test]
    fn full_board_or_raw_throughput_alone_cannot_close_original_gate() {
        assert!(!qualify_original_gate2(true, false, 105_000_000));
        assert!(!qualify_original_gate2(true, true, 99_999_999));
        assert!(!qualify_original_gate2(false, true, 105_000_000));
        assert!(qualify_original_gate2(true, true, 100_000_000));
    }
}
