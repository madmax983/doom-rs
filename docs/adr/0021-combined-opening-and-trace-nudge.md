# ADR 0021: Combined line openings, stale `onground` and the trace nudge

**Date:** 2026-12-22
**Status:** Accepted

## Context

ADR 0018 listed two movement differences the shareware demos never reach. A
test map built for them (`tools/oracle/edge_map.py`) exposed a third.

- **Openings were checked line by line.** Vanilla `P_CheckPosition` narrows
  one running opening (`tmfloorz`, `tmceilingz`, `tmdropoffz`) over every line
  under the box, starting from the sector under the centre. `P_TryMove` then
  tests the actor once against the result. doom-rs tested each line's opening
  alone and ignored the centre's sector. A 20-unit step on one line and a
  72-unit ceiling on another each let a 56-unit player in, though together
  they leave 52. A monster could walk down steep stairs with narrow treads,
  because no single riser was over 24 units.
- **The step was measured from the wrong height.** doom-rs used the higher of
  the feet and the floor under the centre. Vanilla uses `thing->z` only.
- **`onground` was recomputed every tic.** In vanilla it is a global that
  `P_MovePlayer` and `P_DeathThink` set. A teleport's `reactiontime` skips
  `P_MovePlayer`, so a player teleported in mid-air counts as airborne for all
  18 frozen tics and a squatted view does not recover. doom-rs let it recover
  at once.
- **Slide traces started on the line.** `P_PathTraverse` moves a start that
  lies exactly on a blockmap boundary by one unit ("don't side exactly on a
  line"). Hitscans did this; the corner traces of `P_SlideMove` did not. A
  player flush against a wall on such a boundary traces from beyond the wall
  in vanilla, finds nothing and takes the stairstep, which keeps the momentum
  into the wall. doom-rs zeroed it.

## Decision

```mermaid
flowchart TD
    C[check_position = P_CheckPosition] --> T[p_try_move:<br/>CheckedPosition::admits]
    C --> H[tm_heights: P_ThingHeightClip]
    C --> F[P_Move floatok:<br/>CheckedPosition::fits]
    C --> S[move_spechit]
    C --> L[missile_ceilingline]
    C --> P[p_check_position]
    W[path_walk = P_PathTraverse's cell walk] --> SL[P_SlideMove corner traces]
    W --> A[hitscans and autoaim]
```

1. **One line pass.** `movement::check_position` returns everything vanilla
   leaves in its globals. It replaces five copies of the pass, which each kept
   a part of it. `CheckedPosition::admits` is `P_TryMove`'s height test,
   including `MF_TELEPORT`, which skips the head and step checks.
2. **`PlayerState::onground`** is stored by `P_MovePlayer` and `P_DeathThink`
   and read by `P_CalcHeight`. Like vanilla's global it is not saved: a game
   loaded in the middle of a freeze starts from `false`.
3. **`path::path_walk`** is the cell walk of `P_PathTraverse`, moved out of
   `combat.rs` and now used by the slide as well.
4. `p_slide_move` and `p_try_move_blocker`, an older slide that only its own
   tests called, are gone. They needed a single blocking line, which a
   combined opening does not have.

`proofs.rs` proves that a move the combined opening admits passes every line's
own test, that two lines which each admit an actor can block it together, that
the order of two lines does not matter, and that `onground` keeps its value
for exactly the frozen tics.

## Results

Against Chocolate Doom, on the edge map (687 tics):

| | before | after |
|---|---|---|
| log rows that differ | 598 | 0 |
| actor rows that differ (of 2,495) | 1,379 | 0 |
| identical frames (of 686) | 70 | 684 |

The two remaining frames differ by one pixel each, on trunk as well; the cause
has not been traced. DEMO1-3, the teleport map and the crusher map stay at 0
differing log and actor rows.

## Known divergences

None left from this ADR. `p_use_lines` traces through `path_walk` and sector
movers run at their own place in the thinker list since ADR 0020.

## Consequences

- Anything that needs a value from `P_CheckPosition` takes it from
  `check_position`; do not add another line pass.
- `p_check_position` no longer takes `is_player`; it reads the actor's kind.
- Tests live in `check_position_tests.rs`, `path_tests.rs` and
  `player_view_tests.rs`.
