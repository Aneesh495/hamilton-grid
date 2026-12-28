//! Real semantic negative controls.
//! Each control copies a valid verified evidence bundle into an isolated temp directory,
//! mutates one decisive claim, food coordinate, replay action, failure rollup, or
//! topology field while keeping JSON valid AND recomputing `manifest.sha256.json`,
//! then invokes the actual `verify_bundle` and asserts rejection with the intended
//! semantic `RejectCode`.

use crate::verifier::{verify_bundle, RejectCode};
use hg_core::Dir;
use hg_replay::{
    json_obj, sha256_hex, write_atomic_bytes, write_bundle_manifest, CheckpointData,
    DeltaTraceSegment, JsonValue, PackedActions,
};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct NegativeControlCase {
    pub id: String,
    pub description: String,
    pub expected_reject_codes: Vec<RejectCode>,
    pub observed_reject_code: Option<RejectCode>,
    pub detail: String,
    pub passed: bool,
}

impl NegativeControlCase {
    pub fn to_json(&self) -> JsonValue {
        let exp: Vec<JsonValue> = self
            .expected_reject_codes
            .iter()
            .map(|c| JsonValue::String(c.as_str().to_string()))
            .collect();
        json_obj(vec![
            ("id", JsonValue::String(self.id.clone())),
            ("description", JsonValue::String(self.description.clone())),
            ("expected_reject_codes", JsonValue::Array(exp)),
            (
                "observed_reject_code",
                match self.observed_reject_code {
                    Some(c) => JsonValue::String(c.as_str().to_string()),
                    None => JsonValue::Null,
                },
            ),
            ("detail", JsonValue::String(self.detail.clone())),
            ("passed", JsonValue::Bool(self.passed)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct NegativeControlsReport {
    pub all_passed: bool,
    pub total_controls: usize,
    pub passed_controls: usize,
    pub cases: Vec<NegativeControlCase>,
}

impl NegativeControlsReport {
    pub fn to_json(&self) -> JsonValue {
        let arr: Vec<JsonValue> = self.cases.iter().map(|c| c.to_json()).collect();
        json_obj(vec![
            ("all_passed", JsonValue::Bool(self.all_passed)),
            ("total_controls", JsonValue::Number(self.total_controls as f64)),
            (
                "passed_controls",
                JsonValue::Number(self.passed_controls as f64),
            ),
            ("cases", JsonValue::Array(arr)),
        ])
    }
}

pub fn run_all_semantic_negative_controls(
    valid_bundle_dir: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlsReport, String> {
    // Ensure source bundle actually passes first!
    let base_rep = verify_bundle(valid_bundle_dir);
    if !base_rep.passed {
        return Err(format!(
            "source bundle {} failed baseline verification before negative controls: {:?}",
            valid_bundle_dir.display(),
            base_rep.failures
        ));
    }

    let mut cases = Vec::new();
    cases.push(run_neg_altered_food_placement(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_replay_splice(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_fake_progress_inflation(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_omitted_failure_rollup(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_topology_spec_mismatch(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_missing_required_artifact(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_corrupted_checkpoint_crc(valid_bundle_dir, scratch_root)?);
    cases.push(run_neg_final_occupancy_shortfall(valid_bundle_dir, scratch_root)?);

    if valid_bundle_dir.join("canonical_raw_campaign.json").is_file() {
        let dir=scratch_root.join("neg_09_canonical_count");
        copy_dir_clean(valid_bundle_dir,&dir)?;
        let path=dir.join("canonical_raw_campaign.json");
        let mut claim=JsonValue::parse(&fs::read_to_string(&path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        claim.as_obj_mut().ok_or("raw report not an object")?.insert(
            "independently_simulated_raw_ticks".into(),JsonValue::String("100000001".into()));
        write_atomic_bytes(&path,claim.to_pretty_string().as_bytes())?;
        write_bundle_manifest(&dir)?;
        let rep=verify_bundle(&dir);
        let _=fs::remove_dir_all(&dir);
        cases.push(evaluate_case("neg_09_canonical_count",
            "Inflate independently simulated raw steps and recompute manifest",
            vec![RejectCode::OracleDifferentialMismatch],rep));
    }
    let passed_controls = cases.iter().filter(|c| c.passed).count();
    let total_controls = cases.len();
    Ok(NegativeControlsReport {
        all_passed: passed_controls == total_controls,
        total_controls,
        passed_controls,
        cases,
    })
}

fn run_neg_altered_food_placement(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_01_altered_food");
    copy_dir_clean(src, &dir)?;

    // Mutate tick-0 window checkpoint food coordinate AND re-sign manifest + window index
    let wi_path = dir.join("window_index.json");
    let mut wi = JsonValue::parse(&fs::read_to_string(&wi_path).unwrap()).unwrap();
    let first_win = wi
        .get("windows")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.first())
        .ok_or("missing first window")?
        .clone();
    let ckpt_rel = first_win
        .get("start_checkpoint_file")
        .and_then(|v| v.as_str())
        .ok_or("missing start_checkpoint_file")?
        .to_string();
    let ckpt_full = dir.join(&ckpt_rel);
    let mut ckpt = CheckpointData::decode_bytes(&fs::read(&ckpt_full).unwrap())?;
    if let Some(ref mut fp) = ckpt.food {
        fp.x = if fp.x == 0 { 1 } else { fp.x - 1 };
    }
    let new_bytes = ckpt.encode_bytes();
    let new_sha = sha256_hex(&new_bytes);
    write_atomic_bytes(&ckpt_full, &new_bytes)?;

    if let Some(arr) = wi.as_obj_mut().and_then(|m| m.get_mut("windows")).and_then(|v| match v {
        JsonValue::Array(a) => Some(a),
        _ => None,
    }) {
        if let Some(obj) = arr[0].as_obj_mut() {
            obj.insert("start_checkpoint_sha256".to_string(), JsonValue::String(new_sha));
        }
    }
    write_atomic_bytes(&wi_path, wi.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_01_altered_food_placement",
        "Alter initial food coordinate in checkpoint and recompute valid hashes/manifest",
        vec![RejectCode::FoodRngMismatch, RejectCode::WindowContinuityMismatch],
        rep,
    ))
}

fn run_neg_replay_splice(src: &Path, scratch_root: &Path) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_02_replay_splice");
    copy_dir_clean(src, &dir)?;

    let wi_path = dir.join("window_index.json");
    let mut wi = JsonValue::parse(&fs::read_to_string(&wi_path).unwrap()).unwrap();
    let first_win = wi
        .get("windows")
        .and_then(|v| v.as_arr())
        .and_then(|a| a.first())
        .ok_or("missing first window")?
        .clone();
    let delta_rel = first_win
        .get("delta_file")
        .and_then(|v| v.as_str())
        .ok_or("missing delta_file")?
        .to_string();
    let delta_full = dir.join(&delta_rel);
    let mut delta = DeltaTraceSegment::decode_bytes(&fs::read(&delta_full).unwrap())?;

    // Splice an action inside the packed action stream while keeping CRC32C and SHA-256 valid
    let mut dirs: Vec<Dir> = delta.actions.iter().collect();
    if let Some(first) = dirs.first_mut() {
        *first = first.turn_cw();
    }
    delta.actions = PackedActions::from_dirs(&dirs);
    let new_bytes = delta.encode_bytes();
    let new_sha = sha256_hex(&new_bytes);
    write_atomic_bytes(&delta_full, &new_bytes)?;

    if let Some(arr) = wi.as_obj_mut().and_then(|m| m.get_mut("windows")).and_then(|v| match v {
        JsonValue::Array(a) => Some(a),
        _ => None,
    }) {
        if let Some(obj) = arr[0].as_obj_mut() {
            obj.insert("delta_sha256".to_string(), JsonValue::String(new_sha));
        }
    }
    write_atomic_bytes(&wi_path, wi.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_02_replay_splice",
        "Mutate an action inside compressed HGDELT01 stream and recompute CRC32C + manifest",
        vec![
            RejectCode::ReplayDigestMismatch,
            RejectCode::ShortcutInvariantViolation,
            RejectCode::OracleDifferentialMismatch,
        ],
        rep,
    ))
}

fn run_neg_fake_progress_inflation(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_03_fake_progress");
    copy_dir_clean(src, &dir)?;

    let wit_path = dir.join("full_fill_witness.json");
    let mut wit = JsonValue::parse(&fs::read_to_string(&wit_path).unwrap()).unwrap();
    if let Some(obj) = wit.as_obj_mut() {
        let cur_raw = obj
            .get("raw_ticks")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        obj.insert("raw_ticks".to_string(), JsonValue::Number((cur_raw + 50_000) as f64));
        let cur_tot = obj
            .get("total_ticks")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        obj.insert(
            "total_ticks".to_string(),
            JsonValue::Number((cur_tot + 50_000) as f64),
        );
    }
    write_atomic_bytes(&wit_path, wit.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_03_fake_progress_inflation",
        "Inflate simulated tick counts in full_fill_witness.json and recompute manifest",
        vec![RejectCode::RollupAccountingMismatch],
        rep,
    ))
}

fn run_neg_omitted_failure_rollup(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_04_omitted_failure");
    copy_dir_clean(src, &dir)?;

    let sum_path = dir.join("bundle_summary.json");
    let mut sum = JsonValue::parse(&fs::read_to_string(&sum_path).unwrap()).unwrap();
    if let Some(obj) = sum.as_obj_mut() {
        if let Some(JsonValue::Array(arr)) = obj.get_mut("workload_results") {
            if let Some(first) = arr.first_mut().and_then(|v| v.as_obj_mut()) {
                first.insert("status".to_string(), JsonValue::String("failed".to_string()));
            }
        }
        // Leave workloads_failed == 0 and all_workloads_passed == true!
        obj.insert("all_workloads_passed".to_string(), JsonValue::Bool(true));
    }
    write_atomic_bytes(&sum_path, sum.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_04_omitted_failure_rollup",
        "Flip a workload record to failed while omitting it from rollup summary and recomputing manifest",
        vec![RejectCode::OmittedFailureInRollup],
        rep,
    ))
}

fn run_neg_topology_spec_mismatch(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_05_topology_mismatch");
    copy_dir_clean(src, &dir)?;

    let sum_path = dir.join("bundle_summary.json");
    let mut sum = JsonValue::parse(&fs::read_to_string(&sum_path).unwrap()).unwrap();
    if let Some(obj) = sum.as_obj_mut() {
        obj.insert("topology".to_string(), JsonValue::String("torus_wrap".to_string()));
    }
    write_atomic_bytes(&sum_path, sum.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_05_topology_spec_mismatch",
        "Change declared topology in bundle_summary.json relative to verified witness and recompute manifest",
        vec![RejectCode::TopologySpecMismatch],
        rep,
    ))
}

fn run_neg_missing_required_artifact(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_06_missing_artifact");
    copy_dir_clean(src, &dir)?;

    fs::remove_file(dir.join("final_checkpoint.hgckpt"))
        .map_err(|e| format!("failed removing final checkpoint: {}", e))?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_06_missing_required_artifact",
        "Delete final_checkpoint.hgckpt and regenerate manifest without it",
        vec![RejectCode::MissingRequiredArtifact],
        rep,
    ))
}

fn run_neg_corrupted_checkpoint_crc(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_07_corrupt_ckpt_crc");
    copy_dir_clean(src, &dir)?;

    let ckpt_path = dir.join("final_checkpoint.hgckpt");
    let mut bytes = fs::read(&ckpt_path).map_err(|e| format!("read ckpt: {}", e))?;
    if bytes.len() > 20 {
        bytes[16] ^= 0x55;
    }
    write_atomic_bytes(&ckpt_path, &bytes)?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_07_corrupted_checkpoint_crc",
        "Bit-flip final_checkpoint.hgckpt payload while recomputing valid SHA-256 manifest",
        vec![RejectCode::CorruptedCheckpoint],
        rep,
    ))
}

fn run_neg_final_occupancy_shortfall(
    src: &Path,
    scratch_root: &Path,
) -> Result<NegativeControlCase, String> {
    let dir = scratch_root.join("neg_08_occupancy_shortfall");
    copy_dir_clean(src, &dir)?;

    let ckpt_path = dir.join("final_checkpoint.hgckpt");
    let mut ckpt = CheckpointData::decode_bytes(&fs::read(&ckpt_path).unwrap())?;
    if ckpt.body_tail_to_head.len() > 2 {
        ckpt.body_tail_to_head.pop();
    }
    let ckpt_bytes = ckpt.encode_bytes();
    write_atomic_bytes(&ckpt_path, &ckpt_bytes)?;

    let wit_path = dir.join("full_fill_witness.json");
    let mut wit = JsonValue::parse(&fs::read_to_string(&wit_path).unwrap()).unwrap();
    if let Some(obj) = wit.as_obj_mut() {
        obj.insert(
            "final_length".to_string(),
            JsonValue::Number(ckpt.body_tail_to_head.len() as f64),
        );
    }
    write_atomic_bytes(&wit_path, wit.to_pretty_string().as_bytes())?;
    write_bundle_manifest(&dir)?;

    let rep = verify_bundle(&dir);
    let _ = fs::remove_dir_all(&dir);
    Ok(evaluate_case(
        "neg_08_final_occupancy_shortfall",
        "Truncate final body by 1 cell across checkpoint and witness while preserving valid CRC and manifest",
        vec![RejectCode::FinalOccupancyMismatch],
        rep,
    ))
}

fn evaluate_case(
    id: &str,
    description: &str,
    expected: Vec<RejectCode>,
    rep: crate::verifier::VerificationReport,
) -> NegativeControlCase {
    let observed = rep.failures.first().map(|f| f.code);
    let detail = if rep.passed {
        "ERROR: verifier accepted mutated negative control!".to_string()
    } else {
        rep.failures
            .iter()
            .map(|f| format!("{}: {}", f.code.as_str(), f.detail))
            .collect::<Vec<_>>()
            .join(" | ")
    };
    let passed = !rep.passed
        && observed
            .map(|o| expected.contains(&o))
            .unwrap_or(false);
    NegativeControlCase {
        id: id.to_string(),
        description: description.to_string(),
        expected_reject_codes: expected,
        observed_reject_code: observed,
        detail,
        passed,
    }
}

fn copy_dir_clean(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        fs::remove_dir_all(dst).map_err(|e| format!("rm {}: {}", dst.display(), e))?;
    }
    copy_rec(src, dst)
}

fn copy_rec(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {}", dst.display(), e))?;
    for entry in fs::read_dir(src).map_err(|e| format!("readdir {}: {}", src.display(), e))? {
        let entry = entry.map_err(|e| format!("entry error: {}", e))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        if sp.is_dir() {
            copy_rec(&sp, &dp)?;
        } else {
            fs::copy(&sp, &dp).map_err(|e| format!("copy {}: {}", sp.display(), e))?;
        }
    }
    Ok(())
}
