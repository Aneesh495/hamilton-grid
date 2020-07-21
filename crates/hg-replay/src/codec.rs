//! Compact 2-bit action encoding and pure-Rust lossless LZ/RLE block compression
//! (`HGLZ01`) for storing millions of simulation ticks within tiny RAM/disk budgets.

use hg_core::Dir;

const LZ_MAGIC: [u8; 6] = *b"HGLZ01";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedActions {
    pub tick_count: u64,
    pub bytes: Vec<u8>,
}

impl PackedActions {
    pub fn new() -> Self {
        Self {
            tick_count: 0,
            bytes: Vec::new(),
        }
    }

    pub fn push(&mut self, dir: Dir) {
        let shift = ((self.tick_count & 3) * 2) as u8;
        if shift == 0 {
            self.bytes.push(dir.to_bits());
        } else {
            let last = self.bytes.last_mut().unwrap();
            *last |= dir.to_bits() << shift;
        }
        self.tick_count += 1;
    }

    pub fn get(&self, idx: u64) -> Option<Dir> {
        if idx >= self.tick_count {
            return None;
        }
        let byte_idx = (idx >> 2) as usize;
        let shift = ((idx & 3) * 2) as u8;
        let bits = (self.bytes.get(byte_idx).copied()? >> shift) & 3;
        Dir::from_u8(bits)
    }

    pub fn iter(&self) -> PackedActionsIter<'_> {
        PackedActionsIter {
            packed: self,
            idx: 0,
        }
    }

    pub fn from_dirs(dirs: &[Dir]) -> Self {
        let mut p = Self {
            tick_count: 0,
            bytes: Vec::with_capacity((dirs.len() + 3) / 4),
        };
        for &d in dirs {
            p.push(d);
        }
        p
    }
}

impl Default for PackedActions {
    fn default() -> Self {
        Self::new()
    }
}

pub struct PackedActionsIter<'a> {
    packed: &'a PackedActions,
    idx: u64,
}

impl<'a> Iterator for PackedActionsIter<'a> {
    type Item = Dir;
    fn next(&mut self) -> Option<Self::Item> {
        let d = self.packed.get(self.idx)?;
        self.idx += 1;
        Some(d)
    }
}

/// Pure-Rust lossless block compressor combining RLE + bounded-window LZ77 matching.
/// Token stream after `[HGLZ01][u64 raw_len]`:
/// - `0x00..=0x7f` (len = tag + 1, 1..=128): literal run of `len` raw bytes
/// - `0x80..=0xbf` (len = (tag & 0x3f) + 3, 3..=66): RLE repeat of next 1 byte
/// - `0xc0..=0xff` (len = (tag & 0x3f) + 4, 4..=67): LZ back-reference, followed by `u16 LE distance` (1..=65535)
pub fn compress_lossless(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + input.len() / 2);
    out.extend_from_slice(&LZ_MAGIC);
    out.extend_from_slice(&(input.len() as u64).to_le_bytes());
    if input.is_empty() {
        return out;
    }

    // 4-byte hash table for fast bounded LZ matching
    let mut head = vec![usize::MAX; 16_384];
    let mut i = 0usize;
    let mut lit_start = 0usize;

    let flush_literals = |out: &mut Vec<u8>, src: &[u8], start: usize, end: usize| {
        let mut pos = start;
        while pos < end {
            let chunk = (end - pos).min(128);
            out.push((chunk - 1) as u8);
            out.extend_from_slice(&src[pos..pos + chunk]);
            pos += chunk;
        }
    };

    while i < input.len() {
        // Check RLE run >= 3
        let mut rle = 1usize;
        let b0 = input[i];
        while i + rle < input.len() && rle < 66 && input[i + rle] == b0 {
            rle += 1;
        }
        if rle >= 4 {
            if lit_start < i {
                flush_literals(&mut out, input, lit_start, i);
            }
            out.push(0x80 | ((rle - 3) as u8));
            out.push(b0);
            i += rle;
            lit_start = i;
            continue;
        }

        // Check LZ77 4-byte match within 65535 window
        if i + 4 <= input.len() {
            let key = (((input[i] as usize) * 2654435761)
                ^ ((input[i + 1] as usize) << 5)
                ^ ((input[i + 2] as usize) << 11)
                ^ ((input[i + 3] as usize) << 17))
                & 16_383;
            let cand = head[key];
            head[key] = i;
            if cand != usize::MAX && i - cand <= 65535 && input[cand..cand + 4] == input[i..i + 4] {
                let mut mlen = 4usize;
                let max_len = (input.len() - i).min(67);
                while mlen < max_len && input[cand + mlen] == input[i + mlen] {
                    mlen += 1;
                }
                if lit_start < i {
                    flush_literals(&mut out, input, lit_start, i);
                }
                let dist = (i - cand) as u16;
                out.push(0xc0 | ((mlen - 4) as u8));
                out.extend_from_slice(&dist.to_le_bytes());
                i += mlen;
                lit_start = i;
                continue;
            }
        }
        i += 1;
    }

    if lit_start < input.len() {
        flush_literals(&mut out, input, lit_start, input.len());
    }
    out
}

pub fn decompress_lossless(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 14 || &data[0..6] != LZ_MAGIC {
        return Err("invalid HGLZ01 compressed header".to_string());
    }
    let raw_len = u64::from_le_bytes(data[6..14].try_into().unwrap()) as usize;
    if raw_len > 256 * 1024 * 1024 {
        return Err(format!("decompressed length {} exceeds 256 MiB cap", raw_len));
    }
    let mut out = Vec::with_capacity(raw_len);
    let mut pos = 14usize;
    while pos < data.len() {
        let tag = data[pos];
        pos += 1;
        if tag < 0x80 {
            let len = (tag as usize) + 1;
            if pos + len > data.len() || out.len() + len > raw_len {
                return Err("corrupted literal run in HGLZ01".to_string());
            }
            out.extend_from_slice(&data[pos..pos + len]);
            pos += len;
        } else if tag < 0xc0 {
            let len = ((tag & 0x3f) as usize) + 3;
            let byte = *data
                .get(pos)
                .ok_or_else(|| "truncated RLE run in HGLZ01".to_string())?;
            pos += 1;
            if out.len() + len > raw_len {
                return Err("RLE overrun in HGLZ01".to_string());
            }
            for _ in 0..len {
                out.push(byte);
            }
        } else {
            let len = ((tag & 0x3f) as usize) + 4;
            if pos + 2 > data.len() {
                return Err("truncated LZ match in HGLZ01".to_string());
            }
            let dist = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
            pos += 2;
            if dist == 0 || dist > out.len() || out.len() + len > raw_len {
                return Err(format!("invalid LZ distance {} at out len {}", dist, out.len()));
            }
            for _ in 0..len {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
    if out.len() != raw_len {
        return Err(format!(
            "HGLZ01 length mismatch: decoded {} != expected {}",
            out.len(),
            raw_len
        ));
    }
    Ok(out)
}
