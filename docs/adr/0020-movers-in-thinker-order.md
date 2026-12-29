# ADR 0020: Doors, floors and platforms as vanilla thinkers

**Date:** 2026-12-22
**Status:** Accepted

## Context

ADR 0012 and ADR 0013 ported `T_MovePlane` and the ceilings, and ADR 0017
put the player into the thinker list. The rest of the sector movers still
differed from vanilla:

- **Order.** `P_RunThinkers` walks one list in creation order, actors and
  movers mixed. doom-rs ran every actor first, then doors, ceilings, floors,
  lifts and perpetual platforms, one list after the other.
- **One mover per sector.** Vanilla keeps the mover of a sector in
  `sector->specialdata`, and every tagged `EV_*` function skips a sector that
  has one. Only the ceilings checked it.
- **Doors.** Using an open DR door did nothing; vanilla shuts it. Sector
  special 14 (the door that opens after 5 minutes) was missing, and so was
  special 10 (closes after 30 seconds).
- **Changes on arrival.** `lowerAndChange` and the ring of a donut took their
  new flat and special when the line was used. Vanilla gives them to the
  sector when the floor arrives.

The port found more in the same code: stairs and donuts moved at the wrong
speed, a stopped perpetual platform was deleted instead of put in stasis,
several line types had the wrong trigger or effect (8, 14, 46, 111 and
118) or were missing (50, 55, 111-116, 119, 128-132, 140), a manual door
could be used from behind and clicked like a switch, and `P_UseLines`
rounded to whole map units.

## Decision

```mermaid
flowchart TD
    L[line or boss death] --> EV[doors::ev_do_door, ev_vertical_door<br/>floors::ev_do_floor, ev_build_stairs, ev_do_donut<br/>plats::ev_do_plat<br/>ceiling::ev_do_ceiling]
    EV -->|sector_has_mover| X[skip the sector]
    EV -->|free| N[MobjSlab::take_generation<br/>= P_AddThinker]
    S[actor spawn] --> N
    N --> O[tic::run_thinkers_in_range<br/>actors + movers sorted by number]
    O --> M[P_MobjThinker]
    O --> T[thinkers::run_mover<br/>T_VerticalDoor, T_MoveFloor,<br/>T_PlatRaise, T_MoveCeiling]
    M -->|crossed a line| EV
```

1. **One counter.** A mover takes its number from the counter that numbers
   the actors (`MobjSlab::take_generation`). Sorting both by it gives
   vanilla's list. `tic::run_thinkers_in_range` does that; `thinkers.rs` maps
   a number to its mover. The light thinkers keep their fixed place after the
   level setup.
2. **Crossings fire after each actor.** The lines a monster crossed fire
   right after its thinker instead of after the whole actor pass, so a lift it
   starts is the next thinker and moves on the same tic.
3. **Ports, not patches.** `doors.rs`, `floors.rs` and `plats.rs` are ports
   of `p_doors.c`, `p_floor.c` and `p_plats.c`, with vanilla's fields in
   `DoorMover`, `FloorMover` and `PlatMover`. `surrounding.rs` holds the
   `P_Find*Surrounding` searches, including the 22-neighbour overflow of
   `P_FindNextHighestFloor`. They replace the lift, perpetual platform and
   legacy `activate_linedef` code in `specials.rs`.
4. **One mover per sector.** Every tagged `EV_*` function asks
   `SectorMovers::sector_has_mover`.
5. **`EV_VerticalDoor`.** The player and the monsters share one function.
   Using a raise door (1, 26-28, 117) that has a mover turns it round, without
   a sound at the press. Monsters never close a door. On a platform the same
   write lands on `plat->wait`, as Chocolate Doom keeps it.
6. **Line tables.** `classify_trigger` and `linedef_effect` list exactly the
   lines of `P_CrossSpecialLine`, `P_UseSpecialLine` and
   `P_ShootSpecialLine`.
7. **`P_UseLines`** uses the fixed-point `P_PathTraverse` that the hitscan
   code already had.
8. **Savegames** (version 11) store the movers' vanilla fields and every
   thinker number, so a loaded game continues in the same order. Targets and
   the player's handle are now found by that number; before, a free slot in
   the slab could point them at the wrong actor.

Where vanilla reads memory it never set, doom-rs uses a fixed value:

| vanilla | doom-rs |
|---|---|
| `crush` of a stair step (Chocolate: 10) | hurts and goes back (`CrushAndRevert`), as in Chocolate |
| new special of `lowerAndChange` with no matching neighbour | the sector's own |
| `topheight` of a special 10 door that is blocked | the height it started from |
| donut ring against a one-sided line | height 0 as in Chocolate, but the ring keeps its flat |

`proofs.rs` proves that adding and removing thinkers keeps the list in
order and that the order is unique (so the merge is vanilla's list), that no
sector gets a second mover, that a player's use always turns a door round and
a monster's never closes one, that a special 14 door opens on tic 10,500, and
that a floor keeps its old flat until exactly the tic it arrives.

## Results

`doom-app --verify-sectors` and the oracle's `CHOCO_SECTORS_CSV` write every
change of a sector's heights, floor flat and special.
`tools/oracle/mover_map.py` builds a map with every mover kind above and a
demo of 11,004 tics. Rows that differ from Chocolate Doom:

| | log | actors | sectors |
|---|---|---|---|
| DEMO1 | 0 of 5,026 | 0 of 1,023,059 | 0 of 2,727 |
| DEMO2 | 0 of 3,836 | 0 of 1,122,608 | 0 of 1,849 |
| DEMO3 | 0 of 2,134 | 0 of 552,877 | 0 of 1,020 |
| teleport map | 0 of 651 | 0 of 6,471 | 0 of 8 |
| crusher map | 0 of 765 | 0 of 8,665 | 0 of 2,546 |
| mover map | 0 of 11,004 | 0 of 198,348 | 0 of 12,246 |

On the mover map, trunk before this change differed in 10,980 log rows.

## Known divergences

- `sector_has_mover` means "any mover is on the sector". Vanilla's pointer is
  overwritten when a donut starts a ring that already moves, and cleared when
  the first of the two finishes.
- `raiseToTexture` still guesses the texture height: the level has no texture
  sizes.
- Shots did not trigger the gun lines (24, 46, 47), and a repeatable switch
  did not flip back after `BUTTONTIME`. Both fixed in ADR 0024.
- Savegames held the movers but not the sectors they move. ADR 0023 adds
  the sectors, and clears the targets once the level is attached, as vanilla
  does.

## Consequences

- A new kind of mover implements `MoverThinker` in `thinkers.rs` and takes
  its number from `take_generation`.
- `init_sector_lights` and `spawn_door_specials` clear the specials they
  use, as `P_SpawnSpecials` does, so both take the level mutably.
- Version 10 saves do not load.
