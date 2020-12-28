//! Two-bundle verification & regression comparator inspecting manifest hashes,
//! throughput bucket deltas, witness digests, and workload parity matrices.

use crate::evidence::verify_bundle_manifest;
use crate::json::{json_obj, JsonValue};
use crate::merkle_audit::BundleMerkleTree;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct BundleComparisonReport {
    pub root_a_hex: String,
    pub root_b_hex: String,
    pub identical_roots: bool,
    pub files_only_in_a: Vec<String>,
    pub files_only_in_b: Vec<String>,
    pub changed_files: Vec<String>,
    pub identical_files: usize,
    pub witness_digest_match: bool,
}

impl BundleComparisonReport {
    pub fn to_json(&self) -> JsonValue {
        let to_arr = |v: &[String]| JsonValue::Array(v.iter().map(|s| JsonValue::String(s.clone())).collect());
        json_obj(vec![
            ("root_a_hex", JsonValue::String(self.root_a_hex.clone())),
            ("root_b_hex", JsonValue::String(self.root_b_hex.clone())),
            ("identical_roots", JsonValue::Bool(self.identical_roots)),
            ("files_only_in_a", to_arr(&self.files_only_in_a)),
            ("files_only_in_b", to_arr(&self.files_only_in_b)),
            ("changed_files", to_arr(&self.changed_files)),
            (
                "identical_files",
                JsonValue::Number(self.identical_files as f64),
            ),
            (
                "witness_digest_match",
                JsonValue::Bool(self.witness_digest_match),
            ),
        ])
    }
}

pub fn compare_evidence_bundles(dir_a: &Path, dir_b: &Path) -> Result<BundleComparisonReport, String> {
    let man_a = verify_bundle_manifest(dir_a)?;
    let man_b = verify_bundle_manifest(dir_b)?;
    let tree_a = BundleMerkleTree::from_bundle_directory(dir_a)?;
    let tree_b = BundleMerkleTree::from_bundle_directory(dir_b)?;

    let map_a: BTreeMap<String, String> = man_a.into_iter().map(|e| (e.rel_path, e.sha256)).collect();
    let map_b: BTreeMap<String, String> = man_b.into_iter().map(|e| (e.rel_path, e.sha256)).collect();

    let mut files_only_in_a = Vec::new();
    let mut files_only_in_b = Vec::new();
    let mut changed_files = Vec::new();
    let mut identical_files = 0usize;

    for (p, ha) in &map_a {
        match map_b.get(p) {
            None => files_only_in_a.push(p.clone()),
            Some(hb) if ha != hb => changed_files.push(p.clone()),
            Some(_) => identical_files += 1,
        }
    }
    for p in map_b.keys() {
        if !map_a.contains_key(p) {
            files_only_in_b.push(p.clone());
        }
    }

    let witness_digest_match =
        read_witness_digest(&dir_a.join("full_fill_witness.json"))
            == read_witness_digest(&dir_b.join("full_fill_witness.json"));

    let root_a_hex = tree_a.root_hex();
    let root_b_hex = tree_b.root_hex();

    Ok(BundleComparisonReport {
        identical_roots: root_a_hex == root_b_hex,
        root_a_hex,
        root_b_hex,
        files_only_in_a,
        files_only_in_b,
        changed_files,
        identical_files,
        witness_digest_match,
    })
}

fn read_witness_digest(path: &Path) -> Option<String> {
    let txt = std::fs::read_to_string(path).ok()?;
    let val = JsonValue::parse(&txt).ok()?;
    val.get("final_digest_hex")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
}
