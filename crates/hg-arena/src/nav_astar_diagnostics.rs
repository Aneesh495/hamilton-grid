//! Comparative bounded-horizon A* vs greedy navigation diagnostics across
//! procedurally generated InfiniteArena biomes (`MazeCorridors`, `RuinedPillars`, `HazardBelts`).

use crate::biome::{ArenaBiomeKind, ProceduralArenaSpec, ARENA_CHUNK_DIM};
use crate::chunk_cache::ArenaChunkCache;
use crate::nav_planner::choose_arena_astar_dir;
use hg_core::{CellKind, DeterministicRng, Dir, RngKind, WorldPos};
use hg_replay::{json_obj, JsonValue};
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub struct ArenaNavBenchmarkRow {
    pub start_chunk: (i32, i32),
    pub biome: String,
    pub steps_attempted: u64,
    pub steps_survived: u64,
    pub foods_collected: u64,
    pub mean_manhattan_to_food: f64,
}

impl ArenaNavBenchmarkRow {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            (
                "start_chunk",
                JsonValue::Array(vec![
                    JsonValue::Number(self.start_chunk.0 as f64),
                    JsonValue::Number(self.start_chunk.1 as f64),
                ]),
            ),
            ("biome", JsonValue::String(self.biome.clone())),
            (
                "steps_attempted",
                JsonValue::Number(self.steps_attempted as f64),
            ),
            (
                "steps_survived",
                JsonValue::Number(self.steps_survived as f64),
            ),
            (
                "foods_collected",
                JsonValue::Number(self.foods_collected as f64),
            ),
            (
                "mean_manhattan_to_food",
                JsonValue::Number(self.mean_manhattan_to_food),
            ),
        ])
    }
}

pub fn benchmark_arena_nav_across_biomes(seed: u64) -> Vec<ArenaNavBenchmarkRow> {
    let probe_chunks = [(0, 0), (4, 0), (0, 4), (4, 4), (8, -4)];
    let mut rows = Vec::with_capacity(probe_chunks.len());

    for &(cx, cy) in &probe_chunks {
        let spec = ProceduralArenaSpec {
            seed,
            safe_origin_radius: 4,
            ..ProceduralArenaSpec::default()
        };
        let bname = match spec.biome_at_chunk(cx, cy) {
            ArenaBiomeKind::OpenPlains => "open_plains",
            ArenaBiomeKind::RuinedPillars => "ruined_pillars",
            ArenaBiomeKind::CrystalFields => "crystal_fields",
            ArenaBiomeKind::MazeCorridors => "maze_corridors",
            ArenaBiomeKind::HazardBelts => "hazard_belts",
        };
        let mut cache = ArenaChunkCache::new(spec, 32);
        let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed ^ ((cx as i64 as u64) << 16));
        let mut head = WorldPos::new(
            (cx as i64) * ARENA_CHUNK_DIM + ARENA_CHUNK_DIM / 2,
            (cy as i64) * ARENA_CHUNK_DIM + ARENA_CHUNK_DIM / 2,
        );
        // Ensure starting neighborhood is clear
        for dy in -1..=1 {
            for dx in -1..=1 {
                cache.set_cell(WorldPos::new(head.x + dx, head.y + dy), CellKind::Empty, 0);
            }
        }
        let mut occupied: BTreeSet<WorldPos> = BTreeSet::new();
        occupied.insert(head);

        let mut food = spawn_clear_food(&mut cache, head, &occupied, &mut rng);
        let mut dir = Dir::Right;
        let mut foods_collected = 0u64;
        let mut steps_survived = 0u64;
        let mut manhattan_sum = 0u64;

        for tick in 1..=600u64 {
            let d = choose_arena_astar_dir(
                head,
                Some(food),
                dir,
                occupied.len(),
                &mut cache,
                &occupied,
                tick,
                256,
            );
            let next = match d {
                Dir::Up => WorldPos::new(head.x, head.y - 1),
                Dir::Right => WorldPos::new(head.x + 1, head.y),
                Dir::Down => WorldPos::new(head.x, head.y + 1),
                Dir::Left => WorldPos::new(head.x - 1, head.y),
            };
            let cell_kind = cache.cell_at(next, tick);
            if cell_kind == CellKind::Obstacle
                || cell_kind == CellKind::Hazard
                || occupied.contains(&next)
            {
                break;
            }
            dir = d;
            head = next;
            steps_survived += 1;
            occupied.insert(head);
            if occupied.len() > 24 {
                if let Some(&first) = occupied.iter().next() {
                    if first != head {
                        occupied.remove(&first);
                    }
                }
            }
            manhattan_sum += head.x.abs_diff(food.x) + head.y.abs_diff(food.y);
            if head == food {
                foods_collected += 1;
                food = spawn_clear_food(&mut cache, head, &occupied, &mut rng);
            }
        }

        rows.push(ArenaNavBenchmarkRow {
            start_chunk: (cx, cy),
            biome: bname.to_string(),
            steps_attempted: 600,
            steps_survived,
            foods_collected,
            mean_manhattan_to_food: if steps_survived > 0 {
                manhattan_sum as f64 / steps_survived as f64
            } else {
                0.0
            },
        });
    }
    rows
}

fn spawn_clear_food(
    cache: &mut ArenaChunkCache,
    head: WorldPos,
    occupied: &BTreeSet<WorldPos>,
    rng: &mut DeterministicRng,
) -> WorldPos {
    for _ in 0..32 {
        let dx = (rng.uniform_u32(25) as i64) - 12;
        let dy = (rng.uniform_u32(25) as i64) - 12;
        if dx == 0 && dy == 0 {
            continue;
        }
        let cand = WorldPos::new(head.x + dx, head.y + dy);
        if !occupied.contains(&cand)
            && matches!(cache.cell_at(cand, 1), CellKind::Empty | CellKind::Pickup)
        {
            return cand;
        }
    }
    WorldPos::new(head.x + 1, head.y)
}
