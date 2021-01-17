//! Topological corridor bottleneck & flow-width analyzer measuring 1-cell and 2-cell
//! choke necks along obstructed grids and computing minimum pass width distributions.

use hg_core::{step_index, Dir, GridPos};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct BottleneckProfile {
    pub width: u32,
    pub height: u32,
    pub playable_cells: usize,
    pub degree1_dead_ends: usize,
    pub degree2_corridor_cells: usize,
    pub degree3_junction_cells: usize,
    pub degree4_open_cells: usize,
    pub narrowest_row_gap: u32,
    pub narrowest_col_gap: u32,
    pub choke_coordinates: Vec<(u32, u32)>,
}

impl BottleneckProfile {
    pub fn to_json(&self) -> JsonValue {
        let chokes = self
            .choke_coordinates
            .iter()
            .take(16)
            .map(|&(x, y)| {
                JsonValue::Array(vec![JsonValue::Number(x as f64), JsonValue::Number(y as f64)])
            })
            .collect();
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            (
                "playable_cells",
                JsonValue::Number(self.playable_cells as f64),
            ),
            (
                "degree1_dead_ends",
                JsonValue::Number(self.degree1_dead_ends as f64),
            ),
            (
                "degree2_corridor_cells",
                JsonValue::Number(self.degree2_corridor_cells as f64),
            ),
            (
                "degree3_junction_cells",
                JsonValue::Number(self.degree3_junction_cells as f64),
            ),
            (
                "degree4_open_cells",
                JsonValue::Number(self.degree4_open_cells as f64),
            ),
            (
                "narrowest_row_gap",
                JsonValue::Number(self.narrowest_row_gap as f64),
            ),
            (
                "narrowest_col_gap",
                JsonValue::Number(self.narrowest_col_gap as f64),
            ),
            ("choke_coordinates", JsonValue::Array(chokes)),
        ])
    }
}

pub fn analyze_corridor_bottlenecks(
    width: u32,
    height: u32,
    wrap: bool,
    blocked: &[bool],
) -> BottleneckProfile {
    let n = (width as usize) * (height as usize);
    let mut playable_cells = 0usize;
    let mut deg1 = 0usize;
    let mut deg2 = 0usize;
    let mut deg3 = 0usize;
    let mut deg4 = 0usize;
    let mut choke_coordinates = Vec::new();

    for i in 0..n {
        if blocked.get(i).copied().unwrap_or(false) {
            continue;
        }
        playable_cells += 1;
        let mut deg = 0usize;
        for d in Dir::ALL {
            if let Some(nb) = step_index(i as u32, d, width, height, wrap) {
                if !blocked.get(nb as usize).copied().unwrap_or(false) {
                    deg += 1;
                }
            }
        }
        match deg {
            0 | 1 => {
                deg1 += 1;
                let gp = GridPos::from_index(i as u32, width);
                choke_coordinates.push((gp.x, gp.y));
            }
            2 => deg2 += 1,
            3 => deg3 += 1,
            _ => deg4 += 1,
        }
    }

    // Measure minimum contiguous playable run width across interior rows & columns
    let mut narrowest_row_gap = width;
    for y in 0..height {
        let mut max_run = 0u32;
        let mut cur_run = 0u32;
        for x in 0..width {
            if !blocked.get((y * width + x) as usize).copied().unwrap_or(false) {
                cur_run += 1;
                max_run = max_run.max(cur_run);
            } else {
                cur_run = 0;
            }
        }
        if max_run > 0 {
            narrowest_row_gap = narrowest_row_gap.min(max_run);
        }
    }

    let mut narrowest_col_gap = height;
    for x in 0..width {
        let mut max_run = 0u32;
        let mut cur_run = 0u32;
        for y in 0..height {
            if !blocked.get((y * width + x) as usize).copied().unwrap_or(false) {
                cur_run += 1;
                max_run = max_run.max(cur_run);
            } else {
                cur_run = 0;
            }
        }
        if max_run > 0 {
            narrowest_col_gap = narrowest_col_gap.min(max_run);
        }
    }

    BottleneckProfile {
        width,
        height,
        playable_cells,
        degree1_dead_ends: deg1,
        degree2_corridor_cells: deg2,
        degree3_junction_cells: deg3,
        degree4_open_cells: deg4,
        narrowest_row_gap,
        narrowest_col_gap,
        choke_coordinates,
    }
}
