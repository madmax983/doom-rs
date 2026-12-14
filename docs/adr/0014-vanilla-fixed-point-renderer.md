# ADR 0014: A Fixed-Point Port of the Vanilla Renderer

**Date:** 2026-12-14
**Status:** Accepted

## Context

The 3D view was drawn by a floating-point renderer of our own (`render.rs`,
`seg.rs`, `visplane.rs`, `clip.rs`, `sprite_clip.rs` and friends). It looked
like Doom but no frame matched Chocolate Doom: wall edges, texture columns,
light bands, flat spans and sprite edges all came out a pixel or a row away,
and sprites, the weapon and the sky had their own approximations. Nothing
could be checked against vanilla beyond "looks right".

Mark asked for fixed point: vanilla's 16.16 `fixed_t`, its lookup tables and
its integer stepping, so a frame can be compared with Chocolate pixel by
pixel.

## Decision

```mermaid
flowchart LR
    T[doom_types::trig<br/>finesine, finetangent, tantoangle] --> S
    S[view::setup<br/>R_ExecuteSetViewSize, R_InitLightTables] --> R
    R[ViewRenderer::render] --> B[view::bsp<br/>R_RenderBSPNode, solidsegs, R_CheckBBox]
    B --> G[view::segs<br/>R_StoreWallRange, R_RenderSegLoop]
    B --> Th[view::things<br/>R_ProjectSprite]
    G --> P[view::planes<br/>R_FindPlane, R_DrawPlanes, R_MapPlane]
    P --> M[view::things<br/>R_DrawMasked, psprites]
    G & P & M --> D[view::draw<br/>R_DrawColumn, R_DrawSpan, fuzz]
    C[texture_columns<br/>R_GenerateLookup, R_GenerateComposite] --> G & M
```

1. **`doom_renderer::view` is a line-by-line port of `r_main.c`, `r_bsp.c`,
   `r_segs.c`, `r_plane.c`, `r_things.c`, `r_sky.c` and `r_draw.c`.** All math
   is `i32` 16.16 and `u32` binary angles with vanilla's wrapping, shifts and
   truncations. The tables (`finesine`, new `finetangent`, `tantoangle` moved
   from `doom-game`) live in `doom_types::trig`, so the game and the renderer
   share one copy. The public surface is `ViewRenderer::render(fb, &Scene,
   &ViewWindow) -> ViewOutput` plus `point_in_subsector`; frame state that
   vanilla keeps in globals (clip arrays, visplanes, drawsegs, openings,
   vissprites, the span cache, the fuzz position) lives in `ViewRenderer` and
   is reused between frames.
2. **Texture columns are built as vanilla builds them.** `texture_columns`
   follows `R_GenerateLookup`: a column covered by one patch is read straight
   from the patch lump (so tutti-frutti and `&127` wrap reads come out as in
   vanilla), and a column covered by several patches is composited, including
   the `R_DrawColumnInCache` quirk where a patch above the texture top keeps
   copying from its first pixel (it shows on `TEKWALL1`).
3. **Masked columns and sprites read posts out of the lump.** A post's 128
   readable bytes run on into the bytes that follow it in the lump, as
   vanilla's `dc_source` does, which is what draws the stray pixels at some
   sprite edges. `SpriteCache` keeps the raw lumps for this.
4. **The weapon is a vissprite.** Psprites use vanilla's 16.16 `sx`/`sy`
   (`PlayerState` now stores them that way) and go through `R_DrawPSprite`,
   including the shadow (fuzz) weapon and the full-bright flag.
5. **The old renderer is removed**, together with its standalone column, span,
   fuzz, lighting, clip and weapon-animation modules and their tests. The
   view tests are new and run on synthetic WADs and levels
   (`view/tests.rs`); the Criterion bench now renders a textured room.

### Game-side fixes the comparison exposed

Frames can only match when the game state matches, so the oracle also found
timing bugs in `doom-game`. Each was checked against demo sync (DEMO1-3
`--verify-log` CSVs are byte-identical before and after):

- `P_MovePsprites` order: the weapon psprite ticks before the flash, so a
  flash started this tic is already one tic shorter.
- Item pickups run after the psprites and end-of-think counters (vanilla
  touches items in the player's `P_MobjThinker`, after `P_PlayerThink`), so a
  new weapon is switched to one tic later.
- A dead player keeps ticking psprites (`P_DeathThink` calls
  `P_MovePsprites`), `P_KillMobj` calls `P_DropWeapon`, and `A_Lower` parks a
  dead player's weapon at the bottom.
- `EV_DoPlat` raise-and-change copies the front sector's floor flat at
  activation.
- Lights: line 35 (W1 to 35) was missing; 12/80 are "brightest neighbor", 13,
  81 and 138 are 255, 35/79/139 are 35. `EV_LightTurnOn` carries `bright`
  across tagged sectors as vanilla does, and `EV_TurnTagLightsOff` includes
  the sector's own light in the minimum.

### How parity was measured

`tools/oracle/renderer-dump.patch` makes Chocolate dump every frame
(`CHOCO_SHOT_DIR`) and its vissprites, psprites, sector checksums and seg
parameters. `doom-app --capture-dir` dumps the same frames from doom-rs, and
`tools/oracle/render_diff.sh` compares the 3D view of every frame of a demo.

| Demo | Frames identical | Frames with matching game state that differ |
|------|------------------|---------------------------------------------|
| DEMO1 (E1M5) | 3,130 of 5,025 | 1 (3 pixels, a read past a sprite lump's end) |
| DEMO2 (E1M3) | 3,025 of 3,835 | 2 (reads past a lump's end) |
| DEMO3 (E1M7) | 1,648 of 2,133 | 0 |

DEMO3 was also checked at screen sizes 3, 7, 10 and 11 in high detail and 5,
9 and 11 in low detail, with the same result (one frame each at three sizes,
all lump-end reads). The other differing frames all have game-state
differences (see below).

## Known divergences (accepted)

- A post read past the end of its lump gets zeros; vanilla reads whatever
  memory follows the lump. This is undefined in vanilla and the only
  remaining renderer difference found.
- Masked textures made of several patches ("Medusa" in vanilla) are drawn
  without the effect.
- The visplane (`MAXVISPLANES`) and openings limits are not enforced, so a
  scene that would crash vanilla with "no more visplanes" renders.
  `MAXDRAWSEGS` (256) and `MAXVISSPRITES` (128) are kept, since they change
  what is drawn rather than crash.

## Follow-ups (game state, not renderer)

- `P_ZMovement` for non-player mobjs: blood, puffs, falling corpses and
  dropped items keep the wrong height. Done in ADR 0015.
- Some sector movers are one tic off vanilla (a door ceiling 2 units off in
  places).
- Donut and `lowerAndChange` texture changes happen at activation, not when
  the floor arrives.
- Line 17 (`A_StartLightStrobing`) does nothing.
- Vissprites at the same scale can sort differently because our sector thing
  lists are not built in vanilla's order.
- The status bar's ARMS numbers are not drawn gray for unowned weapons.

## Consequences

- Rendering is integer-only and deterministic, and stays `no_std` (ADR 0011).
- It is faster: the timedemo (`--warp E1M1 --timedemo DEMOn.lmp`, release,
  12 interleaved runs) went from about 2,800-3,500 fps to about 10,000 fps
  on all three demos.
- A renderer change can now be checked against Chocolate frame by frame with
  `render_diff.sh`; the view tests pin the behaviour those checks established.
