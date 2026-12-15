# ADR 0016: Vanilla `EV_Teleport` and `P_TeleportMove`

**Date:** 2026-12-14
**Status:** Accepted

## Context

While landing `P_ZMovement` (ADR 0015) we found that teleporters sent every
thing to the first teleport destination in the map's `THINGS` lump. The tag
on the line was only used to check that some sector carried it. The rest of
`EV_Teleport` was missing or wrong too:

- The destination was read from the map's `THINGS` lump, not from the live
  `MT_TELEPORTMAN` things, so the tag's sector never mattered.
- No teleport fog spawned, so the two `P_Random` draws that `P_SpawnMobj`
  makes for the fogs never happened.
- The player was not frozen for 18 tics (`reactiontime`), and could turn
  and run straight off the destination.
- Missiles and things that crossed the line from the back still teleported.
- Nothing was telefragged, and a monster could arrive on top of another
  thing.
- A W1 teleport (39) was cleared even when nothing teleported, and the
  player crossing a W1 monsters-only line (125) cleared it.
- `floorz`/`ceilingz` came from a full `P_CheckPosition` pass instead of the
  destination sector alone.
- Monsters' teleports ran after the whole thinker pass, so the fog draws
  landed in the wrong place in the random number stream.

DEMO1-3 never cross a teleport line, so the demo logs could not show any of
this.

## Decision

```mermaid
flowchart TD
    X[P_CrossSpecialLine<br/>39 97 any thing<br/>125 126 not the player] --> T{EV_Teleport}
    T -->|MF_MISSILE or back side| N[no teleport]
    T --> S[sectors in index order with the line's tag]
    S --> D[first MT_TELEPORTMAN in thinker order<br/>standing in that sector]
    D -->|none in any tagged sector| N
    D --> M{P_TeleportMove}
    M -->|monster meets a shootable thing<br/>off MAP30| N
    M -->|player, or MAP30| K[telefrag: 10000 damage]
    K --> P[move; floorz and ceilingz<br/>= destination sector]
    M --> P
    P --> Z[z = floorz; player viewz]
    Z --> F[fog at the old spot, fog 20 units<br/>in front of the destination<br/>2 P_Random draws, 2 sounds]
    F --> R[angle = destination; momentum 0<br/>player reactiontime = 18]
```

1. **`doom_game::teleport` ports `EV_Teleport`, `P_TeleportMove` and
   `PIT_StompThing`.** The destination is chosen by
   `select_teleport_dest`: the first `MT_TELEPORTMAN` in thinker (creation)
   order standing in the lowest-numbered sector that carries the tag and
   holds one. A destination earlier in thinker order loses to one in a
   lower-numbered tagged sector, as in vanilla.
2. **`cross_teleport_line`** holds `P_CrossSpecialLine`'s teleport cases.
   `dispatch_linedef` now passes the side the thing came from, and clears a
   W1 teleport only when the thing moved.
3. **Line crossings carry their side.** `movement::LineCrossing` records
   `P_CrossSpecialLine`'s `oldside`.
4. **The player's crossings fire after each `P_XYMovement` step**, not after
   the whole move, as vanilla's `P_TryMove` does. The rest of a split move
   continues from the destination. Vanilla reads each crossing's side from
   the thing's live position, so after a teleport a later line in the same
   step fires only if the new position is still across it.
5. **A monster teleports inside its move.** `queue_monster_crossings` runs
   teleport lines at once, so the fog draws come at the monster's place in
   the thinker pass. Clearing a W1 line needs the mutable level, so it waits
   in `GameState::pending_line_clears` until
   `dispatch_pending_monster_crossings`. Until then a second monster
   treats that line as cleared. Other monster lines are still queued.
6. **`P_PlayerThink`'s `reactiontime`.** While it is above 0 it counts down
   instead of running `P_MovePlayer`: no turning, no thrust, no run cycle.
7. **The player only touches items when its `P_XYMovement` runs a
   `P_TryMove`.** A player at rest touches nothing, and neither does one
   whose last step teleported it. A player teleported onto an item picks it
   up once it moves.
8. **The Icon of Sin's spawn cubes use `p_teleport_move`**, which also sets
   the new monster's `floorz`/`ceilingz` to its sector's.

`proofs.rs` models the selection rule in Verus. The pick stands in a sector
with the tag. No lower-numbered tagged sector holds a destination. No
earlier thing in thinker order stands in the same sector. No pick means no
tagged sector holds one. A proptest checks `select_teleport_dest` against
the two nested loops of `EV_Teleport`. A second proof shows the player is
frozen for exactly 18 tics.

## Results

`tools/oracle/teleport_map.py` builds a test map and demo. The player
crosses a teleport line from the back (no teleport), then one whose tag's
first destination in `THINGS` is in the wrong sector. The player lands on a
zombieman, crosses a W1 line, then a WR line back. A demon walks over a
monsters-only line. Against Chocolate Doom:

| | before | after |
|---|---|---|
| first per-tic log divergence | tic 9 (back-side line) | none in 651 tics, `P_Random` index included |
| actor rows that differ | from tic 9 on | 40 of 6,471 |

The 40 rows are all the telefragged zombieman's death animation, one tic
ahead (see below). DEMO1-3 per-tic logs and actor dumps are byte-identical
to trunk.

## Known divergences

- The player's `P_XYMovement` still runs in `p_move_player` before the
  thinkers (ADR 0015). Something the player telefrags has already thought
  that tic in vanilla, so its death animation runs one tic later there. A
  monster chasing a moving player sees it one tic ahead.
- The first Final Doom executable did not set `z` on arrival. doom-rs has no
  game-version switch for it and always sets `z`.
- The player's pickup check runs once, at the end of the move, rather than
  at every `P_TryMove` step.

## Consequences

- Teleport lines now work as in vanilla, including the monster-only lines
  and telefrags. Maps with more than one teleporter go to the right place.
- Every teleport draws two `P_Random` values, so any demo that teleports now
  depends on this code for sync.
- `GameState::pending_line_clears` is empty between tics, so savegames do not
  change (`SAVE_VERSION` stays 10).
