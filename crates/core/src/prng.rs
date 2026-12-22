//! SplitMix64. The state is a single `u64`, which makes it trivial to save
//! and restore: the random sequence continues exactly after a reload.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prng {
    state: u64,
}

impl Prng {
    pub const fn new(seed: u64) -> Prng {
        Prng { state: seed }
    }

    pub const fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform in `min..=max` (multiply-shift, no division, no loop).
    pub fn range_inclusive(&mut self, min: i32, max: i32) -> i32 {
        assert!(min <= max);
        let span = (i64::from(max) - i64::from(min) + 1) as u64;
        assert!(span <= 1 << 32);
        let offset = (u64::from(self.next_u32()) * span) >> 32;
        let result = i64::from(min) + offset as i64;
        assert!(result >= i64::from(min) && result <= i64::from(max));
        result as i32
    }

    /// True with probability `numerator / denominator`.
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        assert!(denominator > 0);
        assert!(numerator <= denominator);
        u64::from(self.next_u32()) * u64::from(denominator) < u64::from(numerator) << 32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sequence() {
        // Reference values of SplitMix64 for seed 0.
        let mut prng = Prng::new(0);
        assert_eq!(prng.next_u64(), 0xe220_a839_7b1d_cdaf);
        assert_eq!(prng.next_u64(), 0x6e78_9e6a_a1b9_65f4);
    }

    #[test]
    fn range_stays_in_bounds() {
        let mut prng = Prng::new(7);
        for _ in 0..10_000 {
            let value = prng.range_inclusive(-3, 3);
            assert!((-3..=3).contains(&value));
        }
        assert_eq!(prng.range_inclusive(5, 5), 5);
        let _ = prng.range_inclusive(i32::MIN, i32::MAX);
    }

    #[test]
    fn chance_edges() {
        let mut prng = Prng::new(1);
        for _ in 0..1_000 {
            assert!(!prng.chance(0, 10));
            assert!(prng.chance(10, 10));
        }
    }
}
