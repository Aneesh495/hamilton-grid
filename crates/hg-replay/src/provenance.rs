//! Deterministic build, host hardware, CPU/arch, and workspace provenance capture
//! attached to evidence bundles for cross-machine reproduction auditing.

use crate::crypto::sha256_hex;
use crate::evidence::HardwareProfile;
use crate::json::{json_obj, JsonValue};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct ProvenanceRecord {
    pub crate_version: String,
    pub spec_version: u32,
    pub os: String,
    pub arch: String,
    pub cpu_threads: usize,
    pub host_label: String,
    pub unix_timestamp_secs: u64,
    pub binary_sha256: Option<String>,
    pub rust_profile: String,
}

impl ProvenanceRecord {
    pub fn capture(exe_path: Option<&Path>) -> Self {
        let hw = HardwareProfile::detect(Path::new("."));
        let unix_timestamp_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let binary_sha256 = exe_path
            .and_then(|p| std::fs::read(p).ok())
            .map(|bytes| sha256_hex(&bytes));
        let host_label = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| "local-host".to_string());

        Self {
            crate_version: env!("CARGO_PKG_VERSION").to_string(),
            spec_version: hg_core::SIM_SPEC_VERSION,
            os: hw.os,
            arch: hw.arch,
            cpu_threads: hw.logical_cores as usize,
            host_label,
            unix_timestamp_secs,
            binary_sha256,
            rust_profile: if cfg!(debug_assertions) {
                "debug".to_string()
            } else {
                "release".to_string()
            },
        }
    }

    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("crate_version", JsonValue::String(self.crate_version.clone())),
            ("spec_version", JsonValue::Number(self.spec_version as f64)),
            ("os", JsonValue::String(self.os.clone())),
            ("arch", JsonValue::String(self.arch.clone())),
            ("cpu_threads", JsonValue::Number(self.cpu_threads as f64)),
            ("host_label", JsonValue::String(self.host_label.clone())),
            (
                "unix_timestamp_secs",
                JsonValue::Number(self.unix_timestamp_secs as f64),
            ),
            (
                "binary_sha256",
                self.binary_sha256
                    .as_ref()
                    .map(|s| JsonValue::String(s.clone()))
                    .unwrap_or(JsonValue::Null),
            ),
            ("rust_profile", JsonValue::String(self.rust_profile.clone())),
        ])
    }
}
