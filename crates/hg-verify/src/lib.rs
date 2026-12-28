//! Independent verification suite, semantic negative controls, and statistical
//! uniformity/throughput auditing for Hamilton Grid evidence bundles.

pub mod canonical_fill;
pub mod cross_check;
pub mod cycle_surgery_audit;
pub mod differential_matrix;
pub mod neg_controls;
pub mod property_audit;
pub mod replay_bundle_audit;
pub mod replay_diff;
pub mod replay_fuzz_harness;
pub mod report_validator;
pub mod soak_audit;
pub mod soak_drift_audit_cli;
pub mod soak_drift_monitor;
pub mod stats;
pub mod verifier;

pub use cross_check::{run_cross_engine_parity_audit, CrossCheckReport};
pub use cycle_surgery_audit::{run_cycle_surgery_audit, CycleSurgeryAuditReport};
pub use differential_matrix::{run_differential_matrix_audit, DifferentialMatrixReport};
pub use neg_controls::{
    run_all_semantic_negative_controls, NegativeControlCase, NegativeControlsReport,
};
pub use property_audit::{run_property_audit, PropertyAuditResult};
pub use replay_bundle_audit::{
    deep_audit_evidence_bundle, run_multi_seed_convergence_audit, BundleDeepAudit,
    DistributionSummary, MultiSeedConvergenceReport,
};
pub use replay_diff::{inspect_checkpoint_file, inspect_delta_file, render_ascii_window};
pub use replay_fuzz_harness::{run_deterministic_fuzz_harness, FuzzHarnessSummary};
pub use report_validator::{validate_bundle_arithmetic_claims, ClaimValidationResult};
pub use soak_audit::{audit_soak_directory, SoakAuditResult};
pub use soak_drift_audit_cli::{audit_soak_report_trends, SoakTrendAudit};
pub use soak_drift_monitor::{analyze_soak_drift, DriftTrendReport, SoakHeartbeatPoint};
pub use stats::{
    run_rng_suite_uniformity, run_swap_pool_uniformity_audit, LatencySummary,
    OccupancyBucketMetrics,
};
pub use verifier::{verify_bundle, RejectCode, VerificationReport, VerifyFailure};

pub const VERIFIER_VERSION: &str = "HGVerifyV1";

#[cfg(test)]
mod tests {
    use super::*;
    use hg_core::{DenseSim, SimConfig, TerminalReason};
    use hg_cycle::{
        choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig,
    };
    use hg_replay::{
        json_obj, write_atomic_bytes, write_bundle_manifest, BranchableAuditLog, CheckpointData,
        JsonValue, PackedActions,
    };

    #[test]
    fn test_verifier_and_all_six_semantic_negative_controls() {
        // Build a complete verified mini-bundle for a 10x10 full fill
        let tmp = std::env::temp_dir().join("hg_verify_bundle_test");
        let _ = std::fs::remove_dir_all(&tmp);
        let bundle_dir = tmp.join("bundle");
        let scratch = tmp.join("scratch");
        std::fs::create_dir_all(&bundle_dir).unwrap();
        std::fs::create_dir_all(&scratch).unwrap();

        let cycle = CycleTable::build(10, 10, false, CyclePattern::CombHorizontal).unwrap();
        let (init_body, init_dir) = cycle.aligned_initial_body(3);
        let cfg = SimConfig::standard_board(10, 10, 2026);
        let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, true).unwrap();
        let sc_cfg = ShortcutConfig::default();

        let mut audit = BranchableAuditLog::new("mini_10x10", 50);
        let mut win_start = CheckpointData::from_dense(&sim);
        let mut actions = PackedActions::new();
        let mut parent: Option<String> = None;

        while sim.terminal.is_none() {
            let dec = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg);
            actions.push(dec.dir);
            sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
            if actions.tick_count >= 50 || sim.terminal.is_some() {
                let nid = audit
                    .record_window(&bundle_dir, parent.as_deref(), &win_start, &actions, &sim)
                    .unwrap();
                parent = Some(nid);
                win_start = CheckpointData::from_dense(&sim);
                actions = PackedActions::new();
            }
        }
        assert_eq!(sim.terminal, Some(TerminalReason::VictoryFullBoard));

        let final_ckpt = CheckpointData::from_dense(&sim);
        write_atomic_bytes(
            &bundle_dir.join("final_checkpoint.hgckpt"),
            &final_ckpt.encode_bytes(),
        )
        .unwrap();

        let win_arr: Vec<JsonValue> = audit
            .nodes
            .values()
            .map(|n| {
                json_obj(vec![
                    ("node_id", JsonValue::String(n.node_id.clone())),
                    ("start_tick", JsonValue::Number(n.start_tick as f64)),
                    ("end_tick", JsonValue::Number(n.end_tick as f64)),
                    (
                        "start_checkpoint_file",
                        JsonValue::String(n.start_checkpoint_file.clone()),
                    ),
                    ("delta_file", JsonValue::String(n.delta_file.clone())),
                    (
                        "start_checkpoint_sha256",
                        JsonValue::String(n.start_checkpoint_sha256.clone()),
                    ),
                    ("delta_sha256", JsonValue::String(n.delta_sha256.clone())),
                    ("end_digest_hex", JsonValue::String(format!("{:016x}", n.end_digest_u64))),
                    ("end_body_len", JsonValue::Number(n.end_body_len as f64)),
                    ("end_foods_eaten", JsonValue::Number(n.end_foods_eaten as f64)),
                ])
            })
            .collect();
        write_atomic_bytes(
            &bundle_dir.join("window_index.json"),
            json_obj(vec![("windows", JsonValue::Array(win_arr))])
                .to_pretty_string()
                .as_bytes(),
        )
        .unwrap();

        let witness = json_obj(vec![
            ("width", JsonValue::Number(10.0)),
            ("height", JsonValue::Number(10.0)),
            ("topology", JsonValue::String("bounded_wall".to_string())),
            ("cycle_pattern", JsonValue::String("comb_horizontal".to_string())),
            ("raw_ticks", JsonValue::Number(sim.raw_ticks as f64)),
            ("batched_ticks", JsonValue::Number(sim.batched_ticks as f64)),
            ("total_ticks", JsonValue::Number(sim.tick as f64)),
            ("foods_eaten", JsonValue::Number(sim.foods_eaten as f64)),
            ("final_length", JsonValue::Number(sim.body.len() as f64)),
            ("final_digest_hex", JsonValue::String(format!("{:016x}", sim.fast_digest()))),
        ]);
        write_atomic_bytes(
            &bundle_dir.join("full_fill_witness.json"),
            witness.to_pretty_string().as_bytes(),
        )
        .unwrap();

        let summary = json_obj(vec![
            ("board_width", JsonValue::Number(10.0)),
            ("board_height", JsonValue::Number(10.0)),
            ("topology", JsonValue::String("bounded_wall".to_string())),
            ("workloads_attempted", JsonValue::Number(1.0)),
            ("workloads_passed", JsonValue::Number(1.0)),
            ("workloads_failed", JsonValue::Number(0.0)),
            ("workloads_timed_out", JsonValue::Number(0.0)),
            ("all_workloads_passed", JsonValue::Bool(true)),
            (
                "workload_results",
                JsonValue::Array(vec![json_obj(vec![
                    ("id", JsonValue::String("mini_10x10".to_string())),
                    ("status", JsonValue::String("passed".to_string())),
                ])]),
            ),
        ]);
        write_atomic_bytes(
            &bundle_dir.join("bundle_summary.json"),
            summary.to_pretty_string().as_bytes(),
        )
        .unwrap();
        write_bundle_manifest(&bundle_dir).unwrap();

        let rep = verify_bundle(&bundle_dir);
        assert!(rep.passed, "baseline bundle failed: {:?}", rep.failures);
        assert_eq!(rep.ticks_replayed_against_oracle, sim.tick);

        let deep = deep_audit_evidence_bundle(&bundle_dir).unwrap();
        assert!(deep.manifest_ok && deep.verifier_ok && deep.reject_codes.is_empty());
        let claims = validate_bundle_arithmetic_claims(&bundle_dir);
        assert!(claims.passed, "claims validation failed: {:?}", claims.failures);

        let conv = run_multi_seed_convergence_audit(12, 12, 2026, 4).unwrap();
        assert_eq!(conv.victories, 4);
        assert!(conv.ticks_summary.mean > 0.0);

        let pts = vec![
            SoakHeartbeatPoint { elapsed_secs: 0.0, rss_bytes: 16_000_000, tps: 500_000.0, resets: 0 },
            SoakHeartbeatPoint { elapsed_secs: 10.0, rss_bytes: 16_004_096, tps: 505_000.0, resets: 0 },
            SoakHeartbeatPoint { elapsed_secs: 20.0, rss_bytes: 16_004_096, tps: 499_000.0, resets: 0 },
        ];
        let drift = analyze_soak_drift(&pts);
        assert!(drift.memory_stable && drift.throughput_stable);

        let soak_missing = audit_soak_report_trends(&scratch).unwrap();
        assert!(!soak_missing.passed);
        assert!(!soak_missing.report_found);

        let neg_rep = run_all_semantic_negative_controls(&bundle_dir, &scratch).unwrap();
        assert!(
            neg_rep.all_passed,
            "negative controls failed: {:?}",
            neg_rep.cases
        );
        assert_eq!(neg_rep.total_controls, 8);
        // A rehashed legacy bundle cannot assert the original million-cell G02.
        let mut forged=summary.clone();
        forged.as_obj_mut().unwrap().insert("gate2_full_fill_passed".into(),JsonValue::Bool(true));
        write_atomic_bytes(&bundle_dir.join("bundle_summary.json"),forged.to_pretty_string().as_bytes()).unwrap();
        write_bundle_manifest(&bundle_dir).unwrap();
        let forged_rep=verify_bundle(&bundle_dir);
        assert!(!forged_rep.passed);
        assert_eq!(forged_rep.failures[0].code,RejectCode::RollupAccountingMismatch);
        let prop = run_property_audit(2026);
        assert!(prop.passed, "property audit failed: {:?}", prop.failure);
        let cc = run_cross_engine_parity_audit(2026);
        assert!(cc.dense_vs_fenwick_ok && cc.dense_vs_oracle_ok && cc.hilbert_shortcut_fill_ok, "{}", cc.detail);
        let surg = run_cycle_surgery_audit(2026);
        assert!(surg.passed, "cycle surgery audit failed: {:?}", surg.failure_detail);
        let diff_mat = run_differential_matrix_audit(2026);
        assert!(diff_mat.all_passed, "diff matrix failed: {:?}", diff_mat.first_error);
        let fuzz = run_deterministic_fuzz_harness(2026);
        assert!(fuzz.passed, "fuzz failed: {:?}", fuzz.first_failure);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
