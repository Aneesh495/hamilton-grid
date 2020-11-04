//! Empirical scaling-law benchmarker and OLS log-log power-law regression
//! T(N) ~ a * N^b comparing pure Hamiltonian cycle vs certified shortcut fills.

use hg_core::{DenseSim, SimConfig, TerminalReason};
use hg_cycle::{
    choose_certified_shortcut_dir, ContiguousBatchRunner, CyclePattern, CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, JsonValue};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ScalingSample {
    pub dim: u32,
    pub total_cells: usize,
    pub pure_ticks: u64,
    pub shortcut_ticks: u64,
    pub shortcut_jumps: u64,
    pub speedup_ratio: f64,
    pub ticks_per_cell_pure: f64,
    pub ticks_per_cell_shortcut: f64,
    pub shortcut_ms: f64,
    pub victory: bool,
}

impl ScalingSample {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("dim", JsonValue::Number(self.dim as f64)),
            ("total_cells", JsonValue::Number(self.total_cells as f64)),
            ("pure_ticks", JsonValue::Number(self.pure_ticks as f64)),
            ("shortcut_ticks", JsonValue::Number(self.shortcut_ticks as f64)),
            ("shortcut_jumps", JsonValue::Number(self.shortcut_jumps as f64)),
            ("speedup_ratio", JsonValue::Number(self.speedup_ratio)),
            (
                "ticks_per_cell_pure",
                JsonValue::Number(self.ticks_per_cell_pure),
            ),
            (
                "ticks_per_cell_shortcut",
                JsonValue::Number(self.ticks_per_cell_shortcut),
            ),
            ("shortcut_ms", JsonValue::Number(self.shortcut_ms)),
            ("victory", JsonValue::Bool(self.victory)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct PowerLawFit {
    pub coefficient_a: f64,
    pub exponent_b: f64,
    pub r_squared: f64,
    pub rmse_log: f64,
}

impl PowerLawFit {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("coefficient_a", JsonValue::Number(self.coefficient_a)),
            ("exponent_b", JsonValue::Number(self.exponent_b)),
            ("r_squared", JsonValue::Number(self.r_squared)),
            ("rmse_log", JsonValue::Number(self.rmse_log)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct ScalingReport {
    pub seed: u64,
    pub pattern: String,
    pub samples: Vec<ScalingSample>,
    pub pure_fit: PowerLawFit,
    pub shortcut_fit: PowerLawFit,
}

impl ScalingReport {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("seed", JsonValue::Number(self.seed as f64)),
            ("pattern", JsonValue::String(self.pattern.clone())),
            (
                "samples",
                JsonValue::Array(self.samples.iter().map(|s| s.to_json()).collect()),
            ),
            ("pure_fit", self.pure_fit.to_json()),
            ("shortcut_fit", self.shortcut_fit.to_json()),
        ])
    }

    pub fn to_csv(&self) -> String {
        let mut out = String::from(
            "dim,total_cells,pure_ticks,shortcut_ticks,shortcut_jumps,speedup_ratio,ticks_per_cell_pure,ticks_per_cell_shortcut,shortcut_ms,victory\n",
        );
        for s in &self.samples {
            out.push_str(&format!(
                "{},{},{},{},{},{:.4},{:.2},{:.2},{:.3},{}\n",
                s.dim,
                s.total_cells,
                s.pure_ticks,
                s.shortcut_ticks,
                s.shortcut_jumps,
                s.speedup_ratio,
                s.ticks_per_cell_pure,
                s.ticks_per_cell_shortcut,
                s.shortcut_ms,
                s.victory
            ));
        }
        out
    }
}

pub fn fit_power_law_ols(xs: &[f64], ys: &[f64]) -> PowerLawFit {
    let mut log_pts: Vec<(f64, f64)> = Vec::new();
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        if x > 0.0 && y > 0.0 {
            log_pts.push((x.ln(), y.ln()));
        }
    }
    let n = log_pts.len();
    if n < 2 {
        return PowerLawFit {
            coefficient_a: 1.0,
            exponent_b: 1.0,
            r_squared: 1.0,
            rmse_log: 0.0,
        };
    }

    let mean_x: f64 = log_pts.iter().map(|p| p.0).sum::<f64>() / (n as f64);
    let mean_y: f64 = log_pts.iter().map(|p| p.1).sum::<f64>() / (n as f64);

    let mut sxx = 0.0f64;
    let mut sxy = 0.0f64;
    let mut syy = 0.0f64;
    for &(lx, ly) in &log_pts {
        let dx = lx - mean_x;
        let dy = ly - mean_y;
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
    }

    let slope = if sxx > 1e-12 { sxy / sxx } else { 0.0 };
    let intercept = mean_y - slope * mean_x;
    let coeff = intercept.exp();

    let mut sse = 0.0f64;
    for &(lx, ly) in &log_pts {
        let pred = intercept + slope * lx;
        let err = ly - pred;
        sse += err * err;
    }
    let rmse_log = (sse / (n as f64)).sqrt();
    let r_squared = if syy > 1e-12 {
        (1.0 - sse / syy).clamp(0.0, 1.0)
    } else {
        1.0
    };

    PowerLawFit {
        coefficient_a: coeff,
        exponent_b: slope,
        r_squared,
        rmse_log,
    }
}

pub fn run_scaling_law_benchmark(
    dims: &[u32],
    seed: u64,
    pattern: CyclePattern,
) -> Result<ScalingReport, String> {
    let mut samples = Vec::with_capacity(dims.len());
    let sc_cfg = ShortcutConfig::default();

    for &dim in dims {
        if dim < 4 || dim % 2 != 0 {
            return Err(format!("scaling dim {} must be even and >= 4", dim));
        }
        let cycle = CycleTable::build(dim, dim, false, pattern).map_err(|e| format!("{:?}", e))?;
        let total_cells = (dim as usize) * (dim as usize);
        let (init_body, init_dir) = cycle.aligned_initial_body(3);

        // 1. Pure Hamiltonian baseline run (if N <= 2600 run raw steps; else exact ContiguousBatchRunner)
        let pure_ticks: u64 = if total_cells <= 2600 {
            let mut pure_cfg = SimConfig::standard_board(dim, dim, seed);
            pure_cfg.max_ticks = Some((total_cells as u64) * (total_cells as u64) * 2);
            let mut pure_sim = DenseSim::with_initial_body(pure_cfg, &init_body, init_dir, false)
                .map_err(|e| format!("{:?}", e))?;
            while pure_sim.terminal.is_none() {
                let head = pure_sim.body.head().unwrap_or(0);
                let d = cycle.dir_at(head);
                pure_sim.step_with_cycle_ranks(d, Some(&cycle.rank));
            }
            pure_sim.tick
        } else {
            let mut cfg = SimConfig::standard_board(dim, dim, seed);
            cfg.max_ticks = Some((total_cells as u64) * (total_cells as u64) * 2);
            let sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, false)
                .map_err(|e| format!("{:?}", e))?;
            let mut runner = ContiguousBatchRunner::from_contiguous_sim(&sim, &cycle)?;
            while runner.terminal.is_none() {
                runner.advance_to_next_food(&cycle)?;
            }
            runner.tick
        };

        // 2. Certified Shortcut full-fill run (always real step-by-step execution)
        let t0 = Instant::now();
        let mut sc_cfg_sim = SimConfig::standard_board(dim, dim, seed);
        sc_cfg_sim.max_ticks = Some((total_cells as u64) * (total_cells as u64) * 2);
        let mut sc_sim = DenseSim::with_initial_body(sc_cfg_sim, &init_body, init_dir, false)
            .map_err(|e| format!("{:?}", e))?;
        let mut shortcut_jumps = 0u64;
        while sc_sim.terminal.is_none() {
            let dec = choose_certified_shortcut_dir(&sc_sim, &cycle, &sc_cfg);
            if dec.is_shortcut {
                shortcut_jumps += 1;
            }
            sc_sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
        }
        let shortcut_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let shortcut_ticks = sc_sim.tick.max(1);
        let victory = sc_sim.terminal == Some(TerminalReason::VictoryFullBoard);

        samples.push(ScalingSample {
            dim,
            total_cells,
            pure_ticks,
            shortcut_ticks,
            shortcut_jumps,
            speedup_ratio: pure_ticks as f64 / shortcut_ticks as f64,
            ticks_per_cell_pure: pure_ticks as f64 / total_cells as f64,
            ticks_per_cell_shortcut: shortcut_ticks as f64 / total_cells as f64,
            shortcut_ms,
            victory,
        });
    }

    let xs: Vec<f64> = samples.iter().map(|s| s.total_cells as f64).collect();
    let ys_pure: Vec<f64> = samples.iter().map(|s| s.pure_ticks as f64).collect();
    let ys_sc: Vec<f64> = samples.iter().map(|s| s.shortcut_ticks as f64).collect();

    Ok(ScalingReport {
        seed,
        pattern: format!("{:?}", pattern),
        samples,
        pure_fit: fit_power_law_ols(&xs, &ys_pure),
        shortcut_fit: fit_power_law_ols(&xs, &ys_sc),
    })
}
