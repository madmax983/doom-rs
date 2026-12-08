# ADR 0005: Cargo Build Profiles (release, dist, profiling, test)

**Date:** 2026-12-08
**Status:** Accepted

## Context

The workspace defined no `[profile.*]` sections, so every build used Cargo's
defaults: release with 16 codegen units, no LTO and unwinding panics, and a
test profile at `opt-level = 0`. Two costs followed:

- The release binary was 9.8 MB and left cross-crate inlining on the table
  (the hot paths call across `doom-types`, `doom-game` and `doom-renderer`).
- `cargo test --workspace` spent 70 of its 77 seconds in `doom-renderer`'s
  pixel-level unit tests, which are slow only because they run unoptimised.

Any change here must keep demo sync bit-exact (see `docs/DEMO_SYNC.md`):
the playsim must produce the same per-tic state on every machine.

## Decision

Four profiles in the root `Cargo.toml`:

| Profile | Settings | Used by |
|---------|----------|---------|
| `release` | `lto = "thin"`, `codegen-units = 1`, `panic = "abort"` | `cargo run --release`, demo-sync harness, benches (inherit) |
| `dist` | inherits release; `lto = "fat"`, `strip = true` | binaries handed to players |
| `profiling` | inherits release; `debug = "line-tables-only"`, `strip = "none"` | perf / flamegraph / samply |
| `test` | `opt-level = 1` for workspace crates; `opt-level = 0` for `"*"` (dependencies) | `cargo test`, `cargo llvm-cov` |

```mermaid
flowchart LR
    dev["dev (Cargo default)"] --> test["test: opt 1 for our crates"]
    release["release: thin LTO, 1 CGU, abort"] --> dist["dist: fat LTO, stripped"]
    release --> profiling["profiling: + line tables"]
    release --> bench["bench (Cargo inherits)"]
```

Not committed, on purpose:

- **No fast-math and no `target-cpu`** in `Cargo.toml` or `.cargo/config.toml`.
  Rust never enables fast-math, and LTO/codegen-unit choices do not change
  float or integer semantics, but a committed `target-cpu=native` would make
  binaries non-portable. `RUSTFLAGS="-C target-cpu=x86-64-v3"` stayed
  bit-exact on DEMO1-3 and measured about 5% faster at the median (inside the
  run-to-run noise), so it is left as a local opt-in.
- **No dev-profile change.** A debug build already plays DEMO1 at about
  760 tics/s, over 20x the 35 Hz game rate, so `cargo run` is playable.
- **No custom linker.** Rust 1.90+ already links with `rust-lld` on
  `x86_64-unknown-linux-gnu`.

## Measurements

Rust 1.97, 4-core cloud container, shareware `doom1.wad`. Timedemo time is
the sum of `--timedemo DEMO1..3` (playsim + software render, no audio/TTY),
runs interleaved across binaries to cancel machine drift.

| Build | Timedemo, min | Timedemo, median (n=20) | Binary |
|-------|---------------|--------------------------|--------|
| Before (Cargo default release) | 1.560 s | 1.650 s | 9.8 MB |
| `release` | 1.450 s | 1.580 s | 3.2 MB |
| `dist` | 1.500 s | 1.570 s | 2.6 MB |

Release with fat LTO measured the same speed as thin LTO, but an incremental
release rebuild after touching `doom-game` took 32 s with fat LTO, 18 s with
thin, and 10 s without LTO. Thin LTO is therefore the everyday `release`;
fat LTO is reserved for `dist`.

| Test suite (`cargo test --workspace --all-features`) | Clean build | Run |
|-------|-------------|-----|
| Before (`opt-level = 0`) | 71 s | 77 s |
| `opt-level = 1` everywhere (rejected) | 182 s | 10 s |
| Chosen: `opt-level = 1` for workspace crates only | 90 s | 11 s |

Incremental test rebuilds after editing `doom-renderer` or `doom-game` took
3 s both before and after. Debug assertions and overflow checks stay on in
the test profile. Workspace line coverage under `cargo llvm-cov` is 88.27%
(floor 87%).

**Bit-exactness:** `--verify-demo DEMO1/2/3 --verify-log` CSVs from the
`release` and `dist` builds are byte-identical to the pre-change build.

## Consequences

- `panic = "abort"` means release builds cannot `catch_unwind`. Nothing in the
  workspace does; panic hooks (terminal restore) still run before the abort.
  Cargo ignores `panic` for test and bench targets, so tests are unaffected.
- `cargo build --release` takes about the same time from clean (~85 s) but a
  little longer to relink incrementally (18 s vs 10 s).
- Re-measure with the timedemo loop above before changing these settings, and
  re-diff the demo-sync CSVs.
