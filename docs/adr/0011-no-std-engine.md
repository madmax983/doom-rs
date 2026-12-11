# ADR 0011: no_std Engine Crates

**Date:** 2026-12-11
**Status:** Accepted

## Context

The playsim and the software renderer are pure computation over bytes: a WAD
goes in, a 320x200 palette-indexed frame comes out. Nothing in them needs an
operating system, yet every crate linked `std`, so the engine could not run on
a bare-metal target (a microcontroller, a console homebrew SDK, a kernel).
`doom-types` already claimed to be `no_std`, but nothing built it that way and
it was not: `strum`'s default features pull in `std`.

A spike built the engine for `thumbv7em-none-eabihf` and found only a handful
of real std dependencies:

| Where | std use | Replacement |
|-------|---------|-------------|
| `doom_game::tables` | `std::sync::OnceLock` for the installed DEH tables | `once_cell::race::OnceBox` (lock-free set-once) |
| `doom_game::random` | RNG call tracing: `thread_local!`, `std::backtrace` | gated on `std`; a no-op stand-in otherwise |
| `doom-map`, `doom-renderer` | `std::collections::HashMap`/`HashSet` | `hashbrown` (the same map std uses) |
| renderer, a few non-playsim game paths | `f32`/`f64` `sin`, `sqrt`, `floor`, ... | `num_traits::Float` backed by `libm` |
| `doom_map::Level::print_stats` | `println!` | gated on `std` |
| `doom_demo::DemoRecorder::to_bytes` | `std::io::Error` in an infallible result | `core::convert::Infallible` |

Everything else was `std::` paths that live in `core` or `alloc`.

## Decision

```mermaid
flowchart TB
    subgraph engine["no_std engine (core + alloc)"]
        T[doom-types] --> W[doom-wad] --> M[doom-map] --> G[doom-game] --> R[doom-renderer]
        T --> D[doom-demo]
    end
    subgraph frontends["std frontends"]
        A[doom-app]; TU[doom-tui]; P[doom-present]; AU[doom-audio]; N[doom-net]
    end
    engine -- "features = [std]" --> frontends
```

- Each engine crate has a default `std` feature and starts with
  `#![cfg_attr(not(any(feature = "std", test)), no_std)]`. Unit tests always
  link std (they use `format!`, `std::sync`, temp files), so `--no-default-features`
  tests still exercise the no-std code paths of the library itself.
- `alloc` is always linked. Each crate has a private `prelude` module with the
  `alloc` names the std prelude would provide (`Vec`, `String`, `Box`,
  `ToString`, `ToOwned`), and only modules that need them `use crate::prelude::*;`.
- The workspace declares the engine crates with `default-features = false`;
  the frontends ask for `features = ["std"]`.
- The playsim stays fixed-point. Its two float calls (`trace_ray`, the old
  `sight::p_look_for_players`) are not on the vanilla tic path, and with std
  linked the inherent float methods are still used, so std builds are
  bit-identical: DEMO1-3 per-tic CSVs and `P_Random` streams match `trunk`.
- `cargo xtask nostd` builds the six crates for `thumbv7em-none-eabihf` with
  no default features; a target without `std` is the only check that cannot
  be fooled by a dependency quietly linking it. CI runs it as its own job.

## Consequences

- The engine runs on any target with a global allocator and pointer-sized
  atomics (`OnceBox` needs compare-and-swap, so `thumbv6m` would need
  `portable-atomic`).
- RNG call tracing (`--verify-rng-trace`) is a std-only diagnostic.
- Public maps in `doom-map` (`analyzer`, `graph`) are `hashbrown` types.
- Floats on a no-std target come from `libm`, whose last-bit rounding can
  differ from the host's libm. Only renderer and diagnostic paths use floats,
  so demo sync is unaffected; pixel output on such a target may differ by a
  rounding step from a desktop build.
- New code in the engine crates must not reach for `std::`; the `nostd` CI job
  fails if it does.
