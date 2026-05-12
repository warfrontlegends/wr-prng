//! Per-battle PRNG construction.
//!
//! The single entry point is [`battle_rng`].  It derives a ChaCha20
//! pseudo-random stream from the round seed and the two committed
//! rosters, exactly as specified in whitepaper §4.1.

use blake3::Hasher;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;
use wr_core::{Roster, Seed};

use crate::encoding::{encode_roster, CommitmentMode};

/// Domain tag used when deriving a per-battle RNG seed from on-chain
/// inputs.  Bumping the suffix would constitute a breaking change to
/// the simulator's RNG schedule and must be coordinated with a
/// ruleset-version bump.
pub const DOMAIN_BATTLE_RNG: &[u8] = b"WFL-BATTLE-RNG-V1";

/// Construct the deterministic ChaCha20 RNG used by a single battle.
///
/// The output is determined entirely by `seed`, `roster_a`, and
/// `roster_b`.  Calling this function twice with the same arguments —
/// on any architecture, in any thread, on any day — produces a
/// `ChaCha20Rng` whose first `next_u32()` (and every subsequent
/// `next_u32()`) is identical.
///
/// ## Encoding contract
///
/// The hashed pre-image is:
///
/// ```text
/// DOMAIN_BATTLE_RNG  ‖  seed (32 bytes)  ‖  encode_roster(A, Bound)  ‖  encode_roster(B, Bound)
/// ```
///
/// where `encode_roster(_, Bound)` is the canonical encoding defined
/// in `encoding.rs`, including each roster's `commitment_hash` field.
/// Binding to the commitment matters: it pins the RNG to the exact
/// roster the chain witnessed, not merely to one with the same
/// constituent heroes.
///
/// ## Example
///
/// ```
/// use rand_core::RngCore;
/// use wr_core::{Hero, HeroClass, Rarity, Roster, Seed, Stat};
/// use wr_prng::battle_rng;
///
/// let seed: Seed = [0u8; 32];
/// let owner = [0u8; 20];
/// let hero = Hero {
///     id: 1, class: HeroClass::Infantry, rarity: Rarity::Common,
///     hp: Stat::from_num(100), atk: Stat::from_num(10),
///     def: Stat::from_num(5), speed: Stat::from_num(8),
///     crit_rate: Stat::from_num(0), crit_damage: Stat::from_num(1),
///     abilities: vec![], veterancy: 0, xp: 0, equipped_items: vec![],
/// };
/// let roster_a = Roster { owner, heroes: vec![hero.clone()], commitment_hash: [0u8; 32] };
/// let roster_b = Roster { owner, heroes: vec![hero], commitment_hash: [0u8; 32] };
///
/// let mut rng = battle_rng(&seed, &roster_a, &roster_b);
/// let _r: u32 = rng.next_u32();
/// ```
pub fn battle_rng(seed: &Seed, roster_a: &Roster, roster_b: &Roster) -> ChaCha20Rng {
    let mut h = Hasher::new();
    h.update(DOMAIN_BATTLE_RNG);
    h.update(seed);
    encode_roster(&mut h, roster_a, CommitmentMode::Bound);
    encode_roster(&mut h, roster_b, CommitmentMode::Bound);
    let derived: [u8; 32] = h.finalize().into();
    ChaCha20Rng::from_seed(derived)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_core::RngCore;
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

    fn roster(owner_marker: u8, hero_ids: &[u64]) -> Roster {
        let mut owner = [0u8; 20];
        owner[0] = owner_marker;
        Roster {
            owner,
            heroes: hero_ids.iter().copied().map(hero).collect(),
            commitment_hash: [owner_marker; 32],
        }
    }

    fn first_n(rng: &mut ChaCha20Rng, n: usize) -> Vec<u32> {
        (0..n).map(|_| rng.next_u32()).collect()
    }

    #[test]
    fn output_is_deterministic_across_runs() {
        let seed: Seed = [42u8; 32];
        let a = roster(1, &[1, 2, 3]);
        let b = roster(2, &[10, 20, 30]);

        let mut r1 = battle_rng(&seed, &a, &b);
        let mut r2 = battle_rng(&seed, &a, &b);
        assert_eq!(first_n(&mut r1, 16), first_n(&mut r2, 16));
    }

    #[test]
    fn output_changes_with_seed() {
        let a = roster(1, &[1, 2]);
        let b = roster(2, &[3, 4]);
        let mut r_lo = battle_rng(&[0u8; 32], &a, &b);
        let mut r_hi = battle_rng(&[1u8; 32], &a, &b);
        assert_ne!(first_n(&mut r_lo, 4), first_n(&mut r_hi, 4));
    }

    #[test]
    fn output_changes_with_roster_a() {
        let seed: Seed = [0u8; 32];
        let a1 = roster(1, &[1, 2]);
        let a2 = roster(1, &[1, 3]); // changed one hero id
        let b = roster(2, &[10, 20]);
        let mut r1 = battle_rng(&seed, &a1, &b);
        let mut r2 = battle_rng(&seed, &a2, &b);
        assert_ne!(first_n(&mut r1, 4), first_n(&mut r2, 4));
    }

    #[test]
    fn output_changes_with_roster_b() {
        let seed: Seed = [0u8; 32];
        let a = roster(1, &[1, 2]);
        let b1 = roster(2, &[10, 20]);
        let b2 = roster(2, &[10, 99]);
        let mut r1 = battle_rng(&seed, &a, &b1);
        let mut r2 = battle_rng(&seed, &a, &b2);
        assert_ne!(first_n(&mut r1, 4), first_n(&mut r2, 4));
    }

    #[test]
    fn role_swap_changes_output() {
        // Battle (A, B) and battle (B, A) are *not* the same battle:
        // side A is the challenger, side B is the defender.  The RNG
        // must distinguish them.
        let seed: Seed = [0u8; 32];
        let a = roster(1, &[1, 2]);
        let b = roster(2, &[3, 4]);
        let mut r1 = battle_rng(&seed, &a, &b);
        let mut r2 = battle_rng(&seed, &b, &a);
        assert_ne!(first_n(&mut r1, 4), first_n(&mut r2, 4));
    }

    #[test]
    fn output_changes_with_commitment_hash_only() {
        // Two rosters containing the *same* heroes but different
        // commitment hashes must yield different RNG streams, because
        // the chain has witnessed different commitment values.
        let seed: Seed = [0u8; 32];
        let mut a1 = roster(1, &[1, 2]);
        let mut a2 = a1.clone();
        a1.commitment_hash = [0u8; 32];
        a2.commitment_hash = [0xFF; 32];
        let b = roster(2, &[3, 4]);
        let mut r1 = battle_rng(&seed, &a1, &b);
        let mut r2 = battle_rng(&seed, &a2, &b);
        assert_ne!(first_n(&mut r1, 4), first_n(&mut r2, 4));
    }
}
