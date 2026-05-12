//! Cross-architecture byte-stability golden tests for the PRNG layer.
//!
//! Locks the exact behavior of `battle_rng`, `roster_commitment`, and
//! the `roll_*` family for fixed inputs. Any change to the encoding
//! protocol, the domain tags, the hash function, or the ChaCha20 RNG
//! version will cause one of these tests to fail — alerting the author
//! that the published RNG schedule (whitepaper §4.1) has shifted and
//! every independent verifier in the wild will desync.
//!
//! Run on x86_64, aarch64, and wasm32 in CI to confirm the
//! "byte-identical across architectures" contract.

use rand_core::RngCore;
use wr_core::{Hero, HeroClass, Rarity, Roster, Seed, Stat};
use wr_prng::{
    battle_rng, roll_crit, roll_index, roll_range, roll_unit, roster_commitment, ChaCha20Rng,
    DOMAIN_BATTLE_RNG, DOMAIN_ROSTER_COMMITMENT,
};

fn hx(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn fixed_hero(id: u64) -> Hero {
    Hero {
        id,
        class: HeroClass::Infantry,
        rarity: Rarity::Common,
        hp: Stat::from_num(100),
        atk: Stat::from_num(20),
        def: Stat::from_num(10),
        speed: Stat::from_num(8),
        crit_rate: Stat::from_num(0),
        crit_damage: Stat::from_num(1),
        abilities: vec![1, 2, 3],
        veterancy: 0,
        xp: 0,
        equipped_items: vec![100, 200],
    }
}

fn fixed_roster(owner_marker: u8, ids: &[u64]) -> Roster {
    Roster {
        owner: [owner_marker; 20],
        heroes: ids.iter().copied().map(fixed_hero).collect(),
        commitment_hash: [owner_marker; 32],
    }
}

// ---------------------------------------------------------------------
//   Domain tags — must never change without a protocol version bump
// ---------------------------------------------------------------------

#[test]
fn golden_domain_tag_battle_rng() {
    assert_eq!(DOMAIN_BATTLE_RNG, b"WFL-BATTLE-RNG-V1");
}

#[test]
fn golden_domain_tag_roster_commitment() {
    assert_eq!(DOMAIN_ROSTER_COMMITMENT, b"WFL-ROSTER-COMMIT-V1");
}

// ---------------------------------------------------------------------
//   roster_commitment — pinned digest for fixed input
// ---------------------------------------------------------------------

#[test]
fn golden_roster_commitment_hash() {
    let r = fixed_roster(0xAB, &[1, 2]);
    let c = roster_commitment(&r);
    assert_eq!(
        hx(&c),
        "a4ee5877a968bcc2257d5709f32f2a391c68abe1fe7393881856b706a1a28f6e"
    );
}

// ---------------------------------------------------------------------
//   battle_rng — first 16 u32 outputs are the canonical schedule that
//   any independent verifier must reproduce
// ---------------------------------------------------------------------

#[test]
fn golden_battle_rng_first_sixteen_u32s() {
    let seed: Seed = [0x42; 32];
    let a = fixed_roster(0xAA, &[1, 2]);
    let b = fixed_roster(0xBB, &[3, 4]);
    let mut rng: ChaCha20Rng = battle_rng(&seed, &a, &b);
    let drawn: Vec<u32> = (0..16).map(|_| rng.next_u32()).collect();
    assert_eq!(
        drawn,
        [
            3974956477u32,
            1183867297,
            1089080402,
            4242592714,
            367018520,
            2048730681,
            2028340049,
            550375624,
            757467215,
            2056420672,
            3123562228,
            3330635509,
            2239579455,
            1765210901,
            3363086405,
            2584503159,
        ]
    );
}

// ---------------------------------------------------------------------
//   roll_unit / roll_range / roll_crit — pinned outputs from a known seed
// ---------------------------------------------------------------------

fn fresh(rng_seed: [u8; 32]) -> ChaCha20Rng {
    use rand_core::SeedableRng;
    ChaCha20Rng::from_seed(rng_seed)
}

#[test]
fn golden_roll_unit_sequence() {
    // First 8 unit rolls from a known seed, in I32F32 raw bits
    // (i64 LE). Any change to the roll_unit formula or to the
    // ChaCha20 stream layout will desync this.
    let mut rng = fresh([7u8; 32]);
    let bits: Vec<i64> = (0..8).map(|_| roll_unit(&mut rng).to_bits()).collect();
    assert_eq!(
        bits,
        [
            2022834420i64,
            1106684503,
            3126981908,
            1887024044,
            3701569932,
            1470854676,
            44308018,
            3854394375,
        ],
        "roll_unit schedule shifted; verifier desync risk"
    );
}

#[test]
fn golden_roll_range_sequence() {
    // First 8 range rolls in [-100, 100] from a known seed.
    let mut rng = fresh([13u8; 32]);
    let drawn: Vec<i32> = (0..8).map(|_| roll_range(&mut rng, -100, 100)).collect();
    assert_eq!(drawn, [-29i32, -42, 50, 84, 89, 36, 63, 45]);
}

// ---------------------------------------------------------------------
//   roll_range — boundary cases
//
//   The span calculation `(high - low + 1) as u64` is the load-bearing
//   piece of arithmetic in the rejection sampler. These tests exercise
//   the three edges of its input domain so the build screams loudly
//   if anyone subtly breaks the cast or the `<= 1` early-return.
// ---------------------------------------------------------------------

#[test]
fn golden_roll_range_full_i32_span() {
    // span = 2^32 — exactly fills the u64 sample window minus the bias
    // strip. Any off-by-one in `zone = u64::MAX - (u64::MAX % span)`
    // would corrupt this.
    let mut rng = fresh([99u8; 32]);
    let drawn: Vec<i32> = (0..4)
        .map(|_| roll_range(&mut rng, i32::MIN, i32::MAX))
        .collect();
    // No need to assert v in [i32::MIN, i32::MAX] — it's tautological
    // by type — but pinning the schedule itself is the actual guard.
    assert_eq!(drawn, [-1182447544, 1676531882, 442927627, -375569332]);
}

#[test]
fn golden_roll_range_minimal_negative_span() {
    // span = 2 — picks one of two values. Stresses the small-span path
    // where bias is most pronounced if rejection is wrong.
    let mut rng = fresh([100u8; 32]);
    let drawn: Vec<i32> = (0..4)
        .map(|_| roll_range(&mut rng, i32::MIN, i32::MIN + 1))
        .collect();
    assert_eq!(drawn, [i32::MIN, i32::MIN + 1, i32::MIN, i32::MIN]);
    for &v in &drawn {
        assert!(v == i32::MIN || v == i32::MIN + 1);
    }
}

#[test]
fn golden_roll_range_minimal_positive_span_at_max() {
    // Symmetric to the previous case at the top of i32.
    let mut rng = fresh([101u8; 32]);
    let drawn: Vec<i32> = (0..4)
        .map(|_| roll_range(&mut rng, i32::MAX - 1, i32::MAX))
        .collect();
    assert_eq!(drawn, [i32::MAX; 4]);
    for &v in &drawn {
        assert!(v == i32::MAX || v == i32::MAX - 1);
    }
}

#[test]
fn golden_roll_crit_at_max_precision_boundary() {
    // crit_rate = STAT_ONE - 1 ULP — the highest representable
    // probability strictly below 1. The non-crit hit lands only when
    // roll_unit produces exactly Stat::from_bits(u32::MAX), with
    // probability 1/2^32 — observing one in 32 trials is functionally
    // impossible. We therefore pin the schedule (bit pattern of crit
    // results) rather than asserting at-least-one non-crit.
    use wr_core::STAT_ONE;
    let mut rng = fresh([200u8; 32]);
    let crit_rate = Stat::from_bits(STAT_ONE.to_bits() - 1);
    let crits: Vec<bool> = (0..32).map(|_| roll_crit(&mut rng, crit_rate)).collect();
    let bits: u32 = crits
        .iter()
        .enumerate()
        .map(|(i, &c)| if c { 1u32 << i } else { 0 })
        .sum();
    assert_eq!(
        bits, 4294967295u32,
        "boundary crit schedule shifted; verifier desync risk"
    );
}

#[test]
fn golden_roll_index_sequence() {
    let mut rng = fresh([21u8; 32]);
    let drawn: Vec<usize> = (0..8)
        .map(|_| roll_index(&mut rng, 8).expect("len > 0"))
        .collect();
    assert_eq!(drawn, [6usize, 7, 5, 6, 6, 3, 1, 7]);
}

#[test]
fn golden_roll_crit_sequence() {
    let mut rng = fresh([5u8; 32]);
    // 25% crit rate, 32 trials.
    let crit_rate = Stat::from_num(1) / Stat::from_num(4);
    let crits: Vec<bool> = (0..32).map(|_| roll_crit(&mut rng, crit_rate)).collect();
    let bits: u32 = crits
        .iter()
        .enumerate()
        .map(|(i, &c)| if c { 1u32 << i } else { 0 })
        .sum();
    assert_eq!(
        bits, 2181240450u32,
        "crit roll schedule shifted; verifier desync risk"
    );
}
