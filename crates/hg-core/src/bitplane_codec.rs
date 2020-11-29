//! 3-bit-per-cell packed `CellKind` occupancy codec with 16x16 uniform-tile elision
//! (`HGBITP01`) achieving ultra-compact lossless grid state archival on large boards.

use crate::occupancy::DenseOccupancy;

const BITPLANE_MAGIC: [u8; 8] = *b"HGBITP01";
const TILE_DIM: u32 = 16;

#[derive(Debug, Clone)]
pub struct BitplaneStats {
    pub width: u32,
    pub height: u32,
    pub raw_bytes: usize,
    pub packed_bytes: usize,
    pub uniform_tiles_elided: usize,
    pub detailed_tiles: usize,
    pub compression_ratio: f64,
}

/// Packs a slice of 3-bit cell kinds (`0..=7`) tightly LSB-first into bytes.
pub fn pack_3bit_cells(kinds: &[u8]) -> Vec<u8> {
    let total_bits = kinds.len() * 3;
    let out_len = total_bits.div_ceil(8);
    let mut out = vec![0u8; out_len];
    let mut bit_pos = 0usize;
    for &k in kinds {
        let v = k & 0x07;
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        out[byte_idx] |= v << bit_off;
        if bit_off > 5 && byte_idx + 1 < out.len() {
            out[byte_idx + 1] |= v >> (8 - bit_off);
        }
        bit_pos += 3;
    }
    out
}

/// Unpacks `cell_count` 3-bit cell kinds packed by `pack_3bit_cells`.
pub fn unpack_3bit_cells(packed: &[u8], cell_count: usize) -> Result<Vec<u8>, String> {
    let needed_bytes = (cell_count * 3).div_ceil(8);
    if packed.len() < needed_bytes {
        return Err(format!(
            "3-bit buffer truncated: need {} bytes for {} cells, got {}",
            needed_bytes,
            cell_count,
            packed.len()
        ));
    }
    let mut out = Vec::with_capacity(cell_count);
    let mut bit_pos = 0usize;
    for _ in 0..cell_count {
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let mut v = (packed[byte_idx] >> bit_off) & 0x07;
        if bit_off > 5 && byte_idx + 1 < packed.len() {
            v |= (packed[byte_idx + 1] << (8 - bit_off)) & 0x07;
        }
        out.push(v);
        bit_pos += 3;
    }
    Ok(out)
}

/// Encodes `DenseOccupancy::kinds` using 16x16 uniform-tile elision + 3-bit cell packing.
pub fn encode_occupancy_bitplane(occ: &DenseOccupancy) -> (Vec<u8>, BitplaneStats) {
    let w = occ.width;
    let h = occ.height;
    let tiles_x = w.div_ceil(TILE_DIM);
    let tiles_y = h.div_ceil(TILE_DIM);
    let num_tiles = (tiles_x as usize) * (tiles_y as usize);

    let mut out = Vec::with_capacity(32 + num_tiles);
    out.extend_from_slice(&BITPLANE_MAGIC);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());

    let mut uniform_tiles_elided = 0usize;
    let mut detailed_tiles = 0usize;

    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let x0 = tx * TILE_DIM;
            let y0 = ty * TILE_DIM;
            let tw = TILE_DIM.min(w - x0);
            let th = TILE_DIM.min(h - y0);
            let tile_cells = (tw as usize) * (th as usize);

            let mut tile_buf = Vec::with_capacity(tile_cells);
            let first = occ.kinds[(y0 * w + x0) as usize] & 0x07;
            let mut all_same = true;
            for dy in 0..th {
                let row_start = ((y0 + dy) * w + x0) as usize;
                let row_end = row_start + (tw as usize);
                for &v in &occ.kinds[row_start..row_end] {
                    let k = v & 0x07;
                    if k != first {
                        all_same = false;
                    }
                    tile_buf.push(k);
                }
            }

            if all_same {
                // Mode bit 0x80 | uniform_kind (1 byte per 256-cell empty tile!)
                out.push(0x80 | first);
                uniform_tiles_elided += 1;
            } else {
                // Mode byte 0x01 followed by tightly packed 3-bit payload
                out.push(0x01);
                let packed = pack_3bit_cells(&tile_buf);
                out.extend_from_slice(&packed);
                detailed_tiles += 1;
            }
        }
    }

    let raw_bytes = occ.kinds.len();
    let packed_bytes = out.len();
    let stats = BitplaneStats {
        width: w,
        height: h,
        raw_bytes,
        packed_bytes,
        uniform_tiles_elided,
        detailed_tiles,
        compression_ratio: if raw_bytes > 0 {
            packed_bytes as f64 / raw_bytes as f64
        } else {
            1.0
        },
    };
    (out, stats)
}

/// Decodes a `HGBITP01` buffer back into a raw `Vec<u8>` kind map matching `width * height`.
pub fn decode_occupancy_bitplane(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    if bytes.len() < 16 {
        return Err("HGBITP01 header truncated".to_string());
    }
    if bytes[..8] != BITPLANE_MAGIC {
        return Err("HGBITP01 invalid magic".to_string());
    }
    let w = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    let h = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
    let total = (w as usize) * (h as usize);
    let mut kinds = vec![0u8; total];

    let tiles_x = w.div_ceil(TILE_DIM);
    let tiles_y = h.div_ceil(TILE_DIM);
    let mut cur = 16usize;

    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            if cur >= bytes.len() {
                return Err("HGBITP01 unexpected EOF reading tile tag".to_string());
            }
            let tag = bytes[cur];
            cur += 1;
            let x0 = tx * TILE_DIM;
            let y0 = ty * TILE_DIM;
            let tw = TILE_DIM.min(w - x0);
            let th = TILE_DIM.min(h - y0);
            let tile_cells = (tw as usize) * (th as usize);

            if (tag & 0x80) != 0 {
                let fill_k = tag & 0x07;
                for dy in 0..th {
                    let row_start = ((y0 + dy) * w + x0) as usize;
                    for dx in 0..tw as usize {
                        kinds[row_start + dx] = fill_k;
                    }
                }
            } else if tag == 0x01 {
                let packed_len = (tile_cells * 3).div_ceil(8);
                if cur + packed_len > bytes.len() {
                    return Err("HGBITP01 unexpected EOF inside packed tile".to_string());
                }
                let tile_vals = unpack_3bit_cells(&bytes[cur..cur + packed_len], tile_cells)?;
                cur += packed_len;
                let mut k_idx = 0usize;
                for dy in 0..th {
                    let row_start = ((y0 + dy) * w + x0) as usize;
                    for dx in 0..tw as usize {
                        kinds[row_start + dx] = tile_vals[k_idx];
                        k_idx += 1;
                    }
                }
            } else {
                return Err(format!("HGBITP01 unknown tile tag 0x{:02x}", tag));
            }
        }
    }

    if cur != bytes.len() {
        return Err(format!(
            "HGBITP01 trailing bytes: expected {} consumed {}",
            bytes.len(),
            cur
        ));
    }
    Ok((w, h, kinds))
}
