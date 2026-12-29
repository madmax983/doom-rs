# ADR 0026: Menu cursor memory, letter shortcuts and netgame refusals

**Date:** 2026-12-29
**Status:** Accepted

## Context

ADR 0023 left three gaps in the menu. Every page opened on its first row, so
the skill page offered "I'm too young to die" where vanilla offers Hurt me
plenty. Letters did nothing. And a game joined with `--connect` could start,
load or end a game on its own, which vanilla refuses.

## Decision

1. **Cursor memory (`lastOn`).** `GameMenu` keeps one row per page. Enter,
   Backspace and Escape store it, as in `M_Responder`; moving the cursor does
   not. Enter on an empty load slot stores nothing. F4 always starts on the
   first slider. The memory lasts until the program exits.
2. **Letter shortcuts (`alphaKey`).** Each `MenuItem` has its vanilla key.
   `GameMenu::shortcut` searches down from the row below the cursor and wraps,
   so M on the Options page alternates between Messages and Mouse Sensitivity.
   It only moves the cursor. `proofs.rs` proves it stays on the page.
3. **Q belongs to the menu while it is open.** Q is vanilla's key for Quit
   Game, but the terminal and window hosts exit on it at once.
   `DoomApp::captures_text` is now true whenever the menu or a message box is
   up. Q still exits at once when the menu is closed. `--turn-based` runs an
   open menu in real time, because letters, Enter and Escape are not turns and
   the menu would never see them.
4. **Netgame refusals.** `NetGameApp` sets `GameMenu::set_netgame`. New Game,
   Load Game, F3, F9, End Game and F7 then show `NEWGAME`, `LOADNET`,
   `QLOADNET` or `NETEND`. Saving is still allowed, as in vanilla.
5. **`--connect` skips the title screen.** `D_DoomMain` does the same for a
   netgame. It has to, because the menu there can no longer start a game.

## Consequences

- To quit with Q from the title screen, whose menu is already open, a player
  now presses Q, Enter, Y, as in vanilla (or Escape, Q).
- Demo playback ignores live input, so Q always exits it.

## Not done

- The open menu still pauses a `--connect` game. Vanilla pauses only single
  player (`P_Ticker`).
