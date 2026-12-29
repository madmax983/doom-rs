# ADR 0023: Quicksave, Read This!, menu sounds, and loads that restore the level

**Date:** 2026-12-22
**Status:** Accepted

## Context

The menu had no quicksave or quickload prompts, no Read This! screens and no
navigation sounds. F5 and F9 saved and loaded a file of their own without
asking.

Vanilla's prompts name the save ("quicksave over your game named 'X'?"), so
they need named slots. Ours were all called "slot N" and could not be named.

Loading was also broken, which a quickload would have hit at once:

- The level was never saved or reloaded. A save from another map put its
  actors into the current map, and a load on the same map left doors, floors
  and used switches as they were at the time of the load.
- Loading from the title screen left the title screen up.
- Actors were not linked into the blockmap, so nothing could touch them, and
  no monster could hear a shot.
- The player was found again by slot index. Any actor freed before the save
  shifted the indices, so the player could become another actor.
- Flickering lights stopped, Nightmare respawn points were lost, and the
  skill was always saved as Hurt Me Plenty.

## Decision

```mermaid
flowchart LR
    K[TicInput] --> R[DoomGame::menu_responder]
    R -->|typing a name| N[GameMenu::save_name_key]
    R -->|message box| M[GameMenu::message_key]
    R -->|menu open| V[move / adjust / select / back / toggle]
    R -->|menu closed, F1-F10| H[GameMenu::hotkey]
    N & M & V & H --> A[MenuResult: SaveGame, LoadGame, ...]
    N & M & V & H --> S[take_sounds: last one is played]
```

1. **One responder.** `DoomGame::menu_responder` follows `M_Responder`'s order
   on the title screen, in play, over the intermission and in the finale. A
   key the menu uses reaches nothing else. Escape closes the menu from any
   page; Backspace goes back one.
2. **The menu queues its own sounds** (`menu::sound`). Vanilla plays them all
   with a `NULL` origin and `S_StartSound` stops that origin's last sound, so
   the app plays only the last one queued in a tic. This is why End Game with
   no game running says "oof" from F7 but fires the pistol from the menu.
   Every queued sound still draws its pitch byte from `M_Random` (ADR 0022),
   heard or not, so the menu moves the status bar face as in vanilla.
3. **Named saves and `quickSaveSlot`** live in `menu::saves`. Like vanilla,
   backing out of the first quicksave leaves the pick pending, so the next
   ordinary save becomes the quicksave slot. `proofs.rs` proves the slot stays
   in range and never moves once picked.
4. **F1 to F10 are vanilla's.** F5 is now graphic detail and F6 quicksave. The
   terminal's renderer cycling moves from F2 to F12, because the help screen
   tells players that F2 saves.
5. **Q does not quit while a name is typed** (`DoomApp::captures_text`).
6. **Saves carry the level.** `WorldArchive` is a section after the game state
   holding what `P_ArchiveWorld` saves, plus the light thinkers, spawn points
   and cheats. `attach_level` restores it into a level fresh from the WAD and
   relinks every actor in thinker order (ADR 0020 saves the order). As in `P_UnArchiveThinkers`, targets
   are cleared and monsters look for one again.

## Consequences

- `SAVE_VERSION` stays 11: the section is optional and starts with `WRLD`.
  Version 11 saves without it load with the level in its starting state, since they never
  recorded it. The old F5 file, `doom_save.bin`, is no longer read.
- Any new field in `Sector`, `Linedef` or `Sidedef` that play changes must be
  added to `WorldArchive`.

## Not done

- The menu does not remember the cursor per page (`lastOn`), so the skill page
  starts on the first skill, not Hurt Me Plenty. Letter shortcuts
  (`alphaKey`) and the netgame messages are missing too. (F11 gamma came with
  ADR 0025.)
- TNT and Plutonia use Doom II's help page, where Backspace returns to the
  main menu; `exe_final` has no way back from it.
