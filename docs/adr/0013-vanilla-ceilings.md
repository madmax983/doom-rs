# ADR 0013: Vanilla Ceilings and Crushers on `T_MovePlane`

**Date:** 2026-12-14
**Status:** Accepted

## Context

ADR 0012 moved doors, floors, lifts and platforms onto one vanilla
`T_MovePlane` but left ceilings (`tick_ceilings`) on their own code. That
code differed from vanilla `p_ceilng.c` in several ways:

- It never ran `P_ChangeSector`. Crush damage was a rough test that hurt
  only the player, every tic, when the ceiling was within 8 units of the
  floor. Monsters were never crushed, corpses never gibbed, dropped items
  never removed, and floating things were not pushed down.
- Crushers slowed to 1 unit per tic near the floor instead of to
  `CEILSPEED / 8` on the first tic something did not fit, and the slow-down
  was applied to the wrong kinds.
- Lines 57 and 74 deleted the crusher. Vanilla puts it in stasis: it keeps
  its sector and a crusher line with the same tag restarts it.
- Line 6 was the slow crusher (vanilla: `fastCrushAndRaise`), 49 was a
  one-shot lower (vanilla: `crushAndRaise`), 41 was missing, 44/72 crushed
  (vanilla `lowerAndCrush` has `crush = false`), most kinds moved at 2 units
  per tic (vanilla `CEILSPEED` is 1), and the ceilings arrived on the tic
  they landed on their destination.
- A ceiling could start on a sector a door, floor, lift or platform owned,
  and switches changed texture even when nothing started.

## Decision

```mermaid
stateDiagram-v2
    [*] --> Down: EV_DoCeiling (crushers, lower*)
    [*] --> Up: EV_DoCeiling (raiseToHighest)
    Down --> Down: crushed / speed = CEILSPEED/8 (crushAndRaise, silent, lowerAndCrush)
    Down --> Up: pastdest / speed = CEILSPEED (crushers)
    Down --> [*]: pastdest (lowerToFloor, lowerAndCrush)
    Up --> Down: pastdest (crushers)
    Up --> [*]: pastdest (raiseToHighest)
    Down --> Stasis: EV_CeilingCrushStop (57, 74)
    Up --> Stasis: EV_CeilingCrushStop (57, 74)
    Stasis --> Down: crusher line, was going down
    Stasis --> Up: crusher line, was going up
```

1. **`doom_game::ceiling` ports `p_ceilng.c`**: `ev_do_ceiling`
   (`EV_DoCeiling`), `activate_in_stasis_ceiling`, `ev_ceiling_crush_stop`,
   `t_move_ceiling` (`T_MoveCeiling`) and `tick_ceilings`. Each step goes
   through `plane::t_move_plane`, so crushing, gibbing, item removal and the
   10-damage-every-4-tics rule come from the ADR 0012 `P_ChangeSector` port.
2. **`CeilingMover` is vanilla `ceiling_t`.** It holds the type, top and
   bottom heights, speed, `crush`, direction and tag. Stasis is an
   `in_stasis` flag beside `direction` instead of vanilla's
   `direction = 0` plus `olddirection`, so a ceiling cannot be "stopped with
   no direction to resume". The silent, one-shot, damage and normal-speed
   fields are gone: vanilla derives all of them from the type.
   `SAVE_VERSION` is 9.
3. **One table of line specials.** `ceiling::ceiling_action` maps every
   vanilla ceiling line (6, 25, 40, 41, 43, 44, 49, 57, 72, 73, 74, 77, 141)
   to `EV_DoCeiling(kind)` or `EV_CeilingCrushStop`. The live
   `linedef_dispatch` and the legacy `activate_linedef` both use it.
4. **`SectorMovers::sector_has_mover` is `sec->specialdata`.**
   `ev_do_ceiling` skips any sector that a door, ceiling, floor, lift or
   platform owns, and returns vanilla's `rtn`, so a switch only changes
   texture (and an S1 line only disarms) when a ceiling started. Line 40's
   floor half never runs, as in vanilla: the ceiling it just started owns
   the sector.
5. **W1 lines are used up whatever they did**, as in vanilla
   `P_CrossSpecialLine`; switches and gun lines still depend on the result.
6. **Not modelled:** vanilla's 30-entry `activeceilings[]` cap. A 31st
   vanilla ceiling moves but can never be stopped or removed.

## Consequences

- DEMO1-3 stay byte-identical to the Chocolate Doom oracle on every tic.
- `tools/oracle/crusher_map.py` builds a test IWAD and demo with four
  crusher rooms, stop and restart lines, and a crusher the player dies
  under. The per-tic player log matches Chocolate byte for byte (health,
  RNG index, position), and every monster's position, health, frame and
  tics match on all 765 tics. Blood sprays still differ: they first think
  one tic late (movers run after mobjs, not in thinker order) and an idle
  thing with no momentum never falls. Both are mobj-thinker gaps outside
  this change. (ADR 0015 and ADR 0018 closed them: the crusher map now
  matches Chocolate on every actor row.)
- The oracle patch gained `CHOCO_ACTORS_CSV`, the actor dump that
  `doom-app --verify-actors` already wrote.
- Verus lemmas `lemma_stasis_round_trip` and
  `lemma_ceiling_speed_stays_valid` pin the stasis round trip and the
  crusher speeds; `ceiling_tests.rs` covers the rest.
- Saves from version 8 no longer load.
