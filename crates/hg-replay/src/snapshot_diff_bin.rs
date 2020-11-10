//! Structural and permutation-level binary checkpoint comparator (`HGCKPT01`)
//! diagnosing body divergence, SwapFreePool order shifts, RNG state drift, and scalar mismatches.

use crate::crypto::to_hex;
use crate::format::CheckpointData;
use crate::json::{json_obj, JsonValue};
use hg_core::WorldPos;
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct BinaryCheckpointDiff {
    pub identical: bool,
    pub same_config: bool,
    pub tick_a: u64,
    pub tick_b: u64,
    pub raw_tick_delta: i128,
    pub batched_tick_delta: i128,
    pub digest_a_hex: String,
    pub digest_b_hex: String,
    pub rng_words_match: bool,
    pub food_a: Option<WorldPos>,
    pub food_b: Option<WorldPos>,
    pub body_len_a: usize,
    pub body_len_b: usize,
    pub body_common_prefix: usize,
    pub first_body_mismatch: Option<(usize, Option<WorldPos>, Option<WorldPos>)>,
    pub free_pool_len_a: usize,
    pub free_pool_len_b: usize,
    pub free_pool_same_multiset: bool,
    pub free_pool_first_order_mismatch: Option<(usize, u32, u32)>,
    pub obstacle_symmetric_diff_count: usize,
    pub field_mismatches: Vec<String>,
}

impl BinaryCheckpointDiff {
    pub fn to_json(&self) -> JsonValue {
        let first_body = match self.first_body_mismatch {
            Some((idx, a, b)) => json_obj(vec![
                ("index", JsonValue::Number(idx as f64)),
                (
                    "a",
                    a.map(|p| {
                        JsonValue::Array(vec![
                            JsonValue::Number(p.x as f64),
                            JsonValue::Number(p.y as f64),
                        ])
                    })
                    .unwrap_or(JsonValue::Null),
                ),
                (
                    "b",
                    b.map(|p| {
                        JsonValue::Array(vec![
                            JsonValue::Number(p.x as f64),
                            JsonValue::Number(p.y as f64),
                        ])
                    })
                    .unwrap_or(JsonValue::Null),
                ),
            ]),
            None => JsonValue::Null,
        };

        let first_pool = match self.free_pool_first_order_mismatch {
            Some((idx, a, b)) => json_obj(vec![
                ("index", JsonValue::Number(idx as f64)),
                ("a_cell", JsonValue::Number(a as f64)),
                ("b_cell", JsonValue::Number(b as f64)),
            ]),
            None => JsonValue::Null,
        };

        json_obj(vec![
            ("identical", JsonValue::Bool(self.identical)),
            ("same_config", JsonValue::Bool(self.same_config)),
            ("tick_a", JsonValue::Number(self.tick_a as f64)),
            ("tick_b", JsonValue::Number(self.tick_b as f64)),
            (
                "raw_tick_delta",
                JsonValue::Number(self.raw_tick_delta as f64),
            ),
            (
                "batched_tick_delta",
                JsonValue::Number(self.batched_tick_delta as f64),
            ),
            ("digest_a_hex", JsonValue::String(self.digest_a_hex.clone())),
            ("digest_b_hex", JsonValue::String(self.digest_b_hex.clone())),
            ("rng_words_match", JsonValue::Bool(self.rng_words_match)),
            ("body_len_a", JsonValue::Number(self.body_len_a as f64)),
            ("body_len_b", JsonValue::Number(self.body_len_b as f64)),
            (
                "body_common_prefix",
                JsonValue::Number(self.body_common_prefix as f64),
            ),
            ("first_body_mismatch", first_body),
            (
                "free_pool_len_a",
                JsonValue::Number(self.free_pool_len_a as f64),
            ),
            (
                "free_pool_len_b",
                JsonValue::Number(self.free_pool_len_b as f64),
            ),
            (
                "free_pool_same_multiset",
                JsonValue::Bool(self.free_pool_same_multiset),
            ),
            ("free_pool_first_order_mismatch", first_pool),
            (
                "obstacle_symmetric_diff_count",
                JsonValue::Number(self.obstacle_symmetric_diff_count as f64),
            ),
            (
                "field_mismatches",
                JsonValue::Array(
                    self.field_mismatches
                        .iter()
                        .map(|s| JsonValue::String(s.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

pub fn diff_binary_checkpoints(a: &CheckpointData, b: &CheckpointData) -> BinaryCheckpointDiff {
    let mut field_mismatches = Vec::new();
    let same_config = a.config == b.config;
    if !same_config {
        field_mismatches.push("config".to_string());
    }
    if a.tick != b.tick {
        field_mismatches.push(format!("tick ({} vs {})", a.tick, b.tick));
    }
    if a.current_dir != b.current_dir {
        field_mismatches.push(format!(
            "current_dir ({:?} vs {:?})",
            a.current_dir, b.current_dir
        ));
    }
    if a.pending_growth != b.pending_growth {
        field_mismatches.push(format!(
            "pending_growth ({} vs {})",
            a.pending_growth, b.pending_growth
        ));
    }
    if a.score != b.score {
        field_mismatches.push(format!("score ({} vs {})", a.score, b.score));
    }
    if a.foods_eaten != b.foods_eaten {
        field_mismatches.push(format!(
            "foods_eaten ({} vs {})",
            a.foods_eaten, b.foods_eaten
        ));
    }
    if a.terminal != b.terminal {
        field_mismatches.push(format!("terminal ({:?} vs {:?})", a.terminal, b.terminal));
    }

    let rng_words_match = a.rng_words == b.rng_words;
    if !rng_words_match {
        field_mismatches.push("rng_words".to_string());
    }
    if a.food != b.food {
        field_mismatches.push(format!("food ({:?} vs {:?})", a.food, b.food));
    }

    let body_common_prefix = a
        .body_tail_to_head
        .iter()
        .zip(b.body_tail_to_head.iter())
        .take_while(|(x, y)| x == y)
        .count();

    let first_body_mismatch = if body_common_prefix < a.body_tail_to_head.len()
        || body_common_prefix < b.body_tail_to_head.len()
    {
        field_mismatches.push("body_tail_to_head".to_string());
        Some((
            body_common_prefix,
            a.body_tail_to_head.get(body_common_prefix).copied(),
            b.body_tail_to_head.get(body_common_prefix).copied(),
        ))
    } else {
        None
    };

    let mut set_a = a.free_pool_cells.clone();
    let mut set_b = b.free_pool_cells.clone();
    set_a.sort_unstable();
    set_b.sort_unstable();
    let free_pool_same_multiset = set_a == set_b;

    let mut free_pool_first_order_mismatch = None;
    for (idx, (&ca, &cb)) in a
        .free_pool_cells
        .iter()
        .zip(b.free_pool_cells.iter())
        .enumerate()
    {
        if ca != cb {
            free_pool_first_order_mismatch = Some((idx, ca, cb));
            field_mismatches.push("free_pool_order".to_string());
            break;
        }
    }
    if free_pool_first_order_mismatch.is_none()
        && a.free_pool_cells.len() != b.free_pool_cells.len()
    {
        field_mismatches.push("free_pool_len".to_string());
    }

    let obs_a: BTreeSet<WorldPos> = a.obstacles.iter().copied().collect();
    let obs_b: BTreeSet<WorldPos> = b.obstacles.iter().copied().collect();
    let obstacle_symmetric_diff_count = obs_a.symmetric_difference(&obs_b).count();
    if obstacle_symmetric_diff_count > 0 {
        field_mismatches.push("obstacles".to_string());
    }

    let identical = field_mismatches.is_empty() && a.digest_u64 == b.digest_u64;

    BinaryCheckpointDiff {
        identical,
        same_config,
        tick_a: a.tick,
        tick_b: b.tick,
        raw_tick_delta: (b.raw_ticks as i128) - (a.raw_ticks as i128),
        batched_tick_delta: (b.batched_ticks as i128) - (a.batched_ticks as i128),
        digest_a_hex: to_hex(&a.digest_u64.to_be_bytes()),
        digest_b_hex: to_hex(&b.digest_u64.to_be_bytes()),
        rng_words_match,
        food_a: a.food,
        food_b: b.food,
        body_len_a: a.body_tail_to_head.len(),
        body_len_b: b.body_tail_to_head.len(),
        body_common_prefix,
        first_body_mismatch,
        free_pool_len_a: a.free_pool_cells.len(),
        free_pool_len_b: b.free_pool_cells.len(),
        free_pool_same_multiset,
        free_pool_first_order_mismatch,
        obstacle_symmetric_diff_count,
        field_mismatches,
    }
}

pub fn diff_checkpoint_bytes(bytes_a: &[u8], bytes_b: &[u8]) -> Result<BinaryCheckpointDiff, String> {
    let ckpt_a = CheckpointData::decode_bytes(bytes_a)?;
    let ckpt_b = CheckpointData::decode_bytes(bytes_b)?;
    Ok(diff_binary_checkpoints(&ckpt_a, &ckpt_b))
}
