# ADR 0008: View Window (`R_SetViewSize`) and Low Detail

**Date:** 2026-12-09
**Status:** Accepted

## Context

The renderer drew every frame at a fixed 320×200 with the horizon on row
100, and the status bar was painted over the bottom 32 rows. Vanilla instead
renders into a *view window* chosen by `screenblocks` (Options "Screen
Size", 3–11) and `detailLevel` (Options "Graphic Detail"):

- blocks 3–10: a window `blocks * 32` pixels wide and
  `(blocks * 168 / 10) & ~7` rows tall, centred above the status bar;
  blocks 10 is 320×168 with the horizon on row 84, not 100;
- blocks 11: full 320×200, no status bar;
- low detail: `detailshift = 1`, half the columns are rendered and each is
  drawn twice (`R_DrawColumnLow`, `R_DrawSpanLow`);
- a window narrower than the screen is framed by `R_FillBackScreen`: the
  `FLOOR7_2` (Doom 1) or `GRNROCK` (Doom II) flat and the `brdr_*` bevel.

The Options page (PR #1611) already stored both settings; nothing used them.

## Decision

1. **`doom_types::ViewWindow`** reproduces `R_ExecuteSetViewSize`'s integer
   math (`scaled_width`, `width`, `height`, `window_x`, `window_y`,
   `center_x/y`, `x_focal`, `y_focal`). It lives in `doom-types` so its
   invariants can be proven: `proofs.rs::lemma_view_window_fits`,
   `lemma_view_window_low_detail_halves`, `lemma_view_window_monotone` and
   `lemma_and_not7_is_round_down_8` (window fits the screen, never overlaps
   the status bar, rows a multiple of 8, low detail halves exactly, bigger
   blocks never shrink). A unit test checks the same invariants on all 512
   `(u8, detail)` inputs plus the hand-worked vanilla table.

2. **Two focal lengths.** Horizontal projection uses `x_focal = centerx`
   (rendered columns, so 80 in low detail at full width); vertical
   projection uses `y_focal = scaledviewwidth / 2`, as vanilla scales heights
   by `projection << detailshift`. Walls, flats, sky, sprites and the masked
   pass all take a `&ViewWindow`. Light diminishing is unchanged: it is
   driven by view-space depth, which vanilla also keeps view-size independent
   (`scalelight` is indexed by `scale * 320 / scaledviewwidth`).

3. **Render view-local, then blit.** `render_level_in_view` and
   `render_actors_in_view` draw into a scratch framebuffer at columns
   `0..width`, rows `0..height`; `blit_view` copies it into the window,
   doubling columns in low detail. This keeps every clip array, visplane
   and sky mask indexed by rendered column with no window offsets in the
   inner loops. The extra copy is at most 64 KB per frame.

4. **Vanilla psprites.** The weapon is drawn by `draw_psprite_in_view`
   with `R_DrawPSprite`'s math (`pspritescale`, `BASEYCENTER`, patch
   offsets, clipped to the window). With the status bar the weapon's bottom
   16 rows fall under the view edge, as in vanilla; at full screen it
   reaches row 199.

5. **The old entry points stay** (`render_level*`,
   `render_actors_with_masked_and_fixed_colormap_ex`,
   `draw_sky_coverage_columns`) and pass `ViewWindow::FULL`. A test pins the
   `FULL` path to be pixel-identical to the legacy one, so every existing
   renderer test still covers the shared code.

6. **App.** `DoomGame::render` builds the window from the menu settings
   each frame (vanilla's `setsizeneeded` is effectively "every frame"),
   fills the border, and draws the status bar only for blocks 3–10 or in the
   automap. `-` / `=` resize during play (`M_SizeDisplay`, `DSSTNMOV`).
   `--screenblocks` / `--detaillevel` apply to headless runs (capture,
   timedemo), which read no config.

## Consequences

- The default view (`screenblocks 9`) is now vanilla's bordered 288×144
  window, and every status-bar view has its horizon on row 84.
- Demo sync is unaffected (rendering is not part of the playsim): DEMO1-3
  per-tic verify logs are byte-identical.
- Performance, timedemo fps with `--warp E1M1`, median of 12 interleaved
  runs per demo against the parent commit:

  | View | DEMO1 | DEMO2 | DEMO3 |
  |------|-------|-------|-------|
  | parent (fixed 320×200) | 2440 | 3091 | 2311 |
  | blocks 11, high | +0.5% | +1.0% | +0.9% |
  | blocks 10, high | +8.8% | +7.8% | +12.7% |
  | blocks 11, low | +42% | +36% | +50% |

- **Benchmark note:** `--timedemo` without `--warp` plays the demo behind
  the title screen and never renders the 3D view, so earlier timedemo
  numbers (ADR 0005, 0007) measured patch drawing, not the renderer. Add
  `--warp E1M1` (the demo header still picks the map) to time the 3D view.
- Not done here: vanilla's psprite `sx`/`sy` still come from the existing
  renderer-side bob, and the renderer is still floating point rather than
  vanilla's fixed-point `R_ScaleFromGlobalAngle`, so pixels differ slightly
  from vanilla at every size, as they did before.
