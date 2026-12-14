# ADR 0015: Vanilla `P_ZMovement` and Cached `floorz` for Every Thinker

**Date:** 2026-12-14
**Status:** Accepted

## Context

The fixed-point renderer (ADR 0014) made every frame whose game state
matches Chocolate Doom pixel-identical, which exposed the largest remaining
game-state gap: only the player and missiles moved vertically.

- `P_ZMovement` ran for other things only inside `P_XYMovement`, as a
  floor clip. Gravity, the ceiling clip and floating toward a target were
  missing. Blood never fell back, puffs never rose (they have no horizontal
  momentum, so the clip never ran), corpses did not drop off ledges, and a
  cacodemon killed in the air stayed in the air.
- `Mobj` had no `floorz`/`ceilingz`. Every caller recomputed the floor
  under the box on demand, so a thing could not fall to a stale cached
  floor as vanilla does, and `P_ThingHeightClip` could not tell whether a
  thing was resting on its floor.
- `P_Move` seated every monster on the floor after each step, floaters
  included, so cacodemons, lost souls and pain elementals walked on the
  ground.
- Only missiles spawned during the thinker pass thought on the same tic.
  Vanilla appends every new thinker to the list it is walking, so a puff or
  blood splat from a monster's hitscan moves on the tic it appears.

Measured against the Chocolate oracle's per-actor dump
(`CHOCO_ACTORS_CSV` / `--verify-actors`), `z` or `momz` differed on 12,025
actor rows in DEMO1, 4,720 in DEMO2 and 3,581 in DEMO3, and 1,895 of the
5,025 DEMO1 frames differed from Chocolate's.

## Decision

```mermaid
flowchart TD
    T[P_MobjThinker] -->|momx or momy or MF_SKULLFLY| XY[P_XYMovement]
    XY -->|P_TryMove ok| C[floorz = tmfloorz<br/>ceilingz = tmceilingz]
    T -->|z != floorz or momz| Z[P_ZMovement]
    Z --> F{z <= floorz}
    F -->|yes| L[land: momz = 0, z = floorz<br/>missile: explode]
    F -->|no, gravity| G[momz -= GRAVITY<br/>first tic: -2 GRAVITY]
    Z --> CE{z + height > ceilingz}
    CE -->|yes| CL[z = ceilingz - height<br/>missile: explode]
    PC[P_ChangeSector] --> HC[P_ThingHeightClip:<br/>onfloor = z == floorz<br/>store P_CheckPosition heights]
```

1. **`Mobj` caches `floorz` and `ceilingz`.** `P_SpawnMobj` seeds them from
   the sector under the centre (fixed-point `R_PointInSubsector`), every
   committed `P_TryMove`, `P_Move` step, missile step and teleport stores
   `tmfloorz`/`tmceilingz`, and `P_ThingHeightClip` refreshes them. A
   freshly built `Mobj` that never saw a level has `UNSET_FLOORZ` /
   `UNSET_CEILINGZ`, far outside any map. `SAVE_VERSION` is 10.
2. **`movement::tm_heights` is vanilla `P_CheckPosition`'s height pass**,
   including where it stops: an `MF_NOCLIP` thing or a solid thing in the
   box leaves only the centre sector's heights, and the line pass ends at
   the first line `PIT_CheckLine` rejects. `P_ThingHeightClip` stores
   whatever it leaves, so an item that the player stands against keeps its
   own sector's floor when a neighbouring floor moves (DEMO3, E1M7).
3. **`tic::p_z_movement` is `P_ZMovement` for every thinker but the
   player** (whose copy, with the step-up and landing squat, stays in
   `p_move_player`). `z_movement_step` holds the arithmetic: gravity, the
   float toward a nearby target by `FLOATSPEED`, the floor and ceiling
   clips, the lost soul bounce, and missile explosions. The lost soul's
   floor bounce follows Chocolate's `gameversion >= exe_ultimate`, which is
   the existing `GameState::ultimate_boss_rules`.
4. **`tick_mobj` is `P_MobjThinker`.** `P_XYMovement` runs while there is
   horizontal momentum or `MF_SKULLFLY`, then `P_ZMovement` while
   `z != floorz || momz != 0`, then the state machine. The old missile-only
   z path and the clip inside the momentum slide are gone.
5. **`P_Move` floats.** A walker that moves is set to its new `floorz`; a
   floater keeps its height and clears `MF_INFLOAT`. A floater whose move
   fails but whose box fits the opening (`floatok`) climbs or sinks
   `FLOATSPEED` toward the opening's floor, sets `MF_INFLOAT` and counts as
   moved.
6. **Everything spawned during the thinker pass thinks on the same tic**, in
   creation order, until no more are spawned.
7. **Spawns without a level are finished later.** `P_KillMobj`'s item drop
   runs inside `P_DamageMobj`, which has no level. `spawn::p_spawn_mobj`
   queues such spawns in `GameState::pending_spawns`, and
   `p_spawn_mobj_on_floor` (vanilla `ONFLOORZ`) marks the drop to be stood
   on its floor. `tick_world` resolves the queue at its start, after the
   actor passes and before anything new thinks, and at its end, so no
   queued thing ever thinks or is clipped with an unset floor.
8. **The player leaves the run cycle when it stops.** `P_XYMovement`'s
   "if in a walking frame, stop moving" now runs for the player: coming to
   rest in `S_PLAY_RUN1`-`4` sets `S_PLAY`.

`proofs.rs` models `z_movement_step` in Verus: a thing that fits its
opening ends inside it, a thing resting on its floor stays put, gravity
pulls a falling thing down by at least `GRAVITY` per tic, a missile
explodes exactly when it touches the floor or ceiling, and the float step
is at most `FLOATSPEED`. A proptest checks the first property against the
Rust code.

## Results

Against the Chocolate oracle (DEMO1-3, shareware IWAD):

| | DEMO1 | DEMO2 | DEMO3 |
|---|---|---|---|
| actor rows with `z`/`momz` off, before | 12,025 | 4,720 | 3,581 |
| actor rows with `z`/`momz` off, after | 0 | 6 | 15 |
| frames identical to Chocolate, before | 3,130 / 5,025 | 3,025 / 3,835 | 1,648 / 2,133 |
| frames identical to Chocolate, after | 4,990 / 5,025 | 3,768 / 3,835 | 2,127 / 2,133 |

The per-tic demo logs stay byte-identical. The remaining actor rows come
from one cause, listed below.

## Known divergences

- The player's `P_XYMovement` runs in `p_move_player`, before the weapon
  fires, instead of in the thinker list after `P_PlayerThink`. A monster
  the player kills drops its item after the player has moved, so the player
  picks it up one tic later than vanilla (DEMO2 tic 3299, DEMO3 tic 800).
- The actor dump prints `NONE` for `S_NULL` things (teleport destinations),
  where vanilla's state table says `TROO`. Nothing draws them.
- A player standing on an item when a sector moves does not pick it up
  (vanilla's `P_ThingHeightClip` on the player runs `PIT_CheckThing` with
  `MF_PICKUP`).
- A missile that hits a sky ceiling still explodes; vanilla removes it in
  `P_XYMovement`.

## Consequences

- Blood, puffs, corpses, dropped items and floating monsters now move
  vertically as in vanilla, which removes most of the remaining frame
  differences against Chocolate.
- `floorz`/`ceilingz` are game state: savegames carry them (version 10),
  and code that teleports or places a thing must store them
  (`movement::store_tm_heights`) or seed them (`spawn::seed_floor_ceiling`).
- The player's `P_CalcHeight` reads its cached `ceilingz`. Its own floor
  (`support_state_at`) is still recomputed on demand in `p_move_player`;
  moving the player's movement into the thinker list (the first known
  divergence) is the place to switch it to `floorz` too.
