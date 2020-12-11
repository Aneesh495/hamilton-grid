//! Streaming chunk-cache viewport extractor translating unbounded InfiniteArena
//! coordinates into bounded browser-ready tile patches.

use hg_arena::{ArenaBiomeKind, ArenaChunkCache, ProceduralArenaSpec, ARENA_CHUNK_DIM};
use hg_core::WorldPos;
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct ArenaViewportSlice {
    pub origin_x: i64,
    pub origin_y: i64,
    pub width: u32,
    pub height: u32,
    pub center_biome: String,
    pub chunk_hits: u64,
    pub chunk_misses: u64,
    pub non_empty_cells: Vec<[i64; 3]>,
}

impl ArenaViewportSlice {
    pub fn to_json(&self) -> JsonValue {
        let cells = self
            .non_empty_cells
            .iter()
            .map(|c| {
                JsonValue::Array(vec![
                    JsonValue::Number(c[0] as f64),
                    JsonValue::Number(c[1] as f64),
                    JsonValue::Number(c[2] as f64),
                ])
            })
            .collect();
        json_obj(vec![
            ("origin_x", JsonValue::Number(self.origin_x as f64)),
            ("origin_y", JsonValue::Number(self.origin_y as f64)),
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("center_biome", JsonValue::String(self.center_biome.clone())),
            ("chunk_hits", JsonValue::Number(self.chunk_hits as f64)),
            ("chunk_misses", JsonValue::Number(self.chunk_misses as f64)),
            ("non_empty_cells", JsonValue::Array(cells)),
        ])
    }
}

pub fn sample_arena_viewport(
    seed: u64,
    center: WorldPos,
    vw: u32,
    vh: u32,
) -> ArenaViewportSlice {
    let spec = ProceduralArenaSpec {
        seed,
        ..ProceduralArenaSpec::default()
    };
    let mut cache = ArenaChunkCache::new(spec, 32);
    let w = vw.clamp(8, 96);
    let h = vh.clamp(8, 96);
    let ox = center.x - (w as i64) / 2;
    let oy = center.y - (h as i64) / 2;

    let cx = center.x.div_euclid(ARENA_CHUNK_DIM) as i32;
    let cy = center.y.div_euclid(ARENA_CHUNK_DIM) as i32;
    let center_biome_kind = cache.spec.biome_at_chunk(cx, cy);
    let center_biome = match center_biome_kind {
        ArenaBiomeKind::OpenPlains => "open_plains",
        ArenaBiomeKind::RuinedPillars => "ruined_pillars",
        ArenaBiomeKind::CrystalFields => "crystal_fields",
        ArenaBiomeKind::MazeCorridors => "maze_corridors",
        ArenaBiomeKind::HazardBelts => "hazard_belts",
    }
    .to_string();

    let mut non_empty = Vec::new();
    for dy in 0..(h as i64) {
        for dx in 0..(w as i64) {
            let wx = ox + dx;
            let wy = oy + dy;
            let k = cache.cell_at(WorldPos::new(wx, wy), 1) as u8;
            if k != 0 {
                non_empty.push([wx, wy, k as i64]);
            }
        }
    }

    ArenaViewportSlice {
        origin_x: ox,
        origin_y: oy,
        width: w,
        height: h,
        center_biome,
        chunk_hits: cache.cache_hits,
        chunk_misses: cache.cache_misses,
        non_empty_cells: non_empty,
    }
}
