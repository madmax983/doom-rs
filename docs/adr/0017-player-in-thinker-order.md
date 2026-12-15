# ADR 0017: The player moves in vanilla thinker order

**Date:** 2026-12-15
**Status:** Accepted

## Context

In vanilla `P_Ticker`, every player runs `P_PlayerThink` first. That only
turns the player, sets its momentum, fires its weapon and presses use. Then
`P_RunThinkers` walks the thinker list. The player's mobj is an ordinary
thinker in that list, so its `P_MobjThinker` (`P_XYMovement`, `P_ZMovement`,
the frame countdown) runs at the player's place in the list. That place is
where `P_SpawnPlayer` put it, among the map things.

doom-rs moved the player inline in `p_move_player`, before any thinker ran,
and left the player out of the thinker loop. Several workarounds kept the
demos in sync: weapon fire sampled a saved pre-move position, item pickups
ran once at the end of the move with a saved z, and the frame countdown and
the corpse slide had their own copies. Some vanilla behaviour could not be
reached this way (ADR 0015, ADR 0016):

- Things before the player in the list think after the player moved, not
  before. A monster the player telefrags started its death animation one
  tic early.
- An item dropped by a monster the player kills is spawned during
  `P_PlayerThink`. Vanilla's player then touches it in its own thinker on
  the same tic. doom-rs touched it one tic late.
- Vanilla touches items in every `P_CheckPosition`: each step of a split
  move, each `P_SlideMove` try, blocked or not, and the height clip when a
  floor moves under a resting player. doom-rs only checked the end of the
  move, and never on a height clip.
- `PIT_CheckThing` stops at the first solid thing it overlaps, in blockmap
  order, so a solid thing can shield an item. doom-rs touched every
  overlapping item.
- A missile blocked under a line whose back sector has a sky ceiling
  vanishes in vanilla ("hack to prevent missiles exploding against the
  sky"). doom-rs exploded it.
- The chainsaw's `MF_JUSTATTACKED` lunge and a dead player's damage-flash
  fade were missing.

## Decision

```mermaid
flowchart TD
    T[GameState::tick] --> P[tick_player = P_PlayerThink]
    P --> P1[noclip flag; chainsaw lunge rewrites cmd<br/>player.cmd = cmd]
    P1 -->|dead| D[P_MovePsprites + P_DeathThink<br/>view sink, turn to killer]
    P1 --> M[reactiontime or P_MovePlayer: turn, thrust, run frame]
    M --> C[P_CalcHeight, special sector, use, psprites, counters]
    T --> W[tick_world = P_RunThinkers ...]
    W --> L[every actor by creation order<br/>the player's mobj included]
    L -->|player| X[p_xy_movement_player]
    X --> E[per P_TryMove: Probe then Cross events]
    E --> R[replay: probe touches items in blockmap order,<br/>stopping at a solid thing; crossings fire]
    L -->|player| Z[p_z_movement_player: step-up view, oof]
    L --> F[frame countdown]
```

1. **`tick_player` is `P_PlayerThink` and nothing more.** It never moves
   the player. The pre-move position and z restores are gone, because
   nothing moved yet when the weapon fires.
2. **The player's mobj thinks in `tick_mobj`** at its place in the
   generation (creation) order, like every other actor. The filters that
   skipped it are removed. `p_xy_movement_player` slides along walls, uses
   `player.cmd` for the STOPSPEED snap and returns a walking player to
   `S_PLAY`. `p_z_movement_player` is the monster arithmetic plus the
   smooth step-up and the landing squat. The cached `floorz`/`ceilingz`
   replace the per-tic support-floor lookups.
3. **The thinker loop takes the level mutably**, so the player's line
   crossings fire inside its own think. A teleport sends the rest of a
   split move on from the destination, as before.
4. **`movement::MoveEvent`.** Each tracked `P_TryMove` records a `Probe`
   (`P_CheckPosition`'s thing pass) and then its `Cross` events. Probes are
   not recorded for an `MF_NOCLIP` mover, because vanilla's
   `P_CheckPosition` returns before the thing pass. The player replays the
   events after each step. A probe recorded after a teleport in the same
   step was taken at the old position, so it is dropped.
5. **`pickups::p_touch_specials_at`** walks the blockmap cells under the box
   widened by `MAXRADIUS`, column by column, each cell's list from its
   head. It touches overlapping specials and stops at the first overlapping
   solid thing. `plane::pit_change_sector` calls it for the player before
   its height clip.
6. **Missiles report what blocked them.** On a wall block,
   `movement::missile_ceilingline` replays the line pass to find vanilla's
   `ceilingline`. If its back sector's ceiling is `F_SKY1`, the missile is
   removed with no sound and no `P_Random` draw.
7. **`PlayerState::cmd`** holds `player->cmd`. It is transient and is not
   saved (`SAVE_VERSION` stays 10).

`proofs.rs` models the touch walk in Verus. The walk returns exactly the
overlapping specials that no earlier solid thing blocks, in order, each
once. A proptest checks `check_thing_touches` against the same rule.

## Results

Against Chocolate Doom (actor dump rows that differ, `S_NULL` sprite
names normalised):

| | before | after |
|---|---|---|
| DEMO1 | 0 | 0 |
| DEMO2 | 9 | 0 |
| DEMO3 | 18 | 0 |
| teleport map (651 tics) | 40 | 0 |
| crusher map | 1,441 | 1,441 |

Per-tic logs (position, angle, health, kills, items, secrets, `P_Random`
index) stay byte-identical for all four demos. The DEMO2 and DEMO3 rows were
a dropped shotgun or clip picked up one tic late, and the puffs and blood
after it in the thinker list, which sat one place off for that tic. The
crusher map rows are the known blood spray of ADR 0013 and do not change.
Renderer frames identical to Chocolate are unchanged: DEMO1 4990 of 5025,
DEMO2 3768 of 3835, DEMO3 2127 of 2133.

## Known divergences

- `P_SlideMove` still fires its crossings after the whole slide, not inside
  each `P_TryMove`. A teleport line crossed mid-slide sends the player on,
  but the rest of the slide was computed from the old position.
- `move_blocked_by_solid_thing` and the other `P_CheckPosition` users still
  scan things in slab order. Only the player's touch walk uses blockmap
  order.
- Vanilla's `onground` is a global that keeps its last value while
  `reactiontime` skips `P_MovePlayer`. doom-rs recomputes it each tic.

## Consequences

- Every actor, the player included, now moves in one place. Anything that
  reads the player's position sees it where vanilla would at that point of
  the tic.
- Tests that drove the player with `tick_player` alone now also run its
  thinker (`tic::think_player_mobj`) or call `GameState::tick`.
- `test_levels` holds the small BSP levels the teleport and player tests
  share.
