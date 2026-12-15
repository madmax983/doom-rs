# doom-rs → Chocolate Doom Parity Roadmap

> Goal: bring **doom-rs** to feature parity with **Chocolate Doom**, the reference vanilla-accurate Doom source port. This document is a current-state inventory, a gap list grouped by subsystem, and a prioritized milestone plan. It is analysis only — no features are implemented yet.
>
> _Last updated: 2026-12-08._
>
> **Status note (2026-12-08):** M3 (IWAD detection), M4 (config) and M5 (CLI) have shipped, and M10 below (monster state/code-pointer parity) landed. The executive summary and §2 table are kept as the July 2026 baseline; read §5 for what is done.

## 0. Executive summary

doom-rs is already a **remarkably complete** Doom engine: ~115k lines of Rust across a 10-crate workspace, ~2,800 unit tests, and near-zero stubs. WAD loading, the software BSP renderer, the full playsim, complete monster AI, all map specials, all 9 weapons, HUD/status bar, menus, automap, cheats, OPL music, and digital SFX are all **fully implemented and heavily tested**.

The parity gaps are therefore **not** "big missing features" — they are **vanilla-fidelity** gaps: the things Chocolate Doom exists to guarantee. The single most important framing point:

> **doom-rs is a terminal (TUI) port, not an SDL port.** It renders a vanilla-style 8-bit paletted software framebuffer, but presents it in the terminal (ratatui/crossterm: halfblocks/sixel/kitty/etc.). There is no SDL2/wgpu window today. This means *pixel-for-pixel display fidelity* and *DOS input feel* — two of Chocolate Doom's stated goals — are out of scope for the *simulation-parity* effort. What **is** achievable and valuable here is **simulation-level parity**: bit-exact playsim, demo sync, vanilla limits/overflow behavior, config/savegame/CLI compatibility. This roadmap targets simulation parity; presentation is a **separate workstream**, and the chosen path for a windowed presentation is the **`abrash`** library (decision §6.2, design in [`ABRASH_INTEGRATION.md`](ABRASH_INTEGRATION.md)) rather than a from-scratch SDL/GPU backend.

**Top 5 gaps (highest severity first):**
1. **Vanilla limits & overflow behavior** — doom-rs uses dynamic `Vec`/`ArrayVec` clip buffers and verification-oriented caps, so it is effectively *limit-removing*. It will not reproduce visplane-overflow crashes, tutti-frutti, medusa, all-ghosts/intercepts overflow, or the "no more plats" fatal — all of which Chocolate reproduces on purpose.
2. **Vanilla demo sync (bit-exactness)** — the LMP format (v1.9 / version 109) is present, but tic-by-tic sync against real DOS/Chocolate `.lmp` demos is **unverified**. This is the hardest and most important acceptance test, gated on exact `M_Random` (`rndtable[256]`) call order.
3. **Config file handling** — **absent**. No `default.cfg` / `chocolate-doom.cfg` read or write; all settings are CLI-only.
4. **Game-mode / IWAD auto-detection** — **absent**. No automatic identification of shareware / registered / Ultimate / Doom II / Final Doom (Plutonia/TNT) / Chex / HACX from IWAD lumps.
5. **CLI arg parity** — several vanilla flags missing (`-nomonsters`, `-respawn`, `-fast`, `-turbo`, `-episode`, `-loadgame`, `-deathmatch`/`-altdeath`, `-file`, response files); doom-rs uses GNU `--long` conventions rather than vanilla single-dash.

**Proposed milestone order:** M1 Playsim correctness + demo sync → M2 Vanilla limits/overflow (opt-in compat mode) → M3 Game-mode auto-detection → M4 Config files → M5 CLI parity → M6 Sound completeness → M7 Vanilla savegame format → M8 Vanilla netplay → M9 Content polish (cast call, BEX). Rationale below.

## 1. Reference target: what "parity" means

Chocolate Doom's design philosophy is deliberately minimalist and historically accurate: 100% free/open-source, **accurate reproduction of the original DOS versions including bugs**, and **compatibility with DOS demo, config, and savegame files**. It refuses gameplay enhancements (no hi-res, mouselook, jumping) — anything that changes feel or breaks vanilla compat is out of scope. That strict bug-for-bug replica is the correct bar for a parity-focused engine.

Sources: [PHILOSOPHY.md](https://github.com/chocolate-doom/chocolate-doom/blob/master/PHILOSOPHY.md), [NOT-BUGS.md](https://github.com/chocolate-doom/chocolate-doom/blob/master/NOT-BUGS.md), [Doom Wiki: Chocolate Doom](https://doom.fandom.com/wiki/Chocolate_Doom).

### "Iron Doom" — the other named target

The user also named **Iron Doom** as a parity target. It is **real** and is _not_ a misremembering of Crispy Doom:

- **Repo:** [`Henrique194/iron-doom`](https://github.com/Henrique194/iron-doom) — "A modern and readable Doom source port written in Rust."
- **Basis:** a Rust rewrite **based on the Chocolate Doom codebase**, using **Bevy's ECS** to map C patterns into idiomatic Rust; GPL-3.0.
- **Status:** young/niche — first release **v0.1.0 on 2024-12-24**, single author, ~55 stars, ~12 commits at time of research. The author explicitly flags the **legacy-demo desync caveat** (readability refactors risk breaking bit-exact sync) — the exact tension this roadmap centers on.
- **Announcement:** [Doomworld: "Iron Doom 0.1.0 (Dec 24, 2024)"](https://www.doomworld.com/forum/topic/150233-iron-doom-010-dec-24-2024/).

**Implication:** Iron Doom is doom-rs's closest existing peer (Rust + Chocolate-based + same demo-sync tension). Iron Doom's C→Rust mapping (Bevy ECS) and its readability-vs-bit-exactness notes are worth studying. **Decision (see §6):** Iron Doom is a **code cross-reference only**, not a fidelity target — **Chocolate Doom is the sole fidelity bar**. Because Iron Doom itself targets the strict-Chocolate bar, its implementation choices remain a useful reference while the acceptance tests stay anchored on Chocolate.

**Crispy Doom** (in case it was the intended target — no evidence it is): Chocolate + optional limit-removal, hi-res (640×400+), widescreen, uncapped fps, mouselook/crosshair, full DeHackEd+BEX — all **off by default**, preserving demo/config/save/net compat. Distinction: **Chocolate = strict replica; Crispy = Chocolate + opt-in QoL; Iron Doom = Rust rewrite of the strict-Chocolate target.** If limit-removal/hi-res is ever wanted without breaking vanilla compat, Crispy is the model — see M2's opt-in framing.

Sources: [fabiangreffrath/crispy-doom](https://github.com/fabiangreffrath/crispy-doom), [Doom Wiki: Crispy Doom](https://doomwiki.org/wiki/Crispy_Doom).

## 2. Current-state inventory

Repo layout (lines approximate):

| Crate | Lines | Responsibility |
|---|---|---|
| `doom-types` | 2,766 | fixed-point, angles/BAM, bbox, limits, weapons, mobj kinds (`no_std`) |
| `doom-wad` | 1,895 | WAD parse + PWAD override stack |
| `doom-map` | 5,732 | BSP, classic + UDMF map parse, exporters |
| `doom-game` | 50,288 | all playsim: mobj, AI, weapons, specials, combat, savegame, cheats, dehacked, sound logic |
| `doom-renderer` | 30,998 | walls/flats/sprites/sky/masked, statusbar, automap, menus, intermission, wipe, fonts |
| `doom-audio` | 4,065 | OPL2 synth, MUS/MIDI, SFX mixer, spatial |
| `doom-net` | 2,916 | custom UDP relay + rollback netcode |
| `doom-demo` | 1,491 | LMP demo record/playback |
| `doom-tui` | 3,742 | terminal render/input |
| `doom-app` | 11,247 | main loop, CLI, orchestration, alt-renderer + AI-director extras |

### Subsystem status

| Subsystem | Status | Notes / evidence |
|---|---|---|
| WAD loading | **FULL** | `doom-wad/src/wad.rs` (`WadFile::parse`, IWAD/PWAD kind, `find_map_marker`), classic + UDMF lump groups; PWAD override stack (last-wins); PNAMES/TEXTURE1/2/flats/sprites consumed by renderer. |
| Renderer (software BSP) | **FULL** | `doom-renderer/src/view/`: a fixed-point port of `r_main.c`, `r_bsp.c`, `r_segs.c`, `r_plane.c`, `r_things.c`, `r_sky.c` and `r_draw.c` (since 2026-12-14, [ADR 0014](adr/0014-vanilla-fixed-point-renderer.md)); frames match Chocolate Doom pixel for pixel whenever the game state matches (`tools/oracle/render_diff.sh`). Palette flashes, screen melt (`wipe.rs`), animated flats/switches. _Presentation is terminal, not SDL._ Sprite lumps that name two rotations (`SARGA2A8`: rotation 2, and rotation 8 mirrored) are filed under both, as `R_InstallSpriteLump` does; before 2026-12-08 the cache only knew the full name, so most monsters vanished from six of eight viewing angles. The view window follows `R_SetViewSize` (since 2026-12-09, [ADR 0008](adr/0008-view-window-and-low-detail.md)): screen sizes 3-11 with the `FLOOR7_2`/`GRNROCK` border and bevel, horizon on row 84 above the status bar, full screen without it at size 11, low detail with doubled columns, and the weapon placed and scaled like `R_DrawPSprite`. Before, every frame was 320x200 with the horizon on row 100. |
| Playsim / thinkers | **FULL** | `Fixed16_16` FRACBITS=16 (`fixed.rs`), BAM angles; ticker/phase machine; `p_try_move`/`p_slide_move`, blockmap+intercepts (`trace.rs`, `sight.rs`); full mobj/state tables. |
| Monster AI | **FULL** (since M10) | `doom-game/src/actions.rs` + `monster_attacks.rs`. Before M10 the monster state tables were abridged (4-frame walk cycles, 1-frame pain, missing raise/xdeath chains) and several `A_*` pointers were approximations; M10 regenerated every monster chain from `info.c` and ported the remaining `p_enemy.c` pointers line for line. `tests/vanilla_monster_chains.rs` pins all 630 reachable states. M11 added `A_BFGSpray` and the full Icon of Sin. |
| Map specials | **FULL** | `specials.rs` + `linedef_dispatch.rs` + `switch.rs` + `movers.rs`: doors, lifts/plats (incl. perpetual), floors/ceilings, crushers, stairs, donut, teleports, scrollers, all light effects, textured switches. |
| Player / weapons | **FULL** | health/armor/god/berserk; all 9 weapons, ammo types, switching, all `A_*` weapon actions; view bob; radius/LOS-gated damage. |
| Pickups | **FULL** | weapons/ammo/health/armor/keys/powerups/backpack; item-count stats. |
| HUD / status bar | **FULL** | `statusbar.rs` (`draw_status_bar`, digits, keys, mugshot/face, arms); messages; fullscreen + bar modes. |
| Menus | **PARTIAL** | main/episode/skill, 6-slot load/save, options. New Game starts the chosen episode's first map (MAP01 for Doom II, which skips the episode page); The Ultimate Doom lists four episodes and shareware refuses episodes 2-3 with vanilla's `SWSTRING` text (since 2026-12-08; before, New Game restarted whatever map was loaded). Vanilla message boxes (`M_StartMessage`, since 2026-12-08) are drawn in the HU font and centred as in `M_Drawer`. They cover the quit confirmation (the eight Doom 1 or Doom II quit lines, then the quit sound and a 1.5 s wait before exiting), the Nightmare check, End Game (back to the title screen, or `DSOOF` when no game is running), `SWSTRING` and `SAVEDEAD`. Any key on the title screen opens the menu. The Options page is vanilla's (since 2026-12-08): End Game, Messages, Graphic Detail, Screen Size and Mouse Sensitivity, with the `M_MSGON`/`M_GDHIGH` patches and `M_DrawThermo` sliders, plus the Sound submenu for the volume sliders. The cursor skips the thermometer rows, Enter on a slider moves it right, and the skull sits 5 px above the row as in vanilla. Turning messages off really hides HUD messages, though the "Messages OFF" note still shows. All four settings load from and save to `default.cfg`. Screen Size and Graphic Detail drive the renderer (since 2026-12-09, [ADR 0008](adr/0008-view-window-and-low-detail.md)), and `-` / `=` resize the view during play. **Missing:** the terminal front end has no mouse, so sensitivity is only stored. Also missing: quicksave/quickload prompts, netgame message variants, Read This! pages, and menu navigation sounds. |
| Automap | **FULL** (since M13) | Port of `am_map.c` ([ADR 0010](adr/0010-vanilla-automap.md)): only lines the 3D view has drawn (`ML_MAPPED`, saved), the computer map, `iddt` lines then things, follow, grid, zoom, pan, `0` whole-map toggle, ten `AMMNUM` marks, the `HU` level title. Before M13 it drew every line from the start and ignored `iddt`. |
| Sound (SFX + music) | **PARTIAL** | Digital SFX (`cpal`) + spatial; from-scratch **OPL2 FM synth**, GENMIDI bank, MUS parser, WAV export; priority/dedup. **Missing: PC speaker (DP*/PCSND).** No native-MIDI / Timidity / GUS device options. |
| Savegames | **PARTIAL (non-vanilla)** | Custom binary format (`SAVE_VERSION=3`), works but **not byte-compatible** with Chocolate `.dsg`; a minimal `savegame_vanilla.rs` stub exists. |
| Demos | **PARTIAL** | Vanilla 13-byte LMP header (v1.9/version 109); record/playback/timedemo; deterministic capture repro. **Bit-exact sync vs real Chocolate/DOS `.lmp` is unverified.** |
| Intermission / finale | **FULL** (since M9a) | WI stats screen; `doom-game/src/finale.rs` ports `f_finale.c`: vanilla texts and flats for Doom, Doom II, TNT and Plutonia, the Doom II mid-game texts (MAP06/11/20/30, secret MAP15/31), art screens, the E3 bunny scroll and the Doom II cast call. |
| Cheats | **FULL** | iddqd, idkfa, idfa, idclip, idspispopd, idbehold[vsiral], idclev, idmus, IDDT, choppers; prefix-conflict handling. |
| Multiplayer / netcode | **PARTIAL (non-vanilla)** | Custom UDP relay + rollback + CRC32 desync detect; **not** vanilla lockstep/Doomcom — will not interoperate with vanilla/Chocolate netgames. |
| Config files | **ABSENT** | No `default.cfg` / `.cfg` read or write anywhere; settings are CLI-only. |
| CLI args | **PARTIAL** | Has `--iwad`, `--pwad`×N, `--warp`, `--skill`, `--compat`, `--record`, `--playdemo`, `--timedemo`, `--deh`, net flags, exporters. **Missing: `-nomonsters`, `-respawn`, `-fast`, `-turbo`, `-episode`, `-loadgame`, `-deathmatch`/`-altdeath`, `-file`, response files.** GNU `--long` convention, not vanilla single-dash. |
| Game-mode detection | **PARTIAL (weak)** | `GameMode` enum is only SinglePlayer/Deathmatch; **no IWAD-based gamemode/gamemission auto-detection**; episode/map only from `--warp`. Doom II vs Doom 1 naming handled; Final Doom / shareware gating not auto-detected. |
| DeHackEd | **DONE (every vanilla section applies)** | `-deh a.deh b.bex` patches the live info tables before anything spawns (M12c-M12e, [ADR 0009](adr/0009-dehacked-runtime-tables.md)): Thing (all 23 vanilla keys, raw units), Frame (fullbright `0x8000`, `Unknown 1/2`), `Pointer`, BEX `[CODEPTR]`, Weapon, Ammo, Misc, `Text` (doom.exe length limit, `*allow-long-strings*`), BEX `[STRINGS]` and `Cheat` (vanilla length limit, `*allow-long-cheats*`) apply. Other BEX sections (`[PARS]`, `[HELPER]`, `[SPRITES]`) are skipped with a warning. |
| Vanilla limits | **DIVERGENT** | `limits.rs` caps are verification bounds, often smaller than vanilla (e.g. `MAX_VISIBLE_THINGS=64` vs vanilla 128) and non-fatal; dynamic buffers make the renderer effectively limit-removing. **No overflow emulation.** |

**Beyond a plain port:** doom-rs also ships a "cogmind" ASCII/tile alt-renderer + FOV, an AI-director + GeoJSON telemetry, a map analyzer with chokepoint analysis, SVG/OBJ/GeoJSON/HTML/JSON exporters, and cargo-fuzz targets. These are orthogonal to parity.

## 3. Vanilla-fidelity reference data

Static limits Chocolate preserves (targets for M2's opt-in compat mode):

| Limit | Symbol | Vanilla value | Failure mode |
|---|---|---|---|
| Visplanes | `MAXVISPLANES` | 128 | "No more visplanes" overflow crash |
| Drawsegs | `MAXDRAWSEGS` | 256 | overflow / HOM |
| Vissprites | `MAXVISSPRITES` | 128 | sprites flicker in/out by sort order |
| Intercepts | `MAXINTERCEPTS` | 128 | overflow → UB; "all-ghosts" bug |
| Openings | `MAXOPENINGS` | 16384 | column-clip overflow |
| Active plats | `MAXPLATS` | 30 | fatal "P_AddActivePlat: no more plats!" |
| Savegame buffer | `SAVEGAMESIZE` | 180224 bytes (~180 KB) | "Savegame buffer overrun" crash |
| Demo buffer | — | ~128 KB | recording stops / exits |

Demo compatibility: Chocolate has no PrBoom `-complevel`; instead `-gameversion` selects a released DOS build (`1.666, 1.7, 1.8, 1.9, ultimate, final, final2, hacx, chex`); `-longtics` records hi-res "1.91" demos; `-shortticfix`, `-demoextend`, `-maxdemo`. Sound: OPL2/OPL3 emulation (default), MUS→MIDI, native MIDI / Timidity, GUS, PC speaker (Doom/Strife/Chex only), digital SFX with vanilla pitch shift + channel cutoff. Netplay: vanilla-compatible peer lockstep + dedicated `chocolate-server`, drone/spy modes. Config: DOS `default.cfg` + `chocolate-doom.cfg`; full vanilla arg set + `@file` response files.

Sources: [Static limits](https://doomwiki.org/wiki/Static_limits), [Compatibility](https://www.chocolate-doom.org/wiki/index.php/Compatibility), [Command line arguments](https://www.chocolate-doom.org/wiki/index.php/Command_line_arguments), [README.Music.md](https://github.com/chocolate-doom/chocolate-doom/blob/master/README.Music.md).

## 4. Gap list grouped by subsystem

**Simulation correctness (the parity core)**
- Verify `M_Random` uses the exact `rndtable[256]` values **and** exact call order/count; ensure UI/menu randomness never advances the game index.
- Prove tic-by-tic demo determinism against a corpus of real DOS/Chocolate `.lmp` demos.
- Implement `-gameversion`-style behavior selection for the subtle per-version playsim differences.

**Vanilla limits & overflow (opt-in "vanilla-compat" mode)**
- Reintroduce fixed-size buffers with vanilla caps and reproduce the overflow *consequences* (visplane crash, tutti-frutti, medusa, all-ghosts/intercepts, spechit, "no more plats", savegame-buffer overrun). Gate behind a compat toggle so the default limit-removing behavior stays available (the Crispy model).

**Compatibility surfaces**
- Config: read/write DOS `default.cfg` + a `chocolate-doom.cfg`-equivalent; map settings to CLI overrides.
- Savegames: optional vanilla `.dsg` read/write under the ~180 KB buffer semantics.
- Netcode: a vanilla lockstep mode + dedicated-server, distinct from the existing rollback relay.
- CLI: add the missing vanilla flags and a vanilla single-dash parsing mode + `@file` response files.
- Game-mode/mission auto-detection from IWAD lumps (shareware/registered/Ultimate/Doom II/Plutonia/TNT/Chex/HACX/FreeDoom), with correct lump gating.

**Sound**
- PC speaker (DP* lumps) emulation; optional native-MIDI/Timidity/GUS music device selection.

**Content polish**
- ~~Doom II cast call (`F_CastPrint`/castorder); finale art/bunny screens.~~ Done in M9a.
- DeHackEd BEX completeness (`[PARS]`, `[HELPER]`, `[SPRITES]`, BEX string mnemonics).

**Presentation (separate workstream, not part of simulation parity)**
- Pixel-identical display output and DOS input-timing "feel" are **not** part of the simulation-parity effort and are **not** delivered by the terminal path. A windowed presentation path is planned via the **`abrash`** library (decision §6.2) rather than a from-scratch SDL2/wgpu backend; design in [`ABRASH_INTEGRATION.md`](ABRASH_INTEGRATION.md). This is tracked as its own workstream — it does not gate, and is not gated by, the simulation-parity milestones (M1–M9).

## 5. Prioritized milestone plan

Effort is expressed as relative size — **S** (small/localized), **M** (moderate), **L** (large/cross-cutting), **XL** (very large / research-heavy) — not calendar time.

### M1 — Playsim correctness + demo playback _(XL)_ — foundation, do first
Everything else rides on deterministic simulation. Verify `rndtable[256]` and M_Random call order; build a demo-sync regression harness that plays a corpus of known DOS/Chocolate `.lmp`s under `-timedemo` and asserts identical end-state (tic count, checksums, player position/kills). Add `-gameversion`-equivalent behavior switches for per-version differences. **Acceptance:** a curated `.lmp` corpus (incl. Compet-N demos) plays to completion without desync. This is the single highest-value milestone and the hardest.

### M2 — Vanilla limits & overflow emulation _(L)_ — opt-in compat mode
Add a `vanilla-compat` toggle that swaps the dynamic clip/plane/sprite buffers for fixed vanilla-sized arrays and reproduces overflow consequences (see §3 table). Chocorenderlimits-style counters make good test oracles. Keep limit-removing as the default. **Acceptance:** known limit-breaking maps overflow at the same points as Chocolate.

### M3 — Game-mode / IWAD auto-detection _(M)_
Identify game/mission from IWAD lumps and set correct episode/level structure, sky, finale text, and lump gating (shareware/registered/Ultimate/Doom II/Plutonia/TNT/Chex/HACX/FreeDoom). Unblocks correct content selection for M1's demo corpus and M5's CLI. **Acceptance:** each supported IWAD boots into the right game mode with correct maps/skies/text.

### M4 — Config file handling _(M)_
Read/write DOS `default.cfg` + a `chocolate-doom.cfg`-equivalent; wire settings through to the engine with CLI overrides. **Acceptance:** a vanilla `default.cfg` is read and round-tripped; key bindings and sound/video settings apply.

### M5 — CLI arg parity _(M)_
Add `-nomonsters`, `-respawn`, `-fast`, `-turbo`, `-episode`, `-loadgame`, `-deathmatch`/`-altdeath`, `-file`, and `@file` response files; add a vanilla single-dash parsing mode alongside the existing GNU `--long` flags. **Acceptance:** the standard vanilla command lines launch equivalent sessions.

### M6 — Sound completeness _(M)_
PC speaker (DP* lump) emulation; optional native-MIDI/Timidity/GUS device selection to complement the existing OPL2 synth. **Acceptance:** PC-speaker mode produces the vanilla beeps; music device is selectable.

### M7 — Vanilla savegame format _(M)_
Optional `.dsg` read/write matching the vanilla layout and ~180 KB buffer semantics, alongside the existing custom format. **Acceptance:** a Chocolate-written `.dsg` loads in doom-rs and vice-versa.

### M8 — Vanilla netplay _(L)_
A vanilla-compatible peer-lockstep mode + dedicated-server, distinct from the existing rollback relay. Depends on M1's determinism. **Acceptance:** doom-rs syncs a netgame using the lockstep model (interop with Chocolate is a stretch goal).

### M9 — Content polish _(S–M)_
Doom II cast call, finale art/bunny screens, and DeHackEd BEX completeness (`[PARS]`, `[HELPER]`, `[SPRITES]`, string mnemonics). **Acceptance:** Doom II ending plays the cast call; BEX patches apply fully.

#### M9a — Finale and cast call — **done 2026-12-08**
`f_finale.c` is ported as a pure state machine (`doom-game/src/finale.rs`) with a separate drawer (`doom-renderer/src/finale.rs`). The finale texts are now vanilla's (the old ones were invented, and their length sets the Doom 1 text timing), typed in the HU font over the tiled flat from `textscreens[]`. Doom 1 moves on to `HELP2`/`CREDIT`, `VICTORY2`, the E3 bunny scroll with its "THE END" stamp, or `ENDPIC`, and stays there until the player uses the menu, as in vanilla. Doom II shows the tally first, then the text after MAP06, MAP11, MAP20, MAP30 and the MAP15/MAP31 secret exits; a button after 50 tics loads the next map, or after MAP30 starts the cast call (walk, alternating attacks with the vanilla sound hacks, a key press kills, holding fire restarts it). Final Doom packs get their own texts. Music follows `mus_victor`/`mus_read_m`/`mus_bunny`/`mus_evil`. The player's `info.c` state chain (run, attack, pain, death, gib) and `mobjinfo` states are now vanilla, and the player mobj's states tick as in `P_MobjThinker`, so the death animation plays and `A_PlayerScream` gives the death cry (`DSPLDETH`, or `DSPDIEHI` for a Doom II over-kill), which never played before. Map progression now follows `G_DoCompleted`: any Doom 1 secret exit leads to ExM9, ExM9 returns to E1M4/E2M6/E3M7/E4M3, and episode 4 progresses at all. Decision record: [ADR 0006](adr/0006-finale-state-machine.md). **Acceptance:** finale unit tests per stage, renderer tests against vanilla coordinates, and DEMO1-3 per-tic logs byte-identical. **Still open in M9:** BEX completeness.

### M10 — Monster state and code-pointer parity _(L)_ — **done 2026-12-08**
Every monster's `info.c` state chain (spawn, see, pain, melee, missile, death, xdeath, raise) and `mobjinfo` stats, plus the monster projectiles, are now generated from Chocolate Doom's `info.c`, and the remaining `p_enemy.c` code pointers are line-for-line ports (`A_VileChase` corpse raising, `A_Tracer` homing, `A_FatAttack1-3`, `A_PainShootSkull`, `A_BossDeath` incl. the Ultimate/Doom II rules, `A_KeenDie`, refires, footsteps). Adds the Chaingunner (`MT_CHAINGUY`). Decision record: [ADR 0004](adr/0004-vanilla-info-c-fixture.md). **Acceptance:** the `info.c` fixture test passes, and DEMO1-3 per-tic logs are byte-identical before and after.

### M11 — BFG spray and Icon of Sin _(M)_ — **done 2026-12-08**
`A_BFGSpray` (40 autoaim rays from the shooter, `MT_EXTRABFG` flashes, 15d8 per hit) replaces a BFG that only exploded. The Icon of Sin is rebuilt from `p_enemy.c`: the shooter (`MT_BOSSSPIT`, `DoomEd` 89) and spawn spots (`MT_BOSSTARGET`, 87) are now spawned at all (before, MAP30 could never spawn a monster), `A_BrainAwake` collects targets, `A_BrainSpit` aims real `MT_SPAWNSHOT` missiles with vanilla flight times and the easy-skill throttle, `A_SpawnFly` uses vanilla's monster table and telefrags on MAP30, and the brain's pain/scream/explode/die chain matches `info.c`. `gameskill` is now set from the chosen skill (it was stuck at Hurt Me Plenty, which also disabled Nightmare respawns). The `info.c` fixture now covers 666 states.

### M12a — Vanilla state numbering _(L)_ — **done 2026-12-09**
`states[]` is now all 967 vanilla `info.c` states in vanilla order, and `sprnames[]` is the 138 vanilla sprites (before, 811 states in doom-rs's own order, which made every DeHackEd frame number point at the wrong state). The weapon chains are now vanilla too: the pistol flash is `PISF`, the plasma gun fires every 3 tics with a 20-tic `A_ReFire` cooldown, the BFG fires on `S_BFG3` after `A_GunFlash`, the super shotgun reload has vanilla tics and sounds, and flashes end in `S_LIGHTDONE`. Save version is now 5 because saves store state numbers. **Acceptance:** `tests/vanilla_states.rs` pins every state at its vanilla index, and DEMO1-3 per-tic logs are byte-identical before and after. **Next:** M12b, vanilla `mobjtype` numbering with full `mobjinfo`; M12c, apply DeHackEd patches to the live tables.

### M12b — Vanilla thing types and `mobjinfo` _(L)_ — **done 2026-12-09**
`MobjKind` is now the 137 vanilla `mobjtype_t` numbers (was 79 in its own order), and `mobjinfo[]` has every vanilla field in vanilla units: `doomednum`, the five sounds (new `doom_types::sfx::SfxId`, vanilla `sfxenum_t`), `reactiontime`, `damage`, and raw `speed`. The `MF_*` bits are vanilla `mobjflag_t` (doom-rs lacked `MF_SLIDE`, so every bit from `MF_FLOAT` up was off by one). `P_SpawnMapThing` now finds the type by scanning `mobjinfo[]` and spawns every map thing as a real state-driven mobj, as vanilla does. Before, only monsters, items and solid decorations had mobjs, items sat on a placeholder `S_NULL` state, and non-solid decorations (corpses, torches, candles, blood) were never drawn at all. `A_VileChase` now steps by vanilla `speed * xspeed` (it multiplied by a fixed-point speed). Save version is now 6. **Acceptance:** `tests/vanilla_mobjinfo.rs` pins all 23 fields of every type, and DEMO1-3 per-tic logs are byte-identical before and after.

### M12c — `DeHackEd` applies to the live tables _(L)_ — **done 2026-12-09**
`doom_game::tables` holds a write-once copy of `states[]` and `mobjinfo[]` that the app builds from every `-deh` file in order, validates and installs before the first spawn (also for demos). Every reader goes through `tables::states()` / `tables::mobjinfo()`. The parser was rewritten to Chocolate Doom's rules: vanilla keys without regard to case, C `atoi` values in raw vanilla units, `Thing N` patches `N - 1`, `Pointer K (Frame N)` copies K's original pointer, `Text X Y` reads exactly X+Y characters, unknown lines warn and bad headers fail. Missile stats now come from the live `mobjinfo[]`. Decision record: [ADR 0009](adr/0009-dehacked-runtime-tables.md). **Acceptance:** parser and apply unit tests, `tests/dehacked_install.rs` (a patched imp spawns with the patched health, size and state tics), a no-op patch keeps DEMO1 byte-identical while a 1000-HP zombieman patch changes it. **Next:** weapon/ammo/misc tables (M12d), then strings and sound names (M12e).

### M12d — weapon, ammo and Misc tables drive play _(L)_ — **done 2026-12-09**
The live tables gained vanilla `weaponinfo[]`, `maxammo[]`, `clipammo[]` and the `deh_misc` values, and DeHackEd `Weapon`, `Ammo` and `Misc` sections and frame `Unknown 1/2` now apply. The code that reads them was ported from `p_pspr.c` and `p_inter.c` at the same time: the psprite machine takes up/down/ready/attack/flash states from `weaponinfo[]`; `A_Fire*` run in vanilla order (sound, `S_PLAY_ATK2`, `DecreaseAmmo` with the `maxammo[]` overflow, flash, shot; plasma draws its flash `P_Random` before the missile; the chaingun flash follows its firing frame; `A_FireBFG` and `A_FireMissile` set no flash); `P_CheckAmmo` uses `BFG cells/shot` and vanilla's switch preferences by game edition (`GameState::edition`, set from the IWAD); `A_WeaponReady` no longer lowers an empty gun before the trigger; `P_SetPsprite` honours `misc1/misc2`; the old sprite-mismatch reset is gone. Pickups are identified by sprite as in `P_TouchSpecialThing`, with `clipammo[]` clips, double ammo on ITYTD and Nightmare, the backpack flag (save version 7), `P_GiveWeapon` refusing a pickup that gives nothing, the commercial-only megasphere, `MF_SHADOW` for invisibility and Misc health and armor values. The `P_PlayerThink` counters now run, so powers expire (they never did) and the bonus and damage flashes fade. Damage no longer throws away overheal, the player starts with Misc `Initial Health`/`Initial Bullets`, IDDQD/IDFA/IDKFA/IDBEHOLD follow `st_stuff.c` and the Misc values, and `Monsters Infight = 202` lets kin hurt each other. **Acceptance:** unit tests per rule, `tests/dehacked_weapons.rs` (a patched pistol draws shells, a patched clip gives 7, `Unknown 1` moves the weapon, patched start health and god-mode health), DEMO1-3 per-tic logs byte-identical. **Next:** M12e, strings (Text, `[STRINGS]`, cheats, pickup messages) and monster sounds from `mobjinfo[]`.

### M12e — `DeHackEd` strings and pickup messages _(M)_ — **done 2026-12-09**
`Text` and BEX `[STRINGS]` now apply. `doom_game::strings` holds the 290 `d_englsh.h` strings and the BEX mnemonic table, generated from Chocolate Doom's `deh_bexstr.c`. The replacements live in `InfoTables::strings`, read through `tables::deh_string` (Chocolate's `DEH_String`). `Text` keeps doom.exe's length limit unless `*allow-long-strings*` came first; `[STRINGS]` mnemonics match case-sensitively and unknown ones are skipped. The renderers take sprite names from `tables::sprite_name`, and sounds and music load from `tables::deh_lump_name` (`"ds%s"`/`"d_%s"` over the renamed name). The player now has vanilla's `player->message`: every `P_TouchSpecialThing` pickup sets its `GOT*` message (keys only the first time, and the medikit keeps vanilla's never-shown `GOTMEDINEED`), locked doors say `PD_*K` for manual doors and `PD_*O` for switched ones, and the HUD shows each message for `HU_MSGTIMEOUT` (4 s). The finale text, flat and cast names and the menu message boxes (quit, Nightmare, end game, save while dead, shareware episode) go through `deh_string`, and so do menu and finale sounds. The finale tunes (`D_VICTOR`, `D_READ_M`, `D_BUNNY`, `D_EVIL`) are now loaded, so the finale has music. **Acceptance:** parser/apply unit tests (length limit, magic comment, mnemonics), pickup and door message tests, `tests/dehacked_strings.rs` (an installed patch renames a sprite, a sound and a music lump and changes the pickup, finale, cast and quit texts), DEMO1-3 per-tic logs byte-identical. **Next:** M12f, the `Cheat` section with a single vanilla cheat detector (doom-app runs two today, and the cheat messages are not vanilla's `STSTR_*`), and monster sounds from `mobjinfo[]`. Also found: locked blaze doors 99 and 133-137 open at normal speed.

### M12f — vanilla cheats and music numbering _(M)_ — **done 2026-12-10**
doom-app ran two cheat detectors on every key (its own `CheatDetector` and `doom_game::cheats::CheatBuffer`), so `iddqd` toggled god mode in one and flipped `MF_SHOOTABLE` in the other, and `idclip` changed the mobj flags directly. Both are gone. `doom_game::cheats` is now `m_cheat.c` and the cheat half of `st_stuff.c`: one `cheatseq_t`-style match state per cheat (`cht_CheckCheat`, including its reset-without-retry quirk and the rule that a shortened parameter cheat never fires), offered every key in `ST_Responder`'s order with its `else if` chains, the `STSTR_*` messages through `DEH_String` (`DQDON`/`DQDOFF`, `NCON`/`NCOFF`, `BEHOLDX`, `BEHOLD`, `CHOPPERS`, `CLEV`, `MUS`/`NOMUS`), `idchoppers`, `idmypos`, Nightmare allowing only `idclev`, `idspispopd` for Doom 1 and `idclip` for Doom II only, `CF_NOCLIP` mirrored onto the player mobj at the start of `P_PlayerThink`, and `iddt` read by the automap only while it is up (cycling `cheating` 0-2). `idclev` warps with vanilla's episode and map checks (episode 4 only on The Ultimate Doom, MAP01-40), and `idmus` keeps vanilla's numbering, v1.9 bug included. The sequences live in `InfoTables::cheats`, so the `DeHackEd` `Cheat` section applies (cut at the vanilla length unless `*allow-long-cheats*`, an error past `MAX_CHEAT_LEN`). `doom_game::music` holds `S_music[]` and `S_Start`'s choice, which fixed level music: Doom II maps asked for `D_MAP01` (they play `D_RUNNIN`...), episode 4 asked for `D_E4M*` (it borrows `spmus[]`), and the title tried `D_INTROA` then `D_INTRO` (Doom II plays `D_DM2TTL`). **Acceptance:** `cheats_tests.rs` (matching, every cheat, Nightmare, warp and music validation), `music.rs` tests, parser tests for `Cheat`, `tests/dehacked_cheats.rs` (an installed patch renames `iddqd` and `idkfa` and disables a shortened `idclev`), doom-app tests that a typed cheat fires once and the console runs the same cheats, DEMO1-3 per-tic logs byte-identical. **Next:** monster sounds from `mobjinfo[]` (`sawup`/`sawidl`, punch hits), the vanilla automap (mapped lines, the `iddt` levels, marks), and the locked blaze doors.

### M12g — monster and weapon sounds from the thing table _(M)_ — **done 2026-12-10**
The game asked the app for kind-based sounds (`MonsterWake(kind)`, `MonsterDie(kind)`, ...), which doom-app mapped through hand-written tables, so a `DeHackEd` patch to a thing's `Alert sound`, `Pain sound`, `Death sound` or `Action sound` changed nothing, and many vanilla sounds never played. `SoundRequest` now carries vanilla sound numbers (`Sfx(SfxId, origin, x, y)` for `S_StartSound(mo, sfx)` and `GlobalSfx(SfxId)` for `S_StartSound(NULL, sfx)`), queued through `sound_prop::start_sound`, and doom-app plays `SfxId::lump()` through `deh_lump_name`. The actor sounds now follow `p_enemy.c`, `p_mobj.c` and `p_pspr.c`: `A_Look` and `A_Scream` play the live `seesound`/`deathsound`, with the `posit`/`bgsit`/`podth`/`bgdth` variant pick drawn from the live sound number (so a patched thing draws or stops drawing like vanilla) and the Spider Mastermind and Cyberdemon at full volume; the death cry moved from `P_KillMobj` to `A_Scream`; `A_XScream` plays `slop`; `A_Pain` plays the live `painsound` (the player's `plpain` was silent); `A_Chase` plays the `attacksound` on a melee lunge and the `activesound` on its 2-in-256 roll, skipping that draw when a patch removes the sound; `A_SkullAttack` uses the live `attacksound`; `A_PosAttack` plays the pistol and `A_SPosAttack`/`A_CPosAttack` the shotgun before firing, `A_TroopAttack` claws only on a melee hit, and `A_SargAttack` is silent. Missiles play their `seesound` on launch and `deathsound` on `P_ExplodeMissile` (rockets, plasma and imp/caco/baron/mancubus fireballs no longer borrow the firer's sound). The player's weapons play `sawup` on raising the chainsaw, `sawidl` in its ready frame, `sawhit`/`sawful` per swing, `punch` only on a hit, `dshtgn` for the super shotgun and `bfg` from `A_BFGsound`. **Acceptance:** `sound_prop` tests (variant draws, origins, fixed mappings), monster, missile and weapon sound tests, `tests/dehacked_sounds.rs` (an installed patch changes a zombie's sight, pain and death sounds, makes the demon's death cry draw a variant, and gives the imp fireball a new launch sound), DEMO1-3 per-tic logs byte-identical. **Next:** the vanilla automap (mapped lines, the `iddt` levels, marks), `stnmov` for moving floors and ceilings, the player's landing `oof` and view squat, and the locked blaze doors.

### M13 — vanilla automap _(M)_ — **done 2026-12-10**

The automap drew every linedef from the moment it opened, in floating point and with its own colours; `iddt` was stored but not drawn, and there were no marks, grid or follow keys, no zoom or pan bindings and no level title. `doom_game::automap` is now a port of `am_map.c` ([ADR 0010](adr/0010-vanilla-automap.md)): the window, scale and follow logic in fixed point (`AM_LevelInit`'s fit-the-map-over-0.7 entry scale, `AM_doFollowPlayer`'s pixel snapping, `M_ZOOMIN`/`M_ZOOMOUT` per tic, `F_PANINC` panning that turns follow off, the `0` whole-map toggle), `AM_drawWalls`'s rules (red walls and secret doors, mid-red teleporters, brown floor and yellow ceiling changes, gray two-sided lines under `iddt`, `ML_DONTDRAW` hidden, gray `GRAYS+3` for unmapped lines with the computer map), the white player arrow (the "ddt" arrow under `iddt`), green `thintriangle_guy` things at `iddt` level 2, the crosshair dot, and the ten marks (`AMMNUM0-9`, "Marked Spot N", "All Marks Cleared") with vanilla's `AM_clipMline` and `AM_drawFline`. Lines appear once the 3D view draws them: the renderer lists the linedefs it drew, `GameState::mapped_lines` keeps them and savegames store them (version 8). The level-name title (`HUSTR_*`, `PHUSTR_*`, `THUSTR_*` through `DEH_String`) is drawn at the bottom left as `HUlib_drawTextLine` does. A new level closes the automap (`G_DoCompleted`, `G_InitNew`). The terminal sends no key-ups, so each press of a zoom or pan key counts as one held tic. **Acceptance:** `automap/tests.rs` (colour rules, mapping, computer map, cheat levels, clipping, window maths, marks, keys, titles), renderer tests for mapped lines, mark patches and the title, savegame round trip, app tests for the keys and level changes, DEMO1-3 per-tic logs byte-identical. **Next:** `stnmov` for moving floors and ceilings, the player's landing `oof` and view squat, and the locked blaze doors.

### M15 — fixed-point vanilla renderer _(L)_ — **done 2026-12-14**
The floating-point renderer is replaced by a line-by-line port of vanilla's `r_*.c` on 16.16 `fixed_t` and the original tables ([ADR 0014](adr/0014-vanilla-fixed-point-renderer.md)): `R_RenderSegLoop` walls with vanilla texture columns (`R_GenerateLookup`, composites, tutti-frutti), visplanes with `R_MapPlane`'s cache, sprites and the weapon through vissprites and `R_DrawPSprite`, fuzz, and the sky under `colormaps[0]`. The comparison with Chocolate also fixed psprite order, pickup timing, the dead player's weapon, raise-and-change flats and the light line types. **Acceptance:** every frame of DEMO1-3 whose game state matches Chocolate is pixel-identical except three frames that read past a sprite lump's end; DEMO1-3 per-tic logs byte-identical; timedemo about 3.4x faster. **Next (game state):** `P_ZMovement` for non-player mobjs, mover timing, donut/`lowerAndChange` texture timing, line 17 strobing.

### M16 — vanilla `P_ZMovement` for every thinker _(M)_ — **done 2026-12-14**
Only the player and missiles moved vertically: other things got a floor clip inside the momentum slide and nothing else, so blood never fell, puffs never rose, corpses hung off ledges and floating monsters walked on the floor. Every `Mobj` now caches vanilla `floorz`/`ceilingz` (seeded by `P_SpawnMobj`, stored by every committed move and teleport, refreshed by `P_ThingHeightClip` through a faithful `P_CheckPosition` height pass), `tick_mobj` is `P_MobjThinker` (`P_XYMovement` on momentum, `P_ZMovement` when `z != floorz || momz`), `P_ZMovement` has gravity, the ceiling clip, floating toward a target and the lost soul bounce, `P_Move` floats (`floatok`, `MF_INFLOAT`) instead of seating floaters on the floor, everything spawned during the thinker pass thinks the same tic, item drops land on `ONFLOORZ`, and a stopping player returns to `S_PLAY` ([ADR 0015](adr/0015-vanilla-z-movement.md)). `SAVE_VERSION` 10. **Acceptance:** actor `z`/`momz` rows differing from Chocolate down from 12,025 / 4,720 / 3,581 to 0 / 6 / 15 (DEMO1/2/3); frames identical to Chocolate up from 3,130 / 3,025 / 1,648 to 4,990 / 3,768 / 2,127; Verus model of `P_ZMovement` (opening, resting, gravity, missile contact, float step); DEMO1-3 per-tic logs byte-identical. **Next:** run the player's `P_XYMovement` in the thinker list (item pickup one tic late after a kill), mover timing, donut/`lowerAndChange` texture timing, line 17 strobing.

### M17 — vanilla teleporters _(S)_ — **done 2026-12-14**
Teleport lines sent every thing to the first teleport destination in the map's `THINGS` lump, whatever the tag; they spawned no fog, did not freeze the player, let missiles and back-side crossings through, never telefragged, and cleared a W1 line that teleported nothing. `doom_game::teleport` is now a port of `EV_Teleport`, `P_TeleportMove` and `PIT_StompThing` ([ADR 0016](adr/0016-vanilla-teleport.md)): the first live `MT_TELEPORTMAN` in thinker order in the lowest-numbered tagged sector that holds one, two fogs (two `P_Random` draws), `z = floorz` of the destination sector, 18 tics of `reactiontime`, telefrags (monsters only on `MAP30`), line crossings that carry `oldside`, player crossings fired after each `P_XYMovement` step, and monster teleports inside the monster's move. A player at rest, or one just teleported onto an item, no longer picks it up. **Acceptance:** `tools/oracle/teleport_map.py` demo identical to Chocolate for 651 tics (log and `P_Random` index; 40 of 6,471 actor rows differ, all the telefragged zombieman's animation timing); Verus model of destination selection and the freeze; DEMO1-3 per-tic logs and actor dumps byte-identical. **Next:** run the player's `P_XYMovement` in the thinker list.

### Sequencing rationale
M1 is the bedrock — demo sync validates the entire playsim and is prerequisite for M8. M2 is next because limit/overflow behavior is the sharpest *observable* divergence and shares test infrastructure with M1. M3 unblocks correct content for demos and CLI. M4/M5 are the compatibility surface users touch first and are low-risk. M6/M7 are self-contained. M8 depends on M1. M9 is polish and can slot in opportunistically.

## 6. Resolved decisions

The three questions that previously stood open here have been decided:

1. **Fidelity bar → Chocolate Doom (only).** Chocolate Doom is *the* fidelity bar; every parity acceptance test is measured against it. **Iron Doom** (`Henrique194/iron-doom`) is demoted to a **code cross-reference** — a source of idiomatic C→Rust mapping ideas — and is **not** a fidelity target. _Rationale: two fidelity bars is one too many; Iron Doom is young/single-author and itself only approximates Chocolate, so anchoring on Chocolate keeps the target stable and unambiguous._

2. **Presentation layer → the `abrash` library.** Rather than building a new SDL2/wgpu presentation backend from scratch, the user's own **`abrash`** graphics library (named after Michael Abrash) plugs in as doom-rs's presentation layer for a windowed path. _Rationale: `abrash` is already Rust, already ships a `winit`+`softbuffer` software presenter, and doom-tui's event loop was in fact ported from `abrash`'s TUI backend — so it is a natural fit and avoids a from-scratch SDL/GPU dependency. Integration design is tracked in [`ABRASH_INTEGRATION.md`](ABRASH_INTEGRATION.md), as a workstream separate from simulation parity._

3. **Vanilla limits → limit-removing stays the DEFAULT; vanilla static limits are opt-in.** doom-rs keeps its current limit-removing behavior as the default, and vanilla fixed-size limits + overflow emulation become an opt-in `vanilla-compat` mode (see M2). _Rationale: this is the Crispy Doom model — QoL/robustness by default, strict-vanilla when explicitly requested — and it matches how doom-rs is already built._
