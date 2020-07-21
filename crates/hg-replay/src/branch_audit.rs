//! Branchable, content-addressed checkpoint windows + losslessly compressed delta
//! traces. Avoids keeping per-tick full state snapshots in RAM while permitting exact
//! deterministic window replay and branching from any saved checkpoint node.

use crate::codec::PackedActions;
use crate::crypto::sha256_hex;
use crate::format::{write_atomic_bytes, CheckpointData, DeltaTraceSegment};
use hg_core::{DenseSim, Dir};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct AuditWindowNode {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub start_tick: u64,
    pub end_tick: u64,
    pub start_checkpoint_file: String,
    pub delta_file: String,
    pub start_checkpoint_sha256: String,
    pub delta_sha256: String,
    pub end_digest_u64: u64,
    pub end_body_len: usize,
    pub end_foods_eaten: u64,
}

#[derive(Debug, Clone)]
pub struct BranchableAuditLog {
    pub run_id: String,
    pub window_size_ticks: u64,
    pub nodes: BTreeMap<String, AuditWindowNode>,
    pub root_id: Option<String>,
    pub head_id: Option<String>,
}

impl BranchableAuditLog {
    pub fn new(run_id: &str, window_size_ticks: u64) -> Self {
        Self {
            run_id: run_id.to_string(),
            window_size_ticks: window_size_ticks.max(1),
            nodes: BTreeMap::new(),
            root_id: None,
            head_id: None,
        }
    }

    pub fn record_window(
        &mut self,
        dir: &Path,
        parent_id: Option<&str>,
        start_ckpt: &CheckpointData,
        actions: &PackedActions,
        end_sim: &DenseSim,
    ) -> Result<String, String> {
        let start_tick = start_ckpt.tick;
        let end_tick = end_sim.tick;
        let ckpt_bytes = start_ckpt.encode_bytes();
        let ckpt_sha = sha256_hex(&ckpt_bytes);

        let delta_seg = DeltaTraceSegment {
            start_tick,
            start_digest: start_ckpt.digest_u64,
            end_digest: end_sim.fast_digest(),
            actions: actions.clone(),
        };
        let delta_bytes = delta_seg.encode_bytes();
        let delta_sha = sha256_hex(&delta_bytes);

        let node_id = format!(
            "w_{:012}_{}",
            start_tick,
            &sha256_hex(format!("{}:{}:{}", ckpt_sha, delta_sha, end_tick).as_bytes())[..12]
        );
        let ckpt_rel = format!("windows/{}.hgckpt", node_id);
        let delta_rel = format!("windows/{}.hgdelt", node_id);

        write_atomic_bytes(&dir.join(&ckpt_rel), &ckpt_bytes)?;
        write_atomic_bytes(&dir.join(&delta_rel), &delta_bytes)?;

        let node = AuditWindowNode {
            node_id: node_id.clone(),
            parent_id: parent_id.map(|s| s.to_string()),
            start_tick,
            end_tick,
            start_checkpoint_file: ckpt_rel,
            delta_file: delta_rel,
            start_checkpoint_sha256: ckpt_sha,
            delta_sha256: delta_sha,
            end_digest_u64: end_sim.fast_digest(),
            end_body_len: end_sim.body.len(),
            end_foods_eaten: end_sim.foods_eaten,
        };
        if self.root_id.is_none() {
            self.root_id = Some(node_id.clone());
        }
        self.head_id = Some(node_id.clone());
        self.nodes.insert(node_id.clone(), node);
        Ok(node_id)
    }

    pub fn branch_from_node(
        &self,
        dir: &Path,
        node_id: &str,
        prefix_ticks: Option<u64>,
        track_heatmap: bool,
    ) -> Result<DenseSim, String> {
        let node = self
            .nodes
            .get(node_id)
            .ok_or_else(|| format!("unknown audit node {}", node_id))?;
        let ckpt_bytes = fs::read(dir.join(&node.start_checkpoint_file))
            .map_err(|e| format!("failed reading {}: {}", node.start_checkpoint_file, e))?;
        if sha256_hex(&ckpt_bytes) != node.start_checkpoint_sha256 {
            return Err(format!("checkpoint sha256 mismatch on node {}", node_id));
        }
        let ckpt = CheckpointData::decode_bytes(&ckpt_bytes)?;
        let delta_bytes = fs::read(dir.join(&node.delta_file))
            .map_err(|e| format!("failed reading {}: {}", node.delta_file, e))?;
        if sha256_hex(&delta_bytes) != node.delta_sha256 {
            return Err(format!("delta sha256 mismatch on node {}", node_id));
        }
        let delta = DeltaTraceSegment::decode_bytes(&delta_bytes)?;
        let mut sim = ckpt.restore_dense(track_heatmap)?;

        let limit = prefix_ticks
            .unwrap_or(delta.actions.tick_count)
            .min(delta.actions.tick_count);
        for i in 0..limit {
            let d: Dir = delta
                .actions
                .get(i)
                .ok_or_else(|| format!("missing action at offset {}", i))?;
            sim.step(d);
        }
        if prefix_ticks.is_none() && sim.fast_digest() != node.end_digest_u64 {
            return Err(format!(
                "branched replay digest mismatch on node {}: got {:#x}, expected {:#x}",
                node_id,
                sim.fast_digest(),
                node.end_digest_u64
            ));
        }
        Ok(sim)
    }
}
