//! Checkpoint materialization audit verifying ContiguousBatchRunner
//! intermediate occupancy, food position, and raw/batched tick splits against raw steps.

use hg_core::{DenseSim, InvariantAuditLedger, SimConfig};
use hg_cycle::{
    audit_contiguous_batch_endpoint, ContiguousBatchRunner, CyclePattern, CycleTable,
};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct BatchMilestoneAudit {
    pub target_len: usize,
    pub total_ticks: u64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub turns: u64,
    pub invariant_ok: bool,
    pub next_food_raw_match_ok: bool,
    pub next_food_exact_replay_match: Option<bool>,
}

impl BatchMilestoneAudit {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("target_len", JsonValue::Number(self.target_len as f64)),
            ("total_ticks", JsonValue::Number(self.total_ticks as f64)),
            ("raw_ticks", JsonValue::Number(self.raw_ticks as f64)),
            (
                "batched_ticks",
                JsonValue::Number(self.batched_ticks as f64),
            ),
            ("turns", JsonValue::Number(self.turns as f64)),
            ("invariant_ok", JsonValue::Bool(self.invariant_ok)),
            (
                "next_food_raw_match_ok",
                JsonValue::Bool(self.next_food_raw_match_ok),
            ),
            ("raw_match_scope", JsonValue::String("movement/growth only; exact replay separately reported".into())),
            ("next_food_exact_replay_match", self.next_food_exact_replay_match
                .map(JsonValue::Bool).unwrap_or(JsonValue::Null)),
        ])
    }
}

pub fn audit_batch_materialization_milestones(
    dim: u32,
    seed: u64,
) -> Result<Vec<BatchMilestoneAudit>, String> {
    let cycle = CycleTable::build(dim, dim, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (ib, id) = cycle.aligned_initial_body(3);
    let mut cfg = SimConfig::standard_board(dim, dim, seed);
    let n = (dim as usize) * (dim as usize);
    cfg.max_ticks = Some((n as u64) * (n as u64) * 2);

    let init_sim = DenseSim::with_initial_body(cfg.clone(), &ib, id, false)
        .map_err(|e| format!("{:?}", e))?;
    let mut runner = ContiguousBatchRunner::from_contiguous_sim(&init_sim, &cycle)?;
    let mut ledger = InvariantAuditLedger::new(16);

    let pct_milestones = [10usize, 30, 60, 90, 98];
    let mut out = Vec::new();
    let mut next_idx = 0usize;

    while runner.terminal.is_none() && next_idx < pct_milestones.len() {
        let target_len = ((n * pct_milestones[next_idx]) / 100).max(4).min(n - 1);
        while runner.len < target_len && runner.terminal.is_none() {
            runner.advance_to_next_food(&cycle)?;
        }
        let mat = runner.materialize_dense_sim(cfg.clone(), &cycle, false)?;
        let invariant_ok = ledger.audit_and_record(&mat).is_ok();
        let endpoint = if mat.len_check_playable() && mat.terminal.is_none() {
            Some(audit_contiguous_batch_endpoint(&mat, &cycle))
        } else {
            None
        };
        let next_food_raw_match_ok = endpoint.as_ref().map(|r| r.is_ok()).unwrap_or(true);
        let next_food_exact_replay_match = endpoint.map(|r| r.map(|a| a.exact_replay_match()).unwrap_or(false));
        out.push(BatchMilestoneAudit {
            target_len: mat.body.len(),
            total_ticks: mat.tick,
            raw_ticks: mat.raw_ticks,
            batched_ticks: mat.batched_ticks,
            turns: mat.turns,
            invariant_ok,
            next_food_raw_match_ok,
            next_food_exact_replay_match,
        });
        next_idx += 1;
    }

    Ok(out)
}

trait PlayableCheck {
    fn len_check_playable(&self) -> bool;
}

impl PlayableCheck for DenseSim {
    fn len_check_playable(&self) -> bool {
        self.body.len() < self.occ.playable_cells() as usize
    }
}
