//! Differential XOR zero-run checkpoint compressor (`HGDX01`) comparing two consecutive
//! `DenseOccupancy::kinds` snapshots and emitting sparse mutation patches with CRC32C.

use crate::crypto::crc32c;

const DX_MAGIC: [u8; 8] = *b"HGDX01\0\0";

#[derive(Debug, Clone)]
pub struct DiffSnapshotPatch {
    pub cell_count: u32,
    pub changed_cells: usize,
    pub payload_bytes: usize,
    pub bytes: Vec<u8>,
}

/// Encodes only cells where `next_kinds[i] != prev_kinds[i]` as `[cell_u32_le, new_kind_u8]`
/// pairs wrapped in a CRC32C container.
pub fn encode_occupancy_diff(
    prev_kinds: &[u8],
    next_kinds: &[u8],
) -> Result<DiffSnapshotPatch, String> {
    if prev_kinds.len() != next_kinds.len() {
        return Err(format!(
            "occupancy diff length mismatch: {} vs {}",
            prev_kinds.len(),
            next_kinds.len()
        ));
    }
    let cell_count = prev_kinds.len() as u32;
    let mut diffs: Vec<(u32, u8)> = Vec::new();
    for (idx, (&a, &b)) in prev_kinds.iter().zip(next_kinds.iter()).enumerate() {
        if a != b {
            diffs.push((idx as u32, b));
        }
    }

    let mut bytes = Vec::with_capacity(16 + diffs.len() * 5 + 4);
    bytes.extend_from_slice(&DX_MAGIC);
    bytes.extend_from_slice(&cell_count.to_le_bytes());
    bytes.extend_from_slice(&(diffs.len() as u32).to_le_bytes());
    for &(idx, new_v) in &diffs {
        bytes.extend_from_slice(&idx.to_le_bytes());
        bytes.push(new_v);
    }
    let crc = crc32c(&bytes);
    bytes.extend_from_slice(&crc.to_le_bytes());

    let payload_bytes = bytes.len();
    Ok(DiffSnapshotPatch {
        cell_count,
        changed_cells: diffs.len(),
        payload_bytes,
        bytes,
    })
}

pub fn apply_occupancy_diff(base_kinds: &[u8], patch_bytes: &[u8]) -> Result<Vec<u8>, String> {
    if patch_bytes.len() < 20 {
        return Err("HGDX01 patch too short".to_string());
    }
    if patch_bytes[..8] != DX_MAGIC {
        return Err("HGDX01 invalid magic".to_string());
    }
    let n = patch_bytes.len();
    let expected_crc = u32::from_le_bytes(patch_bytes[n - 4..n].try_into().unwrap());
    let actual_crc = crc32c(&patch_bytes[..n - 4]);
    if expected_crc != actual_crc {
        return Err("HGDX01 CRC32C mismatch".to_string());
    }

    let cell_count = u32::from_le_bytes(patch_bytes[8..12].try_into().unwrap()) as usize;
    if cell_count != base_kinds.len() {
        return Err(format!(
            "HGDX01 base size {} != patch size {}",
            base_kinds.len(),
            cell_count
        ));
    }
    let diff_count = u32::from_le_bytes(patch_bytes[12..16].try_into().unwrap()) as usize;
    if 16 + diff_count * 5 + 4 != n {
        return Err("HGDX01 truncated diff records".to_string());
    }

    let mut out = base_kinds.to_vec();
    let mut cur = 16usize;
    for _ in 0..diff_count {
        let idx = u32::from_le_bytes(patch_bytes[cur..cur + 4].try_into().unwrap()) as usize;
        let val = patch_bytes[cur + 4];
        if idx >= cell_count {
            return Err(format!("HGDX01 out-of-range cell {}", idx));
        }
        out[idx] = val;
        cur += 5;
    }
    Ok(out)
}
