//! Canonical hashing-input encoding for `Roster` and its members.
//!
//! Used by [`crate::battle_rng`] (where commitment-bearing rosters are
//! folded into a battle's RNG seed) and by [`crate::roster_commitment`]
//! (where a freshly-built roster is hashed into the commitment value
//! the player submits on chain).
//!
//! The two consumers want subtly different inputs:
//!
//! * `battle_rng` consumes the **post-commit** form, including the
//!   `commitment_hash` field — this binds the resulting RNG to the
//!   exact bytes the chain has already seen.
//! * `roster_commitment` consumes the **pre-commit** form, excluding
//!   the `commitment_hash` field — because the function's whole job is
//!   to produce that very value.
//!
//! Both forms emit the same prefix, so an audit reading either side
//! sees the same field order.

use blake3::Hasher;
use wr_core::{Hero, Roster};

/// Whether the encoder should include the roster's `commitment_hash`
/// field in its output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommitmentMode {
    /// Encode the full roster including `commitment_hash` — used when
    /// the commitment is already established and we want to bind to it.
    Bound,
    /// Encode without `commitment_hash` — used when computing the
    /// commitment itself.
    Excluded,
}

/// Canonical-encode a `Roster` into the supplied hasher.
pub(crate) fn encode_roster(h: &mut Hasher, r: &Roster, mode: CommitmentMode) {
    h.update(&r.owner);
    h.update(&(r.heroes.len() as u32).to_le_bytes());
    for hero in &r.heroes {
        encode_hero(h, hero);
    }
    if mode == CommitmentMode::Bound {
        h.update(&r.commitment_hash);
    }
}

/// Canonical-encode a `Hero` into the supplied hasher.
fn encode_hero(h: &mut Hasher, hero: &Hero) {
    h.update(&hero.id.to_le_bytes());
    // Class + rarity packed as two u8s.  Discriminants are stable.
    h.update(&[hero.class as u8, hero.rarity as u8]);

    // Stat values are I32F32, which serialize as a little-endian i64.
    // We re-encode here directly rather than going through serde to
    // make the byte layout self-evident from the source.
    h.update(&hero.hp.to_bits().to_le_bytes());
    h.update(&hero.atk.to_bits().to_le_bytes());
    h.update(&hero.def.to_bits().to_le_bytes());
    h.update(&hero.speed.to_bits().to_le_bytes());
    h.update(&hero.crit_rate.to_bits().to_le_bytes());
    h.update(&hero.crit_damage.to_bits().to_le_bytes());

    // Earned attributes.
    h.update(&hero.veterancy.to_le_bytes());
    h.update(&hero.xp.to_le_bytes());

    // Variable-length collections, length-prefixed.
    h.update(&(hero.abilities.len() as u32).to_le_bytes());
    for &ability in &hero.abilities {
        h.update(&ability.to_le_bytes());
    }
    h.update(&(hero.equipped_items.len() as u32).to_le_bytes());
    for &item in &hero.equipped_items {
        h.update(&item.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wr_core::{HeroClass, Rarity, Stat};

    fn dummy_hero(id: u64) -> Hero {
        Hero {
            id,
            class: HeroClass::Infantry,
            rarity: Rarity::Common,
            hp: Stat::from_num(100),
            atk: Stat::from_num(10),
            def: Stat::from_num(10),
            speed: Stat::from_num(10),
            crit_rate: Stat::from_num(0),
            crit_damage: Stat::from_num(1),
            abilities: vec![1, 2],
            veterancy: 0,
            xp: 0,
            equipped_items: vec![100],
        }
    }

    fn dummy_roster() -> Roster {
        Roster {
            owner: [0xAB; 20],
            heroes: vec![dummy_hero(1), dummy_hero(2)],
            commitment_hash: [0xCD; 32],
        }
    }

    fn hash_with(mode: CommitmentMode) -> [u8; 32] {
        let mut h = Hasher::new();
        encode_roster(&mut h, &dummy_roster(), mode);
        h.finalize().into()
    }

    #[test]
    fn bound_and_excluded_modes_produce_distinct_hashes() {
        assert_ne!(hash_with(CommitmentMode::Bound), hash_with(CommitmentMode::Excluded));
    }

    #[test]
    fn excluded_mode_is_independent_of_commitment_hash() {
        let mut r1 = dummy_roster();
        let mut r2 = dummy_roster();
        r1.commitment_hash = [0u8; 32];
        r2.commitment_hash = [0xFF; 32];
        let mut h1 = Hasher::new();
        let mut h2 = Hasher::new();
        encode_roster(&mut h1, &r1, CommitmentMode::Excluded);
        encode_roster(&mut h2, &r2, CommitmentMode::Excluded);
        assert_eq!(h1.finalize(), h2.finalize());
    }

    #[test]
    fn bound_mode_is_sensitive_to_commitment_hash() {
        let mut r1 = dummy_roster();
        let mut r2 = dummy_roster();
        r1.commitment_hash = [0u8; 32];
        r2.commitment_hash = [0xFF; 32];
        let mut h1 = Hasher::new();
        let mut h2 = Hasher::new();
        encode_roster(&mut h1, &r1, CommitmentMode::Bound);
        encode_roster(&mut h2, &r2, CommitmentMode::Bound);
        assert_ne!(h1.finalize(), h2.finalize());
    }

    #[test]
    fn distinct_hero_lists_hash_distinctly() {
        let r1 = dummy_roster();
        let mut r2 = r1.clone();
        r2.heroes[0].id = 999;
        let mut h1 = Hasher::new();
        let mut h2 = Hasher::new();
        encode_roster(&mut h1, &r1, CommitmentMode::Excluded);
        encode_roster(&mut h2, &r2, CommitmentMode::Excluded);
        assert_ne!(h1.finalize(), h2.finalize());
    }
}
