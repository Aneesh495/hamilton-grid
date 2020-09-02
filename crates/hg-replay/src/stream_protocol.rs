//! Compact binary tile-diff and mipmap streaming protocol (`HGTILE01`) for bounded
//! native-to-browser viewport updates over WebSocket without resending 1M cells per frame.

use crate::crypto::crc32c;
use hg_core::{DenseOccupancy, DirtyTileCoord, SpatialMipmapPyramid};

const TILE_MAGIC: [u8; 8] = *b"HGTILE01";

#[derive(Debug, Clone)]
pub struct TilePatch {
    pub x0: u32,
    pub y0: u32,
    pub w: u32,
    pub h: u32,
    pub kinds: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct TileStreamFrame {
    pub tick: u64,
    pub length: u32,
    pub patches: Vec<TilePatch>,
    pub l2_kinds: Option<Vec<u8>>,
}

impl TileStreamFrame {
    pub fn from_dirty(
        tick: u64,
        length: u32,
        occ: &DenseOccupancy,
        pyramid: &mut SpatialMipmapPyramid,
        max_tiles: usize,
        include_l2_mipmap: bool,
    ) -> Self {
        let coords: Vec<DirtyTileCoord> = pyramid.drain_dirty_tiles(max_tiles);
        let mut patches = Vec::with_capacity(coords.len());
        for tc in coords {
            let (x0, y0, w, h, kinds) = pyramid.extract_tile_kinds(occ, tc);
            patches.push(TilePatch { x0, y0, w, h, kinds });
        }
        let l2_kinds = if include_l2_mipmap {
            pyramid.rebuild_from_occupancy(occ);
            Some(pyramid.level2_kinds.clone())
        } else {
            None
        };
        Self {
            tick,
            length,
            patches,
            l2_kinds,
        }
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64 + self.patches.len() * 1040);
        out.extend_from_slice(&TILE_MAGIC);
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&self.length.to_le_bytes());
        out.extend_from_slice(&(self.patches.len() as u16).to_le_bytes());
        for p in &self.patches {
            out.extend_from_slice(&p.x0.to_le_bytes());
            out.extend_from_slice(&p.y0.to_le_bytes());
            out.extend_from_slice(&(p.w as u16).to_le_bytes());
            out.extend_from_slice(&(p.h as u16).to_le_bytes());
            out.extend_from_slice(&p.kinds);
        }
        if let Some(ref l2) = self.l2_kinds {
            out.push(1);
            out.extend_from_slice(&(l2.len() as u32).to_le_bytes());
            out.extend_from_slice(l2);
        } else {
            out.push(0);
        }
        let crc = crc32c(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 27 || &bytes[0..8] != TILE_MAGIC {
            return Err("invalid HGTILE01 header".to_string());
        }
        let end = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes(bytes[end..].try_into().unwrap());
        if crc32c(&bytes[..end]) != expected_crc {
            return Err("HGTILE01 CRC32C mismatch".to_string());
        }
        let tick = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let length = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        let patch_count = u16::from_le_bytes(bytes[20..22].try_into().unwrap()) as usize;
        let mut pos = 22usize;
        let mut patches = Vec::with_capacity(patch_count);
        for _ in 0..patch_count {
            if pos + 12 > end {
                return Err("truncated tile header".to_string());
            }
            let x0 = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
            let y0 = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap());
            let w = u16::from_le_bytes(bytes[pos + 8..pos + 10].try_into().unwrap()) as u32;
            let h = u16::from_le_bytes(bytes[pos + 10..pos + 12].try_into().unwrap()) as u32;
            pos += 12;
            let sz = (w * h) as usize;
            if pos + sz > end {
                return Err("truncated tile payload".to_string());
            }
            let kinds = bytes[pos..pos + sz].to_vec();
            pos += sz;
            patches.push(TilePatch { x0, y0, w, h, kinds });
        }
        let has_l2 = *bytes.get(pos).ok_or("missing l2 flag")?;
        pos += 1;
        let l2_kinds = if has_l2 != 0 {
            if pos + 4 > end {
                return Err("truncated l2 len".to_string());
            }
            let len = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;
            if pos + len > end {
                return Err("truncated l2 payload".to_string());
            }
            Some(bytes[pos..pos + len].to_vec())
        } else {
            None
        };
        Ok(Self {
            tick,
            length,
            patches,
            l2_kinds,
        })
    }
}
