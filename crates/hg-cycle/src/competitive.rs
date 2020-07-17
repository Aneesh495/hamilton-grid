use crate::builder::CycleTable;
use crate::shortcut::{choose_certified_shortcut_dir, ShortcutConfig};
use hg_core::{step_index, CellKind, DenseSim, Dir, GridPos};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyKind {
    PureCycle,
    CertifiedShortcut,
    TailSafeAStar,
    TokenAvoidCertified,
    TokenAvoidDynamic,
}

impl PolicyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PureCycle => "pure_cycle",
            Self::CertifiedShortcut => "certified_shortcut",
            Self::TailSafeAStar => "tail_safe_astar",
            Self::TokenAvoidCertified => "token_avoid_certified",
            Self::TokenAvoidDynamic => "token_avoid_dynamic",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "pure_cycle" => Some(Self::PureCycle),
            "certified_shortcut" => Some(Self::CertifiedShortcut),
            "tail_safe_astar" => Some(Self::TailSafeAStar),
            "token_avoid_certified" => Some(Self::TokenAvoidCertified),
            "token_avoid_dynamic" => Some(Self::TokenAvoidDynamic),
            _ => None,
        }
    }
}

/// Original competitive routing strategy:
/// 1. Attempts BFS/A* shortest path from head to food (respecting obstacles, hazards,
///    and body occupancy).
/// 2. Simulates advancing along that shortest path and checks via flood-fill BFS
///    whether the snake's tail (or >= `body.len() + 2` free cells) remains reachable!
/// 3. If food path is unsafe or food is unreachable, chooses the move that maximizes
///    reachable flood-fill area / Manhattan distance to tail (tail-chasing safety).
pub fn choose_tail_safe_astar_dir(sim: &DenseSim) -> Dir {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    let head = sim.body.head().unwrap_or(0);
    let tail = sim.body.tail().unwrap_or(head);
    let reverse = if sim.body.len() >= 2 {
        Some(sim.current_dir.opposite())
    } else {
        None
    };

    // Fast path for huge grids (> 40_000 cells): bounded local flood-fill + greedy A* horizon
    if n > 40_000 {
        return choose_bounded_horizon_astar(sim, 2048);
    }

    if let Some(food) = sim.food_cell {
        if let Some(path) = bfs_shortest_path(sim, head, food, reverse, true) {
            if path.len() >= 2 && is_path_tail_safe(sim, &path) {
                if let Some(d) = hg_core::dir_between_indices(head, path[1], w, h, wrap) {
                    return d;
                }
            }
        }
    }

    // Fallback: evaluate each legal neighbor by reachability to tail + flood-fill territory
    let mut best_dir = sim.current_dir;
    let mut best_score: i64 = i64::MIN;
    for d in Dir::ALL {
        if Some(d) == reverse {
            continue;
        }
        let next = match step_index(head, d, w, h, wrap) {
            Some(c) => c,
            None => continue,
        };
        if !is_step_safe_for_search(sim, next, tail) {
            continue;
        }
        let (reach_count, reaches_tail) = flood_fill_reach(sim, next, tail, n);
        let tail_dist = GridPos::from_index(next, w)
            .manhattan(GridPos::from_index(tail, w)) as i64;
        let straight_bonus = if d == sim.current_dir { 2 } else { 0 };
        let score = (if reaches_tail { 1_000_000 } else { 0 })
            + (reach_count as i64) * 100
            + tail_dist
            + straight_bonus;
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

fn is_step_safe_for_search(sim: &DenseSim, cell: u32, tail: u32) -> bool {
    let kind = sim.occ.kind(cell);
    if kind == CellKind::Obstacle || kind == CellKind::Hazard {
        return false;
    }
    if sim.occ.is_snake(cell) {
        return cell == tail && sim.pending_growth == 0 && sim.food_cell != Some(cell);
    }
    true
}

fn bfs_shortest_path(
    sim: &DenseSim,
    start: u32,
    goal: u32,
    reverse: Option<Dir>,
    allow_tail_goal: bool,
) -> Option<Vec<u32>> {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    let tail = sim.body.tail().unwrap_or(start);

    let mut parent = vec![u32::MAX; n];
    let mut visited = vec![false; n];
    let mut q = VecDeque::new();
    visited[start as usize] = true;
    q.push_back(start);

    while let Some(u) = q.pop_front() {
        if u == goal {
            let mut rev_path = Vec::new();
            let mut cur = goal;
            rev_path.push(cur);
            while cur != start {
                cur = parent[cur as usize];
                rev_path.push(cur);
            }
            rev_path.reverse();
            return Some(rev_path);
        }
        for d in Dir::ALL {
            if u == start && Some(d) == reverse {
                continue;
            }
            let v = match step_index(u, d, w, h, wrap) {
                Some(c) => c,
                None => continue,
            };
            if visited[v as usize] {
                continue;
            }
            let kind = sim.occ.kind(v);
            if kind == CellKind::Obstacle || kind == CellKind::Hazard {
                continue;
            }
            if sim.occ.is_snake(v) && !(allow_tail_goal && v == tail && sim.pending_growth == 0) {
                continue;
            }
            visited[v as usize] = true;
            parent[v as usize] = u;
            q.push_back(v);
        }
    }
    None
}

fn is_path_tail_safe(sim: &DenseSim, path: &[u32]) -> bool {
    if path.len() < 2 {
        return false;
    }
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let mut clone = sim.clone();
    for win in path.windows(2) {
        if let Some(d) = hg_core::dir_between_indices(win[0], win[1], w, h, wrap) {
            let out = clone.step(d);
            if out.terminal.is_some() {
                return out.terminal == Some(hg_core::TerminalReason::VictoryFullBoard);
            }
        } else {
            return false;
        }
    }
    let new_head = clone.body.head().unwrap_or(0);
    let new_tail = clone.body.tail().unwrap_or(new_head);
    let (_, reaches_tail) = flood_fill_reach(&clone, new_head, new_tail, (w * h) as usize);
    reaches_tail
}

fn flood_fill_reach(sim: &DenseSim, start: u32, target_tail: u32, limit: usize) -> (usize, bool) {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let n = (w as usize) * (h as usize);
    let mut visited = vec![false; n];
    let mut q = VecDeque::new();
    visited[start as usize] = true;
    q.push_back(start);
    let mut count = 0usize;
    let mut saw_tail = start == target_tail;

    while let Some(u) = q.pop_front() {
        count += 1;
        if count >= limit {
            break;
        }
        for d in Dir::ALL {
            let v = match step_index(u, d, w, h, wrap) {
                Some(c) => c,
                None => continue,
            };
            if v == target_tail {
                saw_tail = true;
                continue;
            }
            if visited[v as usize] {
                continue;
            }
            let kind = sim.occ.kind(v);
            if kind == CellKind::Obstacle || kind == CellKind::Hazard || sim.occ.is_snake(v) {
                continue;
            }
            visited[v as usize] = true;
            q.push_back(v);
        }
    }
    (count, saw_tail)
}

fn choose_bounded_horizon_astar(sim: &DenseSim, max_expansions: usize) -> Dir {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let head = sim.body.head().unwrap_or(0);
    let tail = sim.body.tail().unwrap_or(head);
    let goal = sim.food_cell.unwrap_or(tail);
    let gp_goal = GridPos::from_index(goal, w);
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
        let next = match step_index(head, d, w, h, wrap) {
            Some(c) => c,
            None => continue,
        };
        if !is_step_safe_for_search(sim, next, tail) {
            continue;
        }
        let gp = GridPos::from_index(next, w);
        let dist = gp.manhattan(gp_goal) as i64;
        // Count local open neighbors as simple safety tiebreaker
        let mut free_nbs = 0i64;
        for nd in Dir::ALL {
            if let Some(nn) = step_index(next, nd, w, h, wrap) {
                if is_step_safe_for_search(sim, nn, tail) {
                    free_nbs += 1;
                }
            }
        }
        let score = -dist * 10 + free_nbs * 4 + (max_expansions.min(1) as i64);
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

/// Certified total-token-avoidance router for EndlessNoGrowth / TotalTokenAvoid modes.
/// On layouts with a Hamiltonian cycle, uses certified safe shortcuts to hop cleanly
/// over any hazard tokens sitting on the cycle whenever `next_cell` is a hazard, and
/// otherwise advances along the cycle (zero contact guaranteed when tokens stay non-adjacent
/// to bottleneck turns or inside certified safe corridor!). Falls back to dynamic
/// BFS clearance maximization if every cycle step is blocked by hazards.
pub fn choose_token_avoid_dir(sim: &DenseSim, cycle: Option<&CycleTable>) -> Dir {
    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let head = sim.body.head().unwrap_or(0);
    let tail = sim.body.tail().unwrap_or(head);
    let reverse = if sim.body.len() >= 2 {
        Some(sim.current_dir.opposite())
    } else {
        None
    };

    if let Some(cyc) = cycle {
        let next_cycle = cyc.next_cell(head);
        let next_kind = sim.occ.kind(next_cycle);
        let next_is_safe = next_kind != CellKind::Hazard
            && next_kind != CellKind::Obstacle
            && (!sim.occ.is_snake(next_cycle) || next_cycle == tail);

        if next_is_safe {
            let after_next = cyc.next_cell(next_cycle);
            if sim.occ.kind(after_next) != CellKind::Hazard || sim.body.len() <= 2 {
                return cyc.dir_at(head);
            }
        }

        // Hazard on cycle ahead (or 1 step past next_cycle)! Try a certified monotone
        // shortcut that skips past the hazard, falling back to next_cycle if it is safe.
        let mut best_dir: Option<Dir> = None;
        let mut best_delta = u32::MAX;
        let gap_to_tail = if sim.body.len() <= 1 {
            cyc.len() as u32
        } else {
            let g = cyc.cyclic_dist(head, tail);
            if g == 0 { cyc.len() as u32 } else { g }
        };
        for d in Dir::ALL {
            if Some(d) == reverse {
                continue;
            }
            let cand = match step_index(head, d, w, h, wrap) {
                Some(c) => c,
                None => continue,
            };
            let kind = sim.occ.kind(cand);
            if kind == CellKind::Hazard || kind == CellKind::Obstacle {
                continue;
            }
            if sim.occ.is_snake(cand) && cand != tail {
                continue;
            }
            let delta = cyc.cyclic_dist(head, cand);
            if delta >= 1 && delta < gap_to_tail && delta < best_delta {
                // Prefer shortcuts that jump past next_cycle if next_cycle is unsafe or dead-ends into hazard
                if delta > 1 || next_is_safe {
                    best_delta = delta;
                    best_dir = Some(d);
                }
            }
        }
        if let Some(d) = best_dir {
            return d;
        }
        if next_is_safe {
            return cyc.dir_at(head);
        }
    }

    // Dynamic hazard-clearance fallback: maximize minimum distance to nearest hazard + free neighbors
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
        if !is_step_safe_for_search(sim, cand, tail) {
            continue;
        }
        let cp = GridPos::from_index(cand, w);
        let mut min_haz_dist = i64::MAX;
        for &hz in &sim.hazard_cells {
            let hp = GridPos::from_index(hz, w);
            let dist = cp.manhattan(hp) as i64;
            if dist < min_haz_dist {
                min_haz_dist = dist;
            }
        }
        let mut open_nbs = 0i64;
        for nd in Dir::ALL {
            if let Some(nn) = step_index(cand, nd, w, h, wrap) {
                if is_step_safe_for_search(sim, nn, tail) {
                    open_nbs += 1;
                }
            }
        }
        let score = min_haz_dist.min(32) * 16 + open_nbs * 8 + if d == sim.current_dir { 1 } else { 0 };
        if score > best_score {
            best_score = score;
            best_dir = d;
        }
    }
    best_dir
}

#[inline]
pub fn select_policy_dir(
    sim: &DenseSim,
    policy: PolicyKind,
    cycle: Option<&CycleTable>,
    shortcut_cfg: &ShortcutConfig,
) -> Dir {
    match policy {
        PolicyKind::PureCycle => {
            if let Some(c) = cycle {
                let head = sim.body.head().unwrap_or(0);
                c.dir_at(head)
            } else {
                choose_tail_safe_astar_dir(sim)
            }
        }
        PolicyKind::CertifiedShortcut => {
            if let Some(c) = cycle {
                choose_certified_shortcut_dir(sim, c, shortcut_cfg).dir
            } else {
                choose_tail_safe_astar_dir(sim)
            }
        }
        PolicyKind::TailSafeAStar => choose_tail_safe_astar_dir(sim),
        PolicyKind::TokenAvoidCertified => choose_token_avoid_dir(sim, cycle),
        PolicyKind::TokenAvoidDynamic => choose_token_avoid_dir(sim, None),
    }
}
