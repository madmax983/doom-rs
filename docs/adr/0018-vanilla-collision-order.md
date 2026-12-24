# ADR 0018: Vanilla collision order in `P_SlideMove` and `P_CheckPosition`

**Date:** 2026-12-16
**Status:** Accepted

## Context

ADR 0017 left two known divergences in how the player and other movers
collide, and the crusher map (ADR 0013) still had 1,441 actor rows that
differed from Chocolate Doom:

- **Slide crossings fired after the whole slide.** Vanilla `P_SlideMove`
  calls `P_TryMove` up to three times. Each `P_TryMove` touches items
  (`PIT_CheckThing`) and fires the lines it crossed (`P_CrossSpecialLine`)
  before it returns. A teleport line crossed by the slide's first try moves
  the player and zeroes its momentum, so the rest of the slide is a zero
  move at the destination. doom-rs recorded every try's events and fired
  them once the slide was over, computing the later tries from the old
  position. Those tries could cross a second line that vanilla never
  reaches.
- **Thing checks in slab order.** Vanilla walks the things of
  `P_CheckPosition` with `P_BlockThingsIterator`: the blockmap cells under
  the box widened by `MAXRADIUS`, column by column, each cell's list from
  its head. doom-rs used that order only for the player's item touches.
  Solid-thing blocking, missile hits and the nightmare respawn check
  scanned every slot of the slab. They found things vanilla cannot see
  (`MF_NOBLOCKMAP` things, and things wider than 32 units whose centre
  lies in a cell the widened box misses). A missile hit the first
  shootable thing in slot order instead of the one vanilla finds first.
- **`PIT_CheckThing` branches.** A charging lost soul (`MF_SKULLFLY`)
  passed through things: the slam that damages the thing and stops the
  soul was missing. A missile stopped looking at the first thing that was
  neither solid nor shootable, such as an item under it, so it flew
  through a monster behind the item. `ML_BLOCKMONSTERS` lines only blocked
  `MF_COUNTKILL` things, not every non-player (`!tmthing->player`). The
  nightmare respawn checked solid things and `P_TryMove`'s step heights
  instead of `P_CheckPosition`.
- **Crusher blood thought one tic late.** Blood sprayed by
  `P_ChangeSector` is a new thinker after the ceiling in vanilla's list,
  so `P_RunThinkers` reaches it on the same tic. Its first `P_TryMove` is
  blocked by the live monster it came from, which zeroes its random
  momentum. doom-rs runs the sector movers after the actor pass and let
  their spawns wait a tic, so the blood flew off with its momentum.

## Decision

```mermaid
flowchart TD
    X[p_xy_movement_player] --> T1[try_move_fired]
    T1 -->|blocked| S[p_slide_move_vanilla world]
    S --> T2[try_move_fired per try]
    T1 --> F[MoveWorld::after_try:<br/>touch items, fire crossings]
    T2 --> F
    F -->|teleported: momentum 0| S
    C[P_CheckPosition thing pass] --> N[MobjSlab::things_near<br/>P_BlockThingsIterator order]
    N --> B[move_blocked_by_solid_thing]
    N --> M[missile_check_things]
    N --> K[skull_check_things]
    N --> P[check_thing_touches]
```

1. **`movement::MoveWorld`.** The slide takes a world that hands out the
   slab and level for each try (`parts`) and fires what the try recorded
   (`after_try`). `try_move_fired` is one `P_TryMove` followed by its
   events. `p_slide_move_vanilla` re-reads the position and momentum after
   every try, as vanilla re-reads `mo->x` and `mo->momx`. The player's
   world, `tic::PlayerMoveWorld`, touches the items at the probe and then
   dispatches that try's crossings. `RecordingWorld` fires nothing and
   keeps the events, for geometry-only callers and tests.
2. **`MobjSlab::things_near`** is the one `P_BlockThingsIterator` walk:
   `MAXRADIUS` widening, cells outside the blockmap skipped, `x` outer and
   `y` inner, each list from its head. Without a blockmap (unit tests) it
   visits every slot in order. Every `P_CheckPosition` thing pass uses it:
   solid blocking, the player's touches, missiles, lost souls and the
   nightmare respawn (now `p_check_position` on the corpse).
3. **`skull_check_things`** ports the `MF_SKULLFLY` branch: the first
   thing that is solid, special or shootable and overlaps takes
   `((P_Random()%8)+1) * damage`, and the soul drops `MF_SKULLFLY`, stops
   and returns to its spawn state. The step's `P_TryMove` fails.
4. **`missile_check_things`** continues past a thing that is neither solid
   nor shootable.
5. **`ML_BLOCKMONSTERS`** blocks every mover that is not the player.
6. **Mover spawns think on the same tic.** `tick_world` runs everything the
   sector movers spawned right after them, in creation order, as
   `P_RunThinkers` reaches the end of its list.

`proofs.rs` proves that the block walk visits every linked thing of its
cells exactly once (no pickup, missile hit or slam can run twice for one
thing), that whether the walk finds a blocking solid thing does not depend
on the order of the things it visits, and that a slide whose momentum a
teleport zeroed ends on the destination.

## Results

Against Chocolate Doom (actor dump rows that differ, `S_NULL` sprite
names normalised):

| | before | after |
|---|---|---|
| DEMO1 | 0 | 0 |
| DEMO2 | 0 | 0 |
| DEMO3 | 0 | 0 |
| teleport map (651 tics) | 0 | 0 |
| crusher map (765 tics) | 1,441 | 0 |

Per-tic logs (position, angle, health, kills, items, secrets, `P_Random`
index) stay byte-identical for all five demos.

A test level with a wall and two teleport lines shows the slide change:
on trunk the player ends in sector 1, because the slide's second try
crossed the line at x = 118 from the old position; it now stays on the
sector 2 destination, as in vanilla.

## Known divergences

The second and third were fixed in ADR 0021.

- Sector movers still run after the actor pass, not at their own place in
  the thinker list. Only their spawns were moved.
- Vanilla's `onground` is a global that keeps its last value while
  `reactiontime` skips `P_MovePlayer`. doom-rs recomputes it each tic.
- `try_move_with_blocker` checks each line's opening as it meets it
  rather than accumulating `tmfloorz`/`tmceilingz` over the whole pass.
  The demos have not shown a case where this differs.

## Consequences

- `p_slide_move_vanilla` takes a `MoveWorld` instead of a slab, a level
  and an event sink.
- Anything that needs the things near a position uses
  `MobjSlab::things_near`; scanning the whole slab for collisions is gone.
- Tests live in `collision_order_tests.rs` and
  `ceiling_tests::crusher_blood_thinks_on_the_tic_it_is_sprayed`.
