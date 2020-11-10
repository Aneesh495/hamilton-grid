//! Indexed multi-frame tile stream container (`HGSTRM01`) supporting
//! lossless `HGLZ01` frame payloads and O(log K) binary-search tick seeking.

use crate::codec::{compress_lossless, decompress_lossless};
use crate::crypto::crc32c;
use crate::stream_protocol::TileStreamFrame;

const STREAM_MAGIC: [u8; 8] = *b"HGSTRM01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamIndexEntry {
    pub tick: u64,
    pub body_len: u32,
    pub offset: u64,
    pub compressed_len: u32,
    pub frame_crc32c: u32,
}

#[derive(Debug, Clone)]
pub struct IndexedTileRecording {
    pub payload_blob: Vec<u8>,
    pub index: Vec<StreamIndexEntry>,
}

impl IndexedTileRecording {
    pub fn new() -> Self {
        Self {
            payload_blob: Vec::new(),
            index: Vec::new(),
        }
    }

    pub fn push_frame(&mut self, frame: &TileStreamFrame) {
        let raw = frame.encode_bytes();
        let compressed = compress_lossless(&raw);
        let frame_crc32c = crc32c(&compressed);
        let offset = self.payload_blob.len() as u64;
        let compressed_len = compressed.len() as u32;
        self.payload_blob.extend_from_slice(&compressed);
        self.index.push(StreamIndexEntry {
            tick: frame.tick,
            body_len: frame.length,
            offset,
            compressed_len,
            frame_crc32c,
        });
    }

    pub fn frame_count(&self) -> usize {
        self.index.len()
    }

    pub fn encode_container(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(
            16 + self.payload_blob.len() + self.index.len() * 24 + 8,
        );
        out.extend_from_slice(&STREAM_MAGIC);
        out.extend_from_slice(&(self.index.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.payload_blob.len() as u64).to_le_bytes());
        out.extend_from_slice(&self.payload_blob);
        for e in &self.index {
            out.extend_from_slice(&e.tick.to_le_bytes());
            out.extend_from_slice(&e.body_len.to_le_bytes());
            out.extend_from_slice(&e.offset.to_le_bytes());
            out.extend_from_slice(&e.compressed_len.to_le_bytes());
            out.extend_from_slice(&e.frame_crc32c.to_le_bytes());
        }
        let trailer_crc = crc32c(&out);
        out.extend_from_slice(&trailer_crc.to_le_bytes());
        out
    }

    pub fn decode_container(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 24 {
            return Err("HGSTRM01 container too short".to_string());
        }
        if bytes[..8] != STREAM_MAGIC {
            return Err("HGSTRM01 invalid magic header".to_string());
        }
        let n = bytes.len();
        let expected_crc = u32::from_le_bytes(bytes[n - 4..n].try_into().unwrap());
        let actual_crc = crc32c(&bytes[..n - 4]);
        if expected_crc != actual_crc {
            return Err(format!(
                "HGSTRM01 container CRC mismatch: {:08x} != {:08x}",
                actual_crc, expected_crc
            ));
        }

        let count = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let blob_len = u64::from_le_bytes(bytes[12..20].try_into().unwrap()) as usize;
        let blob_end = 20usize
            .checked_add(blob_len)
            .ok_or_else(|| "HGSTRM01 blob overflow".to_string())?;
        let index_bytes = count
            .checked_mul(28)
            .ok_or_else(|| "HGSTRM01 index overflow".to_string())?;
        if blob_end + index_bytes + 4 != n {
            return Err(format!(
                "HGSTRM01 size mismatch: expected {}, got {}",
                blob_end + index_bytes + 4,
                n
            ));
        }

        let payload_blob = bytes[20..blob_end].to_vec();
        let mut index = Vec::with_capacity(count);
        let mut cur = blob_end;
        for _ in 0..count {
            let tick = u64::from_le_bytes(bytes[cur..cur + 8].try_into().unwrap());
            let body_len = u32::from_le_bytes(bytes[cur + 8..cur + 12].try_into().unwrap());
            let offset = u64::from_le_bytes(bytes[cur + 12..cur + 20].try_into().unwrap());
            let compressed_len =
                u32::from_le_bytes(bytes[cur + 20..cur + 24].try_into().unwrap());
            let frame_crc32c = u32::from_le_bytes(bytes[cur + 24..cur + 28].try_into().unwrap());
            index.push(StreamIndexEntry {
                tick,
                body_len,
                offset,
                compressed_len,
                frame_crc32c,
            });
            cur += 28;
        }

        Ok(Self {
            payload_blob,
            index,
        })
    }

    pub fn decode_frame_at_index(&self, idx: usize) -> Result<TileStreamFrame, String> {
        let entry = self
            .index
            .get(idx)
            .ok_or_else(|| format!("frame index {} out of range ({})", idx, self.index.len()))?;
        let start = entry.offset as usize;
        let end = start + (entry.compressed_len as usize);
        if end > self.payload_blob.len() {
            return Err("HGSTRM01 frame bounds exceed payload".to_string());
        }
        let slice = &self.payload_blob[start..end];
        let actual = crc32c(slice);
        if actual != entry.frame_crc32c {
            return Err(format!(
                "HGSTRM01 frame CRC mismatch at index {}: {:08x} != {:08x}",
                idx, actual, entry.frame_crc32c
            ));
        }
        let raw = decompress_lossless(slice)?;
        TileStreamFrame::decode_bytes(&raw)
    }

    /// Finds the greatest frame whose `tick <= target_tick` via binary search.
    pub fn seek_at_or_before_tick(&self, target_tick: u64) -> Result<Option<TileStreamFrame>, String> {
        if self.index.is_empty() {
            return Ok(None);
        }
        let pos = self.index.partition_point(|e| e.tick <= target_tick);
        let idx = pos.saturating_sub(1);
        let frame = self.decode_frame_at_index(idx)?;
        Ok(Some(frame))
    }
}

impl Default for IndexedTileRecording {
    fn default() -> Self {
        Self::new()
    }
}
