# ADR 0012: One Vanilla `T_MovePlane` for Sector Movers

**Date:** 2026-12-12
**Status:** Accepted

## Context

Doors, floors, lifts and perpetual platforms each moved their plane with
their own code. Three things differed from vanilla `T_MovePlane`
(`p_floor.c`) and `P_ChangeSector` (`p_map.c`):

- Floors, doors and platforms arrived on the tic a step landed exactly on the
  destination. Vanilla reports `pastdest` only when a full step would move
  strictly past it, so an exact landing arrives one tic later. Only lifts had
  the vanilla timing.
- Nothing reported `crushed`. A closing door went through a live monster or
  player, and a lift or platform rose into it, where vanilla sends them back
  the other way. A floor kept rising into a thing where vanilla stalls it.
- The re-clip after each move only dragged things standing on the floor and
  gibbed corpses under doors. Floaters were not pushed under a lowering
  ceiling, dropped items were not removed, and crushing floors damaged only
  the player, with a rough height test.

## Decision

```mermaid
flowchart LR
    D[tick_doors] --> P[plane::t_move_plane]
    F[tick_floors] --> P
    L[tick_lifts] --> P
    Pl[tick_platforms] --> P
    P -- set height --> C[P_ChangeSector over the sector blockbox]
    C -- nofit --> P
    P -- Ok / Crushed / PastDest --> D & F & L & Pl
```

1. **`doom_game::plane` ports `T_MovePlane`, `P_ChangeSector`,
   `PIT_ChangeSector` and `P_ThingHeightClip`.** `t_move_plane` returns
   `PlaneResult::{Ok, Crushed, PastDest}` and keeps vanilla's quirks: a
   `pastdest` step that does not fit goes back but still returns `PastDest`,
   a crushing mover keeps its height when moving into the blocker, and a
   rising ceiling never fails.
2. **The re-clip walks the sector's vanilla blockbox.** The box is the
   `P_GroupLines` bounding box widened by `MAXRADIUS`, walked column by
   column and each cell's thing list head first, so `MF_NOBLOCKMAP` things
   are skipped and blood sprays draw `P_Random` in vanilla order. The box is
   computed per call from the linedefs (no new level data).
3. **`floorz` is sampled, not stored.** Mobjs have no `floorz` field, so
   `t_move_plane` samples each thing's opening before the move and carries it
   across the (up to two) `P_ChangeSector` passes of one step. That is what
   vanilla's cached `thing->floorz` holds at this point.
4. **Each mover reacts like its vanilla thinker.** Doors (`T_VerticalDoor`)
   go back up on `crushed` with `sfx_doropn`, except the close-only kinds,
   and turn at the end of a wait without moving that tic. Lifts and perpetual
   platforms (`T_PlatRaise`) go back down with `sfx_pstart`, and a lift is
   removed on its `pastdest` tic. Floors (`T_MoveFloor`) ignore `crushed`.
5. **No savegame change.** A closing door now keeps its top height in
   `target_height` and closes toward the sector's current floor, as vanilla
   does, so a reversal needs no new field. Close-wait-open doors reopen to
   the ceiling they started at (`topheight = sec->ceilingheight`).

Ceilings (`tick_ceilings`) are not converted yet: crushers still use their
own movement and a simplified crush. Porting `T_MoveCeiling` onto
`t_move_plane` is the follow-up.

## Consequences

- DEMO1-3 stay byte-identical, and still match the Chocolate Doom oracle on
  every tic.
- The Verus lemmas `lemma_plane_step_never_passes_dest`,
  `lemma_exact_landing_arrives_next_tic` and `lemma_steps_to_pastdest` pin
  the arrival timing; `plane_tests.rs` covers the crush, re-clip and mover
  reactions.
- A save made by an older build while a door was closing holds the floor in
  `target_height`. If that door is blocked after loading, it reopens only to
  the floor and then closes again.
- `close30ThenOpen` uses a zero `reopen_height` to mean "not this kind", so a
  close-wait-open door whose ceiling starts at height 0 behaves as a plain
  close.
