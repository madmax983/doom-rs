# Demo-Sync Oracle (instrumented Chocolate Doom)

Ground-truth reference for validating doom-rs demo parity. An instrumented
Chocolate Doom emits a per-tic CSV in the **exact** column layout and sampling
point as the doom-rs harness (`doom-app --verify-demo … --verify-log`), so the
two are directly row-by-row diffable.

doom-rs generates its side of the comparison with
`cargo run -p doom-app --release -- --iwad test-wads/doom1.wad --verify-demo DEMONAME --verify-log out.csv`
(see `docs/DEMO_SYNC.md`); this tree produces the vanilla side.

## Reproduction recipe

| Item | Value |
|------|-------|
| Upstream | `https://github.com/chocolate-doom/chocolate-doom.git` |
| Pinned commit | `353cf5001dfd5777c13327010fa58acb57b913b2` (master, 2026-06-08) |
| IWAD | shareware `doom1.wad`, md5 `f0cefca49926d00903cf57551d901abe` |
| Oracle binary | `$ORACLE_BUILD_DIR/src/chocolate-doom` (default `./chocolate-doom/src/chocolate-doom`) |

The clone/build tree lives in `$ORACLE_BUILD_DIR` (default `tools/oracle/chocolate-doom`,
which is gitignored). Set `ORACLE_BUILD_DIR` to a temp dir to keep the working
tree pristine, e.g. `ORACLE_BUILD_DIR=$(mktemp -d)/oracle`.

### apt deps (Ubuntu/Debian)

```
sudo apt-get update          # REQUIRED first — stale index 404s on libsystemd-dev
sudo apt-get install -y automake autoconf pkg-config \
                        libsdl2-dev libsdl2-mixer-dev libsdl2-net-dev
```

### Build

```
./build.sh                   # clone+pin, apply patch, autogen, make -j
# equivalently, by hand:
git clone https://github.com/chocolate-doom/chocolate-doom.git
cd chocolate-doom && git checkout 353cf5001dfd5777c13327010fa58acb57b913b2
git apply ../oracle-instrumentation.patch
./autogen.sh && make -j$(nproc)
```

### Run (headless)

```
./run.sh demo2 demo2.choco.csv ../../test-wads/doom1.wad
# under the hood:
SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy CHOCO_CSV=demo2.choco.csv \
  chocolate-doom/src/chocolate-doom -iwad doom1.wad -timedemo demo2 \
  -nosound -nomusic -config <tmp>/default.cfg -extraconfig <tmp>/extra.cfg
```

`-timedemo` runs the demo uncapped (fast) and quits; sim tics are identical to
`-playdemo`. The process exits non-zero (`I_Quit` after timedemo) — that is
normal, the CSV is fully written (fflush per row).

Row counts (must match doom-rs): DEMO1 **5026**, DEMO2 **3836**, DEMO3 **2134**.

## The instrumentation (`oracle-instrumentation.patch`)

Single-file patch to `src/doom/p_tick.c`. Adds `#include <stdio.h>/<stdlib.h>`,
`extern int prndindex;`, and an emit block at the **end of `P_Ticker()`**, right
after `leveltime++`. Opens `$CHOCO_CSV` once (env var; if unset, emits nothing —
zero behavioural change to normal play), writes the header, then one row per tic.

### CSV format & sampling point (matched to doom-rs exactly)

Header: `i,rndindex,px,py,pz,angle,health,kills,items,secrets,leveltime`

- **Sampling point**: end of `P_Ticker`, i.e. AFTER `P_PlayerThink` + `P_RunThinkers`
  + `P_UpdateSpecials` + `P_RespawnSpecials`, and AFTER `leveltime++`. This is the
  identical point doom-rs samples (it reads player-0 state right after
  `gs.tick(cmd)` returns). Verified: the first 3 rows of every demo are
  byte-identical between oracle and doom-rs → no phase offset.
- **`i`** = 0-based tic index, emitted as `leveltime - 1` (exactly one P_Ticker
  call per tic; `leveltime` starts at 0, so `leveltime == i+1`).
- **`px,py,pz`** = `players[consoleplayer].mo->x/y/z` — raw `fixed_t` (`%d`).
- **`angle`** = `players[consoleplayer].mo->angle` — raw `angle_t` (`%u`).
- **`rndindex`** = `prndindex` (the **P_Random** stream index), NOT the cosmetic
  `M_Random` `rndindex`. doom-rs uses a single unified RNG whose `index()` is the
  P_Random index, so emitting `prndindex` makes the column directly comparable.
  (DEMO_SYNC.md says "ignore the rndindex column" because in *vanilla* the column
  is normally the cosmetic M_Random counter; here it is deliberately prndindex,
  and it IS a valid RNG-consumption signal.)
- **`health`** = `players[consoleplayer].health` (`%d`, may go negative).
- **`kills/items/secrets`** = `players[consoleplayer].killcount/itemcount/secretcount`.
- **`leveltime`** = the global `leveltime`, post-increment.

### Actor dump (`CHOCO_ACTORS_CSV`)

Set `CHOCO_ACTORS_CSV=<path>` as well to get one row per mobj per tic, in
thinker order, in the same layout as `doom-app --verify-actors`:
`tic,ord,sprite,frame,x,y,z,momx,momy,momz,angle,health,tics`.

### Sector dump (`CHOCO_SECTORS_CSV`)

Set `CHOCO_SECTORS_CSV=<path>` to get one row per sector whose heights, floor
flat or special changed on a tic (every sector on the first tic), in the same
layout as `doom-app --verify-sectors`:
`tic,sector,floor,ceiling,floorflat,special`.

### Crusher map (`crusher_map.py`)

`python3 -I crusher_map.py ../../test-wads/doom1.wad /tmp/crush` (needs
`zdbsp`, `sudo apt-get install zdbsp`) writes `crush.wad`, the shareware IWAD
with E1M1 replaced by a crusher test map, and `crush.lmp`, a demo that walks
over every crusher, stop and restart line and then stands under a crusher
until it dies. Run it with `./run.sh /tmp/crush/crush out.csv /tmp/crush/crush.wad`
and `doom-app --iwad /tmp/crush/crush.wad --verify-demo /tmp/crush/crush.lmp
--verify-log ours.csv --verify-actors ours-actors.csv`. Every actor row
matches Chocolate since ADR 0018 (see ADR 0013 for the earlier blood-spray
differences).

### Teleporter map (`teleport_map.py`)

`python3 -I teleport_map.py ../../test-wads/doom1.wad /tmp/telept` (needs
`zdbsp`) writes `telept.wad` and `telept.lmp` the same way. The demo crosses a
teleport line from the back, takes a WR teleport whose tag's sector is not the
one holding the first destination in `THINGS`, telefrags a zombieman on the
destination, rides a W1 and a WR teleporter, then wakes a demon that walks
over a monsters-only line. Run it with
`CHOCO_ACTORS_CSV=choco-actors.csv ./run.sh /tmp/telept/telept.lmp choco.csv /tmp/telept/telept.wad`
and `doom-app --iwad /tmp/telept/telept.wad --verify-demo /tmp/telept/telept.lmp
--verify-log ours.csv --verify-actors ours-actors.csv`. See ADR 0016 for the
one known difference (the telefragged zombieman's death animation timing).

### Mover map (`mover_map.py`)

`python3 -I mover_map.py ../../test-wads/doom1.wad /tmp/movers` (needs
`zdbsp`) writes `movers.wad` and `movers.lmp` the same way. The demo starts
every kind of door, floor, platform, staircase and donut, tries lines on
sectors that already move, stops and restarts platforms, opens and shuts a
manual door by hand, and then waits for the five-minute door (11,004 tics).
Compare the log, the actor dump and the sector dump (ADR 0020): no row
differs.

The shareware IWAD is the Debian/Ubuntu `doom-wad-shareware` package:
`apt-get download doom-wad-shareware` and `dpkg-deb -x` it.

### Movement edge-case map (`edge_map.py`)

`python3 -I edge_map.py ../../test-wads/doom1.wad /tmp/edge` (needs `zdbsp`)
writes `edge.wad` and `edge.lmp` the same way: a teleport taken in mid-air with
a squatted view, a step and a low ceiling met at once, and an imp above stairs
too steep for it. Run both engines as for the teleporter map. Every log and
actor row matches; compare frames too (`CHOCO_SHOT_DIR`, `--capture-dir`), as
the frozen view shows only there. See ADR 0021.

### Gun line and switch map (`gun_map.py`)

`python3 -I gun_map.py ../../test-wads/doom1.wad /tmp/guns` (needs `zdbsp`)
writes `guns.wad` and `guns.lmp` the same way: the gun lines 24, 46 and 47 shot
and punched by the player and by a zombieman, repeatable switches that overlap,
a barrel just out of a fist's reach, and the exit switch. Run both engines as
for the teleporter map. Switch textures and clicks are only in the frames and
the `snd` lines (`CHOCO_FACE=1`), so compare frames too; every row and every
frame matches. See ADR 0024.

## Diffing

`diff_csv.py <choco.csv> <doomrs.csv>` — first significant divergence (ignores
`rndindex`) with a 4-tic context window. `perfield.py` — first-divergence tic for
every field independently (expects `oracle/demoN.choco.csv` +
`demoN.doomrs.csv`). Both live in this dir.

## Results (trunk `0cf9e69` + M2a fix `1b26c6a`, measured on `m2a-demo2-sync`)

First-divergence tic per field (leveltime = tic + 1). DEMO1/DEMO3 are unchanged
by the M2a monster-line-crossing fix (guardrail-verified); the DEMO2 column
reflects the post-M2a state (see `docs/DEMO_SYNC.md`).

| field | DEMO1 (E1M5) | DEMO2 (E1M3) | DEMO3 (E1M7) |
|-------|-------------|-------------|-------------|
| rndindex (prndindex) | tic 1408 | **tic 1920** | none |
| px | tic 1652 | tic 2000 | **none** |
| py | tic 1652 | tic 2000 | **none** |
| pz | tic 1658 | **tic 1962** | **tic 735** |
| angle | tic 1916 | — | none |
| health | **tic 1408** | — | none |
| kills | tic 1682 | — | none |
| items | none | — | none |
| secrets | tic 1457 | — | none |
| total rows | 5026 | 3836 | 2134 |

(DEMO2 `angle/health/kills/items/secrets` not individually re-measured after M2a;
the first divergence overall is `rndindex` at 1920, first geometry is `pz` at 1962.)

- **DEMO1** first significant divergence: **health at tic 1408 (lt 1409)** — at
  that tic doom-rs draws **1 FEWER** P_Random (89→88) and health is 1 lower
  (86 vs 85): a combat/damage RNG-consumption divergence. Trajectory (px/py)
  holds until tic 1652.
- **DEMO2** (post-M2a): first divergence overall is an `rndindex`/painchance
  mismatch at **tic 1920** (doom-rs draws **1 FEWER** P_Random — a painchance
  roll in `P_DamageMobj`), and the first geometry divergence is **pz at tic 1962**
  (~51%); position (px/py) holds to tic 2000. The prior pre-M2a divergence was at
  tic 814 (2 EXTRA draws), fixed by the M2a monster box-straddle crossing rule.
- **DEMO3** is bit-exact end-to-end on every outcome field
  (rndindex,px,py,angle,health,kills,items,secrets). The **only** residual is a
  transient **pz +4.000-unit** offset (one platform step, 262144 fixed) during
  lift/platform rides — ~60 of 2134 tics, in bursts (first at tic 735), fully
  self-correcting (final rows byte-identical). This is the known-accepted residual.

## Renderer oracle (frame dumps)

`renderer-dump.patch` (applied by `build.sh` after the demo-sync patch) makes
the oracle dump frames and renderer state, each behind an environment
variable so the CSV oracle is unchanged without them:

| Variable | Output |
|----------|--------|
| `CHOCO_SHOT_DIR=dir` | `dir/shot_NNNNN.raw` (320x200 palette indices) after `R_RenderPlayerView`, every `CHOCO_SHOT_EVERY` tics (default 35) |
| `CHOCO_SCREENS=1` | with `CHOCO_SHOT_DIR`: the title, tally and finale too, and every step of a melt as `melt_NNNNN_SS.raw` (one tic per step) |
| `CHOCO_PAL=1` | per level frame, one `pal` line with `st_palette` |
| `CHOCO_VIS=1` | one `vis` line per drawn vissprite (lump, scale, x range, gz) on stderr |
| `CHOCO_PSP=1` | weapon and flash psprite state, tics, `extralight`, sx, sy per tic |
| `CHOCO_SEC=1` | a per-tic checksum of sector heights and lights (`CHOCO_SECDUMP=tic` dumps them) |
| `CHOCO_FACE=1` | per tic, one `snd` line per audible `S_StartSound` and one `face` line: `st_faceindex`, `st_facecount` and the `M_Random` index |
| `CHOCO_SEG=tic` | `R_StoreWallRange` parameters for every seg drawn that tic (`CHOCO_COL=x` adds one column's) |

`doom-app --capture out.raw --capture-frames N --capture-dir dir` writes the
same `shot_NNNNN.raw` files from doom-rs. `render_diff.sh` runs both on a
shareware demo and compares every frame's 3D view and status bar with
`cmp_frames.py`:

```
ORACLE_BUILD_DIR=/tmp/oracle bash tools/oracle/render_diff.sh 3 E1M7 /tmp/render3   # 1 = E1M5, 2 = E1M3
```

Set `ORACLE_BUILD_DIR` to the directory `build.sh` built into; without it the
script looks in `tools/oracle/chocolate-doom`, finds no binary and reports
"0 of 0 frames".

A frame can only match when the game state matches, so compare the `vis`
and `sec` lines first when a frame differs (see ADR 0014). Results on the
fixed-point renderer (2026-12-14): DEMO1 3,130 of 5,025 frames identical,
DEMO2 3,025 of 3,835, DEMO3 1,648 of 2,133. After vanilla
`P_ZMovement` for every thinker (ADR 0015): DEMO1 4,990 of 5,025, DEMO2
3,768 of 3,835, DEMO3 2,127 of 2,133. Every differing frame traced so
far comes from a game-state difference or a read past the end of a sprite
lump (doom-rs reads zeros, vanilla reads whatever memory follows). After
ADR 0019 (sector thing-list order, `VDOORWAIT`): DEMO1 5,020 of 5,025,
DEMO2 3,830 of 3,835, DEMO3 2,131 of 2,133, and every remaining frame is
such a read. Chocolate's bytes there come from its heap, so two Chocolate
runs can disagree on them (DEMO1 tic 2747, DEMO2 tics 2153 and 2284).

The status bar matches on every frame of DEMO1, DEMO2 and DEMO3 (ADR 0020,
ADR 0022). The face reads `M_Random`, which every
audible sound also draws from, so one sound too many or too few shifts it
for the rest of the level: compare the `snd` lines of `CHOCO_FACE` first.

### Screens between levels

`screens_diff.sh` compares everything a demo shows, level frames as above and
tallies, finales and melts whole, plus the palette of each frame
(`--capture-dir` also writes `melt_*.raw` and `palettes.csv`):

```
python3 -I tools/oracle/intermission_map.py test-wads/doom1.wad /tmp/inter
export ORACLE_BUILD_DIR=/tmp/oracle
bash tools/oracle/screens_diff.sh /tmp/inter/tally.lmp  E1M1 /tmp/inter/inter.wad /tmp/s1
bash tools/oracle/screens_diff.sh /tmp/inter/secret.lmp E1M1 /tmp/inter/inter.wad /tmp/s2
bash tools/oracle/screens_diff.sh /tmp/inter/death.lmp  E1M9 /tmp/inter/inter.wad /tmp/s3
bash tools/oracle/screens_diff.sh /tmp/inter/finale.lmp E1M8 /tmp/inter/inter.wad /tmp/s4
```

All of it matches (ADR 0025) but one pixel of `secret.lmp`.

## Files in this dir (committed)

- `oracle-instrumentation.patch` — the standalone instrumentation diff.
- `renderer-dump.patch` — frame and renderer-state dumps (on top of the above).
- `build.sh`, `run.sh` — reproduction scripts.
- `crusher_map.py` — crusher test map + demo builder (ADR 0013).
- `teleport_map.py` — teleporter test map + demo builder (ADR 0016).
- `mover_map.py` — door, floor and platform test map + demo builder (ADR 0020).
- `edge_map.py` — movement edge-case test map + demo builder (ADR 0021).
- `gun_map.py` — gun line and switch test map + demo builder (ADR 0024).
- `intermission_map.py` — quick-exit test map + demo builder (ADR 0025).
- `screens_diff.sh`, `cmp_screens.py` — the comparison of every screen.
- `render_diff.sh`, `cmp_frames.py` — the renderer frame comparison.
- `diff_csv.py`, `perfield.py` — analysis.
- `README.md` — this file.

Not committed (gitignored, see `.gitignore`): `chocolate-doom/` (the pinned,
patched, built clone) and the generated `demo{1,2,3}.choco.csv` traces.
