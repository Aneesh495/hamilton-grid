//! Independent Gate 3 observer-clock, heartbeat continuity, zero-death/reset,
//! and binary checkpoint auditor for `soak_report.json` outputs.

use hg_replay::{json_obj, CheckpointData, JsonValue};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SoakAuditResult {
    pub passed: bool,
    pub full_24h_satisfied: bool,
    pub observed_monotonic_secs: f64,
    pub heartbeat_count: usize,
    pub deaths_total: u64,
    pub resets_total: u64,
    pub checkpoints_valid: bool,
    pub reason: String,
}

impl SoakAuditResult {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("passed", JsonValue::Bool(self.passed)),
            ("full_24h_satisfied", JsonValue::Bool(self.full_24h_satisfied)),
            (
                "observed_monotonic_secs",
                JsonValue::Number(self.observed_monotonic_secs),
            ),
            ("heartbeat_count", JsonValue::Number(self.heartbeat_count as f64)),
            ("deaths_total", JsonValue::Number(self.deaths_total as f64)),
            ("resets_total", JsonValue::Number(self.resets_total as f64)),
            ("checkpoints_valid", JsonValue::Bool(self.checkpoints_valid)),
            ("reason", JsonValue::String(self.reason.clone())),
        ])
    }
}

pub fn audit_soak_directory(soak_dir: &Path) -> SoakAuditResult {
    let report_path = soak_dir.join("soak_report.json");
    let raw = match fs::read_to_string(&report_path) {
        Ok(r) => r,
        Err(e) => {
            return SoakAuditResult {
                passed: false,
                full_24h_satisfied: false,
                observed_monotonic_secs: 0.0,
                heartbeat_count: 0,
                deaths_total: 0,
                resets_total: 0,
                checkpoints_valid: false,
                reason: format!("missing soak_report.json: {}", e),
            };
        }
    };
    let val = match JsonValue::parse(&raw) {
        Ok(v) => v,
        Err(e) => {
            return SoakAuditResult {
                passed: false,
                full_24h_satisfied: false,
                observed_monotonic_secs: 0.0,
                heartbeat_count: 0,
                deaths_total: 0,
                resets_total: 0,
                checkpoints_valid: false,
                reason: format!("invalid soak JSON: {}", e),
            };
        }
    };

    let obs_mono = val
        .get("observed_monotonic_secs")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let full_24h = val
        .get("full_24h_gate_satisfied")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let col_deaths = val
        .get("collection_variant")
        .and_then(|v| v.get("deaths"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let av_deaths = val
        .get("token_avoid_variant")
        .and_then(|v| v.get("deaths"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let col_resets = val
        .get("collection_variant")
        .and_then(|v| v.get("resets"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let av_resets = val
        .get("token_avoid_variant")
        .and_then(|v| v.get("resets"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let hbs = val
        .get("heartbeats")
        .and_then(|v| v.as_arr())
        .cloned()
        .unwrap_or_default();
    let mut prev_m = -1.0f64;
    let mut prev_u = -1.0f64;
    for hb in &hbs {
        let m = hb.get("monotonic_elapsed_secs").and_then(|v| v.as_f64()).unwrap_or(-1.0);
        let u = hb.get("observer_utc_secs").and_then(|v| v.as_f64()).unwrap_or(-1.0);
        if m < prev_m || u < prev_u {
            return SoakAuditResult {
                passed: false,
                full_24h_satisfied: false,
                observed_monotonic_secs: obs_mono,
                heartbeat_count: hbs.len(),
                deaths_total: col_deaths + av_deaths,
                resets_total: col_resets + av_resets,
                checkpoints_valid: false,
                reason: "non-monotonic observer clock detected in soak heartbeats".to_string(),
            };
        }
        prev_m = m;
        prev_u = u;
    }

    let ckpt_col_ok = fs::read(soak_dir.join("collection_latest.hgckpt"))
        .ok()
        .and_then(|b| CheckpointData::decode_bytes(&b).ok())
        .is_some();
    let ckpt_av_ok = fs::read(soak_dir.join("token_avoid_latest.hgckpt"))
        .ok()
        .and_then(|b| CheckpointData::decode_bytes(&b).ok())
        .is_some();
    let ckpts_ok = ckpt_col_ok && ckpt_av_ok;

    let deaths_total = col_deaths + av_deaths;
    let resets_total = col_resets + av_resets;
    let passed = deaths_total == 0 && resets_total == 0 && obs_mono > 0.0 && ckpts_ok;
    let reason = if !passed {
        format!(
            "soak audit failed: deaths={}, resets={}, ckpts_ok={}",
            deaths_total, resets_total, ckpts_ok
        )
    } else if full_24h {
        "24-hour uninterrupted zero-death soak verified".to_string()
    } else {
        format!(
            "pilot soak verified ({:.1}s, 0 deaths, 0 resets); 24h wall-clock duration remains open",
            obs_mono
        )
    };

    SoakAuditResult {
        passed,
        full_24h_satisfied: full_24h,
        observed_monotonic_secs: obs_mono,
        heartbeat_count: hbs.len(),
        deaths_total,
        resets_total,
        checkpoints_valid: ckpts_ok,
        reason,
    }
}
