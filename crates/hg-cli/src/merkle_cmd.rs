//! CLI handlers for SHA-256 Merkle bundle proving and two-bundle regression comparison.

use hg_replay::{
    compare_evidence_bundles, json_obj, write_atomic_bytes, BundleMerkleTree, JsonValue,
};
use std::path::Path;

pub fn run_merkle_prove(bundle: &Path, out_path: &Path) -> Result<(), String> {
    let tree = BundleMerkleTree::from_bundle_directory(bundle)?;
    let mut proofs = Vec::with_capacity(tree.labels.len());
    for i in 0..tree.labels.len() {
        let pr = tree.prove(i)?;
        if !BundleMerkleTree::verify_inclusion(&pr)? {
            return Err(format!("merkle self-check failed at leaf {}", i));
        }
        proofs.push(pr.to_json());
    }
    let report = json_obj(vec![
        ("tree", tree.to_summary_json()),
        ("all_proofs_verified", JsonValue::Bool(true)),
        ("proofs", JsonValue::Array(proofs)),
    ]);
    write_atomic_bytes(out_path, report.to_pretty_string().as_bytes())?;
    println!(
        "merkle-prove verified {} leaves (root={})",
        tree.labels.len(),
        tree.root_hex()
    );
    Ok(())
}

pub fn run_compare_bundles(dir_a: &Path, dir_b: &Path) -> Result<(), String> {
    let rep = compare_evidence_bundles(dir_a, dir_b)?;
    println!("{}", rep.to_json().to_pretty_string());
    Ok(())
}
