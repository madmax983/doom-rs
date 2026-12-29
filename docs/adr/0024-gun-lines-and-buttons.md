# ADR 0024: Gun lines, buttons and the end of a trace

**Date:** 2026-12-29
**Status:** Accepted

## Context

ADR 0020 ported every line that is walked over or used and left two gaps:

- Shooting a line did nothing, so lines 24, 46 and 47 were dead.
- A repeatable switch stayed pressed in. Vanilla flips it back after a second
  (`P_StartButton`, `P_UpdateSpecials`).

Reading `p_switch.c` next to our code showed more. The 11 Doom II switch pairs
were missing. A wall with two switch textures could flip the wrong one. Exits
played `swtchx`, which vanilla never does. Every click came from the switch,
which vanilla's does not. The test map built for the gun lines then showed that
a fist hit things more than 64 units away.

## Decision

```mermaid
flowchart TD
    S[p_line_attack<br/>PTR_ShootTraverse] -->|line has a special| Q[GameState::pending_shot_lines]
    Q -->|shooter's thinker is done| P[dispatch_pending_shot_lines<br/>P_ShootSpecialLine]
    U[p_use_lines<br/>P_UseSpecialLine] --> C
    P --> E[dispatch_linedef: EV_DoFloor, EV_DoDoor, EV_DoPlat]
    P --> C[switch::change_switch_texture]
    C -->|repeatable| B[SectorMovers::buttons]
    B -->|35 tics, after the thinkers| R[tick_buttons:<br/>texture back, click]
```

1. **Shot lines wait for the end of the shooter's thinker.** The attack code
   borrows the level immutably, like the monster crossings of ADR 0020, so a
   shot records the special lines it reaches and they fire right after
   `P_MovePsprites` (the player) or the monster's thinker. A door still starts
   on the tic it was shot. Each entry reads the special again, so one shotgun
   blast spends a G1 line once and flips a GR switch once per pellet.
2. **`P_ShootSpecialLine`'s rules.** Any shot or punch works a line, from
   either side, also when it passes through. Monsters can only work line 46.
   The switch flips whether or not a sector started to move.
3. **`change_switch_texture` is `P_ChangeSwitchTexture`.** It has all 40 pairs,
   limited to those of the running release, and searches them in vanilla order.
4. **`SectorMovers::buttons` is `buttonlist`.** One button per line, first free
   slot. Savegames leave it out, as vanilla does: a switch saved while pressed
   in stays in.
5. **Clicks sound where vanilla's do.** A press plays from the origin of the
   first button slot: everywhere, or from that switch's sector while one is
   pressed in. A release passes the address of a pointer, whose "position" is
   next to (0, 0), so it plays from the map's origin. This decides whether
   the sound draws from `M_Random`, and so which way the face looks.
6. **Traces end at their end.** `p_path_traverse` drops intercepts beyond
   `FRACUNIT`, as `P_TraverseIntercepts` does. Only the use key did so before.

`P_UseLines` needed no change: since ADR 0020 and ADR 0021 it already runs on
the shared `P_PathTraverse` walk in fixed point.

`proofs.rs` proves that flipping a switch twice restores it, that a button
stays in for exactly 35 tics, and that no line has two buttons.

## Results

`tools/oracle/gun_map.py` builds a map with every gun line, buttons that
overlap, a wall to punch, a barrel just out of a fist's reach, a monster that
shoots through gun lines and an exit switch. Against Chocolate Doom:

| gun map | before | after |
|---|---|---|
| log rows that differ | 404 of 1,294 | 0 |
| actor rows that differ | 1,287 of 4,542 | 0 |
| sector rows that differ | 598 of 670 | 0 |
| identical 3D views | 438 of 1,293 | 1,293 |
| identical status bars | 480 of 1,293 | 1,293 |

The log, actor and sector dumps of DEMO1-3 and of the crusher, teleporter,
mover and edge maps still match Chocolate.

## Known divergences

- A mover started by a shot takes its thinker number after the puffs of that
  shot; vanilla's comes before them. Both first run on the same tic.
- Vanilla quits with an error when 17 buttons are pressed in at once. Here the
  list grows.
- The names in the switch list do not go through `DEH_String`.
