//! Deterministic multi-biome procedural terrain generator for unbounded `(i64, i64)`
//! infinite arena chunks. Uses integer hash noise so any coordinate `(x, y)` evaluates
//! identically across chunk evictions and reloads.

use hg_core::{CellKind, WorldPos};

pub const ARENA_CHUNK_DIM: i64 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArenaBiomeKind {
    OpenPlains,
    RuinedPillars,
    CrystalFields,
    MazeCorridors,
    HazardBelts,
}

impl ArenaBiomeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenPlains => "open_plains",
            Self::RuinedPillars => "ruined_pillars",
            Self::CrystalFields => "crystal_fields",
            Self::MazeCorridors => "maze_corridors",
            Self::HazardBelts => "hazard_belts",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProceduralArenaSpec {
    pub seed: u64,
    pub safe_origin_radius: i64,
    pub obstacle_scale_bps: u16,
    pub hazard_scale_bps: u16,
    pub pickup_scale_bps: u16,
}

impl Default for ProceduralArenaSpec {
    fn default() -> Self {
        Self {
            seed: 20261213,
            safe_origin_radius: 18,
            obstacle_scale_bps: 350,
            hazard_scale_bps: 80,
            pickup_scale_bps: 110,
        }
    }
}

impl ProceduralArenaSpec {
    #[inline]
    pub fn biome_at_chunk(&self, cx: i32, cy: i32) -> ArenaBiomeKind {
        if cx == 0 && cy == 0 {
            return ArenaBiomeKind::OpenPlains;
        }
        let region_x = cx.div_euclid(4) as i64;
        let region_y = cy.div_euclid(4) as i64;
        let h = hash2d(region_x, region_y, self.seed ^ 0xb10e_cafe);
        match h % 5 {
            0 => ArenaBiomeKind::OpenPlains,
            1 => ArenaBiomeKind::RuinedPillars,
            2 => ArenaBiomeKind::CrystalFields,
            3 => ArenaBiomeKind::MazeCorridors,
            _ => ArenaBiomeKind::HazardBelts,
        }
    }

    /// Evaluates static terrain (`Empty`, `Obstacle`, `Pickup`, or `Hazard`) at an unbounded
    /// world coordinate `(pos.x, pos.y)` in O(1) without storing empty chunks.
    pub fn base_terrain_at(&self, pos: WorldPos) -> CellKind {
        if pos.x.abs() <= self.safe_origin_radius && pos.y.abs() <= self.safe_origin_radius {
            return CellKind::Empty;
        }
        let (cx, cy) = pos.chunk_coord(ARENA_CHUNK_DIM);
        let biome = self.biome_at_chunk(cx, cy);
        let h = hash2d(pos.x, pos.y, self.seed);
        let roll = (h % 10_000) as u16;

        match biome {
            ArenaBiomeKind::OpenPlains => {
                if roll < self.pickup_scale_bps / 2 {
                    CellKind::Pickup
                } else {
                    CellKind::Empty
                }
            }
            ArenaBiomeKind::RuinedPillars => {
                let lx = pos.x.rem_euclid(8);
                let ly = pos.y.rem_euclid(8);
                if (lx == 3 || lx == 4) && (ly == 3 || ly == 4) && (h & 3) != 0 {
                    CellKind::Obstacle
                } else if roll < self.pickup_scale_bps {
                    CellKind::Pickup
                } else {
                    CellKind::Empty
                }
            }
            ArenaBiomeKind::CrystalFields => {
                if roll < self.obstacle_scale_bps {
                    CellKind::Obstacle
                } else if roll < self.obstacle_scale_bps + self.pickup_scale_bps * 2 {
                    CellKind::Pickup
                } else {
                    CellKind::Empty
                }
            }
            ArenaBiomeKind::MazeCorridors => {
                let mx = pos.x.rem_euclid(10);
                let my = pos.y.rem_euclid(10);
                if (mx == 0 && my != 4 && my != 5) || (my == 0 && mx != 4 && mx != 5) {
                    if (h & 7) != 0 {
                        CellKind::Obstacle
                    } else {
                        CellKind::Empty
                    }
                } else {
                    CellKind::Empty
                }
            }
            ArenaBiomeKind::HazardBelts => {
                if roll < self.hazard_scale_bps {
                    CellKind::Hazard
                } else if roll < self.hazard_scale_bps + self.obstacle_scale_bps / 2 {
                    CellKind::Obstacle
                } else {
                    CellKind::Empty
                }
            }
        }
    }
}

#[inline(always)]
pub fn hash2d(x: i64, y: i64, seed: u64) -> u64 {
    let mut h = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (y as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ seed;
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^ (h >> 31)
}
