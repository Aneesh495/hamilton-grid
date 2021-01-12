//! Operational SLO and health-check evaluator inspecting active `StreamSession`
//! telemetry (resets, deaths, throughput, and memory residency limits).

use crate::tile_session::StreamSession;
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct HealthSloEvaluation {
    pub status: String,
    pub zero_resets_ok: bool,
    pub memory_budget_ok: bool,
    pub active_ticks: u64,
    pub body_len: usize,
    pub alerts: Vec<String>,
}

impl HealthSloEvaluation {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("status", JsonValue::String(self.status.clone())),
            ("zero_resets_ok", JsonValue::Bool(self.zero_resets_ok)),
            ("memory_budget_ok", JsonValue::Bool(self.memory_budget_ok)),
            ("active_ticks", JsonValue::Number(self.active_ticks as f64)),
            ("body_len", JsonValue::Number(self.body_len as f64)),
            (
                "alerts",
                JsonValue::Array(
                    self.alerts
                        .iter()
                        .map(|s| JsonValue::String(s.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

pub fn evaluate_session_slo(
    session: &StreamSession,
    max_resident_bytes: usize,
) -> HealthSloEvaluation {
    let mut alerts = Vec::new();
    let mem_bytes = (session.sim.occ.total_cells() as usize) * 6 + session.sim.body.capacity() * 4;
    let zero_resets_ok = session.sim.resets == 0;
    let memory_budget_ok = mem_bytes <= max_resident_bytes;

    if !zero_resets_ok {
        alerts.push(format!("unexpected resets={}", session.sim.resets));
    }
    if !memory_budget_ok {
        alerts.push(format!(
            "memory {} bytes exceeds budget {} bytes",
            mem_bytes, max_resident_bytes
        ));
    }
    if let Some(term) = session.sim.terminal {
        if term.is_death() {
            alerts.push(format!("terminal death reason: {}", term.as_str()));
        }
    }

    let status = if alerts.is_empty() {
        "healthy".to_string()
    } else {
        "degraded".to_string()
    };

    HealthSloEvaluation {
        status,
        zero_resets_ok,
        memory_budget_ok,
        active_ticks: session.sim.tick,
        body_len: session.sim.body.len(),
        alerts,
    }
}
