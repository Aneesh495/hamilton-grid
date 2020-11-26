//! Cross-seed statistical convergence metrics and deep on-disk bundle consistency audit.

use crate::verifier::verify_bundle;
use hg_core::{DenseSim, SimConfig, TerminalReason};
use hg_cycle::{
    choose_certified_shortcut_dir, CyclePattern, CycleTable, ShortcutConfig,
};
use hg_replay::{json_obj, verify_bundle_manifest, JsonValue};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DistributionSummary {
    pub count: usize,
    pub mean: f64,
    pub std_dev: f64,
    pub median: f64,
    pub iqr: f64,
    pub ci95_low: f64,
    pub ci95_high: f64,
    pub min: f64,
    pub max: f64,
}

impl DistributionSummary {
    pub fn from_samples(samples: &[f64]) -> Self {
        let n = samples.len();
        if n == 0 {
            return Self {
                count: 0,
                mean: 0.0,
                std_dev: 0.0,
                median: 0.0,
                iqr: 0.0,
                ci95_low: 0.0,
                ci95_high: 0.0,
                min: 0.0,
                max: 0.0,
            };
        }
        let mut sorted = samples.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let sum: f64 = sorted.iter().sum();
        let mean = sum / (n as f64);
        let var = if n > 1 {
            sorted
                .iter()
                .map(|x| (x - mean) * (x - mean))
                .sum::<f64>()
                / ((n - 1) as f64)
        } else {
            0.0
        };
        let std_dev = var.sqrt();
        let q25 = quantile_sorted(&sorted, 0.25);
        let median = quantile_sorted(&sorted, 0.50);
        let q75 = quantile_sorted(&sorted, 0.75);
        let se = std_dev / (n as f64).sqrt();
        let t_crit = t_critical_95(n.saturating_sub(1));
        Self {
            count: n,
            mean,
            std_dev,
            median,
            iqr: (q75 - q25).max(0.0),
            ci95_low: mean - t_crit * se,
            ci95_high: mean + t_crit * se,
            min: sorted[0],
            max: sorted[n - 1],
        }
    }

    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("count", JsonValue::Number(self.count as f64)),
            ("mean", JsonValue::Number(self.mean)),
            ("std_dev", JsonValue::Number(self.std_dev)),
            ("median", JsonValue::Number(self.median)),
            ("iqr", JsonValue::Number(self.iqr)),
            ("ci95_low", JsonValue::Number(self.ci95_low)),
            ("ci95_high", JsonValue::Number(self.ci95_high)),
            ("min", JsonValue::Number(self.min)),
            ("max", JsonValue::Number(self.max)),
        ])
    }
}

fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let pos = q.clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

fn t_critical_95(df: usize) -> f64 {
    match df {
        0 | 1 => 12.706,
        2 => 4.303,
        3 => 3.182,
        4 => 2.776,
        5 => 2.571,
        6 => 2.447,
        7 => 2.365,
        8 => 2.306,
        9 => 2.262,
        10..=15 => 2.131,
        16..=30 => 2.042,
        _ => 1.96,
    }
}

#[derive(Debug, Clone)]
pub struct MultiSeedConvergenceReport {
    pub width: u32,
    pub height: u32,
    pub seed_count: usize,
    pub victories: usize,
    pub ticks_summary: DistributionSummary,
    pub shortcuts_summary: DistributionSummary,
}

impl MultiSeedConvergenceReport {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("width", JsonValue::Number(self.width as f64)),
            ("height", JsonValue::Number(self.height as f64)),
            ("seed_count", JsonValue::Number(self.seed_count as f64)),
            ("victories", JsonValue::Number(self.victories as f64)),
            ("ticks_summary", self.ticks_summary.to_json()),
            ("shortcuts_summary", self.shortcuts_summary.to_json()),
        ])
    }
}

pub fn run_multi_seed_convergence_audit(
    width: u32,
    height: u32,
    base_seed: u64,
    seed_count: usize,
) -> Result<MultiSeedConvergenceReport, String> {
    let cycle = CycleTable::build(width, height, false, CyclePattern::CombHorizontal)
        .map_err(|e| format!("{:?}", e))?;
    let (init_body, init_dir) = cycle.aligned_initial_body(3);
    let sc_cfg = ShortcutConfig::default();

    let mut tick_samples = Vec::with_capacity(seed_count);
    let mut shortcut_samples = Vec::with_capacity(seed_count);
    let mut victories = 0usize;

    for i in 0..seed_count.max(1) {
        let seed = base_seed.wrapping_add((i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut cfg = SimConfig::standard_board(width, height, seed);
        cfg.max_ticks = Some(((width as u64) * (height as u64)).saturating_mul(256));
        let mut sim = DenseSim::with_initial_body(cfg, &init_body, init_dir, false)
            .map_err(|e| format!("{:?}", e))?;
        let mut shortcuts = 0u64;
        while sim.terminal.is_none() {
            let dec = choose_certified_shortcut_dir(&sim, &cycle, &sc_cfg);
            if dec.is_shortcut {
                shortcuts += 1;
            }
            sim.step_with_cycle_ranks(dec.dir, Some(&cycle.rank));
        }
        if sim.terminal == Some(TerminalReason::VictoryFullBoard) {
            victories += 1;
        }
        tick_samples.push(sim.tick as f64);
        shortcut_samples.push(shortcuts as f64);
    }

    Ok(MultiSeedConvergenceReport {
        width,
        height,
        seed_count: seed_count.max(1),
        victories,
        ticks_summary: DistributionSummary::from_samples(&tick_samples),
        shortcuts_summary: DistributionSummary::from_samples(&shortcut_samples),
    })
}

#[derive(Debug, Clone)]
pub struct BundleDeepAudit {
    pub manifest_ok: bool,
    pub verifier_ok: bool,
    pub verified_files: usize,
    pub reject_codes: Vec<String>,
}

pub fn deep_audit_evidence_bundle(bundle_dir: &Path) -> Result<BundleDeepAudit, String> {
    let man_ok = verify_bundle_manifest(bundle_dir).is_ok();
    let ver_res = verify_bundle(bundle_dir);
    let codes = ver_res
        .failures
        .iter()
        .map(|f| f.code.as_str().to_string())
        .collect();

    Ok(BundleDeepAudit {
        manifest_ok: man_ok,
        verifier_ok: ver_res.passed,
        verified_files: ver_res.manifest_files_verified,
        reject_codes: codes,
    })
}
