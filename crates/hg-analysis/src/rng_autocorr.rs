//! Statistical randomness diagnostics beyond flat buckets: lag-1..lag-8
//! autocorrelation, bit-plane equidistribution, and Wald-Wolfowitz runs tests
//! across all SimSpecV1 deterministic PRNG engines.

use hg_core::{DeterministicRng, RngKind};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct RngDeepDiagnostics {
    pub rng_kind: String,
    pub seed: u64,
    pub sample_count: usize,
    pub lag_autocorrs: Vec<f64>,
    pub max_abs_autocorr: f64,
    pub bit_balance_max_dev: f64,
    pub wald_wolfowitz_z: f64,
    pub passed: bool,
}

impl RngDeepDiagnostics {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("rng_kind", JsonValue::String(self.rng_kind.clone())),
            ("seed", JsonValue::Number(self.seed as f64)),
            ("sample_count", JsonValue::Number(self.sample_count as f64)),
            (
                "lag_autocorrs",
                JsonValue::Array(self.lag_autocorrs.iter().map(|&x| JsonValue::Number(x)).collect()),
            ),
            (
                "max_abs_autocorr",
                JsonValue::Number(self.max_abs_autocorr),
            ),
            (
                "bit_balance_max_dev",
                JsonValue::Number(self.bit_balance_max_dev),
            ),
            (
                "wald_wolfowitz_z",
                JsonValue::Number(self.wald_wolfowitz_z),
            ),
            ("passed", JsonValue::Bool(self.passed)),
        ])
    }
}

pub fn evaluate_rng_deep_diagnostics(
    kind: RngKind,
    seed: u64,
    sample_count: usize,
) -> RngDeepDiagnostics {
    let n = sample_count.max(1000);
    let mut rng = DeterministicRng::new(kind, seed);
    let mut u64_vals = Vec::with_capacity(n);
    let mut floats = Vec::with_capacity(n);
    let mut bit_ones = [0u64; 64];

    for _ in 0..n {
        let v = rng.next_u64();
        u64_vals.push(v);
        floats.push((v >> 11) as f64 / ((1u64 << 53) as f64));
        for (bit, slot) in bit_ones.iter_mut().enumerate() {
            if ((v >> bit) & 1) != 0 {
                *slot += 1;
            }
        }
    }

    let nf = n as f64;
    let bit_balance_max_dev = bit_ones
        .iter()
        .map(|&ones| ((ones as f64 / nf) - 0.5).abs())
        .fold(0.0f64, f64::max);

    let mean = floats.iter().sum::<f64>() / nf;
    let var = floats.iter().map(|&x| (x - mean) * (x - mean)).sum::<f64>();

    let mut lag_autocorrs = Vec::with_capacity(8);
    let mut max_abs_autocorr = 0.0f64;
    for lag in 1..=8usize {
        let mut cov = 0.0f64;
        for i in 0..(n - lag) {
            cov += (floats[i] - mean) * (floats[i + lag] - mean);
        }
        let r = if var > 1e-12 { cov / var } else { 0.0 };
        max_abs_autocorr = max_abs_autocorr.max(r.abs());
        lag_autocorrs.push(r);
    }

    // Wald-Wolfowitz runs above/below median (0.5)
    let mut n1 = 0usize;
    let mut n2 = 0usize;
    let mut runs = 1usize;
    let mut prev_above = floats[0] >= 0.5;
    if prev_above {
        n1 += 1;
    } else {
        n2 += 1;
    }
    for &x in floats.iter().skip(1) {
        let above = x >= 0.5;
        if above {
            n1 += 1;
        } else {
            n2 += 1;
        }
        if above != prev_above {
            runs += 1;
            prev_above = above;
        }
    }

    let n1f = n1 as f64;
    let n2f = n2 as f64;
    let tot = n1f + n2f;
    let exp_runs = (2.0 * n1f * n2f) / tot + 1.0;
    let var_runs =
        (2.0 * n1f * n2f * (2.0 * n1f * n2f - tot)) / (tot * tot * (tot - 1.0).max(1.0));
    let wald_wolfowitz_z = if var_runs > 1e-12 {
        ((runs as f64) - exp_runs) / var_runs.sqrt()
    } else {
        0.0
    };

    let passed =
        max_abs_autocorr < 0.05 && bit_balance_max_dev < 0.035 && wald_wolfowitz_z.abs() < 4.5;

    RngDeepDiagnostics {
        rng_kind: kind.as_str().to_string(),
        seed,
        sample_count: n,
        lag_autocorrs,
        max_abs_autocorr,
        bit_balance_max_dev,
        wald_wolfowitz_z,
        passed,
    }
}

pub fn audit_all_rng_deep_diagnostics(seed: u64) -> Vec<RngDeepDiagnostics> {
    [
        RngKind::SplitMix64,
        RngKind::Pcg32,
        RngKind::Xoroshiro256PlusPlus,
    ]
    .iter()
    .map(|&k| evaluate_rng_deep_diagnostics(k, seed, 20_000))
    .collect()
}
