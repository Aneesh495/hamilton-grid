//! Flat binary tick-range audit index (`HGAIDX01`) providing O(log W) binary-search
//! lookup across trajectory audit windows with CRC32C structural integrity.

use crate::crypto::{crc32c, from_hex, to_hex};
use crate::json::{json_obj, JsonValue};

const IDX_MAGIC: [u8; 8] = *b"HGAIDX01";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditWindowIndexEntry {
    pub window_id: u32,
    pub start_tick: u64,
    pub end_tick: u64,
    pub start_digest: [u8; 8],
    pub end_digest: [u8; 8],
    pub oracle_checked: bool,
}

impl AuditWindowIndexEntry {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("window_id", JsonValue::Number(self.window_id as f64)),
            ("start_tick", JsonValue::Number(self.start_tick as f64)),
            ("end_tick", JsonValue::Number(self.end_tick as f64)),
            (
                "start_digest_hex",
                JsonValue::String(to_hex(&self.start_digest)),
            ),
            ("end_digest_hex", JsonValue::String(to_hex(&self.end_digest))),
            ("oracle_checked", JsonValue::Bool(self.oracle_checked)),
        ])
    }

    pub fn from_u64_digests(
        window_id: u32,
        start_tick: u64,
        end_tick: u64,
        start_digest_u64: u64,
        end_digest_u64: u64,
        oracle_checked: bool,
    ) -> Self {
        Self {
            window_id,
            start_tick,
            end_tick,
            start_digest: start_digest_u64.to_be_bytes(),
            end_digest: end_digest_u64.to_be_bytes(),
            oracle_checked,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AuditWindowIndex {
    pub entries: Vec<AuditWindowIndexEntry>,
}

impl AuditWindowIndex {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn append(&mut self, entry: AuditWindowIndexEntry) -> Result<(), String> {
        if let Some(last) = self.entries.last() {
            if entry.start_tick < last.end_tick {
                return Err(format!(
                    "non-monotonic window tick boundary: prev end={} > next start={}",
                    last.end_tick, entry.start_tick
                ));
            }
        }
        self.entries.push(entry);
        Ok(())
    }

    pub fn find_window_for_tick(&self, tick: u64) -> Option<&AuditWindowIndexEntry> {
        if self.entries.is_empty() {
            return None;
        }
        let pos = self.entries.partition_point(|e| e.start_tick <= tick);
        if pos == 0 {
            return None;
        }
        let cand = &self.entries[pos - 1];
        if tick <= cand.end_tick {
            Some(cand)
        } else {
            None
        }
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        // Record size = 4 + 8 + 8 + 8 + 8 + 1 = 37 bytes
        let mut out = Vec::with_capacity(12 + self.entries.len() * 37 + 4);
        out.extend_from_slice(&IDX_MAGIC);
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for e in &self.entries {
            out.extend_from_slice(&e.window_id.to_le_bytes());
            out.extend_from_slice(&e.start_tick.to_le_bytes());
            out.extend_from_slice(&e.end_tick.to_le_bytes());
            out.extend_from_slice(&e.start_digest);
            out.extend_from_slice(&e.end_digest);
            out.push(if e.oracle_checked { 1 } else { 0 });
        }
        let crc = crc32c(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 {
            return Err("HGAIDX01 index too short".to_string());
        }
        if bytes[..8] != IDX_MAGIC {
            return Err("HGAIDX01 invalid magic".to_string());
        }
        let n = bytes.len();
        let expected_crc = u32::from_le_bytes(bytes[n - 4..n].try_into().unwrap());
        let actual_crc = crc32c(&bytes[..n - 4]);
        if expected_crc != actual_crc {
            return Err("HGAIDX01 CRC mismatch".to_string());
        }
        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if 12 + count * 37 + 4 != n {
            return Err("HGAIDX01 record byte length mismatch".to_string());
        }
        let mut entries = Vec::with_capacity(count);
        let mut cur = 12usize;
        for _ in 0..count {
            let window_id = u32::from_le_bytes(bytes[cur..cur + 4].try_into().unwrap());
            let start_tick = u64::from_le_bytes(bytes[cur + 4..cur + 12].try_into().unwrap());
            let end_tick = u64::from_le_bytes(bytes[cur + 12..cur + 20].try_into().unwrap());
            let mut start_digest = [0u8; 8];
            start_digest.copy_from_slice(&bytes[cur + 20..cur + 28]);
            let mut end_digest = [0u8; 8];
            end_digest.copy_from_slice(&bytes[cur + 28..cur + 36]);
            let oracle_checked = bytes[cur + 36] != 0;
            entries.push(AuditWindowIndexEntry {
                window_id,
                start_tick,
                end_tick,
                start_digest,
                end_digest,
                oracle_checked,
            });
            cur += 37;
        }
        Ok(Self { entries })
    }

    pub fn hex_roundtrip_check(hex: &str) -> Result<[u8; 8], String> {
        let raw = from_hex(hex)?;
        if raw.len() != 8 {
            return Err("expected 8-byte digest hex".to_string());
        }
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&raw);
        Ok(arr)
    }
}

impl Default for AuditWindowIndex {
    fn default() -> Self {
        Self::new()
    }
}
