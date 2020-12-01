//! Multi-chunk biome terrain census and traversability profiler across
//! procedurally generated InfiniteArena coordinates.

use crate::biome::{ArenaBiomeKind, ProceduralArenaSpec, ARENA_CHUNK_DIM};
use crate::chunk_cache::ArenaChunk;
use hg_core::CellKind;
use hg_replay::{json_obj, JsonValue};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct BiomeCensusRow {
    pub biome: String,
    pub chunks_sampled: usize,
    pub total_cells: usize,
    pub obstacle_cells: usize,
    pub hazard_cells: usize,
    pub pickup_cells: usize,
    pub empty_cells: usize,
    pub traversable_pct: f64,
}

impl BiomeCensusRow {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("biome", JsonValue::String(self.biome.clone())),
            (
                "chunks_sampled",
                JsonValue::Number(self.chunks_sampled as f64),
            ),
            ("total_cells", JsonValue::Number(self.total_cells as f64)),
            (
                "obstacle_cells",
                JsonValue::Number(self.obstacle_cells as f64),
            ),
            ("hazard_cells", JsonValue::Number(self.hazard_cells as f64)),
            ("pickup_cells", JsonValue::Number(self.pickup_cells as f64)),
            ("empty_cells", JsonValue::Number(self.empty_cells as f64)),
            (
                "traversable_pct",
                JsonValue::Number(self.traversable_pct),
            ),
        ])
    }
}

pub fn sample_biome_census(seed: u64, radius_chunks: i32) -> Vec<BiomeCensusRow> {
    let spec = ProceduralArenaSpec {
        seed,
        ..ProceduralArenaSpec::default()
    };
    let mut accum: BTreeMap<&'static str, (usize, usize, usize, usize, usize)> = BTreeMap::new();
    let per_chunk = (ARENA_CHUNK_DIM as usize) * (ARENA_CHUNK_DIM as usize);

    for cy in -radius_chunks..=radius_chunks {
        for cx in -radius_chunks..=radius_chunks {
            let chunk = ArenaChunk::generate(cx, cy, &spec, 1);
            let bname = match chunk.biome {
                ArenaBiomeKind::OpenPlains => "open_plains",
                ArenaBiomeKind::RuinedPillars => "ruined_pillars",
                ArenaBiomeKind::CrystalFields => "crystal_fields",
                ArenaBiomeKind::MazeCorridors => "maze_corridors",
                ArenaBiomeKind::HazardBelts => "hazard_belts",
            };
            let entry = accum.entry(bname).or_insert((0, 0, 0, 0, 0));
            entry.0 += 1;
            for &c in &chunk.cells {
                match CellKind::from_u8(c) {
                    CellKind::Obstacle => entry.1 += 1,
                    CellKind::Hazard => entry.2 += 1,
                    CellKind::Pickup => entry.3 += 1,
                    _ => entry.4 += 1,
                }
            }
        }
    }

    let mut rows = Vec::with_capacity(accum.len());
    for (biome, (chunks, obs, haz, pic, emp)) in accum {
        let total = chunks * per_chunk;
        let trav = if total > 0 {
            ((emp + pic) as f64 / total as f64) * 100.0
        } else {
            100.0
        };
        rows.push(BiomeCensusRow {
            biome: biome.to_string(),
            chunks_sampled: chunks,
            total_cells: total,
            obstacle_cells: obs,
            hazard_cells: haz,
            pickup_cells: pic,
            empty_cells: emp,
            traversable_pct: trav,
        });
    }
    rows
}
