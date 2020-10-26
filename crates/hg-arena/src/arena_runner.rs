//! Streaming runner & memory-cap benchmark for the multi-biome InfiniteArena.

use crate::biome::ProceduralArenaSpec;
use crate::chunk_cache::ArenaChunkCache;
use crate::nav_planner::choose_arena_astar_dir;
use hg_core::{CellKind, DeterministicRng, Dir, RngKind, SparseBodyRing, TerminalReason, WorldPos};
use std::collections::BTreeSet;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct InfiniteArenaSummary {
    pub ticks_executed: u64,
    pub foods_eaten: u64,
    pub pickups_eaten: u64,
    pub final_length: usize,
    pub peak_resident_bytes: usize,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub chunk_evictions: u64,
    pub terminal: Option<TerminalReason>,
    pub wall_secs: f64,
}

pub fn run_infinite_arena_session(
    seed: u64,
    max_ticks: u64,
    max_resident_chunks: usize,
) -> InfiniteArenaSummary {
    let t0 = Instant::now();
    let spec = ProceduralArenaSpec {
        seed,
        ..ProceduralArenaSpec::default()
    };
    let mut cache = ArenaChunkCache::new(spec, max_resident_chunks);
    let mut body = SparseBodyRing::with_capacity(256);
    let mut snake_set = BTreeSet::new();
    let mut rng = DeterministicRng::new(RngKind::Xoroshiro256PlusPlus, seed);

    for i in 0..4i64 {
        let p = WorldPos::new(i, 0);
        let k = if i == 3 {
            CellKind::Head
        } else if i == 0 {
            CellKind::Tail
        } else {
            CellKind::Body
        };
        body.push_head(p);
        snake_set.insert(p);
        cache.set_cell(p, k, 0);
    }

    let mut current_dir = Dir::Right;
    let mut pending_growth = 0u32;
    let mut food = spawn_arena_food(&mut cache, &snake_set, &mut rng, WorldPos::new(3, 0), 0);
    let mut tick = 0u64;
    let mut foods_eaten = 0u64;
    let mut pickups_eaten = 0u64;
    let mut peak_bytes = cache.total_bytes();
    let mut terminal = None;

    for _ in 0..max_ticks {
        let head = body.head().unwrap();
        let dir = choose_arena_astar_dir(
            head,
            food,
            current_dir,
            body.len(),
            &mut cache,
            &snake_set,
            tick,
            256,
        );
        current_dir = if body.len() >= 2 && dir == current_dir.opposite() {
            current_dir
        } else {
            dir
        };
        let next_h = head.step_unbounded(current_dir);
        let cell_k = cache.cell_at(next_h, tick);

        if cell_k == CellKind::Obstacle {
            terminal = Some(TerminalReason::CollisionObstacle);
            break;
        }
        if cell_k == CellKind::Hazard {
            terminal = Some(TerminalReason::CollisionHazard);
            break;
        }

        let ate_food = food == Some(next_h);
        let ate_pickup = cell_k == CellKind::Pickup;
        let will_grow = pending_growth > 0 || ate_food;
        if !will_grow {
            if let Some(old_t) = body.pop_tail() {
                snake_set.remove(&old_t);
                cache.set_cell(old_t, CellKind::Empty, tick);
            }
        }
        if snake_set.contains(&next_h) {
            terminal = Some(TerminalReason::CollisionSelf);
            break;
        }
        if ate_food {
            foods_eaten += 1;
            pending_growth += 1;
            food = None;
        } else if ate_pickup {
            pickups_eaten += 1;
        }

        cache.set_cell(head, CellKind::Body, tick);
        body.push_head(next_h);
        snake_set.insert(next_h);
        cache.set_cell(next_h, CellKind::Head, tick);

        if pending_growth > 0 {
            pending_growth -= 1;
        }
        if ate_food {
            food = spawn_arena_food(&mut cache, &snake_set, &mut rng, next_h, tick);
        }
        tick += 1;
        let cur_b = cache.total_bytes() + body.byte_size();
        if cur_b > peak_bytes {
            peak_bytes = cur_b;
        }
    }

    InfiniteArenaSummary {
        ticks_executed: tick,
        foods_eaten,
        pickups_eaten,
        final_length: body.len(),
        peak_resident_bytes: peak_bytes,
        cache_hits: cache.cache_hits,
        cache_misses: cache.cache_misses,
        chunk_evictions: cache.evictions,
        terminal,
        wall_secs: t0.elapsed().as_secs_f64(),
    }
}

fn spawn_arena_food(
    cache: &mut ArenaChunkCache,
    snake_set: &BTreeSet<WorldPos>,
    rng: &mut DeterministicRng,
    head: WorldPos,
    tick: u64,
) -> Option<WorldPos> {
    for _ in 0..512 {
        let dx = (rng.uniform_u32(41) as i64) - 20;
        let dy = (rng.uniform_u32(41) as i64) - 20;
        let p = WorldPos::new(head.x + dx, head.y + dy);
        if !snake_set.contains(&p) {
            let k = cache.cell_at(p, tick);
            if k == CellKind::Empty {
                cache.set_cell(p, CellKind::Food, tick);
                return Some(p);
            }
        }
    }
    None
}
