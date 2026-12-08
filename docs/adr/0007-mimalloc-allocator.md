# ADR 0007: mimalloc Global Allocator; PGO Rejected

**Date:** 2026-12-08
**Status:** Accepted

## Context

ADR 0005 tuned the Cargo profiles (thin LTO, one codegen unit, abort on
panic). This is the next round: what else in the toolchain buys runtime speed
without touching playsim code or demo sync?

Two candidates were measured on trunk `49d3ede`, Rust 1.97, 4-core cloud
container, with the method from ADR 0005: the summed `--timedemo` time of
DEMO1-3 from the shareware IWAD, binaries interleaved run by run.

### PGO (profile-guided optimisation): rejected

Instrumented with `-Cprofile-generate`, trained on DEMO1-3 timedemos, merged
with `llvm-profdata`, rebuilt with `-Cprofile-use`. Symbol names in the
profile match the final binary, so the profile was applied. The result was
consistently slower:

| Build | Timedemo, min | Timedemo, median |
|-------|---------------|------------------|
| `release` (trunk) | 1.600 s | 1.840 s (n=10) |
| `release` + PGO | 2.510 s | 2.760 s (n=10) |
| `dist` + PGO | 2.570 s | 2.590 s (n=8) |

The cause was not chased further without `perf` in the container. PGO would
also need a committed training profile or a WAD in CI, which the repo cannot
ship. Revisit only with a profiler that can show what the PGO build did to
`Framebuffer::draw_patch`.

The training profile did show where the time goes:
`Framebuffer::draw_patch` dominates, and `Vec<PatchPost>::clone` plus
`PatchImage` drops run about 15 million times over the three demos, which
means the renderer allocates and frees patch buffers every frame.

### mimalloc: accepted

That allocation churn made the allocator a cheap lever. Swapping glibc
malloc for [mimalloc](https://crates.io/crates/mimalloc) in `doom-app`:

| Build | Timedemo, min | Timedemo, median (n=12) |
|-------|---------------|--------------------------|
| `release`, system allocator | 1.510 s | 1.680 s |
| `release`, mimalloc | 0.910 s | 1.030 s |

About 39% less time per demo. DEMO1-3 `--verify-demo --verify-log` CSVs are
byte-identical to the system-allocator build: the allocator does not touch
playsim state.

## Decision

- `doom-app` gains a `mimalloc` cargo feature, **on by default**, that sets
  `mimalloc::MiMalloc` as the `#[global_allocator]`. Library crates do not
  choose an allocator; only the binary does.
- `--no-default-features` restores the system allocator, for platforms where
  mimalloc's C build is unwanted or for tools such as Valgrind/Miri.
- PGO is not adopted.

## Consequences

- mimalloc is C, built by `cc` from `libmimalloc-sys`. It builds on Linux,
  macOS and Windows (MSVC and GNU) with the toolchains CI already installs.
- The real fix for the churn is in the renderer: cache or borrow the composed
  patch posts instead of cloning them per draw. That is a code change, not a
  compiler flag, and is left for a follow-up; mimalloc stays useful after it
  because the menu, HUD and level loader still allocate.
