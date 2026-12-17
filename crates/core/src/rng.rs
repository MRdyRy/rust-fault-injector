//! Minimal deterministic RNG (SplitMix64) used as the randomness seam.

use crate::eval::RngSource;

/// A small, auditable generator. Deterministic for a fixed seed so
/// statistical tests never flake; not intended as a cryptographic source.
#[derive(Debug, Clone)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        // SplitMix64 step.
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
}

impl RngSource for SeededRng {
    fn next_unit(&mut self) -> f64 {
        // 53 random bits mapped to [0, 1).
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, bound_exclusive: u64) -> u64 {
        if bound_exclusive <= 1 {
            return 0;
        }
        // Rejection sampling removes modulo bias: only draws below a whole
        // multiple of the bound are reduced.
        let zone = (u64::MAX / bound_exclusive) * bound_exclusive;
        loop {
            let draw = self.next_u64();
            if draw < zone {
                return draw % bound_exclusive;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_draws_stay_in_half_open_unit_interval() {
        let mut rng = SeededRng::new(42);
        for _ in 0..10_000 {
            let u = rng.next_unit();
            assert!((0.0..1.0).contains(&u));
        }
    }

    #[test]
    fn below_respects_bound_and_handles_zero() {
        let mut rng = SeededRng::new(9);
        assert_eq!(rng.below(0), 0);
        assert_eq!(rng.below(1), 0);
        for _ in 0..1_000 {
            assert!(rng.below(5) < 5);
        }
    }

    #[test]
    fn same_seed_replays_same_sequence() {
        let mut a = SeededRng::new(123);
        let mut b = SeededRng::new(123);
        for _ in 0..100 {
            assert_eq!(a.next_unit(), b.next_unit());
            assert_eq!(a.below(1_000), b.below(1_000));
        }
    }
}
