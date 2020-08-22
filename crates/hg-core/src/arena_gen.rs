//! Deterministic procedural obstacle, room, and corridor generation plus
//! BFS connectivity repair so blocked graphs remain single-component playable.

use crate::coords::{step_index, Dir, GridPos, WorldPos};
use crate::occupancy::{CellKind, DenseOccupancy};
use crate::rng::DeterministicRng;
use crate::spec::RngKind;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArenaBiome {
    OpenGrid,
    RoomCorridors,
    PillarFields,
    SparseAsteroids,
}

#[derive(Debug, Clone)]
pub struct ConnectivityRepairReport {
    pub initial_components: usize,
    pub obstacles_removed: usize,
    pub final_components: usize,
    pub dead_ends_opened: usize,
}

/// Generates procedural obstacles on a finite board and repairs any disconnected
/// pockets or dead-ends created around the initial snake so playable space remains connected.
pub fn generate_connected_obstacles(
    occ: &mut DenseOccupancy,
    wrap: bool,
    biome: ArenaBiome,
    density_bps: u16,
    seed: u64,
    protected_head: u32,
) -> ConnectivityRepairReport {
    let w = occ.width;
    let h = occ.height;
    let mut rng = DeterministicRng::new(RngKind::SplitMix64, seed ^ 0xca11_ab1e);

    match biome {
        ArenaBiome::OpenGrid => {}
        ArenaBiome::PillarFields => {
            let step_x = (w / 6).max(4);
            let step_y = (h / 6).max(4);
            for y in (2..h.saturating_sub(2)).step_by(step_y as usize) {
                for x in (2..w.saturating_sub(2)).step_by(step_x as usize) {
                    let c = GridPos::new(x, y).to_index(w);
                    if occ.kind(c) == CellKind::Empty {
                        occ.place_item(c, CellKind::Obstacle);
                    }
                }
            }
        }
        ArenaBiome::RoomCorridors => {
            if w >= 12 && h >= 12 {
                let mid_x = w / 2;
                let mid_y = h / 2;
                for x in 1..w - 1 {
                    if x % 5 != 2 {
                        let c = GridPos::new(x, mid_y).to_index(w);
                        if occ.kind(c) == CellKind::Empty {
                            occ.place_item(c, CellKind::Obstacle);
                        }
                    }
                }
                for y in 1..h - 1 {
                    if y % 5 != 2 {
                        let c = GridPos::new(mid_x, y).to_index(w);
                        if occ.kind(c) == CellKind::Empty {
                            occ.place_item(c, CellKind::Obstacle);
                        }
                    }
                }
            }
        }
        ArenaBiome::SparseAsteroids => {
            let target = ((occ.total_cells() as u64) * (density_bps.min(2500) as u64) / 10_000) as usize;
            let mut placed = 0usize;
            let mut tries = 0usize;
            while placed < target && tries < target * 6 + 64 {
                tries += 1;
                if let Some(c) = occ.free_pool.sample_uniform(&mut rng) {
                    occ.place_item(c, CellKind::Obstacle);
                    placed += 1;
                } else {
                    break;
                }
            }
        }
    }

    repair_obstacle_connectivity(occ, wrap, protected_head)
}

pub fn repair_obstacle_connectivity(
    occ: &mut DenseOccupancy,
    wrap: bool,
    protected_seed: u32,
) -> ConnectivityRepairReport {
    let w = occ.width;
    let h = occ.height;
    let n = occ.total_cells() as usize;

    // Step 1: Open degree-0 or degree-1 dead-end cells by clearing one adjacent obstacle
    let mut dead_ends_opened = 0usize;
    let mut obstacles_removed = 0usize;
    for idx in 0..n {
        if occ.is_obstacle(idx as u32) {
            continue;
        }
        let mut open_deg = 0usize;
        let mut obs_nb = None;
        for d in Dir::ALL {
            if let Some(nb) = step_index(idx as u32, d, w, h, wrap) {
                if occ.is_obstacle(nb) {
                    obs_nb = Some(nb);
                } else {
                    open_deg += 1;
                }
            }
        }
        if open_deg < 2 {
            if let Some(ob) = obs_nb {
                occ.clear_item(ob);
                obstacles_removed += 1;
                dead_ends_opened += 1;
            }
        }
    }

    // Step 2: Flood-fill from protected_seed and bridge disconnected components
    let initial_components = count_components(occ, wrap);
    let mut current_components = initial_components;
    let mut guard = 0usize;
    while current_components > 1 && guard < 256 {
        guard += 1;
        let comp = bfs_reachable(occ, wrap, protected_seed);
        let mut bridged = false;
        for idx in 0..n {
            if occ.is_obstacle(idx as u32) {
                let mut touches_main = false;
                let mut touches_other = false;
                for d in Dir::ALL {
                    if let Some(nb) = step_index(idx as u32, d, w, h, wrap) {
                        if !occ.is_obstacle(nb) {
                            if comp[nb as usize] {
                                touches_main = true;
                            } else {
                                touches_other = true;
                            }
                        }
                    }
                }
                if touches_main && touches_other {
                    occ.clear_item(idx as u32);
                    obstacles_removed += 1;
                    bridged = true;
                    break;
                }
            }
        }
        if !bridged {
            // Remove any obstacle touching reachable main component to expand frontier
            for idx in 0..n {
                if occ.is_obstacle(idx as u32) {
                    let touches = Dir::ALL.iter().any(|&d| {
                        step_index(idx as u32, d, w, h, wrap)
                            .map(|nb| comp[nb as usize])
                            .unwrap_or(false)
                    });
                    if touches {
                        occ.clear_item(idx as u32);
                        obstacles_removed += 1;
                        break;
                    }
                }
            }
        }
        current_components = count_components(occ, wrap);
    }

    ConnectivityRepairReport {
        initial_components,
        obstacles_removed,
        final_components: current_components,
        dead_ends_opened,
    }
}

fn bfs_reachable(occ: &DenseOccupancy, wrap: bool, start: u32) -> Vec<bool> {
    let w = occ.width;
    let h = occ.height;
    let n = occ.total_cells() as usize;
    let mut vis = vec![false; n];
    if occ.is_obstacle(start) {
        return vis;
    }
    let mut q = VecDeque::new();
    vis[start as usize] = true;
    q.push_back(start);
    while let Some(u) = q.pop_front() {
        for d in Dir::ALL {
            if let Some(v) = step_index(u, d, w, h, wrap) {
                if !vis[v as usize] && !occ.is_obstacle(v) {
                    vis[v as usize] = true;
                    q.push_back(v);
                }
            }
        }
    }
    vis
}

fn count_components(occ: &DenseOccupancy, wrap: bool) -> usize {
    let w = occ.width;
    let h = occ.height;
    let n = occ.total_cells() as usize;
    let mut vis = vec![false; n];
    let mut comps = 0usize;
    let mut q = VecDeque::new();
    for i in 0..n {
        if occ.is_obstacle(i as u32) || vis[i] {
            continue;
        }
        comps += 1;
        vis[i] = true;
        q.push_back(i as u32);
        while let Some(u) = q.pop_front() {
            for d in Dir::ALL {
                if let Some(v) = step_index(u, d, w, h, wrap) {
                    if !vis[v as usize] && !occ.is_obstacle(v) {
                        vis[v as usize] = true;
                        q.push_back(v);
                    }
                }
            }
        }
    }
    comps
}

/// Evaluates whether an unbounded coordinate `(x, y)` in InfiniteChunked arena is an obstacle.
#[inline]
pub fn infinite_chunk_obstacle(pos: WorldPos, seed: u64, density_bps: u16) -> bool {
    if pos.y == 0 && pos.x.abs() <= 16 {
        return false;
    }
    let mut h = (pos.x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (pos.y as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ seed;
    h = (h ^ (h >> 30)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (h % 10_000) < (density_bps as u64)
}
