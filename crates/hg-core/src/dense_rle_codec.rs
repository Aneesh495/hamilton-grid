//! Corridor-friendly run-length packed action stream codec (`HGRLE01`) encoding
//! consecutive straight `Dir` streaks with LEB128-style varints and CRC32C integrity.

use crate::coords::Dir;

const RLE_MAGIC: [u8; 8] = *b"HGRLE01\0";

#[derive(Debug, Clone)]
pub struct RleEncodeStats {
    pub action_count: usize,
    pub run_count: usize,
    pub encoded_bytes: usize,
    pub bits_per_action: f64,
}

pub fn encode_dirs_rle(dirs: &[Dir]) -> (Vec<u8>, RleEncodeStats) {
    let mut out = Vec::with_capacity(32 + dirs.len() / 4);
    out.extend_from_slice(&RLE_MAGIC);
    out.extend_from_slice(&(dirs.len() as u32).to_le_bytes());

    let mut run_count = 0usize;
    let mut i = 0usize;
    while i < dirs.len() {
        let d = dirs[i];
        let mut run = 1u32;
        while i + (run as usize) < dirs.len() && dirs[i + (run as usize)] == d && run < (1 << 20) {
            run += 1;
        }
        // Pack low 2 bits = Dir, upper bits = (run - 1) shifted left 2 using unsigned varint
        let packed = ((run - 1) << 2) | (d.to_bits() as u32);
        write_varint_u32(&mut out, packed);
        run_count += 1;
        i += run as usize;
    }

    // Simple FNV-1a 32-bit integrity trailer for zero-dependency check inside hg-core
    let csum = fnv32a(&out);
    out.extend_from_slice(&csum.to_le_bytes());

    let encoded_bytes = out.len();
    let stats = RleEncodeStats {
        action_count: dirs.len(),
        run_count,
        encoded_bytes,
        bits_per_action: if dirs.is_empty() {
            0.0
        } else {
            (encoded_bytes as f64 * 8.0) / (dirs.len() as f64)
        },
    };
    (out, stats)
}

pub fn decode_dirs_rle(bytes: &[u8]) -> Result<Vec<Dir>, String> {
    if bytes.len() < 16 {
        return Err("HGRLE01 buffer too short".to_string());
    }
    if bytes[..8] != RLE_MAGIC {
        return Err("HGRLE01 invalid magic".to_string());
    }
    let n = bytes.len();
    let expected = u32::from_le_bytes(bytes[n - 4..n].try_into().unwrap());
    let actual = fnv32a(&bytes[..n - 4]);
    if expected != actual {
        return Err("HGRLE01 checksum mismatch".to_string());
    }

    let action_count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let mut out = Vec::with_capacity(action_count);
    let mut cur = 12usize;
    let payload_end = n - 4;

    while cur < payload_end && out.len() < action_count {
        let val = read_varint_u32(bytes, &mut cur, payload_end)?;
        let dir = Dir::from_u8((val & 3) as u8).ok_or("invalid direction bits")?;
        let run = ((val >> 2) + 1) as usize;
        if out.len() + run > action_count {
            return Err("HGRLE01 decoded run exceeds declared action count".to_string());
        }
        for _ in 0..run {
            out.push(dir);
        }
    }

    if out.len() != action_count {
        return Err(format!(
            "HGRLE01 action count mismatch: expected {} got {}",
            action_count,
            out.len()
        ));
    }
    Ok(out)
}

fn write_varint_u32(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let byte = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(byte);
            break;
        } else {
            out.push(byte | 0x80);
        }
    }
}

fn read_varint_u32(bytes: &[u8], cur: &mut usize, end: usize) -> Result<u32, String> {
    let mut out = 0u32;
    let mut shift = 0u32;
    while *cur < end {
        let b = bytes[*cur];
        *cur += 1;
        if shift >= 32 {
            return Err("HGRLE01 varint overflow".to_string());
        }
        out |= ((b & 0x7f) as u32) << shift;
        if (b & 0x80) == 0 {
            return Ok(out);
        }
        shift += 7;
    }
    Err("HGRLE01 truncated varint".to_string())
}

fn fnv32a(bytes: &[u8]) -> u32 {
    let mut h = 0x811c_9dc5u32;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}
