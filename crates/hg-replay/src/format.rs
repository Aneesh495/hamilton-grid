//! Versioned binary checkpoint (`HGCKPT01`) and delta trace (`HGDELT01`) formats
//! with portable little-endian integer encoding, CRC32C checksums, and atomic disk writes.

use crate::codec::{compress_lossless, decompress_lossless, PackedActions};
use crate::crypto::{crc32c, sha256_hex};
use hg_core::{
    CellKind, DenseSim, DeterministicRng, Dir, GameMode, GridPos, ObstaclePreset, ReversalPolicy,
    RngKind, SimConfig, SpawnRule, TailVacateRule, TerminalReason, TopologyKind, WorldPos,
    SIM_SPEC_VERSION,
};
use std::fs;
use std::io::Write;
use std::path::Path;

const CKPT_MAGIC: [u8; 8] = *b"HGCKPT01";
const DELTA_MAGIC: [u8; 8] = *b"HGDELT01";

#[derive(Debug, Clone)]
pub struct CheckpointData {
    pub config: SimConfig,
    pub tick: u64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub current_dir: Dir,
    pub pending_growth: u32,
    pub score: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub turns: u64,
    pub resets: u64,
    pub terminal: Option<TerminalReason>,
    pub rng_words: [u64; 4],
    pub food: Option<WorldPos>,
    pub body_tail_to_head: Vec<WorldPos>,
    pub obstacles: Vec<WorldPos>,
    pub pickups: Vec<WorldPos>,
    pub hazards: Vec<WorldPos>,
    pub free_pool_cells: Vec<u32>,
    pub digest_u64: u64,
}

impl CheckpointData {
    pub fn from_dense(sim: &DenseSim) -> Self {
        let snap = sim.snapshot();
        Self {
            config: snap.config,
            tick: snap.tick,
            raw_ticks: snap.raw_ticks,
            batched_ticks: snap.batched_ticks,
            current_dir: snap.current_dir,
            pending_growth: snap.pending_growth,
            score: snap.score,
            foods_eaten: snap.foods_eaten,
            pickups_eaten: snap.pickups_eaten,
            turns: snap.turns,
            resets: snap.resets,
            terminal: snap.terminal,
            rng_words: snap.rng_words,
            food: snap.food,
            body_tail_to_head: snap.body_tail_to_head,
            obstacles: snap.obstacles,
            pickups: snap.pickups,
            hazards: snap.hazards,
            free_pool_cells: sim.occ.free_pool.free_slice().to_vec(),
            digest_u64: sim.fast_digest(),
        }
    }

    pub fn restore_dense(&self, track_heatmap: bool) -> Result<DenseSim, String> {
        self.config
            .validate()
            .map_err(|e| format!("invalid checkpoint config: {}", e))?;
        let w = self.config.width;
        let body_cells: Vec<u32> = self
            .body_tail_to_head
            .iter()
            .map(|p| GridPos::new(p.x as u32, p.y as u32).to_index(w))
            .collect();
        let mut sim = DenseSim::with_initial_body_empty(
            self.config.clone(),
            &body_cells,
            self.current_dir,
            track_heatmap,
        )
        .map_err(|e| format!("restore body failed: {}", e))?;

        for &op in &self.obstacles {
            let idx = GridPos::new(op.x as u32, op.y as u32).to_index(w);
            sim.occ.place_item(idx, CellKind::Obstacle);
        }
        for &pp in &self.pickups {
            let idx = GridPos::new(pp.x as u32, pp.y as u32).to_index(w);
            sim.occ.place_item(idx, CellKind::Pickup);
            sim.pickup_cells.push(idx);
        }
        for &hp in &self.hazards {
            let idx = GridPos::new(hp.x as u32, hp.y as u32).to_index(w);
            sim.occ.place_item(idx, CellKind::Hazard);
            sim.hazard_cells.push(idx);
        }
        if let Some(fp) = self.food {
            let idx = GridPos::new(fp.x as u32, fp.y as u32).to_index(w);
            sim.occ.place_item(idx, CellKind::Food);
            sim.food_cell = Some(idx);
        }
        if !self.free_pool_cells.is_empty() || (sim.occ.free_pool.free_count() == 0 && self.free_pool_cells.is_empty()) {
            sim.occ.free_pool.restore_exact_order(&self.free_pool_cells)?;
        }

        sim.rng = DeterministicRng::from_state_words(self.config.rng_kind, self.rng_words);
        sim.tick = self.tick;
        sim.raw_ticks = self.raw_ticks;
        sim.batched_ticks = self.batched_ticks;
        sim.pending_growth = self.pending_growth;
        sim.score = self.score;
        sim.foods_eaten = self.foods_eaten;
        sim.pickups_eaten = self.pickups_eaten;
        sim.turns = self.turns;
        sim.resets = self.resets;
        sim.terminal = self.terminal;
        Ok(sim)
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(256 + self.body_tail_to_head.len() * 8);
        payload.extend_from_slice(&self.config.spec_version.to_le_bytes());
        payload.extend_from_slice(&self.config.width.to_le_bytes());
        payload.extend_from_slice(&self.config.height.to_le_bytes());
        payload.push(self.config.topology as u8);
        payload.push(self.config.mode as u8);
        payload.push(self.config.tail_rule as u8);
        payload.push(self.config.reversal_policy as u8);
        payload.push(self.config.rng_kind as u8);
        payload.push(self.config.spawn_rule as u8);
        payload.push(self.config.obstacle_preset as u8);
        payload.extend_from_slice(&self.config.obstacle_density_bps.to_le_bytes());
        payload.extend_from_slice(&self.config.seed.to_le_bytes());
        payload.extend_from_slice(&self.config.initial_length.to_le_bytes());
        payload.extend_from_slice(&self.config.growth_per_food.to_le_bytes());
        payload.extend_from_slice(&self.config.non_growth_pickup_count.to_le_bytes());
        payload.extend_from_slice(&self.config.hazard_token_count.to_le_bytes());
        payload.extend_from_slice(&self.config.max_ticks.unwrap_or(u64::MAX).to_le_bytes());

        payload.extend_from_slice(&self.tick.to_le_bytes());
        payload.extend_from_slice(&self.raw_ticks.to_le_bytes());
        payload.extend_from_slice(&self.batched_ticks.to_le_bytes());
        payload.push(self.current_dir.to_bits());
        payload.extend_from_slice(&self.pending_growth.to_le_bytes());
        payload.extend_from_slice(&self.score.to_le_bytes());
        payload.extend_from_slice(&self.foods_eaten.to_le_bytes());
        payload.extend_from_slice(&self.pickups_eaten.to_le_bytes());
        payload.extend_from_slice(&self.turns.to_le_bytes());
        payload.extend_from_slice(&self.resets.to_le_bytes());
        payload.push(self.terminal.map(|t| t as u8).unwrap_or(0));
        for w in self.rng_words {
            payload.extend_from_slice(&w.to_le_bytes());
        }
        payload.extend_from_slice(&self.digest_u64.to_le_bytes());

        if let Some(fp) = self.food {
            payload.push(1);
            payload.extend_from_slice(&fp.x.to_le_bytes());
            payload.extend_from_slice(&fp.y.to_le_bytes());
        } else {
            payload.push(0);
        }

        write_pos_list(&mut payload, &self.body_tail_to_head);
        write_pos_list(&mut payload, &self.obstacles);
        write_pos_list(&mut payload, &self.pickups);
        write_pos_list(&mut payload, &self.hazards);
        write_delta_varints(&mut payload, &self.free_pool_cells);

        let compressed = compress_lossless(&payload);
        let mut frame = Vec::with_capacity(12 + compressed.len());
        frame.extend_from_slice(&CKPT_MAGIC);
        frame.extend_from_slice(&compressed);
        let crc = crc32c(&frame);
        frame.extend_from_slice(&crc.to_le_bytes());
        frame
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 12 || &bytes[0..8] != CKPT_MAGIC {
            return Err("invalid HGCKPT01 magic header".to_string());
        }
        let body_end = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes(bytes[body_end..].try_into().unwrap());
        let actual_crc = crc32c(&bytes[..body_end]);
        if actual_crc != expected_crc {
            return Err(format!(
                "checkpoint CRC32C mismatch: got {:#x}, expected {:#x}",
                actual_crc, expected_crc
            ));
        }
        let raw = decompress_lossless(&bytes[8..body_end])?;
        let mut r = ByteReader::new(&raw);
        let spec_version = r.read_u32()?;
        if spec_version != SIM_SPEC_VERSION {
            return Err(format!("unsupported checkpoint spec_version {}", spec_version));
        }
        let width = r.read_u32()?;
        let height = r.read_u32()?;
        let topology = match r.read_u8()? {
            0 => TopologyKind::BoundedWall,
            1 => TopologyKind::TorusWrap,
            2 => TopologyKind::BlockedGraph,
            3 => TopologyKind::InfiniteChunked,
            v => return Err(format!("invalid topology byte {}", v)),
        };
        let mode = match r.read_u8()? {
            0 => GameMode::FiniteStandard,
            1 => GameMode::EndlessRerun,
            2 => GameMode::EndlessNoGrowth,
            3 => GameMode::TotalTokenAvoid,
            4 => GameMode::InfiniteArena,
            v => return Err(format!("invalid mode byte {}", v)),
        };
        let tail_rule = if r.read_u8()? == 0 {
            TailVacateRule::VacateBeforeCollision
        } else {
            TailVacateRule::StrictOccupied
        };
        let reversal_policy = if r.read_u8()? == 0 {
            ReversalPolicy::RejectReverseWhenLenGt1
        } else {
            ReversalPolicy::ReverseIsSelfCollision
        };
        let rng_kind = match r.read_u8()? {
            0 => RngKind::SplitMix64,
            1 => RngKind::Pcg32,
            2 => RngKind::Xoroshiro256PlusPlus,
            v => return Err(format!("invalid rng byte {}", v)),
        };
        let spawn_rule = match r.read_u8()? {
            0 => SpawnRule::UniformFreeCell,
            1 => SpawnRule::AdversarialFarCorner,
            2 => SpawnRule::AdversarialOppositeCycle,
            3 => SpawnRule::CanonicalCombV1,
            v => return Err(format!("invalid spawn_rule byte {}", v)),
        };
        let obstacle_preset = match r.read_u8()? {
            0 => ObstaclePreset::None,
            1 => ObstaclePreset::SymmetricPillars,
            2 => ObstaclePreset::CrossGates,
            3 => ObstaclePreset::DeterministicSparse,
            v => return Err(format!("invalid obstacle_preset byte {}", v)),
        };
        let obstacle_density_bps = r.read_u16()?;
        let seed = r.read_u64()?;
        let initial_length = r.read_u32()?;
        let growth_per_food = r.read_u32()?;
        let non_growth_pickup_count = r.read_u32()?;
        let hazard_token_count = r.read_u32()?;
        let max_t = r.read_u64()?;
        let max_ticks = if max_t == u64::MAX { None } else { Some(max_t) };

        let tick = r.read_u64()?;
        let raw_ticks = r.read_u64()?;
        let batched_ticks = r.read_u64()?;
        let current_dir = Dir::from_u8(r.read_u8()?).ok_or("invalid dir byte")?;
        let pending_growth = r.read_u32()?;
        let score = r.read_u64()?;
        let foods_eaten = r.read_u64()?;
        let pickups_eaten = r.read_u64()?;
        let turns = r.read_u64()?;
        let resets = r.read_u64()?;
        let terminal = match r.read_u8()? {
            0 => None,
            1 => Some(TerminalReason::VictoryFullBoard),
            2 => Some(TerminalReason::CollisionWall),
            3 => Some(TerminalReason::CollisionSelf),
            4 => Some(TerminalReason::CollisionObstacle),
            5 => Some(TerminalReason::CollisionHazard),
            6 => Some(TerminalReason::TickBudgetReached),
            7 => Some(TerminalReason::NoFreeSpawn),
            8 => Some(TerminalReason::UserAbort),
            v => return Err(format!("invalid terminal byte {}", v)),
        };
        let rng_words = [r.read_u64()?, r.read_u64()?, r.read_u64()?, r.read_u64()?];
        let digest_u64 = r.read_u64()?;
        let has_food = r.read_u8()? != 0;
        let food = if has_food {
            Some(WorldPos::new(r.read_i64()?, r.read_i64()?))
        } else {
            None
        };
        let body_tail_to_head = read_pos_list(&mut r)?;
        let obstacles = read_pos_list(&mut r)?;
        let pickups = read_pos_list(&mut r)?;
        let hazards = read_pos_list(&mut r)?;
        let free_pool_cells = read_delta_varints(&mut r)?;

        Ok(Self {
            config: SimConfig {
                spec_version,
                width,
                height,
                topology,
                mode,
                tail_rule,
                reversal_policy,
                rng_kind,
                spawn_rule,
                seed,
                initial_length,
                growth_per_food,
                obstacle_preset,
                obstacle_density_bps,
                non_growth_pickup_count,
                hazard_token_count,
                max_ticks,
                chunk_lru_cap: 256,
            },
            tick,
            raw_ticks,
            batched_ticks,
            current_dir,
            pending_growth,
            score,
            foods_eaten,
            pickups_eaten,
            turns,
            resets,
            terminal,
            rng_words,
            food,
            body_tail_to_head,
            obstacles,
            pickups,
            hazards,
            free_pool_cells,
            digest_u64,
        })
    }

    pub fn sha256(&self) -> String {
        sha256_hex(&self.encode_bytes())
    }
}

/// Losslessly compressed action-delta trace segment covering `[start_tick, start_tick + tick_count)`.
#[derive(Debug, Clone)]
pub struct DeltaTraceSegment {
    pub start_tick: u64,
    pub start_digest: u64,
    pub end_digest: u64,
    pub actions: PackedActions,
}

impl DeltaTraceSegment {
    pub fn encode_bytes(&self) -> Vec<u8> {
        let compressed_actions = compress_lossless(&self.actions.bytes);
        let mut frame = Vec::with_capacity(40 + compressed_actions.len());
        frame.extend_from_slice(&DELTA_MAGIC);
        frame.extend_from_slice(&self.start_tick.to_le_bytes());
        frame.extend_from_slice(&self.start_digest.to_le_bytes());
        frame.extend_from_slice(&self.end_digest.to_le_bytes());
        frame.extend_from_slice(&self.actions.tick_count.to_le_bytes());
        frame.extend_from_slice(&compressed_actions);
        let crc = crc32c(&frame);
        frame.extend_from_slice(&crc.to_le_bytes());
        frame
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 44 || &bytes[0..8] != DELTA_MAGIC {
            return Err("invalid HGDELT01 header".to_string());
        }
        let body_end = bytes.len() - 4;
        let expected_crc = u32::from_le_bytes(bytes[body_end..].try_into().unwrap());
        if crc32c(&bytes[..body_end]) != expected_crc {
            return Err("HGDELT01 CRC32C mismatch".to_string());
        }
        let start_tick = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        let start_digest = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
        let end_digest = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
        let tick_count = u64::from_le_bytes(bytes[32..40].try_into().unwrap());
        let action_bytes = decompress_lossless(&bytes[40..body_end])?;
        let expected_bytes = ((tick_count + 3) / 4) as usize;
        if action_bytes.len() != expected_bytes {
            return Err(format!(
                "packed action byte length {} != expected {}",
                action_bytes.len(),
                expected_bytes
            ));
        }
        Ok(Self {
            start_tick,
            start_digest,
            end_digest,
            actions: PackedActions {
                tick_count,
                bytes: action_bytes,
            },
        })
    }
}

/// Atomic file write using temp sibling + `sync_all` + atomic rename.
pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create dir {}: {}", parent.display(), e))?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)
            .map_err(|e| format!("failed to create {}: {}", tmp.display(), e))?;
        f.write_all(data)
            .map_err(|e| format!("failed to write {}: {}", tmp.display(), e))?;
        f.sync_all()
            .map_err(|e| format!("failed to fsync {}: {}", tmp.display(), e))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("failed to rename to {}: {}", path.display(), e))?;
    Ok(())
}

fn write_pos_list(out: &mut Vec<u8>, list: &[WorldPos]) {
    out.extend_from_slice(&(list.len() as u32).to_le_bytes());
    for p in list {
        out.extend_from_slice(&p.x.to_le_bytes());
        out.extend_from_slice(&p.y.to_le_bytes());
    }
}

fn read_pos_list(r: &mut ByteReader<'_>) -> Result<Vec<WorldPos>, String> {
    let count = r.read_u32()? as usize;
    if count > 16_777_216 {
        return Err(format!("pos list count {} exceeds cap", count));
    }
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(WorldPos::new(r.read_i64()?, r.read_i64()?));
    }
    Ok(out)
}

fn write_uvarint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(((v as u8) & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_uvarint(r: &mut ByteReader<'_>) -> Result<u64, String> {
    let mut acc = 0u64;
    let mut shift = 0u32;
    loop {
        let b = r.read_u8()?;
        acc |= ((b & 0x7f) as u64) << shift;
        if (b & 0x80) == 0 {
            return Ok(acc);
        }
        shift += 7;
        if shift >= 64 {
            return Err("varint overflow".to_string());
        }
    }
}

fn write_delta_varints(out: &mut Vec<u8>, cells: &[u32]) {
    out.extend_from_slice(&(cells.len() as u32).to_le_bytes());
    let mut prev: i64 = 0;
    for &c in cells {
        let cur = c as i64;
        let diff = cur - prev;
        let zz = ((diff << 1) ^ (diff >> 63)) as u64;
        write_uvarint(out, zz);
        prev = cur;
    }
}

fn read_delta_varints(r: &mut ByteReader<'_>) -> Result<Vec<u32>, String> {
    let count = r.read_u32()? as usize;
    if count > 16_777_216 {
        return Err(format!("free_pool_cells count {} exceeds cap", count));
    }
    let mut out = Vec::with_capacity(count);
    let mut prev: i64 = 0;
    for _ in 0..count {
        let zz = read_uvarint(r)?;
        let diff = ((zz >> 1) as i64) ^ (-((zz & 1) as i64));
        let cur = prev + diff;
        if cur < 0 || cur > u32::MAX as i64 {
            return Err("decoded free cell out of u32 bounds".to_string());
        }
        out.push(cur as u32);
        prev = cur;
    }
    Ok(out)
}

struct ByteReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        let b = *self.buf.get(self.pos).ok_or("unexpected EOF")?;
        self.pos += 1;
        Ok(b)
    }

    fn read_u16(&mut self) -> Result<u16, String> {
        if self.pos + 2 > self.buf.len() {
            return Err("unexpected EOF".to_string());
        }
        let v = u16::from_le_bytes(self.buf[self.pos..self.pos + 2].try_into().unwrap());
        self.pos += 2;
        Ok(v)
    }

    fn read_u32(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.buf.len() {
            return Err("unexpected EOF".to_string());
        }
        let v = u32::from_le_bytes(self.buf[self.pos..self.pos + 4].try_into().unwrap());
        self.pos += 4;
        Ok(v)
    }

    fn read_u64(&mut self) -> Result<u64, String> {
        if self.pos + 8 > self.buf.len() {
            return Err("unexpected EOF".to_string());
        }
        let v = u64::from_le_bytes(self.buf[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }

    fn read_i64(&mut self) -> Result<i64, String> {
        if self.pos + 8 > self.buf.len() {
            return Err("unexpected EOF".to_string());
        }
        let v = i64::from_le_bytes(self.buf[self.pos..self.pos + 8].try_into().unwrap());
        self.pos += 8;
        Ok(v)
    }
}


#[cfg(test)]
mod canonical_comb_checkpoint_tests {
    use super::*;

    #[test]
    fn canonical_comb_v1_checkpoint_roundtrip_retains_exact_future_spawn() {
        let mut config = SimConfig::standard_board(6, 4, 71);
        config.spawn_rule = SpawnRule::CanonicalCombV1;
        let mut sim = DenseSim::with_initial_body_empty(config, &[0, 1, 7], Dir::Down, false).unwrap();
        sim.occ.place_item(13, CellKind::Food);
        sim.food_cell = Some(13);
        let original = CheckpointData::from_dense(&sim);
        let decoded = CheckpointData::decode_bytes(&original.encode_bytes()).unwrap();
        assert_eq!(decoded.config.spawn_rule, SpawnRule::CanonicalCombV1);
        assert_eq!(decoded.config.config_fingerprint(), original.config.config_fingerprint());
        let mut restored = decoded.restore_dense(false).unwrap();
        let first = sim.step(Dir::Down);
        let second = restored.step(Dir::Down);
        assert!(first.ate_food);
        assert_eq!(first, second);
        assert_eq!(sim.snapshot(), restored.snapshot());
    }
}
