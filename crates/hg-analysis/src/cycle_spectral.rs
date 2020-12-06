//! Spectral transition, corridor run-length entropy, and shortcut rank-jump
//! distribution profiling over certified Hamiltonian cycles.

use hg_core::{dir_between_indices, DenseSim, Dir, SimConfig};
use hg_cycle::{choose_certified_shortcut_dir, CycleTable, ShortcutConfig};
use hg_replay::{json_obj, JsonValue};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct CycleSpectralProfile {
    pub width: u32,
    pub height: u32,
    pub dir_transition_matrix: [[usize; 4]; 4],
    pub corridor_entropy_bits: f64,
    pub longest_corridor: usize,
    pub straight_continuation_prob: f64,
    pub shortcut_jump_histogram: BTreeMap<String, usize>,
    pub mean_nonzero_jump_delta: f64,
}

impl CycleSpectralProfile {
    pub fn to_json(&self) -> JsonValue {
        let mut hist_obj = BTreeMap::new();
        for (k, v) in &self.shortcut_jump_histogram {
            hist_obj.insert(k.clone(), JsonValue::Number(*v as f64));
        }
        let mat = self
            .dir_transition_matrix
            .iter()
            .map(|row| JsonValue::Array(row.iter().map(|&c| JsonValue::Number(c as f64)).collect()))
            .collect();
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("dir_transition_matrix", JsonValue::Array(mat)),
            (
                "corridor_entropy_bits",
                JsonValue::Number(self.corridor_entropy_bits),
            ),
            (
                "longest_corridor",
                JsonValue::Number(self.longest_corridor as f64),
            ),
            (
                "straight_continuation_prob",
                JsonValue::Number(self.straight_continuation_prob),
            ),
            ("shortcut_jump_histogram", JsonValue::Object(hist_obj)),
            (
                "mean_nonzero_jump_delta",
                JsonValue::Number(self.mean_nonzero_jump_delta),
            ),
        ])
    }
}

pub fn analyze_cycle_spectral_and_jumps(
    table: &CycleTable,
    seed: u64,
    sample_ticks: u64,
) -> Result<CycleSpectralProfile, String> {
    let n = table.len();
    let w = table.width;
    let h = table.height;

    let mut dirs = Vec::with_capacity(n);
    for i in 0..n {
        let u = table.cycle[i];
        let v = table.cycle[(i + 1) % n];
        dirs.push(dir_between_indices(u, v, w, h, table.wrap).unwrap_or(Dir::Right));
    }

    let mut mat = [[0usize; 4]; 4];
    let mut straight = 0usize;
    let mut run_hist: BTreeMap<usize, usize> = BTreeMap::new();
    let mut run = 1usize;
    let mut longest = 1usize;

    for i in 0..n {
        let d_cur = dirs[i];
        let d_nxt = dirs[(i + 1) % n];
        mat[d_cur.to_bits() as usize][d_nxt.to_bits() as usize] += 1;
        if d_cur == d_nxt {
            straight += 1;
        }
        if i > 0 {
            if d_cur == dirs[i - 1] {
                run += 1;
            } else {
                *run_hist.entry(run).or_insert(0) += 1;
                longest = longest.max(run);
                run = 1;
            }
        }
    }
    *run_hist.entry(run).or_insert(0) += 1;
    longest = longest.max(run);

    let total_runs: usize = run_hist.values().sum();
    let mut corridor_entropy_bits = 0.0f64;
    if total_runs > 0 {
        let tr = total_runs as f64;
        for &cnt in run_hist.values() {
            let p = cnt as f64 / tr;
            if p > 0.0 {
                corridor_entropy_bits -= p * p.log2();
            }
        }
    }

    // Run live shortcut trajectory to sample jump-delta bucket distribution
    let (ib, id) = table.aligned_initial_body(3);
    let mut cfg = SimConfig::standard_board(w, h, seed);
    if table.wrap {
        cfg.topology = hg_core::TopologyKind::TorusWrap;
    }
    let mut sim = DenseSim::with_initial_body(cfg, &ib, id, false).map_err(|e| format!("{:?}", e))?;
    let sc_cfg = ShortcutConfig::default();

    let mut hist: BTreeMap<String, usize> = BTreeMap::new();
    for label in ["pure_1", "short_2_4", "mid_5_16", "far_17_64", "long_65_plus"] {
        hist.insert(label.to_string(), 0);
    }

    let mut jump_sum = 0u64;
    let mut jump_cnt = 0u64;
    for _ in 0..sample_ticks {
        if sim.terminal.is_some() {
            break;
        }
        let dec = choose_certified_shortcut_dir(&sim, table, &sc_cfg);
        let bucket = match dec.cycle_delta {
            1 => "pure_1",
            2..=4 => "short_2_4",
            5..=16 => "mid_5_16",
            17..=64 => "far_17_64",
            _ => "long_65_plus",
        };
        *hist.get_mut(bucket).unwrap() += 1;
        if dec.cycle_delta > 1 {
            jump_sum += dec.cycle_delta as u64;
            jump_cnt += 1;
        }
        sim.step_with_cycle_ranks(dec.dir, Some(&table.rank));
    }

    Ok(CycleSpectralProfile {
        width: w,
        height: h,
        dir_transition_matrix: mat,
        corridor_entropy_bits,
        longest_corridor: longest,
        straight_continuation_prob: if n > 0 { straight as f64 / n as f64 } else { 0.0 },
        shortcut_jump_histogram: hist,
        mean_nonzero_jump_delta: if jump_cnt > 0 {
            jump_sum as f64 / jump_cnt as f64
        } else {
            0.0
        },
    })
}
