//! Bounded-horizon A* + hazard clearance navigator for the unbounded InfiniteArena.

use crate::chunk_cache::ArenaChunkCache;
use hg_core::{CellKind, Dir, WorldPos};
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::cmp::Reverse;

pub fn choose_arena_astar_dir(
    head: WorldPos,
    goal: Option<WorldPos>,
    current_dir: Dir,
    body_len: usize,
    cache: &mut ArenaChunkCache,
    occupied_snake: &BTreeSet<WorldPos>,
    tick: u64,
    max_expansions: usize,
) -> Dir {
    let reverse = if body_len >= 2 {
        Some(current_dir.opposite())
    } else {
        None
    };

    if let Some(target) = goal {
        if let Some(first_dir) =
            bounded_astar(head, target, reverse, cache, occupied_snake, tick, max_expansions)
        {
            return first_dir;
        }
    }

    // Fallback: evaluate immediate safe directions maximizing open 2-step escape degree
    let mut best_dir = current_dir;
    let mut best_score = i64::MIN;
    for d in Dir::ALL {
        if Some(d) == reverse {
            continue;
        }
        let cand = head.step_unbounded(d);
        if !is_world_passable(cand, cache, occupied_snake, tick) {
            continue;
        }
        let mut free_nbs = 0i64;
        for nd in Dir::ALL {
            let nn = cand.step_unbounded(nd);
            if is_world_passable(nn, cache, occupied_snake, tick) {
                free_nbs += 1;
            }
        }
        let dist_penalty = goal.map(|g| cand.manhattan(g) as i64).unwrap_or(0);
        let score = free_nbs * 32 - dist_penalty + if d == current_dir { 2 } else { 0 };
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

fn is_world_passable(
    pos: WorldPos,
    cache: &mut ArenaChunkCache,
    occupied_snake: &BTreeSet<WorldPos>,
    tick: u64,
) -> bool {
    if occupied_snake.contains(&pos) {
        return false;
    }
    let k = cache.cell_at(pos, tick);
    k != CellKind::Obstacle && k != CellKind::Hazard
}

fn bounded_astar(
    start: WorldPos,
    goal: WorldPos,
    reverse: Option<Dir>,
    cache: &mut ArenaChunkCache,
    occupied_snake: &BTreeSet<WorldPos>,
    tick: u64,
    max_expansions: usize,
) -> Option<Dir> {
    if start == goal {
        return None;
    }
    let mut open: BinaryHeap<Reverse<(u64, u64, i64, i64)>> = BinaryHeap::new();
    let mut g_score: BTreeMap<WorldPos, u64> = BTreeMap::new();
    let mut came_from: BTreeMap<WorldPos, (WorldPos, Dir)> = BTreeMap::new();

    g_score.insert(start, 0);
    open.push(Reverse((start.manhattan(goal), 0, start.x, start.y)));

    let mut expansions = 0usize;
    while let Some(Reverse((_, g_u, ux, uy))) = open.pop() {
        let u = WorldPos::new(ux, uy);
        if u == goal {
            let mut cur = goal;
            while let Some(&(prev, d)) = came_from.get(&cur) {
                if prev == start {
                    return Some(d);
                }
                cur = prev;
            }
            return None;
        }
        expansions += 1;
        if expansions > max_expansions {
            break;
        }
        if g_u > *g_score.get(&u).unwrap_or(&u64::MAX) {
            continue;
        }

        for d in Dir::ALL {
            if u == start && Some(d) == reverse {
                continue;
            }
            let v = u.step_unbounded(d);
            if v != goal && !is_world_passable(v, cache, occupied_snake, tick) {
                continue;
            }
            let ng = g_u + 1;
            if ng < *g_score.get(&v).unwrap_or(&u64::MAX) {
                g_score.insert(v, ng);
                came_from.insert(v, (u, d));
                let f = ng + v.manhattan(goal);
                open.push(Reverse((f, ng, v.x, v.y)));
            }
        }
    }
    None
}
