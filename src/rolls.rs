//! Roll primitives the simulator builds on top of a [`ChaCha20Rng`].
//!
//! These are the only places a game rule should be reading randomness.
//! Each function consumes a known, documented number of bytes from the
//! stream — that contract is what makes whitepaper §4.1's
//! "randomness schedule" auditable: a reader of the ruleset can count
//! the rolls and reproduce them.
//!
//! ## Bias guarantees
//!
//! * [`roll_unit`] consumes exactly 4 bytes.  Output is uniform on
//!   `[0, 1)` to within one part in `2³²`.
//! * [`roll_range`] consumes 8 bytes per attempt and uses rejection
//!   sampling to remove modulo bias entirely.  The attempt count is a
//!   geometric random variable with mean `< 2`, so the worst-case roll
//!   reads `< 16` bytes with probability `> 0.999`.
//! * [`roll_index`] is a thin wrapper over `roll_range`.
//! * [`roll_crit`] is a thin wrapper over `roll_unit`.

use rand_chacha::ChaCha20Rng;
use rand_core::RngCore;
use wr_core::{Stat, STAT_ZERO};

/// Roll a uniform `Stat` in the half-open interval `[0, 1)`.
///
/// Implementation: read 32 bits from the stream and place them in the
/// fractional half of an `I32F32`.  Because `I32F32` has exactly 32
/// fractional bits, every distinct `u32` maps to a distinct fixed-point
/// value, and the integer half stays zero — so the result is in
/// `[0, 1)` by construction.
#[inline]
pub fn roll_unit(rng: &mut ChaCha20Rng) -> Stat {
    let raw = rng.next_u32();
    Stat::from_bits(i64::from(raw))
}

/// Roll an inclusive integer in `[low, high]` with no modulo bias.
///
/// # Panics
///
/// Panics in debug builds if `high < low`.  In release builds the
/// behavior is implementation-defined but does not invoke UB.
pub fn roll_range(rng: &mut ChaCha20Rng, low: i32, high: i32) -> i32 {
    debug_assert!(high >= low, "roll_range: high ({high}) < low ({low})");

    // Span fits in u64: max possible span = 2^32.
    let span: u64 = (i64::from(high) - i64::from(low) + 1) as u64;
    if span <= 1 {
        return low;
    }

    // Largest multiple of `span` that fits in u64.  Anything ≥ this
    // would introduce modulo bias, so we redraw.
    let zone: u64 = u64::MAX - (u64::MAX % span);

    loop {
        let hi = u64::from(rng.next_u32());
        let lo = u64::from(rng.next_u32());
        let r: u64 = (hi << 32) | lo;
        if r < zone {
            // Compute through i64 so the intermediate (r % span) does
            // not have to fit in i32. With span = 2^32 and low =
            // i32::MIN, `(r % span) as i32` would overflow before the
            // add, producing UB in debug and wrong results in release.
            // i64 path is exact: result is guaranteed in [low, high].
            let offset = (r % span) as i64;
            return (i64::from(low) + offset) as i32;
        }
    }
}

/// Pick an index in `[0, len)`.  Returns `None` for `len == 0`.
#[inline]
pub fn roll_index(rng: &mut ChaCha20Rng, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let high = (len - 1).min(i32::MAX as usize) as i32;
    Some(roll_range(rng, 0, high) as usize)
}

/// Roll a critical hit given a fixed-point probability in `[0, 1]`.
///
/// Values outside that interval are clamped: a `crit_rate` ≤ 0 never
/// crits, a `crit_rate` ≥ 1 always crits.  A roll always consumes 32
/// bits even on the always/never paths, to keep the byte budget
/// per-decision constant for verifiability.
#[inline]
pub fn roll_crit(rng: &mut ChaCha20Rng, crit_rate: Stat) -> bool {
    let roll = roll_unit(rng);
    if crit_rate <= STAT_ZERO {
        return false;
    }
    if crit_rate >= wr_core::STAT_ONE {
        return true;
    }
    roll < crit_rate
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use rand_core::SeedableRng;

    fn rng(seed: u8) -> ChaCha20Rng {
        ChaCha20Rng::from_seed([seed; 32])
    }

    #[test]
    fn unit_roll_is_in_half_open_unit_interval() {
        let mut r = rng(1);
        for _ in 0..1000 {
            let v = roll_unit(&mut r);
            assert!(v >= STAT_ZERO);
            assert!(v < wr_core::STAT_ONE);
        }
    }

    #[test]
    fn unit_roll_mean_is_close_to_one_half() {
        let mut r = rng(7);
        let n = 10_000;
        let mut acc = Stat::from_num(0);
        for _ in 0..n {
            acc += roll_unit(&mut r);
        }
        let mean = acc / Stat::from_num(n);
        // 0.5 ± 0.02 — generous tolerance, this is just a sanity check.
        assert!(mean > Stat::from_num(48) / Stat::from_num(100));
        assert!(mean < Stat::from_num(52) / Stat::from_num(100));
    }

    #[test]
    fn range_roll_with_degenerate_span_returns_low() {
        let mut r = rng(2);
        for _ in 0..100 {
            assert_eq!(roll_range(&mut r, 7, 7), 7);
        }
    }

    #[test]
    fn range_roll_stays_in_bounds() {
        let mut r = rng(3);
        for _ in 0..1000 {
            let v = roll_range(&mut r, -5, 5);
            assert!((-5..=5).contains(&v));
        }
    }

    #[test]
    fn range_roll_covers_full_span() {
        let mut r = rng(4);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..2000 {
            seen.insert(roll_range(&mut r, 1, 6));
        }
        for v in 1..=6 {
            assert!(seen.contains(&v), "value {v} never observed");
        }
    }

    #[test]
    fn index_roll_returns_none_on_empty() {
        let mut r = rng(5);
        assert_eq!(roll_index(&mut r, 0), None);
    }

    #[test]
    fn index_roll_stays_in_bounds() {
        let mut r = rng(6);
        for _ in 0..1000 {
            let i = roll_index(&mut r, 8).unwrap();
            assert!(i < 8);
        }
    }

    #[test]
    fn crit_roll_with_zero_rate_never_crits() {
        let mut r = rng(9);
        for _ in 0..1000 {
            assert!(!roll_crit(&mut r, STAT_ZERO));
        }
    }

    #[test]
    fn crit_roll_with_full_rate_always_crits() {
        let mut r = rng(10);
        for _ in 0..1000 {
            assert!(roll_crit(&mut r, wr_core::STAT_ONE));
        }
    }

    #[test]
    fn crit_roll_with_negative_rate_never_crits() {
        let mut r = rng(11);
        let neg = Stat::from_num(-1);
        for _ in 0..100 {
            assert!(!roll_crit(&mut r, neg));
        }
    }

    proptest! {
        // Property: range is always in bounds, regardless of seed and span.
        #[test]
        fn range_roll_property(seed in any::<u8>(), low in -1000i32..1000, span in 1u32..1000) {
            let high = low + span as i32;
            let mut r = rng(seed);
            for _ in 0..50 {
                let v = roll_range(&mut r, low, high);
                prop_assert!(v >= low);
                prop_assert!(v <= high);
            }
        }

        // Property: same seed → same sequence.
        #[test]
        fn deterministic_replay(seed in any::<u8>()) {
            let mut r1 = rng(seed);
            let mut r2 = rng(seed);
            for _ in 0..32 {
                prop_assert_eq!(roll_range(&mut r1, 0, 1000),
                                roll_range(&mut r2, 0, 1000));
            }
        }
    }
}
