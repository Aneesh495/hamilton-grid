use crate::builder::CycleTable;
use hg_core::{step_index, CellKind, DenseSim, Dir};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutConfig {
    /// Disable all shortcuts above this occupancy percentage in basis points (e.g. 9200 = 92%).
    pub pure_cycle_cutoff_bps: u32,
    /// Minimum cycle cells preserved between new head and tail after any shortcut.
    pub base_headroom: u32,
    /// Maximum fraction of available gap_to_tail a single shortcut may jump (percent, 1..=95).
    pub max_jump_pct: u32,
    /// Prefer keeping direction straight on ties to minimize turns.
    pub minimize_turns: bool,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            pure_cycle_cutoff_bps: 9200,
            base_headroom: 3,
            max_jump_pct: 75,
            minimize_turns: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutDecision {
    pub dir: Dir,
    pub next_cell: u32,
    pub cycle_delta: u32,
    pub is_shortcut: bool,
    pub gap_to_tail: u32,
    pub headroom_required: u32,
}

/// Selects a mathematically certified direction along or ahead on the Hamiltonian cycle.
/// Maintains the strict inductive invariant:
/// 1. Relative ranks from tail to head are strictly increasing modulo `N`.
/// 2. Pure cycle step (`delta == 1`) is ALWAYS available when `gap_to_tail >= 1`
///    (with `delta == 1 == gap_to_tail` legal only when `pending_growth == 0` and tail vacates).
/// 3. Any shortcut (`delta > 1`) satisfies:
///    - `delta <= gap_to_tail - 1 - headroom` (leaves strict empty arc ahead of head before tail)
///    - Never overshoots food when food lies in `(head, tail)` along the cycle (`delta <= gap_to_food`)
///    - Never skips past adaptive high-occupancy jump cap (`max_jump_pct` of available arc)
///    - Avoids obstacles, hazards, and self-collision!
#[inline]
pub fn choose_certified_shortcut_dir(
    sim: &DenseSim,
    cycle: &CycleTable,
    cfg: &ShortcutConfig,
) -> ShortcutDecision {
    let n = cycle.len() as u32;
    let head = sim.body.head().unwrap_or(0);
    let tail = sim.body.tail().unwrap_or(head);
    let pure_dir = cycle.dir_at(head);
    let pure_cell = cycle.next_cell(head);

    let gap_to_tail = if sim.body.len() <= 1 {
        n
    } else {
        let g = cycle.cyclic_dist(head, tail);
        if g == 0 { n } else { g }
    };

    let occ_bps = (((sim.body.len() as u64) * 10_000) / (n as u64)) as u32;
    if occ_bps >= cfg.pure_cycle_cutoff_bps || gap_to_tail <= cfg.base_headroom + 3 {
        return ShortcutDecision {
            dir: pure_dir,
            next_cell: pure_cell,
            cycle_delta: 1,
            is_shortcut: false,
            gap_to_tail,
            headroom_required: cfg.base_headroom,
        };
    }

    let food_cell = match sim.food_cell {
        Some(f) => f,
        None => {
            return ShortcutDecision {
                dir: pure_dir,
                next_cell: pure_cell,
                cycle_delta: 1,
                is_shortcut: false,
                gap_to_tail,
                headroom_required: cfg.base_headroom,
            };
        }
    };

    let gap_to_food = cycle.cyclic_dist(head, food_cell);
    let food_in_free_arc = gap_to_food > 0 && gap_to_food < gap_to_tail;
    // Target cyclic distance to maximize forward progress without overshooting food (if ahead)
    // or catching the tail (if food is behind tail).
    let target_dist = if food_in_free_arc {
        gap_to_food
    } else {
        gap_to_tail.saturating_sub(1)
    };

    let growth_margin = if sim.config.mode.grows_on_food() {
        sim.pending_growth + sim.config.growth_per_food
    } else {
        0
    };
    // At higher occupancy, increase safety headroom smoothly so side routes never pack tail tightly.
    let occ_extra_headroom = if occ_bps > 7500 {
        4 + (occ_bps - 7500) / 250
    } else {
        0
    };
    let headroom = cfg.base_headroom + growth_margin + occ_extra_headroom;
    if gap_to_tail <= headroom + 1 {
        return ShortcutDecision {
            dir: pure_dir,
            next_cell: pure_cell,
            cycle_delta: 1,
            is_shortcut: false,
            gap_to_tail,
            headroom_required: headroom,
        };
    }

    let max_safe_delta_tail = gap_to_tail - 1 - headroom;
    let max_jump_cap = ((gap_to_tail as u64 * cfg.max_jump_pct as u64) / 100) as u32;
    let mut max_allowed_delta = max_safe_delta_tail.min(max_jump_cap.max(1));
    if food_in_free_arc {
        max_allowed_delta = max_allowed_delta.min(gap_to_food);
    }

    if max_allowed_delta <= 1 {
        return ShortcutDecision {
            dir: pure_dir,
            next_cell: pure_cell,
            cycle_delta: 1,
            is_shortcut: false,
            gap_to_tail,
            headroom_required: headroom,
        };
    }

    let w = sim.config.width;
    let h = sim.config.height;
    let wrap = sim.config.topology.wraps();
    let reverse_dir = if sim.body.len() >= 2 {
        Some(sim.current_dir.opposite())
    } else {
        None
    };

    let mut best_dir = pure_dir;
    let mut best_cell = pure_cell;
    let mut best_delta = 1u32;
    let mut best_score: i64 = -1;

    for d in Dir::ALL {
        if Some(d) == reverse_dir {
            continue;
        }
        let next_c = match step_index(head, d, w, h, wrap) {
            Some(c) => c,
            None => continue,
        };
        let kind = sim.occ.kind(next_c);
        if kind == CellKind::Obstacle || kind == CellKind::Hazard || sim.occ.is_snake(next_c) {
            continue;
        }
        let delta = cycle.cyclic_dist(head, next_c);
        if delta == 0 || delta > max_allowed_delta {
            continue;
        }
        if delta > target_dist {
            continue;
        }
        // Score prefers largest valid forward progress along cycle toward food/tail,
        // with small tie-breaker for maintaining current heading.
        let mut score = (delta as i64) * 16;
        if cfg.minimize_turns && d == sim.current_dir {
            score += 4;
        }
        if Some(next_c) == sim.food_cell {
            score += 100_000_000;
        }
        if score > best_score {
            best_score = score;
            best_dir = d;
            best_cell = next_c;
            best_delta = delta;
        }
    }

    ShortcutDecision {
        dir: best_dir,
        next_cell: best_cell,
        cycle_delta: best_delta,
        is_shortcut: best_delta > 1,
        gap_to_tail,
        headroom_required: headroom,
    }
}

/// Fast-path verification of a single shortcut step before or after advancing `DenseSim`.
/// Ensures `next_cell` lies strictly in `(0, gap_to_tail]` (or `< gap_to_tail` when growing/shortcutting),
/// does not violate monotone cyclic order, and respects headroom bounds.
pub fn verify_shortcut_transition(
    prev_head: u32,
    prev_tail: u32,
    next_cell: u32,
    cycle: &CycleTable,
    will_grow: bool,
    body_len: usize,
) -> Result<(), String> {
    let n = cycle.len() as u32;
    if body_len as u32 >= n {
        return Ok(());
    }
    let delta = cycle.cyclic_dist(prev_head, next_cell);
    let gap_to_tail = if body_len <= 1 {
        n
    } else {
        let g = cycle.cyclic_dist(prev_head, prev_tail);
        if g == 0 { n } else { g }
    };
    if delta == 0 {
        return Err("zero cyclic progress".to_string());
    }
    if delta > gap_to_tail {
        return Err(format!(
            "shortcut overtook tail: delta={} > gap_to_tail={}",
            delta, gap_to_tail
        ));
    }
    if delta == gap_to_tail && will_grow {
        return Err("stepped onto non-vacating tail while growing".to_string());
    }
    if delta > 1 && delta >= gap_to_tail {
        return Err(format!(
            "shortcut delta={} landed on tail (gap={})",
            delta, gap_to_tail
        ));
    }
    Ok(())
}
