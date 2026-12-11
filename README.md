# Doom Engine in Rust

A modular, terminal-based implementation of the classic Doom engine, written in Rust.

## Architecture

The engine is divided into several decoupled crates to ensure separation of concerns and maintainability.

- **`doom-types`**: Core numeric types, math primitives, and bounded values. Zero dependencies, `no_std` compatible, and intended for formal verification.
- **`doom-wad`**: WAD file parsing, lump management, and asset extraction.
- **`doom-map`**: BSP tree traversal, classic binary map parsing, Doom-namespace UDMF `TEXTMAP` parsing, and subsector management.
- **`doom-game`**: The core game logic, including the state machine, player movement, entity interactions, weapons, and collision detection. Completely independent of rendering and audio.
- **`doom-audio`**: Audio backend managing SFX mixing and OPL2 MIDI playback via `cpal`.
- **`doom-net`**: Multiplayer networking logic using UDP sockets, providing client and server implementations for Tic command synchronization.
- **`doom-renderer`**: Software renderer that draws walls, flats, and sprites into an off-screen buffer.
- **`doom-tui`**: Terminal User Interface handling input and displaying the rendered frame using `ratatui` and `crossterm`.
- **`doom-demo`**: Demo recording and playback functionality.
- **`doom-app`**: The main executable that orchestrates all subsystems, handling the main loop, input polling, and configuration.

## Development

- Requires `libasound2-dev` on Linux for audio support.
- Use `cargo run --release` to run the game (it requires a WAD file).
- Build profiles ([ADR 0005](docs/adr/0005-build-profiles.md)): `--release` for everyday
  optimised builds, `--profile dist` for shipped binaries (fat LTO, stripped), and
  `--profile profiling` for perf/flamegraph (release codegen plus line tables).
- Use `cargo doc --open` to explore the extensive internal documentation.

### CI gates (`cargo xtask`)

The GitHub Actions pipeline runs the same `cargo xtask` tasks you can run
locally (see [ADR 0003](docs/adr/0003-ci-pipeline-xtask.md)):

```sh
cargo xtask fmt          # rustfmt check (`--fix` to apply)
cargo xtask clippy       # pedantic + nursery, all targets/features, -D warnings
cargo xtask test         # workspace tests, all features
cargo xtask features     # feature matrix via cargo-hack
cargo xtask nostd        # engine crates without std, for thumbv7em-none-eabihf
cargo xtask coverage     # cargo-llvm-cov, fails under 87% line coverage
cargo xtask verify       # Verus proofs
cargo xtask ci           # everything, in pipeline order
```

Add `--install` to any task to provision what it needs first: ALSA headers
(apt-get, Linux), rustup components, the pinned `cargo-hack` /
`cargo-llvm-cov`, and the pinned Verus release. CI runs every job as
`cargo xtask <task> --install`, so `cargo xtask ci --install` on a fresh
machine is the whole pipeline.

### no_std engine

The engine crates (`doom-types`, `doom-wad`, `doom-map`, `doom-game`,
`doom-renderer`, `doom-demo`) build on `core` + `alloc` alone: depend on them
with `default-features = false` to drop their `std` feature. The playsim and
software renderer then run on any target with an allocator, such as a
microcontroller. The frontends (`doom-app`, `doom-tui`, `doom-present`,
`doom-audio`, `doom-net`) need an OS and stay std-only. See
[ADR 0011](docs/adr/0011-no-std-engine.md).
