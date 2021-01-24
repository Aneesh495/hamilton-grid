//! BFS obstacle & wall clearance distance transform computing maximum plaza radius
//! and tight tunnel prevalence over finite grids.

use hg_core::{step_index, Dir};
use hg_replay::{json_obj, JsonValue};
use std::collections::VecDeque;

#[derive(Debug, Clone)]
pub struct ClearanceMapSummary {
    pub width: u32,
    pub height: u32,
    pub max_clearance: u32,
    pub mean_clearance: f64,
    pub tight_tunnel_cells: usize,
    pub wide_plaza_cells: usize,
}

impl ClearanceMapSummary {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("max_clearance", JsonValue::Number(self.max_clearance as f64)),
            ("mean_clearance", JsonValue::Number(self.mean_clearance)),
            (
                "tight_tunnel_cells",
                JsonValue::Number(self.tight_tunnel_cells as f64),
            ),
            (
                "wide_plaza_cells",
                JsonValue::Number(self.wide_plaza_cells as f64),
            ),
        ])
    }
}

/// Multi-source BFS assigning each playable cell its L1 distance to the nearest
/// obstacle cell or board boundary wall (if bounded).
pub fn compute_obstacle_clearance_map(
    width: u32,
    height: u32,
    wrap: bool,
    blocked: &[bool],
) -> (Vec<u32>, ClearanceMapSummary) {
    let n = (width as usize) * (height as usize);
    let mut dist = vec![u32::MAX; n];
    let mut q = VecDeque::new();

    for y in 0..height {
        for x in 0..width {
            let idx = (y * width + x) as usize;
            let is_obs = blocked.get(idx).copied().unwrap_or(false);
            let touches_wall = !wrap && (x == 0 || y == 0 || x + 1 == width || y + 1 == height);
            if is_obs {
                dist[idx] = 0;
                q.push_back(idx as u32);
            } else if touches_wall {
                dist[idx] = 1;
                q.push_back(idx as u32);
            }
        }
    }

    while let Some(u) = q.pop_front() {
        let d_next = dist[u as usize] + 1;
        for dir in Dir::ALL {
            if let Some(v) = step_index(u, dir, width, height, wrap) {
                let vi = v as usize;
                if !blocked.get(vi).copied().unwrap_or(false) && dist[vi] > d_next {
                    dist[vi] = d_next;
                    q.push_back(v);
                }
            }
        }
    }

    let mut max_c = 0u32;
    let mut sum_c = 0u64;
    let mut playable = 0usize;
    let mut tight = 0usize;
    let mut wide = 0usize;

    for d in &dist {
        if *d != u32::MAX && *d > 0 {
            playable += 1;
            sum_c += *d as u64;
            max_c = max_c.max(*d);
            if *d <= 1 {
                tight += 1;
            } else if *d >= 3 {
                wide += 1;
            }
        }
    }

    let summary = ClearanceMapSummary {
        width,
        height,
        max_clearance: max_c,
        mean_clearance: if playable > 0 {
            sum_c as f64 / playable as f64
        } else {
            0.0
        },
        tight_tunnel_cells: tight,
        wide_plaza_cells: wide,
    };
    (dist, summary)
}
