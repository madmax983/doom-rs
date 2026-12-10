# ADR 0009: Write-Once Runtime Info Tables for `DeHackEd`

**Date:** 2026-12-09
**Status:** Accepted

## Context

`DeHackEd` patches edit vanilla's info tables (`states[]`, `mobjinfo[]`,
`weaponinfo[]`, the ammo tables and a handful of misc constants) by index, at
startup, before any level loads. doom-rs had a `--deh` flag and a parser, but
three things kept patches from ever taking effect:

1. The tables were not vanilla-numbered. M12a and M12b made `states[]` the 967
   vanilla states and `MobjKind` the 137 vanilla `mobjtype_t` numbers, so
   `Frame N` and `Thing N` now name the right entry.
2. The tables were `static` data. The app applied the patch to throwaway
   copies, and the playsim and renderer kept reading the originals.
3. The parser used non-vanilla keys and units (`Radius` and `Damage` instead
   of `Width` and `Missile damage`, `Width` shifted left by 16, no `Pointer`
   section, no fullbright mapping for `Sprite subnumber`).

## Decision

1. **One write-once table, read through accessors.** `doom_game::tables` holds
   an `InfoTables` (owned copies of `states[]` and `mobjinfo[]`) in a
   `OnceLock`. The app builds it from `InfoTables::vanilla()`, applies every
   `-deh` file in order, validates it and calls `tables::install` before the
   first spawn. Every reader in doom-game, doom-renderer and doom-app goes
   through `tables::states()` / `tables::mobjinfo()`, which fall back to the
   vanilla statics when nothing is installed.

   We chose a process-wide `OnceLock` over threading the tables through
   `GameState` because the readers include the renderer and sprite lookup,
   which never see a `GameState`. A patch is fixed for the life of the process
   in vanilla too. The cost is that a test that installs must run in its own
   process (`tests/dehacked_install.rs`), and unit tests always see vanilla.

2. **Validate before install.** `InfoTables::validate` checks the vanilla
   lengths and that every state, sprite and code-pointer reference is in
   range, so readers can keep indexing without new bounds checks.
   `DehPatch::apply` rejects out-of-range values with `DehError::BadValue`
   before they reach the table.

3. **Parse like Chocolate Doom, apply in file order.** The parser records every
   assignment as a `DehOp` in file order and `apply` replays them, so a later
   assignment wins as in vanilla. Keys are vanilla's, matched without regard
   to case. Values are read with C `atoi` semantics and stored in raw vanilla
   units. `Pointer K (Frame N)` copies the original pointer of state K from
   the vanilla table, as vanilla's `codeptrs[]` snapshot does. Unknown keys
   and sections are warnings, and bad headers are errors, as in Chocolate
   Doom. BEX `[CODEPTR]` and `[STRINGS]` are understood as well.

4. **Nothing is dropped silently.** Every vanilla section now applies. A
   `[STRINGS]` line with an unknown mnemonic (which Chocolate ignores) is
   counted in `ApplyReport::not_applied`, and the app prints one line for
   it. (Weapon, Ammo and Misc were reported there until M12d, Text and
   `[STRINGS]` until M12e, and Cheat until M12f added `InfoTables::cheats`.)

5. **Overflow is emulated, not rejected, where vanilla relies on it.** A
   weapon's `Ammo type` may be 0..8: vanilla indexes `player->ammo[]` without
   a bounds check, so 4..8 land in `maxammo[]`, and Chocolate Doom emulates
   that in `DecreaseAmmo`. `PlayerState::ammo_slot` and `decrease_ammo_slot`
   do the same. Counts saturate at 0 instead of going negative.

6. **Strings are one substitution map, as in Chocolate Doom.** `Text` and
   `[STRINGS]` fill `InfoTables::strings`, keyed by the original string, and
   `tables::deh_string` is Chocolate's `DEH_String`: an exact match returns
   the replacement, anything else comes back unchanged. `[STRINGS]` looks the
   mnemonic up (case-sensitively) in the BEX table generated from
   `deh_bexstr.c` (`doom_game::strings`) and replaces that original string.
   `Text` keeps doom.exe's limit (the original rounded up to its 4-byte
   slot, minus the NUL) unless an earlier `*allow-long-strings*` comment
   lifts it. Readers call `deh_string` where vanilla calls `DEH_String`:
   sprite names (`tables::sprite_name`, cut to four characters), sound and
   music lump names (`tables::deh_lump_name`, which renames the part after
   `DS`/`D_` the way `"ds%s"`/`"d_%s"` do), pickup and key messages, the
   finale text, flat and cast names, and the menu message boxes.

## Consequences

- A patch now changes the game. A no-op patch leaves DEMO1 byte-identical,
  and giving zombiemen 1000 HP makes DEMO1 diverge, which shows the patch
  reaches the playsim.
- `-deh` takes several files, and vanilla's single-dash form works.
- Missile stats (`projectile_info`) now come from the live `mobjinfo[]`
  instead of a separate hand-written table.
- M12d: the weapon, ammo and Misc tables are live, and the code that reads
  them (psprites, `P_CheckAmmo`, `P_TouchSpecialThing`, cheats, player
  start) was ported from vanilla in the same change.
- M12e: `Text` and `[STRINGS]` apply. `player->message` exists now, so
  pickups and locked doors show the vanilla messages on the HUD.
- M12f: `Cheat` applies; `doom_game::cheats` is the one vanilla cheat
  detector and reads the live sequences.
- M12g: monster, missile and weapon sounds read the live `mobjinfo` sound
  fields; `SoundRequest` carries vanilla `SfxId` numbers instead of thing
  kinds, so doom-app no longer keeps its own per-monster sound tables.
