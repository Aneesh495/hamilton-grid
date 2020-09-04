//! Counterfactual branch replay and tick-window query helpers over `BranchableAuditLog`.

use crate::branch_audit::BranchableAuditLog;
use hg_core::{DenseSim, Dir, TerminalReason};
use hg_cycle::{choose_certified_shortcut_dir, choose_tail_safe_astar_dir, CycleTable, PolicyKind, ShortcutConfig};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct BranchReplayComparison {
    pub base_node_id: String,
    pub branch_tick: u64,
    pub horizon_ticks: u64,
    pub original_end_len: usize,
    pub counterfactual_end_len: usize,
    pub counterfactual_foods_eaten: u64,
    pub counterfactual_terminal: Option<TerminalReason>,
    pub counterfactual_digest_hex: String,
}

/// Branches from a saved `AuditWindowNode` at offset `prefix_ticks`, switches policy
/// to `alt_policy`, and runs `horizon_ticks` counterfactual steps to compare outcomes!
pub fn run_counterfactual_branch(
    log: &BranchableAuditLog,
    bundle_dir: &Path,
    node_id: &str,
    prefix_ticks: u64,
    horizon_ticks: u64,
    alt_policy: PolicyKind,
    cycle: Option<&CycleTable>,
) -> Result<BranchReplayComparison, String> {
    let node = log
        .nodes
        .get(node_id)
        .ok_or_else(|| format!("unknown node {}", node_id))?;
    let mut sim: DenseSim = log.branch_from_node(bundle_dir, node_id, Some(prefix_ticks), false)?;
    let branch_tick = sim.tick;
    let sc_cfg = ShortcutConfig::default();

    for _ in 0..horizon_ticks {
        if sim.terminal.is_some() {
            break;
        }
        let d: Dir = match (alt_policy, cycle) {
            (PolicyKind::PureCycle, Some(c)) => c.dir_at(sim.body.head().unwrap()),
            (PolicyKind::CertifiedShortcut, Some(c)) => {
                choose_certified_shortcut_dir(&sim, c, &sc_cfg).dir
            }
            _ => choose_tail_safe_astar_dir(&sim),
        };
        sim.step(d);
    }

    Ok(BranchReplayComparison {
        base_node_id: node_id.to_string(),
        branch_tick,
        horizon_ticks,
        original_end_len: node.end_body_len,
        counterfactual_end_len: sim.body.len(),
        counterfactual_foods_eaten: sim.foods_eaten,
        counterfactual_terminal: sim.terminal,
        counterfactual_digest_hex: format!("{:016x}", sim.fast_digest()),
    })
}
