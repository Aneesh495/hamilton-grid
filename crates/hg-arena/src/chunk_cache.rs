//! Memory-bounded LRU chunk cache and binary chunk serializer (`HGCHNK01`)
//! for the infinite non-finite arena.

use crate::biome::{ArenaBiomeKind, ProceduralArenaSpec, ARENA_CHUNK_DIM};
use hg_core::{CellKind, WorldPos};
use hg_replay::{compress_lossless, crc32c, decompress_lossless};
use std::collections::{BTreeMap, VecDeque};

const CHUNK_MAGIC: [u8; 8] = *b"HGCHNK01";
const CHUNK_DIM_U: usize = ARENA_CHUNK_DIM as usize;
const CHUNK_CELLS_U: usize = CHUNK_DIM_U * CHUNK_DIM_U;

#[derive(Debug, Clone)]
pub struct ArenaChunk {
    pub cx: i32,
    pub cy: i32,
    pub biome: ArenaBiomeKind,
    pub cells: Vec<u8>,
    pub heatmap: Vec<u32>,
    pub dirty_snake_or_collected: u32,
    pub last_access_tick: u64,
}

impl ArenaChunk {
    pub fn generate(cx: i32, cy: i32, spec: &ProceduralArenaSpec, tick: u64) -> Self {
        let biome = spec.biome_at_chunk(cx, cy);
        let mut cells = vec![0u8; CHUNK_CELLS_U];
        let base_x = (cx as i64) * ARENA_CHUNK_DIM;
        let base_y = (cy as i64) * ARENA_CHUNK_DIM;
        for ly in 0..CHUNK_DIM_U {
            for lx in 0..CHUNK_DIM_U {
                let k = spec.base_terrain_at(WorldPos::new(base_x + lx as i64, base_y + ly as i64));
                cells[ly * CHUNK_DIM_U + lx] = k as u8;
            }
        }
        Self {
            cx,
            cy,
            biome,
            cells,
            heatmap: vec![0u32; CHUNK_CELLS_U],
            dirty_snake_or_collected: 0,
            last_access_tick: tick,
        }
    }

    #[inline(always)]
    pub fn get(&self, lx: usize, ly: usize) -> CellKind {
        CellKind::from_u8(self.cells[ly * CHUNK_DIM_U + lx])
    }

    #[inline(always)]
    pub fn set(&mut self, lx: usize, ly: usize, kind: CellKind, tick: u64) {
        let idx = ly * CHUNK_DIM_U + lx;
        let prev = CellKind::from_u8(self.cells[idx]);
        if prev != kind {
            self.dirty_snake_or_collected += 1;
        }
        self.cells[idx] = kind as u8;
        if kind == CellKind::Head {
            self.heatmap[idx] = self.heatmap[idx].saturating_add(1);
        }
        self.last_access_tick = tick;
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let comp = compress_lossless(&self.cells);
        let mut out = Vec::with_capacity(24 + comp.len());
        out.extend_from_slice(&CHUNK_MAGIC);
        out.extend_from_slice(&self.cx.to_le_bytes());
        out.extend_from_slice(&self.cy.to_le_bytes());
        out.extend_from_slice(&self.last_access_tick.to_le_bytes());
        out.extend_from_slice(&comp);
        let crc = crc32c(&out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }

    pub fn decode_bytes(bytes: &[u8], spec: &ProceduralArenaSpec) -> Result<Self, String> {
        if bytes.len() < 28 || &bytes[0..8] != CHUNK_MAGIC {
            return Err("invalid HGCHNK01 header".to_string());
        }
        let end = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes(bytes[end..].try_into().unwrap());
        if crc32c(&bytes[..end]) != expected_crc {
            return Err("HGCHNK01 CRC32C mismatch".to_string());
        }
        let cx = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let cy = i32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let last_access_tick = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
        let cells = decompress_lossless(&bytes[24..end])?;
        if cells.len() != CHUNK_CELLS_U {
            return Err(format!("chunk cell count {} != {}", cells.len(), CHUNK_CELLS_U));
        }
        Ok(Self {
            cx,
            cy,
            biome: spec.biome_at_chunk(cx, cy),
            cells,
            heatmap: vec![0u32; CHUNK_CELLS_U],
            dirty_snake_or_collected: 0,
            last_access_tick,
        })
    }

    pub fn byte_size(&self) -> usize {
        self.cells.len() + self.heatmap.len() * 4
    }
}

#[derive(Debug, Clone)]
pub struct ArenaChunkCache {
    pub spec: ProceduralArenaSpec,
    pub chunks: BTreeMap<(i32, i32), ArenaChunk>,
    pub lru: VecDeque<(i32, i32)>,
    pub max_resident_chunks: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub evictions: u64,
}

impl ArenaChunkCache {
    pub fn new(spec: ProceduralArenaSpec, max_resident_chunks: usize) -> Self {
        Self {
            spec,
            chunks: BTreeMap::new(),
            lru: VecDeque::new(),
            max_resident_chunks: max_resident_chunks.max(16),
            cache_hits: 0,
            cache_misses: 0,
            evictions: 0,
        }
    }

    pub fn get_or_generate(&mut self, cx: i32, cy: i32, tick: u64) -> &mut ArenaChunk {
        let key = (cx, cy);
        if self.chunks.contains_key(&key) {
            self.cache_hits += 1;
            let ch = self.chunks.get_mut(&key).unwrap();
            ch.last_access_tick = tick;
            return ch;
        }
        self.cache_misses += 1;
        self.evict_if_full();
        let ch = ArenaChunk::generate(cx, cy, &self.spec, tick);
        self.chunks.insert(key, ch);
        self.lru.push_back(key);
        self.chunks.get_mut(&key).unwrap()
    }

    pub fn cell_at(&mut self, pos: WorldPos, tick: u64) -> CellKind {
        let (cx, cy) = pos.chunk_coord(ARENA_CHUNK_DIM);
        let (lx, ly) = pos.chunk_local(ARENA_CHUNK_DIM);
        self.get_or_generate(cx, cy, tick).get(lx as usize, ly as usize)
    }

    pub fn set_cell(&mut self, pos: WorldPos, kind: CellKind, tick: u64) {
        let (cx, cy) = pos.chunk_coord(ARENA_CHUNK_DIM);
        let (lx, ly) = pos.chunk_local(ARENA_CHUNK_DIM);
        self.get_or_generate(cx, cy, tick)
            .set(lx as usize, ly as usize, kind, tick);
    }

    fn evict_if_full(&mut self) {
        let max_scan = self.lru.len();
        let mut scanned = 0usize;
        while self.chunks.len() >= self.max_resident_chunks && scanned < max_scan {
            if let Some(oldest) = self.lru.pop_front() {
                let has_snake = self
                    .chunks
                    .get(&oldest)
                    .map(|c| {
                        c.cells.iter().any(|&v| {
                            let k = CellKind::from_u8(v);
                            k.is_snake() || k == CellKind::Food
                        })
                    })
                    .unwrap_or(false);
                if !has_snake {
                    self.chunks.remove(&oldest);
                    self.evictions += 1;
                } else {
                    self.lru.push_back(oldest);
                }
            }
            scanned += 1;
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.chunks.values().map(|c| c.byte_size()).sum()
    }
}
