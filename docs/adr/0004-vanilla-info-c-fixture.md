# ADR 0004: Pin Monster State Tables to Vanilla `info.c` with a Generated Fixture

**Date:** 2026-12-08
**Status:** Accepted

## Context

The roadmap rated monster AI as complete, but the state tables told a
different story. Many monsters had abridged chains: four-frame walk cycles
where vanilla has eight, a single pain frame where vanilla has two (the second
runs `A_Pain`), missing raise and gib chains, wrong projectile sprites (the
cacodemon fired imp fireballs) and approximated code pointers (`A_VileAttack`
did 90 damage, `A_VileChase` used a Manhattan radius, the lost-soul cap was
off by one). None of this showed up in DEMO1-3 because those E1 demos only
exercise the zombies, imps and demons whose tics happened to line up.

Every state tic and every code pointer sits on the `P_Random` stream, so a
table that is "close" still desyncs any demo where the monster appears.

## Decision

1. **Vanilla is the oracle, checked in as data.** `tests/vanilla_monster_chains.rs`
   holds a fixture generated from Chocolate Doom's `info.c`: every state
   reachable from each monster's eight `mobjinfo` state fields (630 states,
   31 kinds including the monster projectiles), with sprite, frame,
   fullbright bit, tics, code pointer and next state, plus each kind's
   health, painchance, mass, speed, radius, height and flags. The test fails
   with the full list of differing states, not just the first.

2. **Keep state indices stable.** States that already existed are rewritten
   in place; new vanilla states are appended. Savegames and anything else
   that stores a state index keeps working. A few superseded doom-rs-only
   states (for example `S_TRACER1`) stay in the table, unreachable.

3. **Ports live in `monster_attacks.rs`.** The Doom II bestiary and boss code
   pointers are line-for-line ports of `p_enemy.c`, kept apart from the older
   `actions.rs` so each function reads against its C original.

4. **Invariants get Verus specs.** `proofs.rs` models `steer_toward` (the
   revenant missile turns at most `TRACEANGLE` per step and snaps when
   close), the lost-soul cap (pain elementals keep the count at or below 21),
   and the `A_BossDeath` gating table (Doom II reacts only on MAP07; Ultimate
   episodes react only to their own boss).

## Consequences

- A change to a monster chain now needs a matching change to the fixture,
  which makes "close enough" edits visible in review.
- The demo regression (DEMO1-3 per-tic CSVs) stayed byte-identical, so the
  E1 sync that already worked is unaffected.
- M11 extended the fixture to `MT_BFG`, `MT_EXTRABFG` and the Icon of Sin
  things (`MT_BOSSBRAIN`, `MT_BOSSSPIT`, `MT_BOSSTARGET`, `MT_SPAWNSHOT`,
  `MT_SPAWNFIRE`), 666 states in all.
