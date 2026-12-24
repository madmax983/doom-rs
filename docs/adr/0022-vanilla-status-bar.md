# ADR 0022: Vanilla status bar and the `M_Random` stream

**Date:** 2026-12-22
**Status:** Accepted

## Context

The renderer oracle (`tools/oracle/render_diff.sh`) compared the 3D view
only. Comparing the status bar as well (rows 168-199) found a difference in
every frame of DEMO1-3, in two places. Ammo, health, armor, keys and the
ammo tally already matched.

- **ARMS numbers.** Vanilla draws number `i + 2` from `weaponowned[i + 1]`,
  yellow (`STYSNUM`) if owned and gray (`STGNUM`) if not. doom-rs read
  `weapons[i + 2]`, drew owned weapons in gray and left the rest out.
- **Face.** `FaceState` was not a port. It had its own events, hold times
  and lump names (`STFKLL00`, which no WAD has), looked around on a fixed
  timer, and only ran in the interactive loop, so demos showed one face.

The vanilla face picks where to look with `M_Random`, a second walk over
the random table that must stay apart from the playsim's `P_Random`. Three
things advance it during a level: `ST_Ticker` (one byte a tic),
`S_StartSound` (one byte for the pitch of an audible sound, except
`sfx_itemup` and `sfx_tink`) and `wipe_initMelt` (320 bytes when a level
first appears). The face therefore only matches if the sounds do.

## Decision

```mermaid
flowchart LR
    T[GameState::tick] --> P[tick_player, tick_world]
    P --> Q[sound_prop::queue_sound]
    Q -->|audible: 1 byte| M[(GameState::m_random)]
    T --> S[GameState::st_ticker]
    M -->|1 byte| S
    S --> F[FaceState::tick]
    W[doom-app: first frame of a level] -->|320 bytes| M
    F --> R[draw_status_bar_wad]
```

1. **`face.rs` is a port of `ST_updateFaceWidget`**, with vanilla's
   priorities, counts and its ouch-face bug (health has to *rise* by more
   than 20). `GameState::tick` ends with `st_ticker`, so live play, demos
   and netplay share it. While the menu pauses the game, doom-app calls
   `st_ticker` alone, as `G_Ticker` does.
2. **`GameState::m_random`** (`MRandom`) is the `M_Random` stream. The
   playsim never reads it, the RNG trace skips it and savegames leave it
   out. It carries over to the next level and restarts with a new or loaded
   game (`G_InitNew`).
3. **Every sound goes through `sound_prop::queue_sound`**, which draws the
   pitch byte when `S_AdjustSoundParams` would let the sound through. It is
   decided at call time, because the listener moves within a tic.
4. **doom-app skips 320 bytes on a level's first frame.** It has no melt of
   its own yet.
5. **`attackdown` changes only in `A_WeaponReady`.** The rampage face counts
   it, and it used to follow the button. A rocket launcher whose trigger is
   released and pressed again during the recoil no longer fires.
6. **The bar's redraw residue is kept.** Vanilla erases an ARMS number with
   the bar's backing screen, which lacks the ARMS panel, so a weapon picked
   up during the level leaves five or six off-shade pixels until the next
   full redraw. `StatusBarData::weapons_at_refresh` reproduces that.

Two sounds were wrong and are fixed: a manual door (1, 26-28, 31-34, 117,
118) used by the player clicked like a switch, as did a line without a
switch texture, and a monster opened a door without `sfx_doropn`.

The bar also draws the skull key over the card of the same color, leaves
the ammo count blank for the fist and chainsaw, and reads the weapon's ammo
type from the live `DeHackEd` table.

`proofs.rs` proves that the face index stays inside the 42-entry lump
table, that a worse pain row never shows for better health, and that the
dead face outranks the others.

## Results

Frames whose status bar is pixel-identical to Chocolate:

| | before | after |
|---|---|---|
| DEMO1 (E1M5) | 0 of 5,025 | 5,025 |
| DEMO2 (E1M3) | 0 of 3,835 | 3,835 |
| DEMO3 (E1M7) | 0 of 2,133 | 2,133 |

The last 47 frames of DEMO3 needed ADR 0020: the player uses an open door at
tic 1664, which closes it without a sound. Before that ADR, doom-rs ignored
the press and closed the door with `sfx_dorcls` at tic 1826, one `M_Random`
draw too many.

The 3D view results of ADR 0019 are unchanged, and the per-tic logs of
DEMO1-3 stay byte-identical to Chocolate.

## Not emulated

- The intermission also draws from `M_Random` and melts in and out. doom-rs
  does neither, so the stream is off from the second level of a game on.
- Audibility is judged at the default sound volume.
- An attacker whose mobj is gone counts as no attacker. Vanilla reads the
  freed memory.
