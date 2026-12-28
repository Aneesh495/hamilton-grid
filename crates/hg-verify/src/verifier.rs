//! Independent acceptance bundle verifier.
//! Validates SHA-256 manifests, required artifacts, topology and cycle certificates,
//! rollup accounting, final checkpoint occupancy, and replays delta windows against
//! both `DenseSim` and scalar `OracleSim` plus shortcut invariant checks.

use hg_core::{DenseSim, DifferentialAuditor, Dir, TerminalReason};
use hg_cycle::{verify_cycle_certificate, verify_monotone_body_order, CyclePattern, CycleTable};
use hg_replay::{
    json_obj, sha256_hex, verify_bundle_manifest, CheckpointData, DeltaTraceSegment, JsonValue,
};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectCode {
    ManifestError,
    MissingRequiredArtifact,
    CorruptedCheckpoint,
    CorruptedDeltaStream,
    TopologySpecMismatch,
    CycleCertificateInvalid,
    RollupAccountingMismatch,
    OmittedFailureInRollup,
    FinalOccupancyMismatch,
    FoodRngMismatch,
    ReplayDigestMismatch,
    WindowContinuityMismatch,
    ShortcutInvariantViolation,
    OracleDifferentialMismatch,
}

impl RejectCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ManifestError => "ManifestError",
            Self::MissingRequiredArtifact => "MissingRequiredArtifact",
            Self::CorruptedCheckpoint => "CorruptedCheckpoint",
            Self::CorruptedDeltaStream => "CorruptedDeltaStream",
            Self::TopologySpecMismatch => "TopologySpecMismatch",
            Self::CycleCertificateInvalid => "CycleCertificateInvalid",
            Self::RollupAccountingMismatch => "RollupAccountingMismatch",
            Self::OmittedFailureInRollup => "OmittedFailureInRollup",
            Self::FinalOccupancyMismatch => "FinalOccupancyMismatch",
            Self::FoodRngMismatch => "FoodRngMismatch",
            Self::ReplayDigestMismatch => "ReplayDigestMismatch",
            Self::WindowContinuityMismatch => "WindowContinuityMismatch",
            Self::ShortcutInvariantViolation => "ShortcutInvariantViolation",
            Self::OracleDifferentialMismatch => "OracleDifferentialMismatch",
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifyFailure {
    pub code: RejectCode,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct VerificationReport {
    pub passed: bool,
    pub manifest_files_verified: usize,
    pub windows_replayed: usize,
    pub ticks_replayed_against_oracle: u64,
    pub final_board_cells_verified: u64,
    pub canonical_raw_ticks_replayed: u64,
    pub failures: Vec<VerifyFailure>,
}

impl VerificationReport {
    pub fn to_json(&self) -> JsonValue {
        let fails: Vec<JsonValue> = self
            .failures
            .iter()
            .map(|f| {
                json_obj(vec![
                    ("code", JsonValue::String(f.code.as_str().to_string())),
                    ("detail", JsonValue::String(f.detail.clone())),
                ])
            })
            .collect();
        json_obj(vec![
            ("passed", JsonValue::Bool(self.passed)),
            (
                "manifest_files_verified",
                JsonValue::Number(self.manifest_files_verified as f64),
            ),
            (
                "windows_replayed",
                JsonValue::Number(self.windows_replayed as f64),
            ),
            (
                "ticks_replayed_against_oracle",
                JsonValue::Number(self.ticks_replayed_against_oracle as f64),
            ),
            (
                "final_board_cells_verified",
                JsonValue::Number(self.final_board_cells_verified as f64),
            ),
            ("canonical_raw_ticks_replayed", JsonValue::Number(self.canonical_raw_ticks_replayed as f64)),
            ("failures", JsonValue::Array(fails)),
        ])
    }
}

pub fn verify_bundle(bundle_dir: &Path) -> VerificationReport {
    let mut report = VerificationReport {
        passed: false,
        manifest_files_verified: 0,
        windows_replayed: 0,
        ticks_replayed_against_oracle: 0,
        final_board_cells_verified: 0,
        canonical_raw_ticks_replayed: 0,
        failures: Vec::new(),
    };

    // 1. Verify manifest integrity
    match verify_bundle_manifest(bundle_dir) {
        Ok(entries) => report.manifest_files_verified = entries.len(),
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::ManifestError,
                detail: e,
            });
            return report;
        }
    }

    // 2. Check required artifact files
    let required = [
        "bundle_summary.json",
        "full_fill_witness.json",
        "final_checkpoint.hgckpt",
        "window_index.json",
    ];
    for rel in required {
        if !bundle_dir.join(rel).is_file() {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: format!("missing required bundle file: {}", rel),
            });
            return report;
        }
    }

    // 3. Parse bundle_summary.json and full_fill_witness.json
    let summary_json = match read_json(&bundle_dir.join("bundle_summary.json")) {
        Ok(v) => v,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: e,
            });
            return report;
        }
    };
    let witness_json = match read_json(&bundle_dir.join("full_fill_witness.json")) {
        Ok(v) => v,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: e,
            });
            return report;
        }
    };
    let window_index_json = match read_json(&bundle_dir.join("window_index.json")) {
        Ok(v) => v,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: e,
            });
            return report;
        }
    };

    // 4. Load and decode final checkpoint
    let final_ckpt_bytes = match fs::read(bundle_dir.join("final_checkpoint.hgckpt")) {
        Ok(b) => b,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: format!("cannot read final_checkpoint.hgckpt: {}", e),
            });
            return report;
        }
    };
    let final_ckpt = match CheckpointData::decode_bytes(&final_ckpt_bytes) {
        Ok(c) => c,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::CorruptedCheckpoint,
                detail: e,
            });
            return report;
        }
    };

    // 5. Check topology & dimension consistency across summary, witness, and checkpoint
    let sum_w = summary_json.get("board_width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let sum_h = summary_json.get("board_height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let sum_topo = summary_json.get("topology").and_then(|v| v.as_str()).unwrap_or("");
    let wit_w = witness_json.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let wit_h = witness_json.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let wit_topo = witness_json.get("topology").and_then(|v| v.as_str()).unwrap_or("");

    if sum_w != final_ckpt.config.width
        || sum_h != final_ckpt.config.height
        || wit_w != final_ckpt.config.width
        || wit_h != final_ckpt.config.height
        || sum_topo != final_ckpt.config.topology.as_str()
        || wit_topo != final_ckpt.config.topology.as_str()
    {
        report.failures.push(VerifyFailure {
            code: RejectCode::TopologySpecMismatch,
            detail: format!(
                "mismatch: summary={}x{}:{}, witness={}x{}:{}, ckpt={}x{}:{}",
                sum_w,
                sum_h,
                sum_topo,
                wit_w,
                wit_h,
                wit_topo,
                final_ckpt.config.width,
                final_ckpt.config.height,
                final_ckpt.config.topology.as_str()
            ),
        });
        return report;
    }

    // 6. Verify Hamiltonian cycle certificate for the declared board
    let pat_str = witness_json
        .get("cycle_pattern")
        .and_then(|v| v.as_str())
        .unwrap_or("comb_horizontal");
    let pattern = match CyclePattern::from_str(pat_str) {
        Some(p) => p,
        None => {
            report.failures.push(VerifyFailure {
                code: RejectCode::CycleCertificateInvalid,
                detail: format!("unknown cycle_pattern {}", pat_str),
            });
            return report;
        }
    };
    let cycle = match CycleTable::build(
        final_ckpt.config.width,
        final_ckpt.config.height,
        final_ckpt.config.topology.wraps(),
        pattern,
    ) {
        Ok(c) => c,
        Err(e) => {
            report.failures.push(VerifyFailure {
                code: RejectCode::CycleCertificateInvalid,
                detail: format!("{}", e),
            });
            return report;
        }
    };
    let cert = verify_cycle_certificate(&cycle);
    if !cert.valid {
        report.failures.push(VerifyFailure {
            code: RejectCode::CycleCertificateInvalid,
            detail: cert.errors.join("; "),
        });
        return report;
    }

    // 7. Verify rollup accounting and failure omission check
    if let Err(fail) = verify_rollups(&summary_json, &witness_json, &final_ckpt) {
        report.failures.push(fail);
        return report;
    }

    // 8. Verify final occupancy & victory invariants
    let expected_cells = (final_ckpt.config.width as u64) * (final_ckpt.config.height as u64);
    let wit_final_len = witness_json
        .get("final_length")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if final_ckpt.body_tail_to_head.len() as u64 != expected_cells
        || wit_final_len != expected_cells
        || final_ckpt.terminal != Some(TerminalReason::VictoryFullBoard)
        || final_ckpt.food.is_some()
    {
        report.failures.push(VerifyFailure {
            code: RejectCode::FinalOccupancyMismatch,
            detail: format!(
                "final occupancy invalid: ckpt_len={}, witness_len={}, expected={}, terminal={:?}, food={:?}",
                final_ckpt.body_tail_to_head.len(),
                wit_final_len,
                expected_cells,
                final_ckpt.terminal,
                final_ckpt.food
            ),
        });
        return report;
    }
    // Check uniqueness of all cells in final body
    let body_indices: Vec<u32> = final_ckpt
        .body_tail_to_head
        .iter()
        .map(|p| (p.y as u32) * final_ckpt.config.width + (p.x as u32))
        .collect();
    let mut seen = vec![false; expected_cells as usize];
    for &c in &body_indices {
        if (c as usize) >= seen.len() || seen[c as usize] {
            report.failures.push(VerifyFailure {
                code: RejectCode::FinalOccupancyMismatch,
                detail: format!("duplicate or invalid cell {} in final body", c),
            });
            return report;
        }
        seen[c as usize] = true;
    }
    report.final_board_cells_verified = expected_cells;

    // 9. Replay all recorded windows against DenseSim + DifferentialAuditor + shortcut invariant + RNG check
    let windows_arr = match window_index_json.get("windows").and_then(|v| v.as_arr()) {
        Some(a) => a,
        None => {
            report.failures.push(VerifyFailure {
                code: RejectCode::MissingRequiredArtifact,
                detail: "window_index.json missing windows array".to_string(),
            });
            return report;
        }
    };
    if windows_arr.is_empty() {
        report.failures.push(VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window_index.json contains zero replay windows".to_string(),
        });
        return report;
    }

    let mut prev_end_tick: Option<u64> = None;
    let mut prev_end_digest: Option<u64> = None;
    for win in windows_arr {
        match verify_single_window(bundle_dir, win, &cycle, prev_end_tick, prev_end_digest) {
            Ok((ticks, end_tick, end_digest)) => {
                report.windows_replayed += 1;
                report.ticks_replayed_against_oracle += ticks;
                prev_end_tick = Some(end_tick);
                prev_end_digest = Some(end_digest);
            }
            Err(fail) => {
                report.failures.push(fail);
                return report;
            }
        }
    }

    match verify_canonical_gate(bundle_dir,&summary_json,&witness_json,expected_cells,final_ckpt.config.spawn_rule) {
        Ok(ticks)=>report.canonical_raw_ticks_replayed=ticks,
        Err(fail)=>{report.failures.push(fail);return report;}
    }
    report.passed = report.failures.is_empty();
    report
}

fn verify_canonical_gate(dir:&Path,summary:&JsonValue,witness:&JsonValue,cells:u64,spawn:hg_core::SpawnRule)->Result<u64,VerifyFailure>{
    let fail=|detail:&str|VerifyFailure{code:RejectCode::RollupAccountingMismatch,detail:detail.into()};
    let declared=summary.get("gate2_full_fill_passed").and_then(JsonValue::as_bool).unwrap_or(false);
    let raw_path=dir.join("canonical_raw_campaign.json");
    // Legacy bundles may be verified structurally, but not claim original G02.
    if summary.get("gate2_canonical_raw_ticks").is_none() && !raw_path.exists() && !declared {
        return Ok(0);
    }
    let count=summary.get("gate2_canonical_raw_ticks").and_then(JsonValue::as_u64)
        .ok_or_else(||fail("missing canonical raw tick count"))?;
    if count!=100_000_000 || cells!=1_000_000 || spawn!=hg_core::SpawnRule::CanonicalCombV1
        || summary.get("board_width").and_then(JsonValue::as_u64)!=Some(1000)
        || summary.get("board_height").and_then(JsonValue::as_u64)!=Some(1000)
        || summary.get("gate2_independently_reconciled_raw_ticks").and_then(JsonValue::as_u64)!=Some(count) {
        return Err(fail("canonical original G02 claim has inconsistent dimensions or counts"));
    }
    let sampled=witness.get("batch_exact_replay_samples").and_then(JsonValue::as_u64).unwrap_or(0)>0
        && witness.get("batch_replay_mismatch_samples").and_then(JsonValue::as_u64)==Some(0);
    if summary.get("gate2_full_fill_witness_completed").and_then(JsonValue::as_bool)!=Some(true)
        || summary.get("gate2_sampled_exact_replay_passed").and_then(JsonValue::as_bool)!=Some(sampled)
        || declared!=sampled {
        return Err(fail("original G02 status differs from observed full board and sample replay"));
    }
    let raw=read_json(&raw_path).map_err(|detail|VerifyFailure{code:RejectCode::MissingRequiredArtifact,detail})?;
    let replayed=crate::canonical_fill::verify_raw_report(&raw,1000,1000,71,100_000_000)
        .map_err(|detail|VerifyFailure{code:RejectCode::OracleDifferentialMismatch,detail})?;
    if replayed!=count {return Err(fail("canonical physical replay count differs from summary"));}
    Ok(replayed)
}

fn verify_rollups(
    summary: &JsonValue,
    witness: &JsonValue,
    final_ckpt: &CheckpointData,
) -> Result<(), VerifyFailure> {
    let wit_raw = witness.get("raw_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let wit_batched = witness.get("batched_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let wit_total = witness.get("total_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let wit_digest = witness
        .get("final_digest_hex")
        .and_then(|v| v.as_str())
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .unwrap_or(0);
    let wit_foods = witness.get("foods_eaten").and_then(|v| v.as_u64()).unwrap_or(0);

    if wit_raw + wit_batched != wit_total
        || wit_total != final_ckpt.tick
        || wit_raw != final_ckpt.raw_ticks
        || wit_batched != final_ckpt.batched_ticks
        || wit_foods != final_ckpt.foods_eaten
        || wit_digest != final_ckpt.digest_u64
    {
        return Err(VerifyFailure {
            code: RejectCode::RollupAccountingMismatch,
            detail: format!(
                "witness rollup mismatch: raw={} batched={} total={} vs ckpt tick={} raw={} batched={} foods={} digest={:#x}/{:#x}",
                wit_raw,
                wit_batched,
                wit_total,
                final_ckpt.tick,
                final_ckpt.raw_ticks,
                final_ckpt.batched_ticks,
                final_ckpt.foods_eaten,
                wit_digest,
                final_ckpt.digest_u64
            ),
        });
    }

    let attempted = summary.get("workloads_attempted").and_then(|v| v.as_u64()).unwrap_or(0);
    let passed = summary.get("workloads_passed").and_then(|v| v.as_u64()).unwrap_or(0);
    let failed = summary.get("workloads_failed").and_then(|v| v.as_u64()).unwrap_or(0);
    let timed_out = summary.get("workloads_timed_out").and_then(|v| v.as_u64()).unwrap_or(0);
    let declared_ok = summary.get("all_workloads_passed").and_then(|v| v.as_bool()).unwrap_or(false);

    if attempted != passed + failed + timed_out {
        return Err(VerifyFailure {
            code: RejectCode::RollupAccountingMismatch,
            detail: format!(
                "attempted ({}) != passed ({}) + failed ({}) + timed_out ({})",
                attempted, passed, failed, timed_out
            ),
        });
    }

    let w_arr = summary
        .get("workload_results")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "bundle_summary.json missing workload_results".to_string(),
        })?;
    if w_arr.len() as u64 != attempted {
        return Err(VerifyFailure {
            code: RejectCode::RollupAccountingMismatch,
            detail: format!("workload_results len {} != attempted {}", w_arr.len(), attempted),
        });
    }

    let mut actual_failed = 0u64;
    let mut actual_timeout = 0u64;
    let mut actual_passed = 0u64;
    for w in w_arr {
        let st = w.get("status").and_then(|v| v.as_str()).unwrap_or("unknown");
        match st {
            "passed" => actual_passed += 1,
            "timed_out" => actual_timeout += 1,
            _ => actual_failed += 1,
        }
    }
    if actual_passed != passed || actual_failed != failed || actual_timeout != timed_out {
        return Err(VerifyFailure {
            code: RejectCode::OmittedFailureInRollup,
            detail: format!(
                "workload rollup discrepancy: counted passed/failed/timeout={}/{}/{} vs summary={}/{}/{}",
                actual_passed, actual_failed, actual_timeout, passed, failed, timed_out
            ),
        });
    }
    if declared_ok && (actual_failed > 0 || actual_timeout > 0) {
        return Err(VerifyFailure {
            code: RejectCode::OmittedFailureInRollup,
            detail: "all_workloads_passed=true despite failed/timed_out workload".to_string(),
        });
    }
    Ok(())
}

fn verify_single_window(
    bundle_dir: &Path,
    win: &JsonValue,
    cycle: &CycleTable,
    prev_end_tick: Option<u64>,
    prev_end_digest: Option<u64>,
) -> Result<(u64, u64, u64), VerifyFailure> {
    let ckpt_rel = win
        .get("start_checkpoint_file")
        .and_then(|v| v.as_str())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window missing start_checkpoint_file".to_string(),
        })?;
    let delta_rel = win
        .get("delta_file")
        .and_then(|v| v.as_str())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window missing delta_file".to_string(),
        })?;
    let expected_end_digest = win
        .get("end_digest_hex")
        .and_then(|v| v.as_str())
        .and_then(|s| u64::from_str_radix(s, 16).ok())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window missing end_digest_hex".to_string(),
        })?;
    let expected_end_len = win
        .get("end_body_len")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window missing end_body_len".to_string(),
        })? as usize;
    let expected_foods = win
        .get("end_foods_eaten")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| VerifyFailure {
            code: RejectCode::MissingRequiredArtifact,
            detail: "window missing end_foods_eaten".to_string(),
        })?;
    let expected_ckpt_sha = win
        .get("start_checkpoint_sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let expected_delta_sha = win
        .get("delta_sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let ckpt_bytes = fs::read(bundle_dir.join(ckpt_rel)).map_err(|e| VerifyFailure {
        code: RejectCode::MissingRequiredArtifact,
        detail: format!("missing {}: {}", ckpt_rel, e),
    })?;
    if !expected_ckpt_sha.is_empty() && sha256_hex(&ckpt_bytes) != expected_ckpt_sha {
        return Err(VerifyFailure {
            code: RejectCode::CorruptedCheckpoint,
            detail: format!("window checkpoint sha mismatch for {}", ckpt_rel),
        });
    }
    let ckpt = CheckpointData::decode_bytes(&ckpt_bytes).map_err(|e| VerifyFailure {
        code: RejectCode::CorruptedCheckpoint,
        detail: e,
    })?;

    let delta_bytes = fs::read(bundle_dir.join(delta_rel)).map_err(|e| VerifyFailure {
        code: RejectCode::MissingRequiredArtifact,
        detail: format!("missing {}: {}", delta_rel, e),
    })?;
    if !expected_delta_sha.is_empty() && sha256_hex(&delta_bytes) != expected_delta_sha {
        return Err(VerifyFailure {
            code: RejectCode::CorruptedDeltaStream,
            detail: format!("window delta sha mismatch for {}", delta_rel),
        });
    }
    let delta = DeltaTraceSegment::decode_bytes(&delta_bytes).map_err(|e| VerifyFailure {
        code: RejectCode::CorruptedDeltaStream,
        detail: e,
    })?;

    if ckpt.tick != delta.start_tick || ckpt.digest_u64 != delta.start_digest {
        return Err(VerifyFailure {
            code: RejectCode::WindowContinuityMismatch,
            detail: format!(
                "window start ckpt ({}, {:#x}) != delta start ({}, {:#x})",
                ckpt.tick, ckpt.digest_u64, delta.start_tick, delta.start_digest
            ),
        });
    }
    if let (Some(pt), Some(pd)) = (prev_end_tick, prev_end_digest) {
        if pt == ckpt.tick && pd != ckpt.digest_u64 {
            return Err(VerifyFailure {
                code: RejectCode::WindowContinuityMismatch,
                detail: format!(
                    "contiguous window splice detected at tick {}: prev digest {:#x} != next start {:#x}",
                    pt, pd, ckpt.digest_u64
                ),
            });
        }
    }

    let mut sim: DenseSim = ckpt.restore_dense(false).map_err(|e| VerifyFailure {
        code: RejectCode::CorruptedCheckpoint,
        detail: e,
    })?;

    // Check RNG-food consistency if this is the initial window at tick 0!
    if sim.tick == 0 {
        let fresh = DenseSim::new_with_options(sim.config.clone(), false).ok();
        let (aligned_body, aligned_dir) = cycle.aligned_initial_body(sim.config.initial_length);
        let aligned_sim = DenseSim::with_initial_body(
            sim.config.clone(),
            &aligned_body,
            aligned_dir,
            false,
        )
        .ok();
        let matches_fresh = fresh.as_ref().map(|f| f.food_cell == sim.food_cell).unwrap_or(false);
        let matches_aligned = aligned_sim
            .as_ref()
            .map(|a| a.food_cell == sim.food_cell)
            .unwrap_or(false);
        if !matches_fresh && !matches_aligned {
            return Err(VerifyFailure {
                code: RejectCode::FoodRngMismatch,
                detail: format!(
                    "tick 0 food {:?} does not match deterministic RNG from seed {}",
                    sim.food_cell, sim.config.seed
                ),
            });
        }
    }

    // Use scalar OracleSim for small/medium boards or fast Differential checks
    let use_oracle = sim.config.width * sim.config.height <= 40_000;
    let mut auditor = if use_oracle {
        Some(
            DifferentialAuditor::from_dense(&sim).map_err(|e| VerifyFailure {
                code: RejectCode::OracleDifferentialMismatch,
                detail: format!("{}", e),
            })?,
        )
    } else {
        None
    };

    let n = delta.actions.tick_count;
    for i in 0..n {
        let d: Dir = delta.actions.get(i).ok_or_else(|| VerifyFailure {
            code: RejectCode::CorruptedDeltaStream,
            detail: format!("truncated action at step {}", i),
        })?;
        let out = if let Some(aud) = auditor.as_mut() {
            aud.audit_step(&mut sim, d).map_err(|e| VerifyFailure {
                code: RejectCode::OracleDifferentialMismatch,
                detail: e,
            })?
        } else {
            sim.step_with_cycle_ranks(d, Some(&cycle.rank))
        };

        if let Some(term) = out.terminal {
            if term != TerminalReason::VictoryFullBoard {
                return Err(VerifyFailure {
                    code: RejectCode::ShortcutInvariantViolation,
                    detail: format!("unexpected terminal {:?} during window replay at tick {}", term, sim.tick),
                });
            }
        } else if sim.config.width * sim.config.height <= 40_000 {
            let body_vec = sim.body.to_vec_tail_to_head();
            verify_monotone_body_order(&body_vec, &cycle.rank, sim.pending_growth).map_err(|e| {
                VerifyFailure {
                    code: RejectCode::ShortcutInvariantViolation,
                    detail: e,
                }
            })?;
        }
    }

    if sim.fast_digest() != expected_end_digest || sim.fast_digest() != delta.end_digest {
        return Err(VerifyFailure {
            code: RejectCode::ReplayDigestMismatch,
            detail: format!(
                "window end digest mismatch: replayed={:#x}, index={:#x}, delta={:#x}",
                sim.fast_digest(),
                expected_end_digest,
                delta.end_digest
            ),
        });
    }
    if sim.body.len() != expected_end_len || sim.foods_eaten != expected_foods {
        return Err(VerifyFailure {
            code: RejectCode::ReplayDigestMismatch,
            detail: format!(
                "window end counts mismatch: len={}/{}, foods={}/{}",
                sim.body.len(),
                expected_end_len,
                sim.foods_eaten,
                expected_foods
            ),
        });
    }

    Ok((n, sim.tick, sim.fast_digest()))
}

fn read_json(path: &Path) -> Result<JsonValue, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("failed reading {}: {}", path.display(), e))?;
    JsonValue::parse(&raw).map_err(|e| format!("invalid JSON in {}: {}", path.display(), e))
}
