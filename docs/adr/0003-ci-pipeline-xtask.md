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
   checks out, bootstraps stable Rust, restores caches and calls
   `cargo xtask <task> --install`, so a green `cargo xtask ci --install`
   locally means a green pipeline. (Amended 2026-12-11: `--install` moved
   the last shell steps into xtask, see item 7.)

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

6. **Verus proofs (added 2026-12-08):** `cargo xtask verify [--install]`
   runs `verus --crate-type lib` on every `crates/*/src/proofs.rs` (what the
   `DOOM_VERIFY=1` build scripts do) and reports every failing file. The
   Verus release is pinned in `xtask/verus-release.txt`; `--install`
   downloads that release into `target/verus/<release>/` with `curl` and
   `unzip` and installs the rustup toolchain named in its `version.json`.
   `VERUS=<path>` overrides the binary. The `verify` CI job needs no other
   job, caches `target/verus` keyed on the pin file, and `cargo xtask ci`
   runs it last. Before this job, proofs were only checked by hand, and two
   doom-game lemmas (from M10 and M11) had in fact never verified.

7. **Provisioning in xtask (added 2026-12-11):** every task takes
   `--install` (`xtask/src/setup.rs`), which installs only what is missing:
   ALSA dev headers via `apt-get` (with `sudo` unless root), rustup
   components (`rustfmt`, `clippy`, `llvm-tools-preview`), and `cargo
   install --locked` of `cargo-hack` / `cargo-llvm-cov` at versions pinned in
   `setup::PLUGINS` (a plugin already on `PATH` is kept). `coverage --lcov`
   appends the llvm-cov summary to `$GITHUB_STEP_SUMMARY` itself, even when
   the floor fails. This replaced the workflow's apt step,
   `taiki-e/install-action`, toolchain `components:` and the inline summary
   script. What stays in YAML is what only Actions can do: checkout, the
   toolchain bootstrap, caches (`Swatinem/rust-cache` also caches
   `~/.cargo/bin`, so plugins build once) and the lcov artifact upload.

## Consequences

- New clippy lints on a new stable toolchain can turn CI red without a code
  change; fix them (or allow them in `Cargo.toml` with a reason) as they land.
- `cargo-hack` and `cargo-llvm-cov` are needed for `features` and
  `coverage`; `--install` builds the pinned versions, and without it the
  xtask names any missing plugin and how to install it. Bump the pins in
  `xtask/src/setup.rs`.
- Linux builds need `libasound2-dev` and `pkg-config` (cpal/ALSA);
  `--install` handles that on apt-based hosts.
- Bumping the Verus pin can break proofs (new vstd, new solver); bump it in
  its own PR and fix the proofs there.

```mermaid
flowchart LR
    fmt --> clippy
    clippy --> test
    clippy --> features
    clippy --> coverage
    verify
```
