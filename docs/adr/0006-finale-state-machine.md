# ADR 0006: Port the Finale as a Pure State Machine with a Separate Drawer

**Date:** 2026-12-08
**Status:** Accepted

## Context

The finale was a stand-in. `GamePhase::Finale` held a character counter that
advanced every 3 tics, the screen auto-returned to the title after 525 tics,
and the renderer drew text that was not vanilla's (invented paragraphs, so
even the Doom 1 text timing, which depends on `strlen`, was wrong). There was
no Doom II cast call, no art screens apart from an approximate bunny, no flat
backgrounds, and no Doom II mid-game texts: MAP06, MAP11, MAP20 and the secret
exits of MAP15 and MAP31 went straight to the next map. MAP30 skipped the
tally.

Vanilla's `f_finale.c` mixes three things: the stage machine (`F_Ticker`,
`F_CastTicker`, `F_CastResponder`), sound and music calls, and drawing. One
sound, the bunny scroll's pistol shot, is even triggered from the drawer.

## Decision

1. **The state machine lives in `doom-game` and does no I/O.**
   `finale::Finale` holds `finalestage`, `finalecount`, the selected text and
   flat, and the cast state. `ticker(buttons)` is `F_Ticker` and returns
   `true` for `ga_worlddone`; `key_down()` is `F_Responder`. Sounds and music
   changes go into a queue of `FinaleAudio` values that the app drains each
   tic. The bunny's pistol shot moved from the drawer into the ticker; it
   fires on the same tic because vanilla draws once per tic after ticking.

2. **The drawer lives in `doom-renderer` and only reads.** `draw_finale`
   follows vanilla's coordinates: text at (10, 10) with 11-pixel lines and a
   4-pixel advance for characters outside the HU font, the cast name centred
   on y = 180, the cast sprite's origin on (160, 170), `END` patches at
   (108, 68), and the bunny copied column by column ignoring patch offsets.

3. **Texts are data copied from `d_englsh.h`,** including the TNT and
   Plutonia sets, and a unit test pins their byte lengths.

4. **The phase flow follows `G_DoCompleted` / `G_WorldDone`.** Doom 1's ExM8
   skips the tally (`ga_victory`). Doom II shows the tally, then the text, and
   a button after 50 tics loads the next map. The Doom 1 art screen and the
   cast call never end by themselves; the player leaves through the menu,
   which pauses the finale while it is open.

5. **The cast reads its own table.** `CAST_ORDER` carries each member's
   states and sounds as `info.c` has them, and a test checks the monster rows
   against `MOBJINFO`. The hero's row needs the vanilla player chain, so that
   chain is now in `STATES`, pinned by the `info.c` fixture, and wired into
   play: the player's `MOBJINFO` states are vanilla, and the player mobj's
   state countdown runs each tic as in `P_MobjThinker` (with `P_MovePlayer`'s
   switch to the run cycle). Dying now plays the death frames and
   `A_PlayerScream`'s cry, which doom-rs never played before.

## Consequences

- DEMO1-3 per-tic logs stay byte-identical: no finale code touches
  `P_Random`, and the player's pointers (`A_Pain`, `A_PlayerScream`,
  `A_Fall`, `A_XScream`) draw none. DEMO3 ends with the player's death.
- The app still plays the player's pain sound on any health drop rather than
  from `A_Pain`, so the player's `A_Pain` stays silent to avoid a double
  sound.
- Quirks are kept on purpose: holding fire or use during the cast restarts it
  every tic, and the Doom 1 text cannot be skipped.
- Map progression was corrected on the way, because the finale depends on it:
  any Doom 1 secret exit leads to ExM9, ExM9 returns to E1M4, E2M6, E3M7 or
  E4M3, and episode 4 progresses instead of ending after every map.
- The menu's "new game" still restarts the current map rather than the chosen
  episode; that is a separate gap.
