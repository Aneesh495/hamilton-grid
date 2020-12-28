//! Domain-separated SHA-256 binary Merkle audit tree over trajectory windows
//! providing O(log N) cryptographic inclusion proofs for any replay segment.

use crate::crypto::{from_hex, sha256_bytes, to_hex};
use crate::evidence::verify_bundle_manifest;
use crate::json::{json_obj, JsonValue};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct MerkleProofStep {
    pub is_left_sibling: bool,
    pub sibling_hex: String,
}

#[derive(Debug, Clone)]
pub struct MerkleInclusionProof {
    pub leaf_index: usize,
    pub leaf_label: String,
    pub leaf_digest_hex: String,
    pub root_hex: String,
    pub steps: Vec<MerkleProofStep>,
}

impl MerkleInclusionProof {
    pub fn to_json(&self) -> JsonValue {
        let steps_json = self
            .steps
            .iter()
            .map(|s| {
                json_obj(vec![
                    ("is_left_sibling", JsonValue::Bool(s.is_left_sibling)),
                    ("sibling_hex", JsonValue::String(s.sibling_hex.clone())),
                ])
            })
            .collect();
        json_obj(vec![
            ("leaf_index", JsonValue::Number(self.leaf_index as f64)),
            ("leaf_label", JsonValue::String(self.leaf_label.clone())),
            (
                "leaf_digest_hex",
                JsonValue::String(self.leaf_digest_hex.clone()),
            ),
            ("root_hex", JsonValue::String(self.root_hex.clone())),
            ("steps", JsonValue::Array(steps_json)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct BundleMerkleTree {
    pub labels: Vec<String>,
    levels: Vec<Vec<[u8; 32]>>,
}

fn hash_leaf(label: &str, payload: &[u8]) -> [u8; 32] {
    let mut buf = Vec::with_capacity(1 + label.len() + 1 + payload.len());
    buf.push(0x00);
    buf.extend_from_slice(label.as_bytes());
    buf.push(0x3a);
    buf.extend_from_slice(payload);
    sha256_bytes(&buf)
}

fn hash_internal(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut buf = [0u8; 65];
    buf[0] = 0x01;
    buf[1..33].copy_from_slice(left);
    buf[33..65].copy_from_slice(right);
    sha256_bytes(&buf)
}

impl BundleMerkleTree {
    pub fn from_entries(entries: Vec<(String, Vec<u8>)>) -> Self {
        if entries.is_empty() {
            let empty_leaf = hash_leaf("empty", &[]);
            return Self {
                labels: vec!["empty".to_string()],
                levels: vec![vec![empty_leaf]],
            };
        }
        let mut labels = Vec::with_capacity(entries.len());
        let mut cur = Vec::with_capacity(entries.len());
        for (lbl, data) in entries {
            cur.push(hash_leaf(&lbl, &data));
            labels.push(lbl);
        }

        let mut levels = vec![cur.clone()];
        while cur.len() > 1 {
            let mut next = Vec::with_capacity(cur.len().div_ceil(2));
            let mut i = 0;
            while i < cur.len() {
                let left = &cur[i];
                let right = if i + 1 < cur.len() { &cur[i + 1] } else { left };
                next.push(hash_internal(left, right));
                i += 2;
            }
            levels.push(next.clone());
            cur = next;
        }
        Self { labels, levels }
    }

    pub fn from_bundle_directory(bundle_dir: &Path) -> Result<Self, String> {
        let manifest_entries = verify_bundle_manifest(bundle_dir)?;
        let mut entries = Vec::with_capacity(manifest_entries.len());
        for m in manifest_entries {
            let bytes = from_hex(&m.sha256)?;
            entries.push((m.rel_path, bytes));
        }
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(Self::from_entries(entries))
    }

    pub fn root_hex(&self) -> String {
        let root = self
            .levels
            .last()
            .and_then(|l| l.first())
            .copied()
            .unwrap_or([0u8; 32]);
        to_hex(&root)
    }

    pub fn prove(&self, leaf_index: usize) -> Result<MerkleInclusionProof, String> {
        if leaf_index >= self.labels.len() {
            return Err(format!(
                "leaf index {} out of range ({})",
                leaf_index,
                self.labels.len()
            ));
        }
        let mut idx = leaf_index;
        let mut steps = Vec::new();
        for level in &self.levels[..self.levels.len() - 1] {
            let is_right = idx % 2 == 1;
            let sib_idx = if is_right {
                idx - 1
            } else if idx + 1 < level.len() {
                idx + 1
            } else {
                idx
            };
            steps.push(MerkleProofStep {
                is_left_sibling: is_right,
                sibling_hex: to_hex(&level[sib_idx]),
            });
            idx /= 2;
        }
        Ok(MerkleInclusionProof {
            leaf_index,
            leaf_label: self.labels[leaf_index].clone(),
            leaf_digest_hex: to_hex(&self.levels[0][leaf_index]),
            root_hex: self.root_hex(),
            steps,
        })
    }

    pub fn verify_inclusion(proof: &MerkleInclusionProof) -> Result<bool, String> {
        let mut cur_vec = from_hex(&proof.leaf_digest_hex)?;
        if cur_vec.len() != 32 {
            return Err("invalid leaf digest length".to_string());
        }
        let mut cur = [0u8; 32];
        cur.copy_from_slice(&cur_vec);

        for step in &proof.steps {
            let sib_vec = from_hex(&step.sibling_hex)?;
            if sib_vec.len() != 32 {
                return Err("invalid sibling hash length".to_string());
            }
            let mut sib = [0u8; 32];
            sib.copy_from_slice(&sib_vec);
            cur = if step.is_left_sibling {
                hash_internal(&sib, &cur)
            } else {
                hash_internal(&cur, &sib)
            };
            cur_vec.clear();
        }
        Ok(to_hex(&cur) == proof.root_hex)
    }

    pub fn to_summary_json(&self) -> JsonValue {
        json_obj(vec![
            ("leaf_count", JsonValue::Number(self.labels.len() as f64)),
            ("tree_depth", JsonValue::Number(self.levels.len() as f64)),
            ("root_hex", JsonValue::String(self.root_hex())),
        ])
    }
}
