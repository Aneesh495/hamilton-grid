//! Cycle-preserving 2x2 obstacle carving and local plaquette cycle surgery.
//! By placing obstacles as 2x2 super-cells that do not disconnect the (W/2)x(H/2)
//! super-grid spanning tree, blocked boards retain a mathematically certified
//! Hamiltonian cycle over all remaining playable cells!

use crate::builder::CycleTable;
use hg_core::{are_adjacent, dir_between_indices, GridPos};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct BlockedCycleResult {
    pub width: u32,
    pub height: u32,
    pub blocked_mask: Vec<bool>,
    pub playable_count: usize,
    pub cycle: Vec<u32>,
    pub rank: Vec<u32>,
    pub valid: bool,
}

/// Constructs an obstacle-bearing grid of size `(width, height)` (even dimensions >= 6)
/// with symmetric or user-specified 2x2 super-cell obstacles removed such that the
/// remaining super-cells remain connected, guaranteeing a certified Hamiltonian cycle
/// over all playable cells!
pub fn build_cycle_around_2x2_obstacles(
    width: u32,
    height: u32,
    blocked_super_coords: &[(u32, u32)],
) -> Result<BlockedCycleResult, String> {
    if width < 6 || height < 6 || width % 2 != 0 || height % 2 != 0 {
        return Err("2x2 super-cell obstacle cycle requires even dimensions >= 6".to_string());
    }
    let sw = (width / 2) as usize;
    let sh = (height / 2) as usize;
    let mut super_blocked = vec![false; sw * sh];
    for &(sx, sy) in blocked_super_coords {
        let sux = sx as usize;
        let suy = sy as usize;
        if sux < sw && suy < sh && (sux != 0 || suy != 0) {
            super_blocked[suy * sw + sux] = true;
        }
    }

    // Build BFS spanning tree on active super-cells rooted at (0, 0)
    let mut visited = vec![false; sw * sh];
    let mut tree_edges = vec![0u8; sw * sh];
    let mut q = VecDeque::new();
    visited[0] = true;
    q.push_back(0usize);
    let mut active_super = 0usize;

    while let Some(u) = q.pop_front() {
        active_super += 1;
        let ux = u % sw;
        let uy = u / sw;
        let nbs = [
            (ux + 1 < sw).then(|| (uy * sw + ux + 1, 1u8, 4u8)),
            (uy + 1 < sh).then(|| ((uy + 1) * sw + ux, 2u8, 8u8)),
            (ux > 0).then(|| (uy * sw + ux - 1, 4u8, 1u8)),
            (uy > 0).then(|| ((uy - 1) * sw + ux, 8u8, 2u8)),
        ];
        for item in nbs.into_iter().flatten() {
            let (v, uv_bit, vu_bit) = item;
            if !super_blocked[v] && !visited[v] {
                visited[v] = true;
                tree_edges[u] |= uv_bit;
                tree_edges[v] |= vu_bit;
                q.push_back(v);
            }
        }
    }

    // Any super-cell unreachable from (0,0) becomes blocked so playable graph stays 100% connected
    let mut blocked_mask = vec![false; (width as usize) * (height as usize)];
    for sy in 0..sh {
        for sx in 0..sw {
            if !visited[sy * sw + sx] {
                for dy in 0..2u32 {
                    for dx in 0..2u32 {
                        let gx = (sx as u32) * 2 + dx;
                        let gy = (sy as u32) * 2 + dy;
                        blocked_mask[GridPos::new(gx, gy).to_index(width) as usize] = true;
                    }
                }
            }
        }
    }

    let playable_count = active_super * 4;
    let mut cycle = Vec::with_capacity(playable_count);
    let mut cx = 0u32;
    let mut cy = 0u32;
    for _ in 0..playable_count {
        cycle.push(GridPos::new(cx, cy).to_index(width));
        let sx = (cx / 2) as usize;
        let sy = (cy / 2) as usize;
        let edges = tree_edges[sy * sw + sx];
        let is_r = (cx & 1) == 1;
        let is_b = (cy & 1) == 1;
        match (is_r, is_b) {
            (false, false) => {
                if (edges & 8) != 0 && sy > 0 {
                    cy -= 1;
                } else {
                    cx += 1;
                }
            }
            (true, false) => {
                if (edges & 1) != 0 && sx + 1 < sw {
                    cx += 1;
                } else {
                    cy += 1;
                }
            }
            (true, true) => {
                if (edges & 2) != 0 && sy + 1 < sh {
                    cy += 1;
                } else {
                    cx -= 1;
                }
            }
            (false, true) => {
                if (edges & 4) != 0 && sx > 0 {
                    cx -= 1;
                } else {
                    cy -= 1;
                }
            }
        }
    }

    let mut rank = vec![u32::MAX; (width as usize) * (height as usize)];
    for (i, &c) in cycle.iter().enumerate() {
        rank[c as usize] = i as u32;
    }

    let mut valid = cycle.len() == playable_count;
    for i in 0..cycle.len() {
        let a = cycle[i];
        let b = cycle[(i + 1) % cycle.len()];
        if blocked_mask[a as usize] || !are_adjacent(a, b, width, height, false) {
            valid = false;
            break;
        }
    }

    Ok(BlockedCycleResult {
        width,
        height,
        blocked_mask,
        playable_count,
        cycle,
        rank,
        valid,
    })
}

/// Counts total 90-degree turns in a `CycleTable` (useful for benchmarking geometric smoothness).
pub fn count_cycle_total_turns(table: &CycleTable) -> usize {
    let n = table.cycle.len();
    let mut turns = 0usize;
    for i in 0..n {
        let a = table.cycle[i];
        let b = table.cycle[(i + 1) % n];
        let c = table.cycle[(i + 2) % n];
        let d1 = dir_between_indices(a, b, table.width, table.height, table.wrap);
        let d2 = dir_between_indices(b, c, table.width, table.height, table.wrap);
        if d1 != d2 {
            turns += 1;
        }
    }
    turns
}
