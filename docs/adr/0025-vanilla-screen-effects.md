# ADR 0025: Vanilla palette flashes, screen melt, intermission and gamma

**Date:** 2026-12-29
**Status:** Accepted

## Context

What happens around the 3D view was mostly invented:

- Damage flashed by health lost and faded on a timer of its own. Pickups, the
  radiation suit and berserk did not tint the screen, and demos showed no
  tint at all. The app also played `DSPLPAIN` on any health loss, on top of
  the one `A_Pain` plays.
- `ScreenWipe` existed and nothing used it.
- The intermission counted at its own speed, moved on by itself after ten
  seconds, drew no map animations and spent none of vanilla's `M_Random`
  bytes, so the status bar face was wrong from the second level on.
- A level exit took effect at the end of its tic, one tic before vanilla.
  Keys and powers survived it, and `P_Random` restarted with each level.
- Demo playback stopped at the first exit and played no sounds.
- The use key did nothing after death.
- F11 did nothing.

## Decision

```mermaid
flowchart TD
    K[Keys] --> M[menu_responder]
    M --> C[TicCmd]
    D[Demo] --> C
    C --> G["DoomGame::game_tic (G_Ticker)"]
    G -->|reborn, next map| L[load level]
    G --> P[GamePhaseController::tick]
    P -->|exit| I[Intermission]
    P -->|ExM8, story maps| F[Finale]
    P -->|in a level| T[level_tic]
    L & I & F & T --> R[render]
    R -->|other screen than last time| W[ScreenWipe]
    W -->|holds the game until done| R
    R --> S[ScreenPalette + gamma bank]
```

1. **One `G_Ticker`.** Live play and demos share `DoomGame::game_tic`
   (`doom-app/src/game_tic.rs`). It first does what the last tic asked for, a
   level exit, the next map or a restart after death, then runs a tic of
   whatever is up. A new screen has therefore always run one tic before it is
   drawn. The menu pauses a level but neither the tally nor the finale.
2. **The palette is worked out from the player on each frame**
   (`doom_game::screen_palette`, `ST_doPaletteStuff`): `damagecount` or a
   fading berserk, then `bonuscount`, then the suit.
3. **Gamma is five palette banks.** `PaletteLut::for_display` holds the 14
   palettes for each `gammatable` row, so F11 only changes the index the
   presenters look up. Colors keep vanilla's 6 bits per channel. F11 sets the
   normal palette, as `M_Responder` does, so a running tint stays off until
   its next step. The level is kept in `usegamma`.
4. **The intermission is a port of `wi_stuff.c`'s single-player half**
   (`doom_game::intermission::Intermission`), down to its use of `M_Random`.
   It waits for a key as vanilla does; Enter counts as the use key because it
   always has here.
5. **The melt holds the game.** `ScreenChanges` (`doom-app/src/screens.rs`)
   starts one whenever another screen, another level or another finale stage
   is drawn. Until it is over, a tic of the host only moves the melt. Keys
   pressed meanwhile reach the first tic after it, a recording gains no tics,
   and a demo spends none.
6. **Melts are off for `--timedemo`, netgames, `--turn-based` and the tile
   renderer.** Those skip the 320 random bytes instead. A netgame's tics
   cannot wait, and the others would only stall.
7. **HUD messages use the HU font in the top left corner, one at a time**,
   as `HU_Drawer` does. They now appear in demos, where the old centered bar
   would have covered the top of the view.

Playing past the first exit exposed two older faults, fixed here: a punch
reached walls and monsters up to a blockmap cell away, because hitscans kept
intercepts beyond the end of the trace; and a weapon now rises where the last
level's bob left it.

`proofs.rs` proves that a damage or pickup tint stays inside its own palettes,
that every melt column starts 0 to 15 tics late, never leaves the screen and
always arrives.

## Verification

`tools/oracle/intermission_map.py` builds a short test level and four demos;
`tools/oracle/screens_diff.sh` compares every screen with Chocolate Doom,
and the palette on it.

| Demo | Levels: view, bar | Tally, map, finale | Melt frames | Palettes |
|------|-------------------|--------------------|-------------|----------|
| tally | 854, 854 of 854 | 1,120 of 1,120 | 73 of 73 | 1,974 of 1,974 |
| secret | 777, 778 of 778 | 393 of 393 | 149 of 149 | 1,171 of 1,171 |
| death | 801, 801 of 801 | 78 of 78 | 78 of 78 | 879 of 879 |
| finale | 254, 254 of 254 | 2,469 of 2,469 | 80 of 80 | 2,723 of 2,723 |

The one view that differs does so by a single pixel. The first melt of each
demo is left out, because a Chocolate timedemo draws its first frame a tic
later than doom-app. DEMO1-3 are unchanged: frames as in ADR 0019 and 0022,
and byte-identical per-tic logs.

## Not emulated

- The netgame and deathmatch tallies, and Chex Quest's par times and five-map
  episode.
- `P_LookForPlayers`' `lastlook`: a monster that could see the player from
  its first look may notice up to ten tics early. Found with the test map;
  DEMO1-3 never show it.
- The three frames after a level appears in which vanilla draws the view
  border over the HUD message.
