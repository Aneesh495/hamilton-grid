//! Arithmetic & conservation claim validator verifying JSON witness files,
//! benchmark reports, and workload rollups without trusting self-reported flags.

use hg_replay::{json_obj, JsonValue};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ClaimValidationResult {
    pub files_checked: usize,
    pub invariants_checked: usize,
    pub failures: Vec<String>,
    pub passed: bool,
}

impl ClaimValidationResult {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("files_checked", JsonValue::Number(self.files_checked as f64)),
            (
                "invariants_checked",
                JsonValue::Number(self.invariants_checked as f64),
            ),
            (
                "failures",
                JsonValue::Array(
                    self.failures
                        .iter()
                        .map(|s| JsonValue::String(s.clone()))
                        .collect(),
                ),
            ),
            ("passed", JsonValue::Bool(self.passed)),
        ])
    }
}

pub fn validate_bundle_arithmetic_claims(bundle_dir: &Path) -> ClaimValidationResult {
    let mut files_checked = 0usize;
    let mut invariants_checked = 0usize;
    let mut failures = Vec::new();

    // 1. Verify full_fill_witness.json conservation laws if present
    let witness_path = bundle_dir.join("full_fill_witness.json");
    if witness_path.exists() {
        files_checked += 1;
        match read_json(&witness_path) {
            Ok(w) => {
                invariants_checked += 1;
                let raw = w.get("raw_ticks").and_then(|v| v.as_u64());
                let batched = w.get("batched_ticks").and_then(|v| v.as_u64());
                let total = w.get("total_ticks").and_then(|v| v.as_u64());
                if let (Some(r), Some(b), Some(t)) = (raw, batched, total) {
                    if r + b != t {
                        failures.push(format!(
                            "witness accounting mismatch: raw({}) + batched({}) != total({})",
                            r, b, t
                        ));
                    }
                } else {
                    failures.push("full_fill_witness.json missing raw_ticks/batched_ticks/total_ticks".to_string());
                }

                invariants_checked += 1;
                let digest_ok = w
                    .get("final_digest_hex")
                    .and_then(|v| v.as_str())
                    .map(|s| s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit()))
                    .unwrap_or(false);
                if !digest_ok {
                    failures.push("full_fill_witness.json invalid 16-hex final_digest_hex".to_string());
                }
            }
            Err(e) => failures.push(e),
        }
    }

    // 2. Verify bundle_summary.json workload count identity if present
    let sum_path = bundle_dir.join("bundle_summary.json");
    if sum_path.exists() {
        files_checked += 1;
        match read_json(&sum_path) {
            Ok(s) => {
                invariants_checked += 1;
                let att = s.get("workloads_attempted").and_then(|v| v.as_u64()).unwrap_or(0);
                let pass = s.get("workloads_passed").and_then(|v| v.as_u64()).unwrap_or(0);
                let fail = s.get("workloads_failed").and_then(|v| v.as_u64()).unwrap_or(0);
                let tout = s.get("workloads_timed_out").and_then(|v| v.as_u64()).unwrap_or(0);
                if pass + fail + tout != att {
                    failures.push(format!(
                        "bundle_summary workload conservation failed: {} + {} + {} != {}",
                        pass, fail, tout, att
                    ));
                }
                if let Some(arr) = s.get("workload_results").and_then(|v| v.as_arr()) {
                    invariants_checked += 1;
                    if arr.len() as u64 != att {
                        failures.push(format!(
                            "workload_results len {} != workloads_attempted {}",
                            arr.len(),
                            att
                        ));
                    }
                }
            }
            Err(e) => failures.push(e),
        }
    }

    // 3. Verify soak_report.json monotonic zero-death claim if present
    let soak_path = bundle_dir.join("soak_report.json");
    if soak_path.exists() {
        files_checked += 1;
        match read_json(&soak_path) {
            Ok(sr) => {
                invariants_checked += 1;
                let deaths = sr.get("deaths").and_then(|v| v.as_u64()).unwrap_or(0);
                let resets = sr.get("resets").and_then(|v| v.as_u64()).unwrap_or(0);
                if deaths > 0 || resets > 0 {
                    failures.push(format!(
                        "soak_report reported non-zero deaths={} resets={}",
                        deaths, resets
                    ));
                }
            }
            Err(e) => failures.push(e),
        }
    }

    ClaimValidationResult {
        files_checked,
        invariants_checked,
        passed: failures.is_empty() && files_checked > 0,
        failures,
    }
}

fn read_json(path: &Path) -> Result<JsonValue, String> {
    let txt = std::fs::read_to_string(path).map_err(|e| format!("read {}: {}", path.display(), e))?;
    JsonValue::parse(&txt).map_err(|e| format!("parse {}: {:?}", path.display(), e))
}
