use crate::spec::RngKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitMix64 {
    pub state: u64,
}

impl SplitMix64 {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    #[inline(always)]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcg32 {
    pub state: u64,
    pub inc: u64,
}

impl Pcg32 {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = SplitMix64::new(seed ^ 0x4d59_5df4_d0f3_3173);
        let init_state = sm.next_u64();
        let init_seq = sm.next_u64();
        let mut rng = Self {
            state: 0,
            inc: (init_seq << 1) | 1,
        };
        let _ = rng.next_u32();
        rng.state = rng.state.wrapping_add(init_state);
        let _ = rng.next_u32();
        rng
    }

    #[inline(always)]
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old
            .wrapping_mul(6364_1362_2384_6793_005)
            .wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    #[inline(always)]
    pub fn next_u64(&mut self) -> u64 {
        let hi = self.next_u32() as u64;
        let lo = self.next_u32() as u64;
        (hi << 32) | lo
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Xoroshiro256PlusPlus {
    pub s: [u64; 4],
}

impl Xoroshiro256PlusPlus {
    pub fn from_seed(seed: u64) -> Self {
        let mut sm = SplitMix64::new(seed);
        let s0 = sm.next_u64();
        let s1 = sm.next_u64();
        let s2 = sm.next_u64();
        let s3 = sm.next_u64();
        let mut s = [s0, s1, s2, s3];
        if s == [0, 0, 0, 0] {
            s[0] = 0x9e37_79b9_7f4a_7c15;
        }
        Self { s }
    }

    #[inline(always)]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[0]
            .wrapping_add(self.s[3])
            .rotate_left(23)
            .wrapping_add(self.s[0]);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeterministicRng {
    SplitMix64(SplitMix64),
    Pcg32(Pcg32),
    Xoroshiro256PlusPlus(Xoroshiro256PlusPlus),
}

impl DeterministicRng {
    pub fn new(kind: RngKind, seed: u64) -> Self {
        match kind {
            RngKind::SplitMix64 => Self::SplitMix64(SplitMix64::new(seed)),
            RngKind::Pcg32 => Self::Pcg32(Pcg32::from_seed(seed)),
            RngKind::Xoroshiro256PlusPlus => {
                Self::Xoroshiro256PlusPlus(Xoroshiro256PlusPlus::from_seed(seed))
            }
        }
    }

    pub fn kind(&self) -> RngKind {
        match self {
            Self::SplitMix64(_) => RngKind::SplitMix64,
            Self::Pcg32(_) => RngKind::Pcg32,
            Self::Xoroshiro256PlusPlus(_) => RngKind::Xoroshiro256PlusPlus,
        }
    }

    #[inline(always)]
    pub fn next_u64(&mut self) -> u64 {
        match self {
            Self::SplitMix64(r) => r.next_u64(),
            Self::Pcg32(r) => r.next_u64(),
            Self::Xoroshiro256PlusPlus(r) => r.next_u64(),
        }
    }

    #[inline(always)]
    pub fn next_u32(&mut self) -> u32 {
        match self {
            Self::Pcg32(r) => r.next_u32(),
            _ => (self.next_u64() >> 32) as u32,
        }
    }

    /// Lemire's nearly divisionless unbiased bounded uniform sampling in [0, bound).
    /// Returns 0 if bound <= 1.
    #[inline(always)]
    pub fn uniform_u32(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        let mut x = self.next_u32();
        let mut m = (x as u64) * (bound as u64);
        let mut l = m as u32;
        if l < bound {
            let t = bound.wrapping_neg() % bound;
            while l < t {
                x = self.next_u32();
                m = (x as u64) * (bound as u64);
                l = m as u32;
            }
        }
        (m >> 32) as u32
    }

    /// Unbiased bounded uniform sampling in [0, bound) over 64-bit integers.
    #[inline(always)]
    pub fn uniform_u64(&mut self, bound: u64) -> u64 {
        if bound <= 1 {
            return 0;
        }
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.next_u64();
            let prod = (r as u128) * (bound as u128);
            let lo = prod as u64;
            if lo >= threshold {
                return (prod >> 64) as u64;
            }
        }
    }

    pub fn fork(&mut self, salt: u64) -> Self {
        let derived = self.next_u64() ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        Self::new(self.kind(), derived)
    }

    pub fn state_words(&self) -> [u64; 4] {
        match self {
            Self::SplitMix64(r) => [r.state, 0, 0, 0],
            Self::Pcg32(r) => [r.state, r.inc, 0, 0],
            Self::Xoroshiro256PlusPlus(r) => r.s,
        }
    }

    pub fn from_state_words(kind: RngKind, words: [u64; 4]) -> Self {
        match kind {
            RngKind::SplitMix64 => Self::SplitMix64(SplitMix64 { state: words[0] }),
            RngKind::Pcg32 => Self::Pcg32(Pcg32 {
                state: words[0],
                inc: words[1] | 1,
            }),
            RngKind::Xoroshiro256PlusPlus => {
                let mut s = words;
                if s == [0, 0, 0, 0] {
                    s[0] = 1;
                }
                Self::Xoroshiro256PlusPlus(Xoroshiro256PlusPlus { s })
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct UniformityReport {
    pub buckets: usize,
    pub samples: u64,
    pub expected_per_bucket: f64,
    pub chi_squared: f64,
    pub max_rel_dev: f64,
    pub min_count: u64,
    pub max_count: u64,
    pub passed: bool,
}

impl UniformityReport {
    /// Unsampleable populations are not statistical passes; numeric fields
    /// use finite sentinel zeros and no draw is consumed.
    pub fn invalid_population(buckets: usize, samples: u64) -> Option<Self> {
        if buckets != 0 && buckets <= u32::MAX as usize && samples != 0 {
            return None;
        }
        Some(Self {
            buckets,
            samples,
            expected_per_bucket: 0.0,
            chi_squared: 0.0,
            max_rel_dev: 0.0,
            min_count: 0,
            max_count: 0,
            passed: false,
        })
    }
}

/// Evaluates Pearson chi-squared uniformity of `uniform_u32(buckets)` across `samples`.
pub fn check_uniformity(rng: &mut DeterministicRng, buckets: usize, samples: u64) -> UniformityReport {
    if let Some(report) = UniformityReport::invalid_population(buckets, samples) {
        return report;
    }
    let mut counts = vec![0u64; buckets];
    for _ in 0..samples {
        let idx = rng.uniform_u32(buckets as u32) as usize;
        counts[idx] += 1;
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
    // Normal approximation to chi-squared tail: threshold = df + 5.5 * sqrt(2 * df)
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


#[cfg(test)]
mod uniformity_population_tests {
    use super::*;

    #[test]
    fn impossible_uniformity_populations_do_not_pass_or_consume_draws() {
        let mut rng = DeterministicRng::new(RngKind::SplitMix64, 42);
        let original = rng.state_words();
        for (buckets, samples) in [(0, 0), (0, 10), (8, 0)] {
            let report = check_uniformity(&mut rng, buckets, samples);
            assert!(!report.passed);
            assert_eq!(report.min_count, 0);
            assert_eq!(report.max_count, 0);
            assert!(report.chi_squared.is_finite());
            assert_eq!(rng.state_words(), original);
        }
        if let Some(oversized) = (u32::MAX as usize).checked_add(1) {
            assert!(!check_uniformity(&mut rng, oversized, 1).passed);
            assert_eq!(rng.state_words(), original);
        }
        let valid = check_uniformity(&mut rng, 1, 10);
        assert!(valid.passed);
        assert_eq!(valid.min_count, 10);
    }
}
