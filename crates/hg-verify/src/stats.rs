//! Statistical uniformity audits, occupancy-bucket throughput profiling, and latency quantiles.

use hg_core::{check_uniformity, DeterministicRng, RngKind, SwapFreePool, UniformityReport};
use hg_replay::{json_obj, JsonValue};

#[derive(Debug, Clone)]
pub struct OccupancyBucketMetrics {
    pub label: String,
    pub min_occ_pct: f64,
    pub max_occ_pct: f64,
    pub raw_ticks: u64,
    pub batched_ticks: u64,
    pub wall_ns: u64,
    pub raw_tps: f64,
    pub effective_tps: f64,
}

impl OccupancyBucketMetrics {
    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("label", JsonValue::String(self.label.clone())),
            ("min_occ_pct", JsonValue::Number(self.min_occ_pct)),
            ("max_occ_pct", JsonValue::Number(self.max_occ_pct)),
            ("raw_ticks", JsonValue::Number(self.raw_ticks as f64)),
            ("batched_ticks", JsonValue::Number(self.batched_ticks as f64)),
            ("wall_ns", JsonValue::Number(self.wall_ns as f64)),
            ("raw_tps", JsonValue::Number(self.raw_tps)),
            ("effective_tps", JsonValue::Number(self.effective_tps)),
        ])
    }
}

#[derive(Debug, Clone)]
pub struct LatencySummary {
    pub count: usize,
    pub min_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    pub mean_ns: f64,
}

impl LatencySummary {
    pub fn from_samples(samples_ns: &[u64]) -> Self {
        if samples_ns.is_empty() {
            return Self {
                count: 0,
                min_ns: 0,
                p50_ns: 0,
                p95_ns: 0,
                p99_ns: 0,
                max_ns: 0,
                mean_ns: 0.0,
            };
        }
        let mut sorted = samples_ns.to_vec();
        sorted.sort_unstable();
        let n = sorted.len();
        let sum: u128 = sorted.iter().map(|&x| x as u128).sum();
        Self {
            count: n,
            min_ns: sorted[0],
            p50_ns: sorted[(n * 50) / 100],
            p95_ns: sorted[((n * 95) / 100).min(n - 1)],
            p99_ns: sorted[((n * 99) / 100).min(n - 1)],
            max_ns: sorted[n - 1],
            mean_ns: (sum as f64) / (n as f64),
        }
    }

    pub fn to_json(&self) -> JsonValue {
        json_obj(vec![
            ("count", JsonValue::Number(self.count as f64)),
            ("min_ns", JsonValue::Number(self.min_ns as f64)),
            ("p50_ns", JsonValue::Number(self.p50_ns as f64)),
            ("p95_ns", JsonValue::Number(self.p95_ns as f64)),
            ("p99_ns", JsonValue::Number(self.p99_ns as f64)),
            ("max_ns", JsonValue::Number(self.max_ns as f64)),
            ("mean_ns", JsonValue::Number(self.mean_ns)),
        ])
    }
}

pub fn run_swap_pool_uniformity_audit(seed: u64, buckets: usize, samples: u64) -> UniformityReport {
    if let Some(report) = UniformityReport::invalid_population(buckets, samples) {
        return report;
    }
    let pool = SwapFreePool::new(buckets as u32);
    let mut rng = DeterministicRng::new(RngKind::Xoroshiro256PlusPlus, seed);
    let mut counts = vec![0u64; buckets];
    for _ in 0..samples {
        if let Some(cell) = pool.sample_uniform(&mut rng) {
            counts[cell as usize] += 1;
        }
    }
    let expected = (samples as f64) / (buckets as f64);
    let mut chi2 = 0.0;
    let mut max_rel = 0.0f64;
    let mut min_c = u64::MAX;
    let mut max_c = 0u64;
    for &c in &counts {
        min_c = min_c.min(c);
        max_c = max_c.max(c);
        let diff = (c as f64) - expected;
        chi2 += (diff * diff) / expected;
        let rel = diff.abs() / expected;
        if rel > max_rel {
            max_rel = rel;
        }
    }
    let df = (buckets.saturating_sub(1)) as f64;
    let upper = df + 5.5 * (2.0 * df).sqrt();
    let lower = (df - 5.5 * (2.0 * df).sqrt()).max(0.0);
    let passed = chi2 >= lower && chi2 <= upper;
    UniformityReport {
        buckets,
        samples,
        expected_per_bucket: expected,
        chi_squared: chi2,
        max_rel_dev: max_rel,
        min_count: min_c,
        max_count: max_c,
        passed,
    }
}

pub fn run_rng_suite_uniformity(seed: u64) -> Vec<(String, UniformityReport)> {
    let mut out = Vec::new();
    for kind in [
        RngKind::SplitMix64,
        RngKind::Pcg32,
        RngKind::Xoroshiro256PlusPlus,
    ] {
        let mut rng = DeterministicRng::new(kind, seed);
        out.push((kind.as_str().to_string(), check_uniformity(&mut rng, 128, 128_000)));
    }
    out.push((
        "swap_free_pool_100".to_string(),
        run_swap_pool_uniformity_audit(seed, 100, 100_000),
    ));
    out
}


#[cfg(test)]
mod uniformity_population_tests {
    use super::*;

    #[test]
    fn empty_swap_pool_audit_is_not_a_verified_population() {
        for (buckets, samples) in [(0, 0), (0, 10), (8, 0)] {
            let report = run_swap_pool_uniformity_audit(42, buckets, samples);
            assert!(!report.passed);
            assert!(report.chi_squared.is_finite());
            assert_eq!(report.min_count, 0);
            assert_eq!(report.max_count, 0);
        }
        if let Some(oversized) = (u32::MAX as usize).checked_add(1) {
            assert!(!run_swap_pool_uniformity_audit(42, oversized, 1).passed);
        }
        let valid = run_swap_pool_uniformity_audit(42, 1, 10);
        assert!(valid.passed);
        assert_eq!(valid.min_count, 10);
    }
}
