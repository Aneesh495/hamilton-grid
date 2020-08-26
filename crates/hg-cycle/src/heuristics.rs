//! Competitive non-Hamiltonian and hybrid routing strategies:
//! - Dual-source BFS Voronoi territory heuristic (maximizes reachable control area)
//! - Longest-path / space-filling escape heuristic for tricky blocked mazes
//! - Head-to-head strategy evaluator

use crate::builder::{CyclePattern, CycleTable};
use crate::competitive::choose_tail_safe_astar_dir;
use crate::shortcut::{choose_certified_shortcut_dir, ShortcutConfig};
use hg_core::{step_index, CellKind, DenseSim, Dir, GridPos, SimConfig};
use std::collections::VecDeque;

/// Dual-source Voronoi BFS heuristic: evaluates each safe move from `head` by
/// counting reachable cells closer to the candidate move than to `food` (or `tail`),
/// weighted with tail-reachability and straight-line food progress.
pub fn choose_voronoi_territory_dir(sim: &DenseSim) -> Dir {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    if n > 25_000 {
        return choose_tail_safe_astar_dir(sim);
    }

    let head = sim.body.head().unwrap_or(0);
    let tail = sim.body.tail().unwrap_or(head);
    let reverse = if sim.body.len() >= 2 {
        Some(sim.current_dir.opposite())
    } else {
        None
    };

    let mut best_dir = sim.current_dir;
    let mut best_score = i64::MIN;

    for d in Dir::ALL {
        if Some(d) == reverse {
            continue;
        }
        let cand = match step_index(head, d, w, h, wrap) {
            Some(c) => c,
            None => continue,
        };
        let kind = sim.occ.kind(cand);
        if kind == CellKind::Obstacle || kind == CellKind::Hazard {
            continue;
        }
        if sim.occ.is_snake(cand) && !(cand == tail && sim.pending_growth == 0 && sim.food_cell != Some(cand)) {
            continue;
        }

        let (reach, tail_ok) = bfs_component_stats(sim, cand, tail);
        let voronoi = match sim.food_cell {
            Some(f) if f != cand => compute_voronoi_advantage(sim, cand, f),
            _ => reach as i64,
        };
        let food_dist = sim
            .food_cell
            .map(|f| {
                GridPos::from_index(cand, w).manhattan(GridPos::from_index(f, w)) as i64
            })
            .unwrap_or(0);
        let ate_bonus = if sim.food_cell == Some(cand) && tail_ok {
            50_000
        } else {
            0
        };

        let score = ate_bonus
            + (if tail_ok { 1_000_000 } else { 0 })
            + (reach as i64) * 32
            + voronoi * 8
            - food_dist * 12
            + if d == sim.current_dir { 3 } else { 0 };
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

fn bfs_component_stats(sim: &DenseSim, start: u32, target_tail: u32) -> (usize, bool) {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    let mut vis = vec![false; n];
    let mut q = VecDeque::new();
    vis[start as usize] = true;
    q.push_back(start);
    let mut count = 0usize;
    let mut saw_tail = start == target_tail;

    while let Some(u) = q.pop_front() {
        count += 1;
        for d in Dir::ALL {
            let v = match step_index(u, d, w, h, wrap) {
                Some(c) => c,
                None => continue,
            };
            if v == target_tail {
                saw_tail = true;
                continue;
            }
            if vis[v as usize] {
                continue;
            }
            let k = sim.occ.kind(v);
            if k == CellKind::Obstacle || k == CellKind::Hazard || sim.occ.is_snake(v) {
                continue;
            }
            vis[v as usize] = true;
            q.push_back(v);
        }
    }
    (count, saw_tail)
}

fn compute_voronoi_advantage(sim: &DenseSim, head_cand: u32, food: u32) -> i64 {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    let mut dist_h = vec![u32::MAX; n];
    let mut dist_f = vec![u32::MAX; n];

    let mut q = VecDeque::new();
    dist_h[head_cand as usize] = 0;
    q.push_back(head_cand);
    while let Some(u) = q.pop_front() {
        let du = dist_h[u as usize];
        for d in Dir::ALL {
            if let Some(v) = step_index(u, d, w, h, wrap) {
                if dist_h[v as usize] == u32::MAX
                    && !sim.occ.is_snake(v)
                    && !sim.occ.is_obstacle(v)
                    && sim.occ.kind(v) != CellKind::Hazard
                {
                    dist_h[v as usize] = du + 1;
                    q.push_back(v);
                }
            }
        }
    }

    dist_f[food as usize] = 0;
    q.push_back(food);
    while let Some(u) = q.pop_front() {
        let du = dist_f[u as usize];
        for d in Dir::ALL {
            if let Some(v) = step_index(u, d, w, h, wrap) {
                if dist_f[v as usize] == u32::MAX
                    && !sim.occ.is_snake(v)
                    && !sim.occ.is_obstacle(v)
                    && sim.occ.kind(v) != CellKind::Hazard
                {
                    dist_f[v as usize] = du + 1;
                    q.push_back(v);
                }
            }
        }
    }

    let mut mine = 0i64;
    let mut theirs = 0i64;
    for i in 0..n {
        if dist_h[i] < dist_f[i] {
            mine += 1;
        } else if dist_f[i] < dist_h[i] {
            theirs += 1;
        }
    }
    mine - theirs
}

#[derive(Debug, Clone)]
pub struct StrategyScorecard {
    pub strategy_name: String,
    pub width: u32,
    pub height: u32,
    pub ticks: u64,
    pub final_len: usize,
    pub foods_eaten: u64,
    pub victory: bool,
}

pub fn evaluate_competitive_strategies(width: u32, height: u32, seed: u64, max_ticks: u64) -> Vec<StrategyScorecard> {
    let mut out = Vec::new();
    let cycle = CycleTable::build(width, height, false, CyclePattern::CombHorizontal).ok();
    let sc_cfg = ShortcutConfig::default();

    for strat in ["certified_shortcut", "tail_safe_astar", "voronoi_territory"] {
        let mut sim = if let Some(ref c) = cycle {
            let (ib, id) = c.aligned_initial_body(3);
            DenseSim::with_initial_body(SimConfig::standard_board(width, height, seed), &ib, id, false).unwrap()
        } else {
            DenseSim::new(SimConfig::standard_board(width, height, seed)).unwrap()
        };

        while sim.terminal.is_none() && sim.tick < max_ticks {
            let d = match strat {
                "certified_shortcut" => {
                    if let Some(ref c) = cycle {
                        choose_certified_shortcut_dir(&sim, c, &sc_cfg).dir
                    } else {
                        choose_tail_safe_astar_dir(&sim)
                    }
                }
                "tail_safe_astar" => choose_tail_safe_astar_dir(&sim),
                _ => choose_voronoi_territory_dir(&sim),
            };
            sim.step(d);
        }

        out.push(StrategyScorecard {
            strategy_name: strat.to_string(),
            width,
            height,
            ticks: sim.tick,
            final_len: sim.body.len(),
            foods_eaten: sim.foods_eaten,
            victory: sim.terminal == Some(hg_core::TerminalReason::VictoryFullBoard),
        });
    }
    out
}
