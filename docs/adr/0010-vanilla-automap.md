# ADR 0010: The Vanilla Automap and Mapped Lines

**Date:** 2026-12-10
**Status:** Accepted

## Context

The automap drew every linedef of the level from the start, in floating
point, with its own colour rules. The `iddt` level was stored but never
read, and there were no map marks, grid or follow keys, no zoom or pan
bindings and no level title. The "seen lines" vector in `GameState` was
meant to be filled by a subsector walk that nothing ever called, so it could
not stand in for vanilla's `ML_MAPPED` either.

In vanilla, `R_StoreWallRange` sets `ML_MAPPED` on every linedef whose wall
reaches the screen, `AM_drawWalls` draws only mapped lines (or all of them
under `iddt`, or the rest in gray with the computer map), and the flag lives
in `line_t.flags`, so savegames keep it.

## Decision

```mermaid
flowchart LR
    R[render_level_in_view] -- RenderOut.mapped_lines --> A[DoomGame::render]
    A -- GameState::map_lines --> G[GameState.mapped_lines]
    G -- savegame v8 --> S[(save file)]
    G --> D[AutomapState::draw = AM_Drawer]
    K[Tab, arrows, - = 0 f g m c] --> Rs[AutomapState::responder = AM_Responder]
    T[tick] --> Tk[AutomapState::ticker = AM_Ticker]
    D --> F[(top 168 rows)]
    F --> M[draw_automap: AMMNUM marks]
    M --> H[draw_automap_title: HU w_title]
```

1. **`doom_game::automap` is a port of `am_map.c`.** `AutomapState` holds
   `am_map.c`'s statics in fixed point (`m_x`/`m_y`/`m_w`/`m_h`,
   `scale_mtof`/`scale_ftom`, `followplayer`, `grid`, `cheating`,
   `markpoints[]`, `bigstate`), and `start`/`stop`/`ticker`/`responder`/
   `draw` are `AM_Start`/`AM_Stop`/`AM_Ticker`/`AM_Responder`/`AM_Drawer`.
   The drawing uses vanilla's `FixedMul`/`FixedDiv`, `AM_clipMline` and
   `AM_drawFline`, so it matches pixel for pixel. C `int` arithmetic that can
   overflow on odd maps wraps instead of panicking.
2. **The renderer reports mapped lines; the game owns the flag.** The
   renderer is not vanilla's (see ADR 0008), but it has the same moment: the
   first wall column of a seg that survives clipping. `RenderOut` lists those
   linedefs, and the app hands them to `GameState::map_lines` after each 3D
   frame. Keeping the flag in `GameState` (not the shared `Level`) keeps it
   per game, resets it with each new level, and lets the savegame store it
   (`SAVE_VERSION` 8, one bit per line).
3. **Patches stay in the renderer.** `AM_Drawer` in doom-game writes palette
   indices into a plain `&mut [u8]`; doom-renderer adds the `AMMNUM0-9` mark
   patches and the level title, drawn as `HUlib_drawTextLine` does (no glyph
   gap, 4 pixels for a space, cut at the right edge). Titles come from
   `mapnames[]`/`mapnames_commercial[]` through `DEH_String`.
4. **No key-up in the terminal.** Vanilla zooms and pans every tic while a
   key is held and stops on key-up. The terminal front end sends no key-ups,
   so each press or auto-repeat of `-`, `=` or an arrow counts as one held
   tic. Outside follow mode the arrows pan instead of moving the player, as
   `AM_Responder` eats them.

## Consequences

- The automap only shows what the player has seen, and `iddt`, the computer
  map, marks, grid, follow, zoom and pan behave as in vanilla.
- `G_DoCompleted`/`G_InitNew` close the automap: every level load in the app
  calls `AutomapState::stop`.
- Saves from version 7 no longer load.
- Netgames draw only the console player's arrow; `AM_drawPlayers`'s
  per-player colours are not ported.
- The old floating-point automap API (`draw_automap_ex`, `render_automap`,
  `RendererAutomapCanvas`, `draw_automap_full` and helpers) is gone.
