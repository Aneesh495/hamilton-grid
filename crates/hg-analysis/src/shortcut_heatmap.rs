//! Spatial tile heatmap, percentile calibration, Shannon spatial entropy,
//! Gini visit inequality, and hotspot locator over simulation runs.

use hg_core::{DenseSim, GridPos};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct HotspotRegion {
    pub tile_x: u32,
    pub tile_y: u32,
    pub cell_x: u32,
    pub cell_y: u32,
    pub total_visits: u64,
    pub peak_cell_visits: u32,
}

impl HotspotRegion {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("tile_x", JsonValue::Number(self.tile_x as f64)),
            ("tile_y", JsonValue::Number(self.tile_y as f64)),
            ("cell_x", JsonValue::Number(self.cell_x as f64)),
            ("cell_y", JsonValue::Number(self.cell_y as f64)),
            ("total_visits", JsonValue::Number(self.total_visits as f64)),
            (
                "peak_cell_visits",
                JsonValue::Number(self.peak_cell_visits as f64),
            ),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct HeatmapProfile {
    pub width: u32,
    pub height: u32,
    pub tile_size: u32,
    pub tiles_x: u32,
    pub tiles_y: u32,
    pub total_visits: u64,
    pub active_cells: usize,
    pub coverage_fraction: f64,
    pub p50_visits: u32,
    pub p95_visits: u32,
    pub p99_visits: u32,
    pub max_visits: u32,
    pub shannon_entropy_bits: f64,
    pub normalized_entropy: f64,
    pub gini_coefficient: f64,
    pub top_hotspots: Vec<HotspotRegion>,
    pub tile_averages: Vec<f64>,
}

impl HeatmapProfile {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("tile_size", JsonValue::Number(self.tile_size as f64)),
            ("tiles_x", JsonValue::Number(self.tiles_x as f64)),
            ("tiles_y", JsonValue::Number(self.tiles_y as f64)),
            ("total_visits", JsonValue::Number(self.total_visits as f64)),
            ("active_cells", JsonValue::Number(self.active_cells as f64)),
            (
                "coverage_fraction",
                JsonValue::Number(self.coverage_fraction),
            ),
            ("p50_visits", JsonValue::Number(self.p50_visits as f64)),
            ("p95_visits", JsonValue::Number(self.p95_visits as f64)),
            ("p99_visits", JsonValue::Number(self.p99_visits as f64)),
            ("max_visits", JsonValue::Number(self.max_visits as f64)),
            (
                "shannon_entropy_bits",
                JsonValue::Number(self.shannon_entropy_bits),
            ),
            (
                "normalized_entropy",
                JsonValue::Number(self.normalized_entropy),
            ),
            ("gini_coefficient", JsonValue::Number(self.gini_coefficient)),
            (
                "top_hotspots",
                JsonValue::Array(self.top_hotspots.iter().map(|h| h.to_json()).collect()),
            ),
        ])
    }
}

pub fn profile_simulation_heatmap(sim: &DenseSim, tile_size: u32, top_k: usize) -> HeatmapProfile {
    let w = sim.config.width.max(1);
    let h = sim.config.height.max(1);
    let ts = tile_size.max(1);
    let tiles_x = w.div_ceil(ts);
    let tiles_y = h.div_ceil(ts);
    let num_tiles = (tiles_x as usize) * (tiles_y as usize);

    let mut tile_sums = vec![0u64; num_tiles];
    let mut tile_counts = vec![0u64; num_tiles];
    let mut tile_peaks = vec![0u32; num_tiles];
    let mut tile_peak_cells = vec![0u32; num_tiles];

    let heat = &sim.occ.heatmap;
    let total_cells = (w as usize) * (h as usize);
    let mut nonzero_vals: Vec<u32> = Vec::new();
    let mut total_visits: u64 = 0;

    if !heat.is_empty() {
        nonzero_vals.reserve(total_cells / 4);
        for idx in 0..total_cells.min(heat.len()) {
            let v = heat[idx];
            if v > 0 {
                nonzero_vals.push(v);
                total_visits += v as u64;
            }
            let x = (idx as u32) % w;
            let y = (idx as u32) / w;
            let tx = x / ts;
            let ty = y / ts;
            let tid = (ty * tiles_x + tx) as usize;
            tile_sums[tid] += v as u64;
            tile_counts[tid] += 1;
            if v >= tile_peaks[tid] {
                tile_peaks[tid] = v;
                tile_peak_cells[tid] = idx as u32;
            }
        }
    }

    let active_cells = nonzero_vals.len();
    let coverage_fraction = if total_cells > 0 {
        active_cells as f64 / total_cells as f64
    } else {
        0.0
    };

    nonzero_vals.sort_unstable();
    let p50_visits = percentile_sorted(&nonzero_vals, 0.50);
    let p95_visits = percentile_sorted(&nonzero_vals, 0.95);
    let p99_visits = percentile_sorted(&nonzero_vals, 0.99);
    let max_visits = nonzero_vals.last().copied().unwrap_or(0);

    // Shannon entropy over cell visit distribution
    let mut shannon_entropy_bits = 0.0f64;
    if total_visits > 0 {
        let total_f = total_visits as f64;
        for &v in &nonzero_vals {
            let p = (v as f64) / total_f;
            if p > 0.0 {
                shannon_entropy_bits -= p * p.log2();
            }
        }
    }
    let max_entropy = if total_cells > 1 {
        (total_cells as f64).log2()
    } else {
        1.0
    };
    let normalized_entropy = if max_entropy > 0.0 {
        (shannon_entropy_bits / max_entropy).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Exact Gini coefficient over visited cells
    let gini_coefficient = compute_gini_sorted(&nonzero_vals);

    let mut tile_averages = Vec::with_capacity(num_tiles);
    let mut hotspots = Vec::with_capacity(num_tiles);
    for tid in 0..num_tiles {
        let cnt = tile_counts[tid].max(1) as f64;
        tile_averages.push(tile_sums[tid] as f64 / cnt);
        let tx = (tid as u32) % tiles_x;
        let ty = (tid as u32) / tiles_x;
        let peak_pos = GridPos::from_index(tile_peak_cells[tid], w);
        hotspots.push(HotspotRegion {
            tile_x: tx,
            tile_y: ty,
            cell_x: peak_pos.x,
            cell_y: peak_pos.y,
            total_visits: tile_sums[tid],
            peak_cell_visits: tile_peaks[tid],
        });
    }

    hotspots.sort_by(|a, b| {
        b.total_visits
            .cmp(&a.total_visits)
            .then_with(|| b.peak_cell_visits.cmp(&a.peak_cell_visits))
    });
    hotspots.truncate(top_k.max(1));

    HeatmapProfile {
        width: w,
        height: h,
        tile_size: ts,
        tiles_x,
        tiles_y,
        total_visits,
        active_cells,
        coverage_fraction,
        p50_visits,
        p95_visits,
        p99_visits,
        max_visits,
        shannon_entropy_bits,
        normalized_entropy,
        gini_coefficient,
        top_hotspots: hotspots,
        tile_averages,
    }
}

fn percentile_sorted(sorted: &[u32], q: f64) -> u32 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() - 1) as f64 * q.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn compute_gini_sorted(sorted: &[u32]) -> f64 {
    let n = sorted.len();
    if n <= 1 {
        return 0.0;
    }
    let sum: f64 = sorted.iter().map(|&v| v as f64).sum();
    if sum <= 0.0 {
        return 0.0;
    }
    let mut weighted = 0.0f64;
    for (i, &v) in sorted.iter().enumerate() {
        weighted += ((i + 1) as f64) * (v as f64);
    }
    let n_f = n as f64;
    ((2.0 * weighted) / (n_f * sum) - (n_f + 1.0) / n_f).clamp(0.0, 1.0)
}
