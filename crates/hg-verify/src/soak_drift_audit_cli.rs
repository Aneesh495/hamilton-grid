//! Independent soak-report heartbeat verifier analyzing time-series trends via
//! Theil-Sen median slope & Mann-Kendall trend Z-score across soak outputs.

use crate::soak_drift_monitor::{analyze_soak_drift, DriftTrendReport, SoakHeartbeatPoint};
use hg_replay::{json_obj, JsonValue};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SoakTrendAudit {
    pub report_found: bool,
    pub duration_secs: f64,
    pub total_ticks: u64,
    pub resets: u64,
    pub deaths: u64,
    pub drift: DriftTrendReport,
    pub passed: bool,
}

impl SoakTrendAudit {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("report_found", JsonValue::Bool(self.report_found)),
            ("duration_secs", JsonValue::Number(self.duration_secs)),
            ("total_ticks", JsonValue::Number(self.total_ticks as f64)),
            ("resets", JsonValue::Number(self.resets as f64)),
            ("deaths", JsonValue::Number(self.deaths as f64)),
            ("drift", self.drift.to_json()),
            ("passed", JsonValue::Bool(self.passed)),
        ])
    }
}

pub fn audit_soak_report_trends(soak_dir: &Path) -> Result<SoakTrendAudit, String> {
    let rep_path = soak_dir.join("soak_report.json");
    if !rep_path.exists() {
        return Ok(SoakTrendAudit {
            report_found: false,
            duration_secs: 0.0,
            total_ticks: 0,
            resets: 0,
            deaths: 0,
            drift: analyze_soak_drift(&[]),
            passed: false,
        });
    }

    let raw = std::fs::read_to_string(&rep_path)
        .map_err(|e| format!("read {}: {}", rep_path.display(), e))?;
    let val = JsonValue::parse(&raw)
        .map_err(|e| format!("parse {}: {:?}", rep_path.display(), e))?;

    let duration_secs = val.get("duration_secs").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let total_ticks = val.get("total_ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let resets = val.get("resets").and_then(|v| v.as_u64()).unwrap_or(0);
    let deaths = val.get("deaths").and_then(|v| v.as_u64()).unwrap_or(0);

    let mut pts = Vec::new();
    if let Some(arr) = val.get("heartbeats").and_then(|v| v.as_arr()) {
        for item in arr {
            let elapsed_secs = item.get("elapsed_secs").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let rss_bytes = item.get("rss_bytes").and_then(|v| v.as_u64()).unwrap_or(0);
            let tps = item.get("tps").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let r = item.get("resets").and_then(|v| v.as_u64()).unwrap_or(0);
            pts.push(SoakHeartbeatPoint {
                elapsed_secs,
                rss_bytes,
                tps,
                resets: r,
            });
        }
    }

    let drift = analyze_soak_drift(&pts);
    let passed = total_ticks > 0
        && resets == 0
        && deaths == 0
        && drift.memory_stable
        && drift.throughput_stable;

    Ok(SoakTrendAudit {
        report_found: true,
        duration_secs,
        total_ticks,
        resets,
        deaths,
        drift,
        passed,
    })
}
