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
        if self.n < 3 || self.m2 <= 1e-18 {
            return 0.0;
        }
        let nf = self.n as f64;
        (nf.sqrt() * self.m3) / (self.m2.powf(1.5))
    }

    pub fn excess_kurtosis(&self) -> f64 {
        if self.n < 4 || self.m2 <= 1e-18 {
            return 0.0;
        }
        let nf = self.n as f64;
        (nf * self.m4) / (self.m2 * self.m2) - 3.0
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
