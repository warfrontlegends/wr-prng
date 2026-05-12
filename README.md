# `wr-prng`

> Deterministic per-battle randomness and canonical roster encoding for the [Warfront Legends](https://warfrontlegends.com) battle simulator.

`wr-prng` is the bridge between two worlds:

1. The **on-chain world**, where a single 256-bit seed is published once per round by the beacon (whitepaper §5).
2. The **simulator world**, where every individual battle needs its own pseudo-random stream that is reproducible from public inputs.

The bridge is one equation from whitepaper §4.1:

```text
stream(s, R_a, R_b)  =  ChaCha20( Blake3( "WFL-BATTLE-RNG-V1" ‖ s ‖ R_a ‖ R_b ) )
```

`battle_rng(seed, roster_a, roster_b)` computes the left-hand side.

## Why this matters

Without a deterministic RNG, "verifiable battle outcomes" is a marketing slogan. With it, anyone who reads the round's seed and both rosters can re-derive every die roll the simulator made — without trusting the operator.

`wr-prng` is small (five files) and audit-friendly on purpose. It is the load-bearing primitive of the entire trust model. If this crate is wrong, every battle in the game is wrong.

## What's inside

| Function | What it does |
|---|---|
| `battle_rng` | Constructs the per-battle `ChaCha20Rng` from `(seed, roster_a, roster_b)` |
| `roster_commitment` | Hashes a roster into the 32-byte commitment players submit on chain |
| `roll_unit` | Draws a `Stat` uniformly in `[0, 1)`, consuming exactly 4 bytes |
| `roll_range` | Inclusive integer roll in `[low, high]` with rejection sampling (8 bytes per attempt) |
| `roll_index` | Pick an index in `[0, len)` |
| `roll_crit` | Roll a critical hit given a fixed-point probability |

| Constant | Value |
|---|---|
| `DOMAIN_BATTLE_RNG` | `b"WFL-BATTLE-RNG-V1"` |
| `DOMAIN_ROSTER_COMMITMENT` | `b"WFL-ROSTER-COMMIT-V1"` |

## Determinism guarantees (mechanically enforced)

| Invariant | Where it is enforced |
|---|---|
| No `unsafe` code | `[lints.rust] unsafe_code = "forbid"` |
| No floating-point arithmetic | `[lints.clippy] float_arithmetic = "deny"` |
| Domain tags never change without a hard fork | Public constants + golden test that pins the literal byte string |
| Roster encoding is length-prefixed at every variable-length field | `src/encoding.rs` |
| Every multi-byte integer is little-endian | `to_le_bytes()` exclusively |
| `battle_rng` produces a specific 16-`u32` schedule from a known `(seed, A, B)` | `tests/golden.rs::golden_battle_rng_first_sixteen_u32s` |
| `roster_commitment` of a known roster produces a specific 32-byte digest | `tests/golden.rs::golden_roster_commitment_hash` |
| `roll_unit`, `roll_range`, `roll_index`, `roll_crit` produce locked sequences for a fixed seed | `tests/golden.rs` |
| `roll_range` handles `(i32::MIN, i32::MAX)` without overflow | `tests/golden.rs::golden_roll_range_full_i32_span` |
| Hash function is exact-pinned (`blake3 = "=1.8.5"`) | `Cargo.toml` |

## Roll byte budget (auditable)

Every roll consumes a fixed number of bytes from the ChaCha20 stream. This is what makes the RNG schedule auditable: a reader of the ruleset can count rolls against the simulator's published trace.

| Primitive | Bytes per call | Notes |
|---|---|---|
| `roll_unit` | 4 | One `next_u32` placed in the fractional bits of an `I32F32` |
| `roll_range` | 8 per attempt | Two `next_u32` assembled into a `u64`; mean attempts < 2 |
| `roll_crit` | 4 | Wraps `roll_unit`; constant cost even at 0% or 100% |
| `roll_index` | 8 per attempt | Wraps `roll_range` |

## Layout

```
wr-prng/
├── Cargo.toml
├── rust-toolchain.toml
├── src/
│   ├── lib.rs           # public exports + module docs
│   ├── battle_rng.rs    # battle_rng + DOMAIN_BATTLE_RNG
│   ├── commitment.rs    # roster_commitment + DOMAIN_ROSTER_COMMITMENT
│   ├── encoding.rs      # canonical roster pre-image (bound vs. excluded modes)
│   └── rolls.rs         # roll_unit, roll_range, roll_index, roll_crit
└── tests/
    └── golden.rs        # 12 pinned-output snapshot tests
```

## Build & test

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
```

All 41 tests should pass (1 ignored doc-test demo); clippy should report no warnings.

## Related repositories

| Repository | Role |
|---|---|
| [`wr-engine`](https://github.com/warfrontlegends/wr-engine) | Shared types and canonical hashing (depended on) |
| **`wr-prng`** (this) | Deterministic per-battle PRNG |
| [`wr-ruleset`](https://github.com/warfrontlegends/wr-ruleset) | Versioned ruleset spec |
| [`wr-sim`](https://github.com/warfrontlegends/wr-sim) | Canonical battle simulator (consumer of `battle_rng`) |
| [`wr-server`](https://github.com/warfrontlegends/wr-server) | Round orchestrator + Renet UDP broadcaster |
| [`wr-verifier`](https://github.com/warfrontlegends/wr-verifier) | Independent re-derivation CLI |

## License

Dual-licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT License ([`LICENSE-MIT`](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

## Links

| Resource | URL |
|---|---|
| Website | <https://warfrontlegends.com> |
| App | <https://play.warfrontlegends.com> |
| Documentation | <https://docs.warfrontlegends.com> |
| Whitepaper | <https://warfrontlegends.com/whitepaper.pdf> |
| X / Twitter | <https://x.com/warfrontlegends> |
| Telegram | <https://t.me/warfrontlegends> |
