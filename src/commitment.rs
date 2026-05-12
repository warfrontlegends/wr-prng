//! Roster commitment hashing.
//!
//! When a player submits a roster for an upcoming round, the on-chain
//! commitment contract stores only a 32-byte hash of the roster — not
//! the roster itself.  This both compresses the on-chain payload and
//! prevents opposing players from inspecting the committed roster
//! before reveal time.
//!
//! [`roster_commitment`] is the canonical computation of that hash.
//! It is called twice in the protocol's lifetime:
//!
//! 1. **Off-chain, by the player's client**, to derive the value the
//!    client signs and submits to the commitment contract.
//! 2. **Off-chain, by any verifier**, to confirm that a revealed
//!    roster matches the previously-committed hash.

use blake3::Hasher;
use wr_core::Roster;

use crate::encoding::{encode_roster, CommitmentMode};

/// Domain tag used when computing a roster commitment.
pub const DOMAIN_ROSTER_COMMITMENT: &[u8] = b"WFL-ROSTER-COMMIT-V1";

/// Compute the canonical commitment hash for a freshly-built roster.
///
/// Excludes the roster's existing `commitment_hash` field from the
/// pre-image so that the function is well-defined regardless of what
/// that field happens to hold at the time of the call.
///
/// ## Round-trip pattern
///
/// ```ignore
/// let mut roster = Roster {
///     owner,
///     heroes,
///     commitment_hash: [0u8; 32], // placeholder
/// };
/// roster.commitment_hash = roster_commitment(&roster);
/// // submit `roster.commitment_hash` to the commitment contract
/// ```
pub fn roster_commitment(roster: &Roster) -> [u8; 32] {
    let mut h = Hasher::new();
    h.update(DOMAIN_ROSTER_COMMITMENT);
    encode_roster(&mut h, roster, CommitmentMode::Excluded);
    h.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wr_core::{Hero, HeroClass, Rarity, Stat};

    fn hero(id: u64) -> Hero {
        Hero {
            id,
            class: HeroClass::Infantry,
            rarity: Rarity::Common,
            hp: Stat::from_num(100),
            atk: Stat::from_num(10),
            def: Stat::from_num(5),
            speed: Stat::from_num(8),
            crit_rate: Stat::from_num(0),
            crit_damage: Stat::from_num(1),
            abilities: vec![],
            veterancy: 0,
            xp: 0,
            equipped_items: vec![],
        }
    }

    fn roster(ids: &[u64]) -> Roster {
        Roster {
            owner: [0xAB; 20],
            heroes: ids.iter().copied().map(hero).collect(),
            commitment_hash: [0u8; 32],
        }
    }

    #[test]
    fn commitment_is_deterministic() {
        let r = roster(&[1, 2, 3]);
        assert_eq!(roster_commitment(&r), roster_commitment(&r));
    }

    #[test]
    fn commitment_ignores_existing_commitment_hash_field() {
        let mut r1 = roster(&[1, 2, 3]);
        let mut r2 = r1.clone();
        r1.commitment_hash = [0u8; 32];
        r2.commitment_hash = [0xFF; 32];
        // Both compute to the *same* commitment, because the function
        // strips the field before hashing.
        assert_eq!(roster_commitment(&r1), roster_commitment(&r2));
    }

    #[test]
    fn commitment_is_sensitive_to_owner() {
        let mut r1 = roster(&[1, 2, 3]);
        let mut r2 = r1.clone();
        r1.owner = [0u8; 20];
        r2.owner = [1u8; 20];
        assert_ne!(roster_commitment(&r1), roster_commitment(&r2));
    }

    #[test]
    fn commitment_is_sensitive_to_hero_set() {
        let r1 = roster(&[1, 2, 3]);
        let r2 = roster(&[1, 2, 4]);
        assert_ne!(roster_commitment(&r1), roster_commitment(&r2));
    }

    #[test]
    fn commitment_is_sensitive_to_hero_order() {
        let r1 = roster(&[1, 2, 3]);
        let r2 = roster(&[3, 2, 1]);
        assert_ne!(roster_commitment(&r1), roster_commitment(&r2));
    }

    #[test]
    fn commitment_round_trip_works() {
        let mut r = roster(&[1, 2, 3]);
        r.commitment_hash = roster_commitment(&r);

        // The recorded commitment matches what a verifier would
        // re-compute on the revealed roster.
        let recomputed = roster_commitment(&r);
        assert_eq!(r.commitment_hash, recomputed);
    }
}
