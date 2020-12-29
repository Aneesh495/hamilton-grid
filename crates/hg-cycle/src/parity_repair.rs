//! Minimal checkerboard parity-defect repair calculator restoring bipartite
//! balance (`even == odd`) on odd-by-odd or obstacle-imbalanced grids via minimal
//! majority-color boundary cell blocking.

use crate::graph_solver::{analyze_graph_topology, GraphTopologyReport};
use hg_core::GridPos;

#[derive(Debug, Clone)]
pub struct ParityRepairPlan {
    pub width: u32,
    pub height: u32,
    pub initial_even: usize,
    pub initial_odd: usize,
    pub imbalance: isize,
    pub evicted_cells: Vec<u32>,
    pub post_repair_report: GraphTopologyReport,
    pub parity_restored: bool,
}

/// Computes a minimal set of border or isolated cells of the majority bipartite color
/// whose conversion into blocked cells restores `bipartite_even_count == bipartite_odd_count`
/// without creating disconnected components or dead-end degree-1 spikes when avoidable.
pub fn compute_minimal_parity_repair(
    width: u32,
    height: u32,
    wrap: bool,
    initial_blocked: &[bool],
) -> ParityRepairPlan {
    let n = (width as usize) * (height as usize);
    let mut blocked = vec![false; n];
    for i in 0..n.min(initial_blocked.len()) {
        blocked[i] = initial_blocked[i];
    }

    let before = analyze_graph_topology(width, height, wrap, &blocked, None);
    let diff = (before.bipartite_even_count as isize) - (before.bipartite_odd_count as isize);
    let mut evicted_cells = Vec::new();

    if diff != 0 {
        let target_parity: u32 = if diff > 0 { 0 } else { 1 };
        let needed = diff.unsigned_abs();

        // Candidate eviction order: prefer perimeter corners first so connectivity & interior degree stay maximal
        let mut candidates: Vec<(u32, u32)> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let idx = (y * width + x) as usize;
                if blocked[idx] {
                    continue;
                }
                if ((x + y) & 1) != target_parity {
                    continue;
                }
                let on_edge_x = x == 0 || x + 1 == width;
                let on_edge_y = y == 0 || y + 1 == height;
                let priority = match (on_edge_x, on_edge_y) {
                    (true, true) => 0u32,  // corner first!
                    (true, false) | (false, true) => 1u32,
                    (false, false) => 2u32,
                };
                candidates.push((priority, idx as u32));
            }
        }
        candidates.sort_unstable();

        for (_, cell) in candidates {
            if evicted_cells.len() >= needed {
                break;
            }
            // Tentatively block cell and verify we do not create disconnected pockets or new dead-end spikes
            blocked[cell as usize] = true;
            let probe = analyze_graph_topology(width, height, wrap, &blocked, None);
            let p_diff =
                (probe.bipartite_even_count as isize) - (probe.bipartite_odd_count as isize);
            if probe.connected_components <= before.connected_components.max(1)
                && probe.dead_end_vertices <= before.dead_end_vertices
                && p_diff.unsigned_abs() < diff.unsigned_abs()
            {
                evicted_cells.push(cell);
            } else {
                blocked[cell as usize] = false;
            }
        }
    }

    let start_hint = (0..n).find(|&i| !blocked[i]).map(|i| i as u32);
    let after = analyze_graph_topology(width, height, wrap, &blocked, start_hint);
    let parity_restored = after.bipartite_even_count == after.bipartite_odd_count
        && after.connected_components <= 1;

    ParityRepairPlan {
        width,
        height,
        initial_even: before.bipartite_even_count,
        initial_odd: before.bipartite_odd_count,
        imbalance: diff,
        evicted_cells,
        post_repair_report: after,
        parity_restored,
    }
}

pub fn describe_repair_coords(plan: &ParityRepairPlan) -> Vec<(u32, u32)> {
    plan.evicted_cells
        .iter()
        .map(|&idx| {
            let gp = GridPos::from_index(idx, plan.width);
            (gp.x, gp.y)
        })
        .collect()
}
