//! Online numerical Welford moments (mean, variance, skewness, kurtosis) and
//! bounded food-interval / shortcut-delta trajectory statistics.

use crate::engine::StepOutcome;

#[derive(Debug, Clone)]
pub struct WelfordMoments {
    n: u64,
    origin: f64,
    mean: f64,
    m2: f64,
    m3: f64,
    m4: f64,
    min: f64,
    max: f64,
}

impl WelfordMoments {
    pub fn new() -> Self {
        Self {
            n: 0,
            origin: 0.0,
            mean: 0.0,
            m2: 0.0,
            m3: 0.0,
            m4: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    /// Updates higher-order central moments stably in a single pass (Pebay 2008 formula).
    pub fn push(&mut self, x: f64) {
        if x < self.min {
            self.min = x;
        }
        if x > self.max {
            self.max = x;
        }
        // Keep the running mean in coordinates relative to the first observation.
        // Rounding an absolute mean near a large offset can erase small increments.
        if self.n == 0 {
            self.origin = x;
        }
        let shifted = x - self.origin;
        let n1 = self.n as f64;
        self.n += 1;
        let nf = self.n as f64;
        let delta = shifted - self.mean;
        let delta_n = delta / nf;
        let delta_n2 = delta_n * delta_n;
        let term1 = delta * delta_n * n1;
        self.mean += delta_n;
        self.m4 += term1 * delta_n2 * (nf * nf - 3.0 * nf + 3.0)
            + 6.0 * delta_n2 * self.m2
            - 4.0 * delta_n * self.m3;
        self.m3 += term1 * delta_n * (nf - 2.0) - 3.0 * delta_n * self.m2;
        self.m2 += term1;
    }


    /// Merge independent (disjoint) abstract trajectory observations. Each side
    /// may have chosen a different first-observation anchor; move the second
    /// residual mean into the first coordinate system before computing the
    /// central-moment correction. Returns None on count or numeric overflow.
    pub fn merged(&self, other: &Self) -> Option<Self> {
        // An empty summary is an identity, not an exemption from the
        // finite numeric contract of a nonempty input.
        let valid = |m: &Self| m.n == 0 ||
            [m.origin, m.mean, m.mean(), m.m2, m.m3, m.m4, m.min, m.max]
                .iter().all(|v| v.is_finite());
        if !valid(self) || !valid(other) {
            return None;
        }
        if self.n == 0 {
            return Some(other.clone());
        }
        if other.n == 0 {
            return Some(self.clone());
        }
        let n = self.n.checked_add(other.n)?;
        let a = self.n as f64;
        let b = other.n as f64;
        let total = n as f64;
        let wa = a / total;
        let wb = b / total;
        let weight = a * wb;
        let delta = (other.origin - self.origin) + (other.mean - self.mean);
        let d2 = delta * delta;
        let mean = self.mean + delta * wb;
        let m2 = self.m2 + other.m2 + d2 * weight;
        let m3 = self.m3
            + other.m3
            + d2 * delta * weight * (wa - wb)
            + 3.0 * delta * (wa * other.m2 - wb * self.m2);
        let m4 = self.m4
            + other.m4
            + d2 * d2 * weight * (wa * wa - wa * wb + wb * wb)
            + 6.0 * d2 * (wa * wa * other.m2 + wb * wb * self.m2)
            + 4.0 * delta * (wa * other.m3 - wb * self.m3);
        if ![mean, m2, m3, m4].iter().all(|v| v.is_finite()) {
            return None;
        }
        Some(Self {
            n,
            origin: self.origin,
            mean,
            m2,
            m3,
            m4,
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        })
    }

    pub fn count(&self) -> u64 {
        self.n
    }

    pub fn mean(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.origin + self.mean
        }
    }

    pub fn variance(&self) -> f64 {
        if self.n <= 1 {
            0.0
        } else {
            self.m2 / ((self.n - 1) as f64)
        }
    }

    pub fn std_dev(&self) -> f64 {
        self.variance().sqrt()
    }

    pub fn skewness(&self) -> f64 {
        if self.n < 3 || self.m2 <= 0.0 {
            return 0.0;
        }
        let nf = self.n as f64;
        ((self.m3 / self.m2) / self.m2.sqrt()) * nf.sqrt()
    }

    pub fn excess_kurtosis(&self) -> f64 {
        if self.n < 4 || self.m2 <= 0.0 {
            return 0.0;
        }
        let nf = self.n as f64;
        ((self.m4 / self.m2) / self.m2) * nf - 3.0
    }

    pub fn range(&self) -> (f64, f64) {
        if self.n == 0 {
            (0.0, 0.0)
        } else {
            (self.min, self.max)
        }
    }
}

impl Default for WelfordMoments {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone)]
pub struct TrajectoryStatsTracker {
    pub inter_food_ticks: WelfordMoments,
    pub turn_streak_ticks: WelfordMoments,
    last_food_tick: u64,
    last_turn_tick: u64,
    last_dir: Option<crate::coords::Dir>,
    pub total_steps: u64,
    pub total_turns: u64,
}

impl TrajectoryStatsTracker {
    pub fn new() -> Self {
        Self {
            inter_food_ticks: WelfordMoments::new(),
            turn_streak_ticks: WelfordMoments::new(),
            last_food_tick: 0,
            last_turn_tick: 0,
            last_dir: None,
            total_steps: 0,
            total_turns: 0,
        }
    }

    pub fn observe_step(&mut self, out: &StepOutcome) {
        self.total_steps += 1;
        if let Some(prev) = self.last_dir {
            if prev != out.dir {
                self.total_turns += 1;
                let streak = out.tick.saturating_sub(self.last_turn_tick);
                self.turn_streak_ticks.push(streak as f64);
                self.last_turn_tick = out.tick;
            }
        }
        self.last_dir = Some(out.dir);

        if out.ate_food {
            let dt = out.tick.saturating_sub(self.last_food_tick);
            self.inter_food_ticks.push(dt as f64);
            self.last_food_tick = out.tick;
        }
    }
}

impl Default for TrajectoryStatsTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod offset_moment_tests {
    use super::WelfordMoments;

    #[test]
    fn large_translation_preserves_centered_trajectory_moments() {
        for offset in [0.0, 2_f64.powi(40), 2_f64.powi(51)] {
            let mut a = WelfordMoments::new();
            for x in [0.0, 1.0, 2.0, 1.0, 2.0, 4.0, 1.0, 5.0] {
                a.push(offset + x);
            }
            // Independent exact integer residuals have sum=16, squared sum=52.
            assert_eq!(a.count(), 8);
            assert_eq!(a.mean(), offset + 2.0);
            assert!((a.variance() - 20.0 / 7.0).abs() < 1e-12);
            assert_eq!(a.range(), (offset, offset + 5.0));
            let mut b = WelfordMoments::new();
            for x in [0.0, 1.0, 2.0, 1.0, 2.0, 4.0, 1.0, 5.0] {
                b.push(x);
            }
            assert!((a.skewness() - b.skewness()).abs() < 1e-12);
            assert!((a.excess_kurtosis() - b.excess_kurtosis()).abs() < 1e-12);
        }
    }
}

#[cfg(test)]
mod merged_moment_tests {
    use super::WelfordMoments;

    #[test]
    fn all_partition_boundaries_match_independent_integer_moments() {
        let values = [0_i32, 1, 2, 1, 2, 4, 1, 5];
        let powers = |power: u32| -> f64 {
            values.iter().map(|v| (v - 2).pow(power)).sum::<i32>() as f64
        };
        for offset in [0.0, 2_f64.powi(40), 2_f64.powi(51)] {
            for mask in 0..128 {
                let mut result = WelfordMoments::new();
                let mut block = WelfordMoments::new();
                for (i, v) in values.iter().enumerate() {
                    block.push(offset + f64::from(*v));
                    if i == 7 || mask & (1 << i) != 0 {
                        result = result.merged(&block).unwrap();
                        block = WelfordMoments::new();
                    }
                }
                assert_eq!(result.count(), 8);
                // Residual mean is subject to ordinary binary64 rounding.
                assert!((result.mean - 2.0).abs() < 1e-12);
                assert!((result.mean() - offset - 2.0).abs() < 1e-12);
                assert!((result.m2 - powers(2)).abs() < 1e-10);
                assert!((result.m3 - powers(3)).abs() < 1e-10);
                assert!((result.m4 - powers(4)).abs() < 1e-10);
                assert_eq!(result.range(), (offset, offset + 5.0));
                assert_eq!(result.merged(&WelfordMoments::new()).unwrap().count(), 8);
            }
        }
    }

    #[test]
    fn merge_rejects_invalid_nonempty_summary_even_with_empty_identity() {
        let empty = WelfordMoments::new();
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut invalid = WelfordMoments::new();
            invalid.push(value);
            assert!(empty.merged(&invalid).is_none());
            assert!(invalid.merged(&empty).is_none());
        }
        let mut overflow = WelfordMoments::new();
        overflow.push(f64::MAX);
        overflow.push(-f64::MAX);
        assert!(empty.merged(&overflow).is_none());
        assert!(overflow.merged(&empty).is_none());
        let mut valid = WelfordMoments::new();
        valid.push(3.0);
        assert_eq!(empty.merged(&valid).unwrap().mean(), 3.0);
        assert_eq!(valid.merged(&empty).unwrap().mean(), 3.0);
    }

    #[test]
    fn merge_rejects_unrepresentable_total_count_or_moments() {
        let mut full = WelfordMoments::new();
        full.push(1.0);
        full.n = u64::MAX;
        let mut one = WelfordMoments::new();
        one.push(1.0);
        assert!(full.merged(&one).is_none());
        let mut far = WelfordMoments::new();
        far.push(1e308);
        assert!(one.merged(&far).is_none());
    }
}

#[cfg(test)]
mod standardized_scale_tests {
    use super::WelfordMoments;

    #[test]
    fn standardized_moments_are_invariant_to_finite_coordinate_scale() {
        // Independent integer central moments: n=8, m2=20, m3=24, m4=116.
        let expected_skew = 8_f64.sqrt() * 24.0 / 20_f64.powf(1.5);
        let expected_kurt = 8.0 * 116.0 / 400.0 - 3.0;
        for scale in [1e-20, 1e-10, 1.0, 1e10, 1e20] {
            let mut moments = WelfordMoments::new();
            for x in [0.0, 1.0, 2.0, 1.0, 2.0, 4.0, 1.0, 5.0] {
                moments.push(x * scale);
            }
            assert!((moments.skewness() - expected_skew).abs() < 1e-12);
            assert!((moments.excess_kurtosis() - expected_kurt).abs() < 1e-12);
        }
    }
}
