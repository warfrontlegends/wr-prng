//! # `wr-prng`
//!
//! Deterministic randomness and canonical encoding helpers for the
//! Warfront Legends battle simulator.
//!
//! This crate is the bridge between two worlds:
//!
//! 1. The **on-chain world**, where a single 256-bit `Seed` is published
//!    once per round by the seed beacon (whitepaper §5).
//! 2. The **simulator world**, where every individual battle needs its
//!    own pseudo-random stream that is reproducible from public inputs.
//!
//! The bridge is a one-line equation from whitepaper §4.1:
//!
//! ```text
//!     stream(s, R_a, R_b)  =  ChaCha20( Blake3( "WFL-BATTLE-RNG-V1" ‖ s ‖ R_a ‖ R_b ) )
//! ```
//!
//! [`battle_rng`] computes that left-hand side.
//!
//! ## What is "canonical"?
//!
//! Two encodings of the same struct count as canonical only if they
//! produce **byte-identical** output on every machine that runs them.
//! Achieving that requires a few discipline points that this crate
//! enforces uniformly:
//!
//! * **Length prefixes.**  Every variable-length collection is preceded
//!   by its length as a little-endian `u32`.  This prevents extension
//!   attacks where two distinct rosters serialize to the same bytes.
//! * **Field order.**  Fields are emitted in declaration order — the
//!   same order `serde` would emit them — but explicitly, so changing
//!   field order in the future is a deliberate decision rather than an
//!   accidental side-effect of a refactor.
//! * **Endianness.**  Every multi-byte integer uses `to_le_bytes()`.
//! * **Domain separation.**  Every hash is prefixed by a constant tag
//!   that names its purpose.  See [`DOMAIN_BATTLE_RNG`],
//!   [`DOMAIN_ROSTER_COMMITMENT`].
//!
//! ## Re-exports
//!
//! This crate re-exports [`ChaCha20Rng`] from `rand_chacha` so that
//! downstream crates do not need to depend on `rand_chacha` directly to
//! type-name a battle RNG.

#![deny(missing_debug_implementations)]
#![deny(rust_2018_idioms)]
#![warn(missing_docs)]

mod battle_rng;
mod commitment;
mod encoding;
mod rolls;

pub use battle_rng::{battle_rng, DOMAIN_BATTLE_RNG};
pub use commitment::{roster_commitment, DOMAIN_ROSTER_COMMITMENT};
pub use rolls::{roll_crit, roll_index, roll_range, roll_unit};

pub use rand_chacha::ChaCha20Rng;
