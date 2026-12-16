# ADR 0019: Sector thing-list order for sprites, and `VDOORWAIT` for every door

**Date:** 2026-12-16
**Status:** Accepted

## Context

After ADR 0018 every actor row of DEMO1-3 matched Chocolate Doom, but the
renderer oracle (`tools/oracle/render_diff.sh`) still found 35, 67 and 6
frames whose 3D view differed (4,990 of 5,025, 3,768 of 3,835 and 2,127
of 2,133 identical). Classifying every one of them gave three causes:

- **Equal-scale sprites overlapped the wrong way (79 frames).** Blood and
  puffs spawned on a monster or a corpse sat under it instead of over it.
  Two sprites at the same distance have the same `scale`, and
  `R_SortVisSprites` then keeps their projection order. `R_AddSprites`
  projects a sector's things in `sector->thinglist` order, and
  `P_SetThingPosition` head-inserts into that list every time a thing is
  spawned or moved. doom-app handed the renderer its things in slab slot
  order, so the renderer rebuilt the lists in the wrong order (a reused
  slot looked old; a monster that had just moved looked older than the
  blood it walked past).
- **Doors closed 30 tics early (17 frames, DEMO2 tics 3250-3266).** Every
  door started from a line (`linedef_dispatch`) waited 120 tics at the top.
  Vanilla `EV_DoDoor` and `EV_VerticalDoor` set `topwait = VDOORWAIT`, 150.
  The legacy `specials` path already used 150. In DEMO2 the E1M3 door of
  sector 97 shut while Chocolate's was still open, hiding the sprites seen
  through a window behind it.
- **Reads past the end of a sprite lump (12 frames, 1-7 pixels each).**
  See "Not emulated" below.

## Decision

```mermaid
flowchart LR
    S[P_SpawnMobj / P_TryMove /<br/>teleport / A_Fire] --> L[MobjSlab::set_thing_position]
    L -->|no MF_NOSECTOR| C[link_clock += 1<br/>Mobj::sector_link = clock]
    L --> B[blockmap head insert]
    C --> O[MobjSlab::sector_link_order<br/>oldest link first]
    O --> A[doom-app view_things]
    A --> R[renderer link_things:<br/>head insert per sector]
    R --> P[R_AddSprites in thinglist order]
```

1. **`Mobj::sector_link`.** `MobjSlab::set_thing_position`, the one port of
   `P_SetThingPosition`, now also stamps the thing from a slab-wide clock
   (`link_clock`, `u64`, never reset) unless it has `MF_NOSECTOR`. A
   head-inserted list is ordered newest link first, so a sector's vanilla
   `thinglist` is exactly its things sorted by descending stamp. No
   per-sector linked list is kept: the stamp is enough, and the slab
   needs no level to compute it.
2. **`MobjSlab::sector_link_order`** lists the drawable things oldest link
   first. doom-app passes them to the renderer in that order. The
   renderer's `link_things` already head-inserts in input order, so it
   rebuilds every `thinglist` as vanilla holds it. `Scene::things` now
   documents that contract.
3. Savegames do not store the stamp. Loading allocates every thing in
   thinker order, which restamps them, as vanilla's `P_UnArchiveThinkers`
   relinks things in thinker order.
4. **`linedef_dispatch::DOOR_WAIT` is `specials::DOOR_WAIT` (150).**

`proofs.rs` proves that linking with a fresh stamp and unlinking any
thing keep a list strictly newest first, and that two newest-first lists
holding the same stamps are equal: sorting by stamp is the only order a
`thinglist` can have. It also proves the door turns at the top exactly on
its 150th waiting tic. A proptest drives random spawns, moves and removals
and checks `sector_link_order` against a head-insertion model.

## Results

Renderer oracle, frames whose 3D view is pixel-identical to Chocolate:

| | before | sector order | + door wait |
|---|---|---|---|
| DEMO1 (E1M5) | 4,990 of 5,025 | 5,020 | 5,020 |
| DEMO2 (E1M3) | 3,768 of 3,835 | 3,813 | 3,830 |
| DEMO3 (E1M7) | 2,127 of 2,133 | 2,131 | 2,131 |

Every remaining frame (5, 5 and 2) is a read past the end of a sprite
lump. The per-tic logs and the actor dumps of DEMO1-3, the teleport map
and the crusher map stay byte-identical to Chocolate.

## Not emulated

`R_DrawColumn` reads `source[(frac >> FRACBITS) & 127]`. At the top edge of
a post, `frac` can be just below zero, so the read lands 127 bytes after
the post's first pixel. For the last columns of a sprite that is past the
end of the lump. Chocolate (without `-mmap`) reads whatever the zone
allocator put after the lump; doom-rs reads zeros. The bytes depend on
heap layout: two Chocolate runs of the same demo differ on DEMO1 tic 2747
and DEMO2 tics 2153 and 2284. DEMO1 tic 2901 is the same read copied one
row up by a spectre's fuzz. These 12 frames (DEMO1 1928, 2366, 2747,
2901, 3066; DEMO2 1424, 2153, 2284, 2296, 3595; DEMO3 186, 262) cannot be
matched without emulating Chocolate's memory layout.

## Consequences

- Anything that moves a thing must go through `unset_thing_position` and
  `set_thing_position` (already true for the blockmap), or the sprite
  order drifts.
- `Mobj` grows by 8 bytes.
- Remaining parity gaps from earlier ADRs are unchanged: sector movers
  run after the actor pass, `onground` during `reactiontime`, status bar
  ARMS numbers (outside the compared 3D view).
