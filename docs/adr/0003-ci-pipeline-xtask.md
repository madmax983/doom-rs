# ADR 0003: CI Pipeline via `cargo xtask` (smop), Pedantic Lints, Feature Matrix

**Date:** 2026-12-07
**Status:** Accepted

## Context

The repository had no CI: only CodeQL default setup. `cargo fmt --check`
failed, clippy reported warnings, and only two of eleven crates opted into
the workspace pedantic + nursery lint profile. Several crates carry cargo
features (`loom`, `window`, `style_meter`, `telemetry`, `director`,
`sound_ripples`, `std`) whose cfg-gated code was never built in any check.

## Decision

1. **Gates live in Rust, in `xtask/`.** `cargo xtask <task>` (alias in
   `.cargo/config.toml`) runs each gate through the
   [`smop`](https://crates.io/crates/smop) `sh` module. GitHub Actions only
   installs toolchains and calls the xtask, so a green `cargo xtask ci`
   locally means a green pipeline.

2. **Pipeline order:** `fmt -> clippy -> {test, features, coverage}`.

   | Task | Command |
   |------|---------|
   | `fmt` | `cargo fmt --all --check` |
   | `clippy` | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
   | `test` | `cargo test --workspace --all-features` |
   | `features` | `cargo hack clippy --feature-powerset -- -D warnings`, then `cargo hack test --each-feature` |
   | `coverage` | `cargo llvm-cov --workspace --all-features --fail-under-lines 87` |

3. **Lint level:** every crate sets `[lints] workspace = true`, so the whole
   workspace is held to `clippy::pedantic` + `clippy::nursery` with warnings
   denied in CI. A short list of lints is allowed in the root `Cargo.toml`,
   each with its reason. They fall into two groups:
   - vanilla-shaped code that is kept reviewable against id's C sources
     (wrapping casts, similar names, long ports, match/comparison shapes,
     decimal flag tables);
   - rewrites that would change floating-point rounding (`mul_add`, `hypot`)
     and so break bit-exact demo sync.

4. **Feature matrix:** clippy runs over the full feature powerset (cheap,
   check-only); tests run once per feature, which keeps the run linear.

5. **Coverage floor:** 87% of lines, just under the 88.2% measured baseline,
   so coverage can only rise. The lcov report is uploaded as an artifact.

## Consequences

- New clippy lints on a new stable toolchain can turn CI red without a code
  change; fix them (or allow them in `Cargo.toml` with a reason) as they land.
- `cargo-hack` and `cargo-llvm-cov` are needed locally for `features` and
  `coverage`; the xtask names any missing plugin and how to install it.
- Linux builds need `libasound2-dev` and `pkg-config` (cpal/ALSA).

```mermaid
flowchart LR
    fmt --> clippy
    clippy --> test
    clippy --> features
    clippy --> coverage
```
