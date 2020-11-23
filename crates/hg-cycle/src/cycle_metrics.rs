//! Geometric quality metrics for Hamiltonian cycles: straight-corridor run lengths,
//! turn density per 1,000 cells, direction balance, and Manhattan chord stretch ratio.

use crate::builder::{CyclePattern, CycleTable};
use hg_core::{dir_between_indices, Dir, GridPos};

#[derive(Debug, Clone)]
pub struct CycleGeometryMetrics {
    pub width: u32,
    pub height: u32,
    pub pattern: CyclePattern,
    pub total_cells: usize,
    pub total_turns: u64,
    pub turns_per_1000_cells: f64,
    pub corridor_count: usize,
    pub mean_corridor_len: f64,
    pub max_corridor_len: u32,
    pub u_turn_count: usize,
    pub dir_counts: [usize; 4],
    pub mean_chord_stretch: f64,
    pub max_chord_stretch: f64,
}

impl CycleGeometryMetrics {
    pub fn to_json_string(&self) -> String {
        format!(
            "{{\"width\":{},\"height\":{},\"pattern\":\"{}\",\"total_cells\":{},\"total_turns\":{},\"turns_per_1000_cells\":{:.3},\"corridor_count\":{},\"mean_corridor_len\":{:.3},\"max_corridor_len\":{},\"u_turn_count\":{},\"mean_chord_stretch\":{:.3},\"max_chord_stretch\":{:.3}}}",
            self.width,
            self.height,
            self.pattern.as_str(),
            self.total_cells,
            self.total_turns,
            self.turns_per_1000_cells,
            self.corridor_count,
            self.mean_corridor_len,
            self.max_corridor_len,
            self.u_turn_count,
            self.mean_chord_stretch,
            self.max_chord_stretch
        )
    }
}

pub fn measure_cycle_geometry(table: &CycleTable) -> CycleGeometryMetrics {
    let n = table.len();
    let w = table.width;
    let h = table.height;

    let mut dir_counts = [0usize; 4];
    let mut dirs = Vec::with_capacity(n);

    for i in 0..n {
        let u = table.cycle[i];
        let v = table.cycle[(i + 1) % n];
        let d = dir_between_indices(u, v, w, h, table.wrap).unwrap_or(Dir::Right);
        dirs.push(d);
        dir_counts[d.to_bits() as usize] += 1;
    }

    let mut corridor_lengths: Vec<u32> = Vec::new();
    let mut run_len = 1u32;
    let mut total_turns = 0u64;
    for i in 1..n {
        if dirs[i] == dirs[i - 1] {
            run_len += 1;
        } else {
            corridor_lengths.push(run_len);
            run_len = 1;
            total_turns += 1;
        }
    }
    if dirs.first() == dirs.last() && !corridor_lengths.is_empty() {
        corridor_lengths[0] += run_len;
    } else {
        corridor_lengths.push(run_len);
        if dirs.first() != dirs.last() {
            total_turns += 1;
        }
    }

    let u_turn_count = corridor_lengths.iter().filter(|&&l| l == 1).count();
    let max_corridor_len = corridor_lengths.iter().copied().max().unwrap_or(0);
    let mean_corridor_len = if corridor_lengths.is_empty() {
        0.0
    } else {
        n as f64 / corridor_lengths.len() as f64
    };
    let turns_per_1000_cells = if n > 0 {
        (total_turns as f64 * 1000.0) / n as f64
    } else {
        0.0
    };

    // Deterministic strided sample of non-trivial Manhattan chord stretches
    let mut stretch_sum = 0.0f64;
    let mut stretch_cnt = 0usize;
    let mut max_chord_stretch = 1.0f64;
    let stride = (n / 128).max(1);
    for i in (0..n).step_by(stride) {
        let u = table.cycle[i];
        let v_idx = (i + (n / 3).max(2)) % n;
        let v = table.cycle[v_idx];
        let pu = GridPos::from_index(u, w);
        let pv = GridPos::from_index(v, w);
        let manhattan = (pu.x.abs_diff(pv.x) + pu.y.abs_diff(pv.y)).max(1) as f64;
        let cyc_dist = table.cyclic_dist(u, v) as f64;
        let ratio = cyc_dist / manhattan;
        stretch_sum += ratio;
        stretch_cnt += 1;
        if ratio > max_chord_stretch {
            max_chord_stretch = ratio;
        }
    }

    CycleGeometryMetrics {
        width: w,
        height: h,
        pattern: table.pattern,
        total_cells: n,
        total_turns,
        turns_per_1000_cells,
        corridor_count: corridor_lengths.len(),
        mean_corridor_len,
        max_corridor_len,
        u_turn_count,
        dir_counts,
        mean_chord_stretch: if stretch_cnt > 0 {
            stretch_sum / stretch_cnt as f64
        } else {
            1.0
        },
        max_chord_stretch,
    }
}
