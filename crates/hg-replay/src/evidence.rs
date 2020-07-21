//! Machine-readable evidence bundle schema, hardware provenance collector,
//! evidence index, and SHA-256 manifest builder/verifier.

use crate::crypto::sha256_hex;
use crate::format::write_atomic_bytes;
use crate::json::{json_obj, JsonValue};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateStatus {
    Passed,
    Failed,
    Blocked,
    Unverified,
}

impl GateStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::Unverified => "unverified",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "passed" => Some(Self::Passed),
            "failed" => Some(Self::Failed),
            "blocked" => Some(Self::Blocked),
            "unverified" => Some(Self::Unverified),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HardwareProfile {
    pub os: String,
    pub arch: String,
    pub cpu_brand: String,
    pub logical_cores: u32,
    pub total_ram_bytes: u64,
    pub rustc_version: String,
    pub git_commit_sha: String,
}

impl HardwareProfile {
    pub fn detect(repo_root: &Path) -> Self {
        let os = std::env::consts::OS.to_string();
        let arch = std::env::consts::ARCH.to_string();
        let cpu_brand = run_cmd_trim("sysctl", &["-n", "machdep.cpu.brand_string"])
            .or_else(|| read_proc_cpu_model())
            .unwrap_or_else(|| format!("{}-{}", os, arch));
        let logical_cores = std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(1);
        let total_ram_bytes = run_cmd_trim("sysctl", &["-n", "hw.memsize"])
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let rustc_version = run_cmd_trim("rustc", &["--version"])
            .unwrap_or_else(|| "unknown".to_string());
        let git_commit_sha = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(repo_root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_else(|| "uncommitted".to_string());

        Self {
            os,
            arch,
            cpu_brand,
            logical_cores,
            total_ram_bytes,
            rustc_version,
            git_commit_sha,
        }
    }

    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("os", JsonValue::String(self.os.clone())),
            ("arch", JsonValue::String(self.arch.clone())),
            ("cpu_brand", JsonValue::String(self.cpu_brand.clone())),
            ("logical_cores", JsonValue::Number(self.logical_cores as f64)),
            ("total_ram_bytes", JsonValue::Number(self.total_ram_bytes as f64)),
            ("rustc_version", JsonValue::String(self.rustc_version.clone())),
            ("git_commit_sha", JsonValue::String(self.git_commit_sha.clone())),
        ])
    }
}

fn run_cmd_trim(bin: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(bin).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn read_proc_cpu_model() -> Option<String> {
    let txt = fs::read_to_string("/proc/cpuinfo").ok()?;
    for line in txt.lines() {
        if line.starts_with("model name") {
            if let Some((_, rhs)) = line.split_once(':') {
                return Some(rhs.trim().to_string());
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct EvidenceItem {
    pub requirement_id: String,
    pub description: String,
    pub implementation_ref: String,
    pub test_ref: String,
    pub raw_evidence_path: String,
    pub observed_outcome: String,
    pub status: GateStatus,
    pub proof_classification: String,
}

impl EvidenceItem {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("requirement_id", JsonValue::String(self.requirement_id.clone())),
            ("description", JsonValue::String(self.description.clone())),
            ("implementation_ref", JsonValue::String(self.implementation_ref.clone())),
            ("test_ref", JsonValue::String(self.test_ref.clone())),
            ("raw_evidence_path", JsonValue::String(self.raw_evidence_path.clone())),
            ("observed_outcome", JsonValue::String(self.observed_outcome.clone())),
            ("status", JsonValue::String(self.status.as_str().to_string())),
            ("proof_classification", JsonValue::String(self.proof_classification.clone())),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct ManifestEntry {
    pub rel_path: String,
    pub sha256: String,
    pub bytes: u64,
}

/// Scans all files in `bundle_dir` (excluding `manifest.sha256.json` itself) in
/// deterministic sorted order and writes `manifest.sha256.json` atomically.
pub fn write_bundle_manifest(bundle_dir: &Path) -> Result<Vec<ManifestEntry>, String> {
    let mut entries = Vec::new();
    collect_files_sorted(bundle_dir, bundle_dir, &mut entries)?;
    entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let json_entries: Vec<JsonValue> = entries
        .iter()
        .map(|e| {
            json_obj(vec![
                ("path", JsonValue::String(e.rel_path.clone())),
                ("sha256", JsonValue::String(e.sha256.clone())),
                ("bytes", JsonValue::Number(e.bytes as f64)),
            ])
        })
        .collect();

    let manifest = json_obj(vec![
        ("manifest_version", JsonValue::Number(1.0)),
        ("file_count", JsonValue::Number(entries.len() as f64)),
        ("files", JsonValue::Array(json_entries)),
    ]);
    write_atomic_bytes(
        &bundle_dir.join("manifest.sha256.json"),
        manifest.to_pretty_string().as_bytes(),
    )?;
    Ok(entries)
}

pub fn verify_bundle_manifest(bundle_dir: &Path) -> Result<Vec<ManifestEntry>, String> {
    let manifest_path = bundle_dir.join("manifest.sha256.json");
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("missing manifest {}: {}", manifest_path.display(), e))?;
    let val = JsonValue::parse(&raw)
        .map_err(|e| format!("invalid manifest JSON: {}", e))?;
    let files = val
        .get("files")
        .and_then(|v| v.as_arr())
        .ok_or("manifest missing files array")?;

    let mut verified = Vec::with_capacity(files.len());
    let mut seen_paths = BTreeMap::new();
    for entry in files {
        let path_str = entry
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or("manifest entry missing path")?;
        let expected_sha = entry
            .get("sha256")
            .and_then(|v| v.as_str())
            .ok_or("manifest entry missing sha256")?;
        let expected_bytes = entry
            .get("bytes")
            .and_then(|v| v.as_u64())
            .ok_or("manifest entry missing bytes")?;

        if path_str.contains("..") || Path::new(path_str).is_absolute() {
            return Err(format!("unsafe relative path in manifest: {}", path_str));
        }
        let full = bundle_dir.join(path_str);
        let data = fs::read(&full)
            .map_err(|e| format!("manifest file missing {}: {}", path_str, e))?;
        let actual_bytes = data.len() as u64;
        if actual_bytes != expected_bytes {
            return Err(format!(
                "manifest byte count mismatch for {}: {} != {}",
                path_str, actual_bytes, expected_bytes
            ));
        }
        let actual_sha = sha256_hex(&data);
        if actual_sha != expected_sha {
            return Err(format!(
                "manifest sha256 mismatch for {}: {} != {}",
                path_str, actual_sha, expected_sha
            ));
        }
        seen_paths.insert(path_str.to_string(), true);
        verified.push(ManifestEntry {
            rel_path: path_str.to_string(),
            sha256: actual_sha,
            bytes: actual_bytes,
        });
    }
    Ok(verified)
}

fn collect_files_sorted(
    root: &Path,
    cur: &Path,
    out: &mut Vec<ManifestEntry>,
) -> Result<(), String> {
    let rd = fs::read_dir(cur).map_err(|e| format!("read_dir {}: {}", cur.display(), e))?;
    let mut paths = Vec::new();
    for item in rd {
        let entry = item.map_err(|e| format!("dir entry error: {}", e))?;
        paths.push(entry.path());
    }
    paths.sort();
    for p in paths {
        if p.is_dir() {
            collect_files_sorted(root, &p, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map_err(|e| format!("strip_prefix error: {}", e))?
                .to_string_lossy()
                .replace('\\', "/");
            if rel == "manifest.sha256.json" || rel.ends_with(".tmp") {
                continue;
            }
            let bytes = fs::read(&p).map_err(|e| format!("read {}: {}", p.display(), e))?;
            out.push(ManifestEntry {
                rel_path: rel,
                sha256: sha256_hex(&bytes),
                bytes: bytes.len() as u64,
            });
        }
    }
    Ok(())
}
