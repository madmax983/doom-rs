//! Sector specials and linedef triggers.
//!
//! Port of Doom's `p_spec.c` (simplified). The movers live in
//! [`crate::doors`], [`crate::floors`], [`crate::plats`] and
//! [`crate::ceiling`].
//!
//! # Implemented
//! - `tick_sector_specials`: damage floors (specials 5, 7, 16) with periodic damage and `RadSuit`.
//! - `tick_sector_damage`: periodic damage (every 32 tics), `RadSuit` protection, God exit (special 11).
//! - `tick_lights`: advance light specials.
//! - `init_sector_lights`: create `SectorLightEffect` entries for sector specials 1-3, 8, 12-13, 17.
//! - `tick_sector_lights`: advance extended sector light effects.
//! - `spawn_level_specials`: initialise light thinkers on level load.
//! - `p_use_lines`: player USE activation, dispatches to
//!   [`crate::linedef_dispatch::dispatch_linedef`].
//! - `player_sector_index`: find which sector the player is standing in.

use doom_map::{Level, SIDEDEF_NONE};
use doom_types::Fixed16_16;

use crate::mobj::MobjHandle;
use crate::state::{
    ConveyorBelt, ExitRequest, GameState, LightEffectType, LightSpecial, LightThinkerKind,
    ScrollingWall, SectorLightEffect,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Distance ahead the player can activate a linedef.
pub const USE_RANGE: i32 = 64;

/// Period for fast blinking lights (tics).
const BLINK_FAST_PERIOD: i32 = 15;

/// Period for slow blinking lights (tics).
const BLINK_SLOW_PERIOD: i32 = 35;

// Vanilla light thinker constants (chocolate-doom `p_spec.h`).
/// Strobe bright phase length (`STROBEBRIGHT`).
const STROBE_BRIGHT: i32 = 5;
/// Strobe fast dark phase length (`FASTDARK`).
const STROBE_FASTDARK: i32 = 15;
/// Strobe slow dark phase length (`SLOWDARK`).
const STROBE_SLOWDARK: i32 = 35;
/// Glow light step per tic (`GLOWSPEED`).
const GLOW_SPEED: i16 = 8;

// Sector damage constants (legacy per tic)
const LEGACY_DAMAGE_HELLSLIME: i32 = 10;
const LEGACY_DAMAGE_NUKAGE: i32 = 5;
const LEGACY_DAMAGE_SUPER_HELLSLIME: i32 = 20;

// Sector damage constants (periodic every 32 tics)
const PERIODIC_DAMAGE_NUKAGE_BLINK: i32 = 5;
const PERIODIC_DAMAGE_HELLSLIME: i32 = 5;
const PERIODIC_DAMAGE_NUKAGE: i32 = 2;
const PERIODIC_DAMAGE_GOD_EXIT: i32 = 20;
const PERIODIC_DAMAGE_SUPER_HELLSLIME: i32 = 20;

// ---------------------------------------------------------------------------
// tick_sector_specials (legacy, kept for backward compatibility)
// ---------------------------------------------------------------------------

/// Apply sector special damage to the actor each tic (legacy version).
///
/// Simplified port of `P_PlayerInSpecialSector`.
///
/// Sector containment is approximated: the actor is considered to be "in" a
/// special sector if `actor.z.to_int() == sector.floor_height.to_int()`.
///
/// Damage sectors update both the player state and player mobj health so
/// monster AI sees the same liveness the HUD does.
pub fn tick_sector_specials(gs: &mut GameState, level: &Level, handle: MobjHandle) {
    // Read actor position.
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (az, _ax, _ay) = (mo.z.to_int(), mo.x.to_int(), mo.y.to_int());

    for sector in &level.sectors {
        if sector.special == 0 {
            continue;
        }

        // Only apply damage if actor is standing on this floor.
        if az != sector.floor_height.to_int() {
            continue;
        }

        let dmg: i32 = match crate::state::SectorDamageType::from_repr(sector.special) {
            Some(crate::state::SectorDamageType::Hellslime) => LEGACY_DAMAGE_HELLSLIME,
            Some(crate::state::SectorDamageType::Nukage) => LEGACY_DAMAGE_NUKAGE,
            Some(crate::state::SectorDamageType::SuperHellslime) => LEGACY_DAMAGE_SUPER_HELLSLIME,
            _ => continue,
        };

        apply_sector_damage(gs, handle, dmg);

        // Only apply one sector's damage per tic (first match wins).
        return;
    }
}

// ---------------------------------------------------------------------------
// tick_sector_damage (periodic, with RadSuit and God exit)
// ---------------------------------------------------------------------------

/// Period in tics between sector damage applications (Doom standard: 32 tics).
const SECTOR_DAMAGE_PERIOD: u32 = 32;

/// Apply periodic sector damage to the player based on sector specials.
///
/// Damage is only applied every `SECTOR_DAMAGE_PERIOD` tics (based on `level_time`).
/// `RadSuit` (`powers[PW_IRONFEET] > 0`) prevents damage for types 4, 5, 7, 16
/// but NOT type 11 (God exit).
///
/// Sector specials:
/// - **4**: -20% health randomly (nukage, blink) — ~5 damage per period
/// - **5**: -10% health (hellslime) — ~5 damage per period
/// - **7**: -5% health (nukage, no blink) — ~2 damage per period
/// - **11**: -20% health + end level when health <= 10 (God exit) — `RadSuit` does NOT protect
/// - **16**: -20% health (super hellslime) — ~20 damage per period
pub fn tick_sector_damage(gs: &mut GameState, level: &Level) {
    // Only apply damage every SECTOR_DAMAGE_PERIOD tics.
    if !gs.stats.level_time.is_multiple_of(SECTOR_DAMAGE_PERIOD) {
        return;
    }

    let handle = gs.player.handle;

    // Read actor position.
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let az = mo.z.to_int();

    // Check if player has RadSuit active.
    let has_radsuit = gs.player.powers[crate::player::powers::PW_IRONFEET] > 0;

    for sector in &level.sectors {
        if sector.special == 0 {
            continue;
        }

        // Only apply damage if actor is standing on this floor.
        if az != sector.floor_height.to_int() {
            continue;
        }

        let Some(damage_type) = crate::state::SectorDamageType::from_repr(sector.special) else {
            continue;
        };

        let (damage, ignores_radsuit) = match damage_type {
            crate::state::SectorDamageType::NukageBlink => (PERIODIC_DAMAGE_NUKAGE_BLINK, false),
            crate::state::SectorDamageType::Hellslime => (PERIODIC_DAMAGE_HELLSLIME, false),
            crate::state::SectorDamageType::Nukage => (PERIODIC_DAMAGE_NUKAGE, false),
            crate::state::SectorDamageType::GodExit => (PERIODIC_DAMAGE_GOD_EXIT, true),
            crate::state::SectorDamageType::SuperHellslime => {
                (PERIODIC_DAMAGE_SUPER_HELLSLIME, false)
            }
        };

        if ignores_radsuit || !has_radsuit {
            apply_sector_damage(gs, handle, damage);
        }

        // God exit specific behavior
        if damage_type == crate::state::SectorDamageType::GodExit {
            if let Some(mo) = gs.mobjslab.get(handle) {
                if mo.health <= 10 {
                    gs.exit_request = Some(ExitRequest::Normal);
                }
            }
        }

        // Only apply one sector's damage per period (first match wins).
        return;
    }
}

/// Apply damage to an actor from a sector special.
fn apply_sector_damage(gs: &mut GameState, handle: MobjHandle, damage: i32) {
    if handle == gs.player.handle {
        gs.damage_player(damage);
    } else if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.health -= damage;
        if mo.health < 0 {
            mo.health = 0;
        }
    }
}

// ---------------------------------------------------------------------------
// P_PlayerInSpecialSector (vanilla-faithful)
// ---------------------------------------------------------------------------

/// Port of vanilla `P_PlayerInSpecialSector` (`p_spec.c`), called once per tic.
///
/// Unlike the legacy [`tick_sector_damage`] / [`tick_sector_secrets`] helpers
/// (which scanned *every* sector whose floor height matched the player's `z`),
/// this uses the single sector the player's origin is actually in
/// (`player->mo->subsector->sector`) and applies the exact vanilla per-special
/// logic:
///
/// - Only acts when `player->mo->z == sector->floorheight` (fully on the floor).
/// - 5 (hellslime): 10 dmg every 32 tics unless ironfeet.
/// - 7 (nukage): 5 dmg every 32 tics unless ironfeet.
/// - 16 / 4 (super hellslime / strobe hurt): if `!ironfeet || P_Random() < 5`,
///   20 dmg every 32 tics.  The `P_Random()` is consumed each tic the ironfeet
///   player stands here (matching vanilla's short-circuit and RNG stream).
/// - 9 (secret): `secret_count++`, clears the special.
/// - 11 (exit super damage): 20 dmg every 32 tics, exit when health <= 10.
pub fn p_player_in_special_sector(gs: &mut GameState, level: &mut Level) {
    let handle = gs.player.handle;
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    // Vanilla resolves `sector = player->mo->subsector->sector`, where the
    // subsector was cached by `R_PointInSubsector` in full fixed-point at the
    // player's last move. Truncating the position to integer map units before
    // the BSP walk (`sector_index_at`) can put a position near a partition line
    // on the wrong side (e.g. `1136.0 - 1/65536` truncates to `1135`), crediting
    // a secret one tic early. Use the fixed-point lookup to match vanilla.
    let (rx, ry, rz) = (mo.x.raw(), mo.y.raw(), mo.z.raw());
    let sector_idx = level.sector_index_at_fixed(rx, ry).or_else(|| {
        // BSP-less fallback for the minimal levels used by unit tests.
        level
            .sectors
            .iter()
            .position(|s| rz == s.floor_height.raw())
    });
    let Some(sector_idx) = sector_idx else {
        return;
    };

    let special = level.sectors[sector_idx].special;
    if special == 0 {
        return;
    }

    // Falling, not all the way down yet? (`player->mo->z != sector->floorheight`,
    // compared in raw fixed-point exactly as vanilla does.)
    if rz != level.sectors[sector_idx].floor_height.raw() {
        return;
    }

    let leveltime = gs.stats.level_time;
    let on_period = leveltime.trailing_zeros() >= 5;
    let has_ironfeet = gs.player.powers[crate::player::powers::PW_IRONFEET] > 0;

    // Vanilla `P_PlayerInSpecialSector` deals damaging-floor damage through
    // `P_DamageMobj(player->mo, NULL, NULL, N)` — NOT a direct health deduction.
    // P_DamageMobj *unconditionally* draws one `P_Random` for the pain check
    // (`if (P_Random() < info->painchance) ...`; the player's painchance is 255),
    // so every damaging-floor tick advances the shared playsim RNG by one draw.
    // Deducting health directly (the old `damage_player` path) skipped that draw
    // and desynced the stream from the first nukage tick onward (DEMO2: the 5%
    // nukage tick at leveltime 1920 drew one fewer P_Random than vanilla).
    let hurt = |gs: &mut GameState, amount: i32| {
        crate::combat::damage_mobj_source(gs, handle, MobjHandle::NULL, MobjHandle::NULL, amount);
    };
    match special {
        5 => {
            // HELLSLIME DAMAGE
            if !has_ironfeet && on_period {
                hurt(gs, 10);
            }
        }
        7 => {
            // NUKAGE DAMAGE
            if !has_ironfeet && on_period {
                hurt(gs, 5);
            }
        }
        16 | 4 => {
            // SUPER HELLSLIME / STROBE HURT.  `P_Random()` is only drawn when
            // ironfeet is active (short-circuit), exactly as in vanilla.
            if (!has_ironfeet || gs.p_random() < 5) && on_period {
                hurt(gs, 20);
            }
        }
        9 => {
            // SECRET SECTOR
            gs.player.secret_count += 1;
            level.sectors[sector_idx].special = 0;
        }
        11 => {
            // EXIT SUPER DAMAGE (God mode is not modeled).
            if on_period {
                hurt(gs, 20);
            }
            if let Some(mo) = gs.mobjslab.get(handle)
                && mo.health <= 10
            {
                gs.exit_request = Some(ExitRequest::Normal);
            }
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// player_sector_index
// ---------------------------------------------------------------------------

/// Find which sector the player is standing in.
///
/// Simple linear scan checking if the player's Z coordinate matches a sector's
/// floor height. Returns the index of the first matching sector, or `None` if
/// no match is found.
///
/// This is a simplified approximation: a proper implementation would use the
/// BSP tree or blockmap for point-in-sector queries.
#[must_use]
pub fn player_sector_index(gs: &GameState, level: &Level) -> Option<usize> {
    let handle = gs.player.handle;
    let az = gs.mobjslab.get(handle)?.z.to_int();

    for (i, sector) in level.sectors.iter().enumerate() {
        if az == sector.floor_height.to_int() {
            return Some(i);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Secret sector tracking
// ---------------------------------------------------------------------------

/// Detect when the player enters a sector with special 9 (secret sector) and
/// increment `secret_count`.  Clears the sector special to prevent double-counting.
///
/// Call once per tic after player movement is resolved.
pub fn tick_sector_secrets(gs: &mut GameState, level: &mut Level) {
    if let Some(sector_idx) = player_sector_index(gs, level) {
        if level.sectors[sector_idx].special == 9 {
            gs.stats.secret_count += 1;
            level.sectors[sector_idx].special = 0;
        }
    }
}

// ---------------------------------------------------------------------------
// init_sector_lights / tick_sector_lights
// ---------------------------------------------------------------------------

/// Scan all sectors and spawn the vanilla light thinkers, mirroring the light
/// cases of chocolate-doom `P_SpawnSpecials` (`p_spec.c`).
///
/// Sectors are visited in index order and the exact `P_Random` draws are
/// consumed as vanilla does:
/// - special 1  → `P_SpawnLightFlash`  : `count = (P_Random() & 64) + 1` (1 draw)
/// - special 2/3/4 → `P_SpawnStrobeFlash(_, _, 0)` : `count = (P_Random() & 7) + 1` (1 draw)
/// - special 12/13 → `P_SpawnStrobeFlash(_, _, 1)` : `count = 1` (no draw)
/// - special 8  → `P_SpawnGlowingLight` (no draw)
/// - special 17 → `P_SpawnFireFlicker`  : `count = 4` (no draw)
///
/// Every spawner clears the sector's special, except for special 4, which
/// also hurts.
///
/// Call this once after loading a level, before the first tic.
pub fn init_sector_lights(gs: &mut GameState, level: &mut Level) {
    for i in 0..level.sectors.len() {
        let special = level.sectors[i].special;
        let light = level.sectors[i].light_level;
        match special {
            // FLICKERING LIGHTS — P_SpawnLightFlash.
            1 => {
                let min_light = find_min_surrounding_light(level, i, light);
                let count = (i32::from(gs.p_random()) & 64) + 1;
                gs.movers.sector_lights.push(SectorLightEffect {
                    sector_index: i,
                    kind: LightThinkerKind::LightFlash,
                    count,
                    max_light: light,
                    min_light,
                    max_time: 64,
                    min_time: 7,
                    dark_time: 0,
                    bright_time: 0,
                    glow_dir: 0,
                });
            }
            // STROBE FAST / SLOW / FAST-DEATHSLIME — non-sync.
            2 => spawn_strobe_flash(gs, level, i, STROBE_FASTDARK, false),
            3 => spawn_strobe_flash(gs, level, i, STROBE_SLOWDARK, false),
            4 => spawn_strobe_flash(gs, level, i, STROBE_FASTDARK, false),
            // GLOWING LIGHT — P_SpawnGlowingLight (no RNG).
            8 => {
                let min_light = find_min_surrounding_light(level, i, light);
                gs.movers.sector_lights.push(SectorLightEffect {
                    sector_index: i,
                    kind: LightThinkerKind::Glow,
                    count: 1,
                    max_light: light,
                    min_light,
                    max_time: 0,
                    min_time: 0,
                    dark_time: 0,
                    bright_time: 0,
                    glow_dir: -1,
                });
            }
            // SYNC STROBE SLOW / FAST — inSync (no RNG).
            12 => spawn_strobe_flash(gs, level, i, STROBE_SLOWDARK, true),
            13 => spawn_strobe_flash(gs, level, i, STROBE_FASTDARK, true),
            // FIRE FLICKER — P_SpawnFireFlicker (no RNG at spawn).
            17 => {
                let min_light = find_min_surrounding_light(level, i, light) + 16;
                gs.movers.sector_lights.push(SectorLightEffect {
                    sector_index: i,
                    kind: LightThinkerKind::FireFlicker,
                    count: 4,
                    max_light: light,
                    min_light,
                    max_time: 0,
                    min_time: 0,
                    dark_time: 0,
                    bright_time: 0,
                    glow_dir: 0,
                });
            }
            _ => continue,
        }
        // "nothing special about it during gameplay": only the strobing
        // slime keeps its number, for the damage.
        if special != 4 {
            level.sectors[i].special = 0;
        }
    }
}

/// Spawn a `T_StrobeFlash` thinker, mirroring vanilla `P_SpawnStrobeFlash`.
///
/// `dark_time` is `FASTDARK` (15) or `SLOWDARK` (35).  A non-`in_sync` strobe
/// draws one `P_Random` (`count = (P_Random() & 7) + 1`); an in-sync strobe
/// uses `count = 1` and draws nothing.
fn spawn_strobe_flash(gs: &mut GameState, level: &Level, i: usize, dark_time: i32, in_sync: bool) {
    let light = level.sectors[i].light_level;
    let mut min_light = find_min_surrounding_light(level, i, light);
    if min_light == light {
        min_light = 0;
    }
    let count = if in_sync {
        1
    } else {
        (i32::from(gs.p_random()) & 7) + 1
    };
    gs.movers.sector_lights.push(SectorLightEffect {
        sector_index: i,
        kind: LightThinkerKind::Strobe,
        count,
        max_light: light,
        min_light,
        max_time: 0,
        min_time: 0,
        dark_time,
        bright_time: STROBE_BRIGHT,
        glow_dir: 0,
    });
}

/// Vanilla `EV_StartLightStrobing` (`p_lights.c`, line 17): start a slow
/// strobe in every sector tagged `tag` that has no mover.
pub fn ev_start_light_strobing(gs: &mut GameState, level: &Level, tag: u16) {
    for i in 0..level.sectors.len() {
        if level.sectors[i].tag == tag && !gs.movers.sector_has_mover(i) {
            spawn_strobe_flash(gs, level, i, STROBE_SLOWDARK, false);
        }
    }
}

/// Port of vanilla `P_FindMinSurroundingLight` (`p_spec.c`): the minimum light
/// level among sectors sharing a two-sided linedef with sector `i`, starting
/// from `max`.
fn find_min_surrounding_light(level: &Level, i: usize, max: i16) -> i16 {
    let mut min = max;
    for ld in &level.linedefs {
        // Only two-sided lines connect adjacent sectors (vanilla getNextSector).
        if ld.left_sidedef == doom_map::SIDEDEF_NONE {
            continue;
        }
        let front = level
            .sidedefs
            .get(ld.right_sidedef as usize)
            .map(|sd| sd.sector as usize);
        let back = level
            .sidedefs
            .get(ld.left_sidedef as usize)
            .map(|sd| sd.sector as usize);
        let other = if front == Some(i) {
            back
        } else if back == Some(i) {
            front
        } else {
            continue;
        };
        if let Some(oi) = other
            && let Some(os) = level.sectors.get(oi)
            && os.light_level < min
        {
            min = os.light_level;
        }
    }
    min
}

/// Advance all vanilla sector light thinkers by one tic, mirroring
/// `T_LightFlash` / `T_StrobeFlash` / `T_FireFlicker` / `T_Glow` (`p_lights.c`),
/// consuming `P_Random` exactly where vanilla does.
///
/// Call this once per tic from `tick()`.
pub fn tick_sector_lights(gs: &mut GameState, level: &mut Level) {
    for effect in &mut gs.movers.sector_lights {
        if effect.sector_index >= level.sectors.len() {
            continue;
        }

        // Vanilla: `if (--count) return;`
        effect.count -= 1;
        if effect.count != 0 {
            continue;
        }

        let sector = &mut level.sectors[effect.sector_index];

        match effect.kind {
            LightThinkerKind::LightFlash => {
                // T_LightFlash.
                if sector.light_level == effect.max_light {
                    sector.light_level = effect.min_light;
                    effect.count = (i32::from(gs.rng.next_byte()) & effect.min_time) + 1;
                } else {
                    sector.light_level = effect.max_light;
                    effect.count = (i32::from(gs.rng.next_byte()) & effect.max_time) + 1;
                }
            }
            LightThinkerKind::Strobe => {
                // T_StrobeFlash — no RNG.
                if sector.light_level == effect.min_light {
                    sector.light_level = effect.max_light;
                    effect.count = effect.bright_time;
                } else {
                    sector.light_level = effect.min_light;
                    effect.count = effect.dark_time;
                }
            }
            LightThinkerKind::FireFlicker => {
                // T_FireFlicker.
                let amount = (i32::from(gs.rng.next_byte()) & 3) * 16;
                if i32::from(sector.light_level) - amount < i32::from(effect.min_light) {
                    sector.light_level = effect.min_light;
                } else {
                    sector.light_level = (i32::from(effect.max_light) - amount) as i16;
                }
                effect.count = 4;
            }
            LightThinkerKind::Glow => {
                // T_Glow — runs every tic, no RNG.
                if effect.glow_dir < 0 {
                    sector.light_level -= GLOW_SPEED;
                    if sector.light_level <= effect.min_light {
                        sector.light_level += GLOW_SPEED;
                        effect.glow_dir = 1;
                    }
                } else {
                    sector.light_level += GLOW_SPEED;
                    if sector.light_level >= effect.max_light {
                        sector.light_level -= GLOW_SPEED;
                        effect.glow_dir = -1;
                    }
                }
                effect.count = 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Sector sound origin
// ---------------------------------------------------------------------------

/// Compute a sector's sound origin: the center of the bounding box of all
/// vertices referenced by linedefs that face the sector (vanilla's
/// `sec->soundorg` equivalent).  Falls back to (0, 0) for a sector with no
/// facing lines.
///
/// Used as the emitter position for mover sounds. Called only when a mover
/// starts a sound (at most once every 8 tics for `stnmov`), never per tic.
pub(crate) fn sector_sound_origin(level: &Level, sector_idx: usize) -> (Fixed16_16, Fixed16_16) {
    let (mut min_x, mut min_y) = (i32::MAX, i32::MAX);
    let (mut max_x, mut max_y) = (i32::MIN, i32::MIN);
    let mut any = false;
    for line in &level.linedefs {
        for side_idx in [line.right_sidedef, line.left_sidedef] {
            if side_idx == u16::MAX {
                continue;
            }
            let Some(side) = level.sidedefs.get(usize::from(side_idx)) else {
                continue;
            };
            if usize::from(side.sector) != sector_idx {
                continue;
            }
            for v_idx in [line.from_vertex, line.to_vertex] {
                let Some(v) = level.vertexes.get(usize::from(v_idx)) else {
                    continue;
                };
                any = true;
                min_x = min_x.min(i32::from(v.x));
                min_y = min_y.min(i32::from(v.y));
                max_x = max_x.max(i32::from(v.x));
                max_y = max_y.max(i32::from(v.y));
            }
        }
    }
    if !any {
        return (Fixed16_16::ZERO, Fixed16_16::ZERO);
    }
    (
        Fixed16_16::from_int(i32::midpoint(min_x, max_x)),
        Fixed16_16::from_int(i32::midpoint(min_y, max_y)),
    )
}

// ---------------------------------------------------------------------------
// tick_lights
// ---------------------------------------------------------------------------

/// Advance all light specials by one tic.
pub fn tick_lights(gs: &mut GameState, level: &mut Level) {
    for light in &mut gs.movers.active_lights {
        light.timer -= 1;
        if light.timer <= 0 {
            light.is_bright = !light.is_bright;
            light.timer = light.period;
            if light.sector < level.sectors.len() {
                level.sectors[light.sector].light_level = if light.is_bright {
                    light.bright
                } else {
                    light.dark
                };
            }
        }
    }
}

// ---------------------------------------------------------------------------
// spawn_level_specials
// ---------------------------------------------------------------------------

/// Scan all sectors and spawn light specials based on `sector.special`.
///
/// Call this once after loading a level, before the first tic.
pub fn spawn_level_specials(gs: &mut GameState, level: &Level) {
    for (i, sector) in level.sectors.iter().enumerate() {
        let Some(effect_type) = LightEffectType::from_repr(sector.special) else {
            continue;
        };

        match effect_type {
            LightEffectType::BlinkRandom => {
                // Random off: slow blink, goes dark.
                gs.movers.active_lights.push(LightSpecial {
                    sector: i,
                    timer: BLINK_SLOW_PERIOD,
                    period: BLINK_SLOW_PERIOD,
                    bright: sector.light_level,
                    dark: 0,
                    is_bright: true,
                });
            }
            LightEffectType::Blink05s => {
                // Fast strobe.
                gs.movers.active_lights.push(LightSpecial {
                    sector: i,
                    timer: BLINK_FAST_PERIOD,
                    period: BLINK_FAST_PERIOD,
                    bright: sector.light_level,
                    dark: 0,
                    is_bright: true,
                });
            }
            LightEffectType::Blink1s => {
                // Slow strobe: dim but not fully dark.
                gs.movers.active_lights.push(LightSpecial {
                    sector: i,
                    timer: BLINK_SLOW_PERIOD,
                    period: BLINK_SLOW_PERIOD,
                    bright: sector.light_level,
                    dark: 35,
                    is_bright: true,
                });
            }
            _ => {} // Other specials handled by tick_sector_specials.
        }
    }
}

// ---------------------------------------------------------------------------
// p_use_lines
// ---------------------------------------------------------------------------

/// Vanilla `P_UseLines` and `PTR_UseTraverse`: use the first special line
/// within [`USE_RANGE`] in front of the player.
///
/// The trace is vanilla's fixed-point `P_PathTraverse`, so the reach is exact
/// to a fraction of a unit. A closed ordinary line before the special one
/// blocks the use with a grunt. The first special line ends the search even
/// when using it does nothing.
pub fn p_use_lines(gs: &mut GameState, level: &mut Level, handle: MobjHandle) {
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (x1, y1) = (mo.x.raw(), mo.y.raw());
    let x2 = x1.wrapping_add(USE_RANGE.wrapping_mul(mo.angle.cos().raw()));
    let y2 = y1.wrapping_add(USE_RANGE.wrapping_mul(mo.angle.sin().raw()));

    for ld_idx in crate::combat::path_traverse_lines(gs, level, x1, y1, x2, y2) {
        let (special, blocks_use, use_side) = {
            let linedef = &level.linedefs[ld_idx];
            let blocks_use = match crate::trace::line_opening(level, linedef) {
                None => true,
                Some((open_bottom, open_top)) => open_top <= open_bottom,
            };
            let v1 = &level.vertexes[usize::from(linedef.from_vertex)];
            let v2 = &level.vertexes[usize::from(linedef.to_vertex)];
            let (v1x, v1y) = (i32::from(v1.x) << 16, i32::from(v1.y) << 16);
            let side = crate::geom::p_point_on_line_side(
                x1,
                y1,
                v1x,
                v1y,
                (i32::from(v2.x) << 16) - v1x,
                (i32::from(v2.y) << 16) - v1y,
            );
            (linedef.special, blocks_use, u8::from(side != 0))
        };

        // USE key only activates switch-type (S1/SR) triggers.
        use crate::linedef_dispatch::{TriggerType, classify_trigger, dispatch_linedef};
        if let Some(trigger) = classify_trigger(special) {
            if matches!(trigger, TriggerType::SwitchOnce | TriggerType::SwitchRepeat) {
                let activated =
                    dispatch_linedef(gs, level, ld_idx, special, trigger, handle, use_side);
                // `EV_VerticalDoor` lines are not switches: no texture to
                // change and no click. `P_ChangeSwitchTexture` clicks only
                // when it finds a switch texture.
                if activated
                    && crate::doors::manual_door_kind(special).is_none()
                    && crate::switch::toggle_switch_texture(level, ld_idx)
                {
                    // Switch click at the linedef midpoint; exit switches
                    // (11/51/52/124) get the exit variant.
                    let line = &level.linedefs[ld_idx];
                    let (fx, fy) = (
                        i32::from(level.vertexes[usize::from(line.from_vertex)].x),
                        i32::from(level.vertexes[usize::from(line.from_vertex)].y),
                    );
                    let (tx, ty) = (
                        i32::from(level.vertexes[usize::from(line.to_vertex)].x),
                        i32::from(level.vertexes[usize::from(line.to_vertex)].y),
                    );
                    let is_exit = matches!(special, 11 | 51 | 52 | 124);
                    crate::sound_prop::queue_sound(
                        gs,
                        crate::state::SoundRequest::SwitchPressed(
                            is_exit,
                            Fixed16_16::from_int(i32::midpoint(fx, tx)),
                            Fixed16_16::from_int(i32::midpoint(fy, ty)),
                        ),
                    );
                }
                return;
            }
        }

        // `PTR_UseTraverse`: "can't use for more than one special line in a row".
        if special != 0 {
            return;
        }

        if blocks_use {
            crate::sound_prop::queue_sound(gs, crate::state::SoundRequest::PlayerUseFail);
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Scrolling walls
// ---------------------------------------------------------------------------

/// Scan all linedefs in the level for scrolling wall specials and register
/// them in `gs.movers.scrolling_walls`.
///
/// Supported line types:
/// - **48**: Scroll texture left (`speed_x` = 1, `speed_y` = 0). The most common
///   scrolling wall in vanilla Doom (used for animated conveyor belts, water
///   textures on walls, etc.).
/// - **85**: Scroll texture right (`speed_x` = -1, `speed_y` = 0). Boom extension
///   but widely used in modern WADs.
pub fn init_scrolling_walls(gs: &mut GameState, level: &Level) {
    for (i, ld) in level.linedefs.iter().enumerate() {
        let (sx, sy) = match ld.special {
            48 => (1i16, 0i16),  // scroll left
            85 => (-1i16, 0i16), // scroll right
            _ => continue,
        };
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: i,
            speed_x: sx,
            speed_y: sy,
            accumulated_x: 0,
            accumulated_y: 0,
        });
    }
}

/// Advance all scrolling wall accumulators by one tic.
///
/// Called once per tic from `GameState::tick`. The accumulated offsets are
/// read by the renderer (via `GameState::get_scroll_offset`) and added to
/// the sidedef's `x_offset` / `y_offset` when drawing.
pub fn tick_scrollers(gs: &mut GameState) {
    for sw in &mut gs.movers.scrolling_walls {
        sw.accumulated_x = sw.accumulated_x.wrapping_add(i32::from(sw.speed_x));
        sw.accumulated_y = sw.accumulated_y.wrapping_add(i32::from(sw.speed_y));
    }
}

// ---------------------------------------------------------------------------
// Conveyor belts
// ---------------------------------------------------------------------------

/// Scan all linedefs in the level for conveyor belt specials and register
/// them in `gs.movers.conveyors`.
///
/// Supported line types:
/// - **253**: Scroll floor + push things (conveyor belt).
/// - **254**: Scroll floor + push things + scroll wall.
/// - **255**: Scroll wall using linedef offsets (generalized scroller).
///
/// The push direction and magnitude are derived from the linedef's sidedef
/// texture offsets (`x_offset` and `y_offset` of the right sidedef).
/// The sector affected is the one on the front side of the linedef (the
/// sector referenced by the right sidedef).
pub fn init_conveyors(gs: &mut GameState, level: &Level) {
    for ld in &level.linedefs {
        match ld.special {
            253..=255 => {}
            _ => continue,
        }

        // The right sidedef must exist for the conveyor to function.
        let sd_idx = ld.right_sidedef;
        if sd_idx == SIDEDEF_NONE || (sd_idx as usize) >= level.sidedefs.len() {
            continue;
        }
        let sd = &level.sidedefs[sd_idx as usize];
        let sector_idx = sd.sector as usize;
        if sector_idx >= level.sectors.len() {
            continue;
        }

        // Derive push force from sidedef offsets: x_offset = horizontal push,
        // y_offset = vertical push. This matches the Boom convention.
        let push_x = i32::from(sd.x_offset);
        let push_y = i32::from(sd.y_offset);

        // Direction and speed are derived for informational purposes.
        // Direction: atan2(push_y, push_x) in degrees. For simplicity, store 0.
        // Speed: magnitude of push vector, simplified as max of abs values.
        let speed = (push_x.abs().max(push_y.abs())) as i16;

        gs.movers.conveyors.push(ConveyorBelt {
            sector_index: sector_idx,
            push_x,
            push_y,
            direction: 0,
            speed,
        });
    }
}

/// Apply conveyor belt push forces to all actors standing in conveyor sectors.
///
/// Called once per tic from `GameState::tick`. For each conveyor belt, any
/// actor whose `floor_z` (approximated as `z`) matches the sector floor is
/// pushed by the conveyor's force vector.
///
/// This is a simplified implementation — real Doom uses momentum-based push
/// rather than direct position adjustment.
///
/// **Performance:** Avoids 2 internal Vec allocations per game tic by iterating
/// over the components of the game state directly instead of performing `.collect::<Vec<_>>()`. NLL
/// provides the compiler proof necessary to drop mutability constraints correctly.
pub fn tick_conveyors(gs: &mut GameState, level: Option<&Level>) {
    if gs.movers.conveyors.is_empty() {
        return;
    }

    let Some(level) = level else { return };

    // Iterate all live actors and apply push if standing in a conveyor sector.
    // Use index iteration to avoid allocating a vector of handles while satisfying the borrow checker,
    // ensuring determinism by capturing the initial bounds.
    let initial_slot_count = gs.mobjslab.slot_count();
    let initial_generation = gs.mobjslab.next_generation();

    for i in 0..initial_slot_count {
        let Some(handle) = gs.mobjslab.handle_at(i) else {
            continue;
        };
        // Skip mobjs spawned during this iteration.
        if handle.generation >= initial_generation {
            continue;
        }

        let Some(mo) = gs.mobjslab.get(handle) else {
            continue;
        };
        let mz = mo.z.to_int();

        for conveyor in &gs.movers.conveyors {
            let sector_idx = conveyor.sector_index;
            if sector_idx >= level.sectors.len() {
                continue;
            }
            let floor_h = level.sectors[sector_idx].floor_height.to_int();

            // Simple containment check: actor z matches sector floor.
            if mz == floor_h {
                if let Some(mo) = gs.mobjslab.get_mut(handle) {
                    mo.x += Fixed16_16::from_raw(conveyor.push_x);
                    mo.y += Fixed16_16::from_raw(conveyor.push_y);
                }
                break; // Only apply one conveyor per actor per tic.
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::Mobj;
    use crate::state::GameState;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{ANG45, Bam, Fixed16_16};

    // -----------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------

    /// Build a minimal 1×1 blockmap identical to the one in `movement.rs` tests.
    fn make_minimal_blockmap() -> doom_map::Blockmap {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes()); // x_count
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes()); // y_count
        // offset table: block 0 is at word-offset 5 from start of lump.
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes()); // sentinel
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes()); // terminator
        doom_map::Blockmap::parse_lump(&bm_data).expect("value must exist in test")
    }

    /// Build a level with one sector that has the given special, no linedefs.
    fn make_damage_level(floor_height: i16, special: u16) -> doom_map::Level {
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floor_height)),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(floor_height + 128)),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special,
                tag: 0,
            }],
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    /// Build an actor with the given floor height as z coordinate.
    fn make_actor_at_z(gs: &mut GameState, floor_height: i32) -> MobjHandle {
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        // The real player mobj is MF_SHOOTABLE; damaging-floor damage now routes
        // through the vanilla `P_DamageMobj` path, which requires it.
        mo.flags = crate::mobj::flags::MF_SHOOTABLE | crate::mobj::flags::MF_SOLID;
        mo.z = Fixed16_16::from_int(floor_height);
        gs.mobjslab.alloc(mo)
    }

    /// Build a two-sided linedef + supporting geometry for door tests.
    ///
    /// Layout:
    /// - Sector 0: front sector (actor is here), floor=0 ceil=128.
    /// - Sector 1: back sector (the door cavity), floor=0 ceil=`door_ceil`.
    /// - Vertex 0: (0, -10) — linedef from-vertex.
    /// - Vertex 1: (0, 10)  — linedef to-vertex (vertical wall at x=0).
    /// - Sidedef 0: right side → sector 0.
    /// - Sidedef 1: left side  → sector 1 (the door).
    /// - Linedef 0: two-sided (`FLAG_TWO_SIDED=4`), special=`special`, right=0, left=1.
    fn make_door_level_with_special(door_ceil: i16, special: u16) -> doom_map::Level {
        // Reject for 2 sectors: ceil(4/8) = 1 byte.
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("value must exist in test");

        let sectors = vec![
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            },
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(door_ceil)),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            },
        ];

        let vertexes = vec![
            doom_map::Vertex { x: 0, y: -10 }, // v0
            doom_map::Vertex { x: 0, y: 10 },  // v1
        ];

        let sidedefs = vec![
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"\0\0\0\0\0\0\0\0",
                lower_texture: *b"\0\0\0\0\0\0\0\0",
                middle_texture: *b"\0\0\0\0\0\0\0\0",
                sector: 0,
            },
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"\0\0\0\0\0\0\0\0",
                lower_texture: *b"\0\0\0\0\0\0\0\0",
                middle_texture: *b"\0\0\0\0\0\0\0\0",
                sector: 1,
            },
        ];

        let linedefs = vec![doom_map::Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0x0004, // FLAG_TWO_SIDED
            special,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: 1,
        }];

        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors,
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    /// Convenience: door level with special=1 (the original helper).
    fn make_door_level(door_ceil: i16) -> doom_map::Level {
        make_door_level_with_special(door_ceil, 1)
    }

    // -----------------------------------------------------------------------
    // Tests: tick_sector_specials
    // -----------------------------------------------------------------------

    #[test]
    fn damage_floor_hurts_actor_standing_on_it() {
        let mut gs = GameState::new("TEST");
        let level = make_damage_level(0, 5); // special 5 = lava, floor=0
        let handle = make_actor_at_z(&mut gs, 0); // z matches floor_height

        tick_sector_specials(&mut gs, &level, handle);

        let health = gs
            .mobjslab
            .get(handle)
            .expect("value must exist in test")
            .health;
        assert_eq!(health, 90, "lava (special 5) must deal 10 damage per tic");
    }

    #[test]
    fn damage_floor_syncs_player_state_health() {
        let mut gs = GameState::new("TEST");
        let level = make_damage_level(0, 5); // special 5 = lava, floor=0
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);

        tick_sector_specials(&mut gs, &level, handle);

        assert_eq!(
            gs.player.health(),
            90,
            "player state must track sector damage"
        );
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .health,
            90,
            "player mobj health must stay aligned with player state"
        );
    }

    #[test]
    fn damage_floor_ignores_actor_above_it() {
        let mut gs = GameState::new("TEST");
        let level = make_damage_level(0, 5); // lava at floor=0
        let handle = make_actor_at_z(&mut gs, 10); // actor z=10, not on the floor

        tick_sector_specials(&mut gs, &level, handle);

        let health = gs
            .mobjslab
            .get(handle)
            .expect("value must exist in test")
            .health;
        assert_eq!(health, 100, "actor above lava floor must take no damage");
    }

    // -----------------------------------------------------------------------
    // Tests: p_use_lines
    // -----------------------------------------------------------------------

    #[test]
    fn p_use_lines_activates_nearest_linedef() {
        let mut gs = GameState::new("TEST");
        // Closed door: ceil == floor (0). make_door_level uses special 1 (SR door).
        let mut level = make_door_level(0);
        level.vertexes.swap(0, 1); // the player stands in front
        link_lines(&mut level);

        // Place actor at (-32, 0) facing East (Bam::ZERO → trig fallback, ray = east).
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        // Before: no active door movers.
        assert_eq!(gs.movers.active_doors.len(), 0);

        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, handle);

        // After: a door mover was queued toward the standard door top height.
        assert_eq!(
            gs.movers.active_doors.len(),
            1,
            "p_use_lines must enqueue a door mover"
        );
        assert_eq!(
            gs.movers.active_doors[0].top_height,
            doom_types::Fixed16_16::from_int(124),
            "door target must be four units below the lowest adjacent ceiling"
        );
    }

    use doom_types::sfx::SfxId;

    /// The sounds one press of use makes on `special` with `texture` on the
    /// front side.
    fn use_sounds(special: u16, texture: [u8; 8]) -> Vec<SfxId> {
        let mut gs = GameState::new("TEST");
        let mut level = make_door_level_with_special(0, special);
        level.sidedefs[0].middle_texture = texture;
        level.linedefs[0].tag = 7;
        // Turn the line so its front faces the player.
        (level.linedefs[0].from_vertex, level.linedefs[0].to_vertex) = (1, 0);
        level.sectors[1].tag = 7;
        link_lines(&mut level);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        p_use_lines(&mut gs, &mut level, handle);
        let flipped = level.sidedefs[0].middle_texture != texture;
        let sounds: Vec<SfxId> = gs
            .sound
            .sound_queue
            .iter()
            .map(crate::sound_prop::SoundRequest::sfx)
            .collect();
        assert_eq!(flipped, sounds.contains(&SfxId::SWTCHN));
        sounds
    }

    #[test]
    fn manual_doors_do_not_click() {
        assert_eq!(use_sounds(1, *b"SW1EXIT\0"), [SfxId::DOROPN]);
    }

    #[test]
    fn switches_click_only_with_a_switch_texture() {
        // SR 63: open, wait, close the tagged door.
        assert!(use_sounds(63, *b"SW1EXIT\0").contains(&SfxId::SWTCHN));
        assert!(!use_sounds(63, *b"STARTAN3").contains(&SfxId::SWTCHN));
    }

    #[test]
    fn p_use_lines_uses_fractional_angle_without_east_fallback() {
        static INIT_TRIG: std::sync::Once = std::sync::Once::new();
        INIT_TRIG.call_once(|| {
            doom_types::Bam::init_trig_tables();
        });

        let mut gs = GameState::new("TEST");
        let mut level = make_door_level(0);
        level.vertexes.swap(0, 1); // the player stands in front
        link_lines(&mut level);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::from_int(-32),
            ANG45,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, handle);

        assert_eq!(gs.movers.active_doors.len(), 1);
    }

    /// Put every line in the blockmap, where `P_PathTraverse` looks for them.
    fn link_lines(level: &mut doom_map::Level) {
        Bam::init_trig_tables();
        level.blockmap = crate::test_levels::blockmap_for(&level.vertexes, &level.linedefs, 0, 2);
    }

    /// A player in front of the door line of [`make_door_level_with_special`],
    /// facing it.
    fn at_the_door(special: u16) -> (GameState, doom_map::Level, crate::mobj::MobjHandle) {
        let mut gs = GameState::new("TEST");
        let mut level = make_door_level_with_special(0, special);
        level.vertexes.swap(0, 1);
        level.sidedefs[0].middle_texture = *b"SW1EXIT\0";
        link_lines(&mut level);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);
        gs.player.handle = handle;
        (gs, level, handle)
    }

    fn clicks(gs: &GameState) -> Vec<bool> {
        gs.sound
            .sound_queue
            .iter()
            .filter_map(|s| match s {
                crate::state::SoundRequest::SwitchPressed(exit, ..) => Some(*exit),
                _ => None,
            })
            .collect()
    }

    /// The USE key opens a DR door, and the next press shuts it. A manual door
    /// is not a switch: no click and no new texture.
    #[test]
    fn using_a_manual_door_twice_shuts_it_without_a_click() {
        let (mut gs, mut level, me) = at_the_door(1);
        level.sidedefs[0].upper_texture = *b"SW1BRN1\0";
        p_use_lines(&mut gs, &mut level, me);
        for _ in 0..70 {
            crate::thinkers::tick_movers(&mut gs, &mut level);
        }
        assert_eq!(level.sectors[1].ceil_height, Fixed16_16::from_int(124));
        p_use_lines(&mut gs, &mut level, me);
        for _ in 0..62 {
            crate::thinkers::tick_movers(&mut gs, &mut level);
        }
        assert_eq!(level.sectors[1].ceil_height, Fixed16_16::ZERO);
        assert_eq!(clicks(&gs), Vec::<bool>::new());
        assert_eq!(&level.sidedefs[0].upper_texture, b"SW1BRN1\0");
    }

    /// `P_UseLines` traces 64 units less a hair in fixed point: a door 63.5
    /// units away is in reach, one at 64 is not.
    #[test]
    fn the_use_reach_is_exact_to_a_fraction_of_a_unit() {
        for (x, reached) in [(-0x003f_8000, true), (-0x0040_0000, false)] {
            let (mut gs, mut level, me) = at_the_door(1);
            gs.mobjslab.get_mut(me).expect("player").x = Fixed16_16::from_raw(x);
            p_use_lines(&mut gs, &mut level, me);
            assert_eq!(!gs.movers.active_doors.is_empty(), reached, "x {x:#x}");
        }
    }

    /// `P_ChangeSwitchTexture` is silent on a line without a switch texture.
    #[test]
    fn a_switch_line_without_a_switch_texture_does_not_click() {
        let (mut gs, mut level, me) = at_the_door(11);
        level.sidedefs[0].middle_texture = *b"STARTAN3";
        p_use_lines(&mut gs, &mut level, me);
        assert!(gs.exit_request.is_some());
        assert_eq!(clicks(&gs), Vec::<bool>::new());
    }

    #[test]
    fn exit_switches_click_with_the_exit_sound() {
        for (special, exit) in [(11, Some(false)), (51, Some(true))] {
            let (mut gs, mut level, me) = at_the_door(special);
            p_use_lines(&mut gs, &mut level, me);
            assert_eq!(clicks(&gs), vec![true], "line {special}");
            let want = exit.map(|secret| {
                if secret {
                    crate::state::ExitRequest::Secret
                } else {
                    crate::state::ExitRequest::Normal
                }
            });
            assert_eq!(gs.exit_request, want, "line {special}");
        }
    }

    /// A switch whose sectors are all busy does nothing: no click, and an S1
    /// line can be used again.
    #[test]
    fn a_switch_on_a_busy_sector_does_not_click() {
        let (mut gs, mut level, me) = at_the_door(29); // S1 door
        level.linedefs[0].tag = 5;
        level.sectors[1].tag = 5;
        crate::floors::ev_do_floor(&mut gs, &level, 5, crate::state::FloorType::LowerFloor);
        p_use_lines(&mut gs, &mut level, me);
        assert_eq!(clicks(&gs), Vec::<bool>::new());
        assert_eq!(level.linedefs[0].special, 29);
        gs.movers.active_floors.clear();
        p_use_lines(&mut gs, &mut level, me);
        assert_eq!(clicks(&gs), vec![false]);
        assert_eq!(level.linedefs[0].special, 0);
    }

    /// `PTR_UseTraverse`: a special line ends the search even when using it
    /// does nothing.
    #[test]
    fn a_special_line_hides_the_one_behind_it() {
        let (mut gs, mut level, me) = at_the_door(1);
        let mut walk = level.linedefs[0].clone();
        walk.special = 2; // W1: nothing to use
        level.linedefs.insert(0, walk);
        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, me);
        assert_eq!(gs.movers.active_doors, Vec::new());
    }

    #[test]
    fn p_use_lines_back_side_does_not_activate_front_only_special() {
        let mut gs = GameState::new("TEST");
        let mut level = make_door_level_with_special(0, 31);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, handle);

        assert!(
            gs.movers.active_doors.is_empty(),
            "front-only use special should not activate from the linedef back side"
        );
    }

    #[test]
    fn p_use_lines_prefers_nearest_crossed_special_over_lump_order() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8; 2], 3).expect("value must exist in test");

        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![
                doom_map::Linedef {
                    from_vertex: 2,
                    to_vertex: 3,
                    flags: 0x0004,
                    special: 1,
                    tag: 0,
                    right_sidedef: 2,
                    left_sidedef: 3,
                },
                doom_map::Linedef {
                    from_vertex: 0,
                    to_vertex: 1,
                    flags: 0x0004,
                    special: 1,
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: 1,
                },
            ],
            sidedefs: vec![
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 1,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 2,
                },
            ],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: 10 },
                doom_map::Vertex { x: 0, y: -10 },
                doom_map::Vertex { x: 24, y: 10 },
                doom_map::Vertex { x: 24, y: -10 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(0),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(0),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, handle);

        assert_eq!(gs.movers.active_doors.len(), 1);
        assert_eq!(
            gs.movers.active_doors[0].sector_index, 1,
            "USE should activate the nearest crossed door, not whichever linedef appears first"
        );
    }

    #[test]
    fn p_use_lines_closed_nonspecial_wall_blocks_special_behind_it() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("value must exist in test");

        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![
                doom_map::Linedef {
                    from_vertex: 0,
                    to_vertex: 1,
                    flags: 0,
                    special: 0,
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: SIDEDEF_NONE,
                },
                doom_map::Linedef {
                    from_vertex: 2,
                    to_vertex: 3,
                    flags: 0x0004,
                    special: 1,
                    tag: 0,
                    right_sidedef: 1,
                    left_sidedef: 2,
                },
            ],
            sidedefs: vec![
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: [0; 8],
                    lower_texture: [0; 8],
                    middle_texture: [0; 8],
                    sector: 1,
                },
            ],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: -10 },
                doom_map::Vertex { x: 0, y: 10 },
                doom_map::Vertex { x: 24, y: -10 },
                doom_map::Vertex { x: 24, y: 10 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(0),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        link_lines(&mut level);
        p_use_lines(&mut gs, &mut level, handle);

        assert_eq!(
            gs.movers.active_doors.len(),
            0,
            "a closed ordinary wall in front of a special must block USE"
        );
        assert_eq!(
            gs.sound.sound_queue.len(),
            1,
            "blocked use should queue feedback for the player"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: spawn_level_specials / tick_lights
    // -----------------------------------------------------------------------

    #[test]
    fn spawn_level_specials_creates_light_thinker() {
        let mut gs = GameState::new("TEST");
        // One sector with special=1 (random off blinking light).
        let level = make_damage_level(0, 1);

        spawn_level_specials(&mut gs, &level);

        assert_eq!(
            gs.movers.active_lights.len(),
            1,
            "spawn_level_specials must create one light thinker for special=1"
        );
    }

    #[test]
    fn light_toggles_after_period() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");
        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 2, // fast strobe
                tag: 0,
            }],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        spawn_level_specials(&mut gs, &level);
        assert_eq!(gs.movers.active_lights.len(), 1);

        // Tick past the period — light should toggle.
        let initial_light = level.sectors[0].light_level;
        for _ in 0..BLINK_FAST_PERIOD {
            tick_lights(&mut gs, &mut level);
        }
        // After one full period, light should have toggled to dark.
        assert_ne!(
            level.sectors[0].light_level, initial_light,
            "light must toggle after one period"
        );
    }

    // -----------------------------------------------------------------------
    // Helpers for crusher / lift / floor tests
    // -----------------------------------------------------------------------

    /// Build a level with multiple sectors connected by two-sided linedefs.
    ///
    /// Layout: 3 sectors, 2 two-sided linedefs connecting them in a chain.
    /// - Sector 0: floor=`floors[0]`, ceil=`ceils[0]`, tag=`tags[0]`
    /// - Sector 1: floor=`floors[1]`, ceil=`ceils[1]`, tag=`tags[1]`
    /// - Sector 2: floor=`floors[2]`, ceil=`ceils[2]`, tag=`tags[2]`
    /// - Linedef 0 connects sector 0 and sector 1 (special=`ld_special`, tag=`ld_tag`)
    /// - Linedef 1 connects sector 1 and sector 2 (special=0, tag=0)
    fn make_multi_sector_level(
        floors: [i16; 3],
        ceils: [i16; 3],
        tags: [u16; 3],
        ld_special: u16,
        ld_tag: u16,
    ) -> doom_map::Level {
        let reject = doom_map::Reject::parse_lump(&[0u8; 2], 3).expect("value must exist in test");

        let sectors = vec![
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floors[0])),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(ceils[0])),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: tags[0],
            },
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floors[1])),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(ceils[1])),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: tags[1],
            },
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floors[2])),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(ceils[2])),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: tags[2],
            },
        ];

        let vertexes = vec![
            doom_map::Vertex { x: 0, y: 0 },
            doom_map::Vertex { x: 64, y: 0 },
            doom_map::Vertex { x: 128, y: 0 },
            doom_map::Vertex { x: 192, y: 0 },
        ];

        // Sidedef pairs for two linedefs.
        let sidedefs = vec![
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: [0; 8],
                lower_texture: [0; 8],
                middle_texture: [0; 8],
                sector: 0,
            },
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: [0; 8],
                lower_texture: [0; 8],
                middle_texture: [0; 8],
                sector: 1,
            },
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: [0; 8],
                lower_texture: [0; 8],
                middle_texture: [0; 8],
                sector: 1,
            },
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: [0; 8],
                lower_texture: [0; 8],
                middle_texture: [0; 8],
                sector: 2,
            },
        ];

        let linedefs = vec![
            doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0x0004, // FLAG_TWO_SIDED
                special: ld_special,
                tag: ld_tag,
                right_sidedef: 0,
                left_sidedef: 1,
            },
            doom_map::Linedef {
                from_vertex: 1,
                to_vertex: 2,
                flags: 0x0004,
                special: 0,
                tag: 0,
                right_sidedef: 2,
                left_sidedef: 3,
            },
        ];

        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors,
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    // -----------------------------------------------------------------------
    // Tests: exit line types (11, 51, 52, 124)
    // -----------------------------------------------------------------------

    #[test]
    fn exit_request_is_none_by_default() {
        let gs = GameState::new("TEST");
        assert_eq!(
            gs.exit_request, None,
            "exit_request must be None on creation"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: Sector Damage (periodic)
    // -----------------------------------------------------------------------

    #[test]
    fn sector_damage_special_5_hurts_player() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 5);

        // Set level_time to a multiple of 32 so damage triggers.
        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 95, "hellslime (special 5) must deal 5 damage");
    }

    #[test]
    fn sector_damage_special_5_syncs_player_state_health() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 5);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        assert_eq!(
            gs.player.health(),
            95,
            "player state must track periodic sector damage"
        );
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .health,
            95,
            "player mobj health must stay aligned with periodic sector damage"
        );
    }

    #[test]
    fn sector_damage_special_7_hurts_less() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 7);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 98, "nukage (special 7) must deal 2 damage");
    }

    #[test]
    fn sector_damage_special_16_hurts_heavily() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 16);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.health, 80,
            "super hellslime (special 16) must deal 20 damage"
        );
    }

    #[test]
    fn radsuit_prevents_nukage_damage() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        // Give player RadSuit.
        gs.player.powers[crate::player::powers::PW_IRONFEET] = 100;
        let level = make_damage_level(0, 7);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 100, "RadSuit must prevent nukage damage");
    }

    #[test]
    fn special_11_damages_and_triggers_exit() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        // Set player health low enough that after 20 damage it triggers exit.
        gs.set_player_health_capped(25, 100);
        let level = make_damage_level(0, 11);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 5, "God exit must deal 20 damage");
        assert_eq!(
            gs.exit_request,
            Some(crate::state::ExitRequest::Normal),
            "God exit must set ExitRequest::Normal when health <= 10"
        );
    }

    #[test]
    fn no_damage_when_sector_special_is_zero() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 0);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 100, "no damage when sector special is 0");
    }

    #[test]
    fn damage_tick_only_applies_every_32_tics() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 5);

        // level_time = 1 (not a multiple of 32) -- no damage.
        gs.stats.level_time = 1;
        tick_sector_damage(&mut gs, &level);
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .health,
            100
        );

        // level_time = 15 -- no damage.
        gs.stats.level_time = 15;
        tick_sector_damage(&mut gs, &level);
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .health,
            100
        );

        // level_time = 32 -- damage applied.
        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .health,
            95
        );
    }

    #[test]
    fn player_full_health_survives_several_nukage_ticks() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 7);

        // Apply damage 5 times (every 32 tics).
        for i in 1..=5 {
            gs.stats.level_time = i * 32;
            tick_sector_damage(&mut gs, &level);
        }

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.health, 90,
            "5 nukage ticks at 2 damage each = 10 total damage, 100-10=90"
        );
        assert!(mo.health > 0, "player must survive 5 nukage periods");
    }

    // -----------------------------------------------------------------------
    // Tests: Sector Light Effects
    // -----------------------------------------------------------------------

    #[test]
    fn init_sector_lights_creates_effects_for_specials_1_2_3() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8; 2], 3).expect("value must exist in test");
        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 200,
                    special: 1, // blink random
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 160,
                    special: 2, // blink 0.5s
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 128,
                    special: 3, // blink 1s
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        init_sector_lights(&mut gs, &mut level);

        assert_eq!(
            gs.movers.sector_lights.len(),
            3,
            "init_sector_lights must create thinkers for specials 1, 2, 3"
        );
        assert_eq!(
            gs.movers.sector_lights[0].kind,
            crate::state::LightThinkerKind::LightFlash,
            "special 1 spawns a T_LightFlash thinker"
        );
        assert_eq!(
            gs.movers.sector_lights[1].kind,
            crate::state::LightThinkerKind::Strobe,
            "special 2 spawns a T_StrobeFlash thinker"
        );
        assert_eq!(
            gs.movers.sector_lights[2].kind,
            crate::state::LightThinkerKind::Strobe,
            "special 3 spawns a T_StrobeFlash thinker"
        );
    }

    #[test]
    fn tick_sector_lights_changes_light_levels() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");
        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 200,
                special: 2, // blink 0.5s
                tag: 0,
            }],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        init_sector_lights(&mut gs, &mut level);
        assert_eq!(gs.movers.sector_lights.len(), 1);

        let initial_light = level.sectors[0].light_level;

        // Tick past the period to trigger a toggle.
        for _ in 0..BLINK_FAST_PERIOD {
            tick_sector_lights(&mut gs, &mut level);
        }

        assert_ne!(
            level.sectors[0].light_level, initial_light,
            "tick_sector_lights must change light level after period"
        );
    }

    #[test]
    fn light_effect_type_derives_partial_eq() {
        use crate::state::LightEffectType;
        assert_eq!(LightEffectType::BlinkRandom, LightEffectType::BlinkRandom);
        assert_ne!(LightEffectType::Blink05s, LightEffectType::Blink1s);
    }

    #[test]
    fn sector_light_effect_clone_works() {
        use crate::state::{LightThinkerKind, SectorLightEffect};
        let effect = SectorLightEffect {
            sector_index: 0,
            kind: LightThinkerKind::LightFlash,
            count: 10,
            max_light: 200,
            min_light: 100,
            max_time: 64,
            min_time: 7,
            dark_time: 0,
            bright_time: 0,
            glow_dir: 0,
        };
        let cloned = effect;
        assert_eq!(cloned.sector_index, 0);
        assert_eq!(cloned.kind, LightThinkerKind::LightFlash);
        assert_eq!(cloned.max_light, 200);
        assert_eq!(cloned.min_light, 100);
        assert_eq!(cloned.count, 10);
    }

    // -----------------------------------------------------------------------
    // Tests: player_sector_index
    // -----------------------------------------------------------------------

    #[test]
    fn player_sector_index_finds_matching_sector() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 32);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let reject = doom_map::Reject::parse_lump(&[0u8; 1], 2).expect("value must exist in test");
        let level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(32),
                    ceil_height: doom_types::Fixed16_16::from_int(160),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        let idx = player_sector_index(&gs, &level);
        assert_eq!(
            idx,
            Some(1),
            "player at z=32 should match sector 1 (floor=32)"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: GameState clone includes sector_lights
    // -----------------------------------------------------------------------

    #[test]
    fn game_state_clone_includes_sector_lights() {
        use crate::state::{LightThinkerKind, SectorLightEffect};
        let mut gs = GameState::new("TEST");
        gs.movers.sector_lights.push(SectorLightEffect {
            sector_index: 0,
            kind: LightThinkerKind::Strobe,
            count: 15,
            max_light: 200,
            min_light: 0,
            max_time: 0,
            min_time: 0,
            dark_time: 15,
            bright_time: 5,
            glow_dir: 0,
        });

        let gs2 = gs.clone();
        assert_eq!(
            gs2.movers.sector_lights.len(),
            1,
            "clone must include sector_lights"
        );
        assert_eq!(gs2.movers.sector_lights[0].max_light, 200);
    }

    // -----------------------------------------------------------------------
    // Tests: init_sector_lights for extended types (8, 12, 13, 17)
    // -----------------------------------------------------------------------

    #[test]
    fn init_sector_lights_creates_oscillate_and_fire_flicker() {
        let mut gs = GameState::new("TEST");
        let reject = doom_map::Reject::parse_lump(&[0u8; 1], 2).expect("value must exist in test");
        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 160,
                    special: 8, // oscillate
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 17, // fire flicker
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        init_sector_lights(&mut gs, &mut level);

        assert_eq!(gs.movers.sector_lights.len(), 2);
        assert_eq!(
            gs.movers.sector_lights[0].kind,
            crate::state::LightThinkerKind::Glow,
            "special 8 spawns a T_Glow thinker"
        );
        assert_eq!(
            gs.movers.sector_lights[1].kind,
            crate::state::LightThinkerKind::FireFlicker,
            "special 17 spawns a T_FireFlicker thinker"
        );
        assert!(level.sectors.iter().all(|s| s.special == 0));
    }

    // -----------------------------------------------------------------------
    // Tests: radsuit does NOT protect from special 11
    // -----------------------------------------------------------------------

    #[test]
    fn radsuit_does_not_protect_from_god_exit() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        gs.player.powers[crate::player::powers::PW_IRONFEET] = 100;
        let level = make_damage_level(0, 11);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.health, 80,
            "RadSuit must NOT protect from God exit (special 11)"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: sector damage special 4
    // -----------------------------------------------------------------------

    #[test]
    fn sector_damage_special_4_nukage_blink() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let level = make_damage_level(0, 4);

        gs.stats.level_time = 32;
        tick_sector_damage(&mut gs, &level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 95, "special 4 (nukage blink) must deal 5 damage");
    }

    // -----------------------------------------------------------------------
    // Tests: p_player_in_special_sector (vanilla harness path)
    // -----------------------------------------------------------------------

    #[test]
    fn special_sector_damages_when_on_floor_on_period() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let mut level = make_damage_level(0, 7); // nukage: 5 damage

        gs.stats.level_time = 32; // 32 & 0x1f == 0 -> damaging period
        p_player_in_special_sector(&mut gs, &mut level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.health, 95,
            "nukage (special 7) must deal 5 damage when the player rests on the floor"
        );
    }

    /// Regression: vanilla `P_PlayerInSpecialSector` deals damaging-floor damage
    /// via `P_DamageMobj(player->mo, NULL, NULL, N)`, which *unconditionally*
    /// draws one `P_Random` for the pain check (`P_Random() < info->painchance`).
    /// A damaging-floor tick must therefore advance the shared playsim RNG by
    /// exactly one draw — deducting health directly (the old path) drew zero and
    /// desynced the stream from the first nukage tick (DEMO2 leveltime 1920).
    #[test]
    fn damaging_floor_draws_one_painchance_random() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let mut level = make_damage_level(0, 7); // nukage: 5 damage

        gs.stats.level_time = 32; // 32 & 0x1f == 0 -> damaging period
        let before = gs.rng.index();
        p_player_in_special_sector(&mut gs, &mut level);
        assert_eq!(
            gs.rng.index(),
            before + 1,
            "a damaging-floor tick must draw exactly one painchance P_Random"
        );
        assert_eq!(
            gs.mobjslab.get(handle).expect("player mobj exists").health,
            95,
            "nukage still deals 5 damage after routing through P_DamageMobj"
        );
    }

    /// The painchance draw is gated on the *damaging period* and the player
    /// resting on the floor, exactly like the damage itself: no period, no draw.
    #[test]
    fn damaging_floor_no_random_off_period() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        let mut level = make_damage_level(0, 7);

        gs.stats.level_time = 33; // 33 & 0x1f != 0 -> not a damaging period
        let before = gs.rng.index();
        p_player_in_special_sector(&mut gs, &mut level);
        assert_eq!(
            gs.rng.index(),
            before,
            "no damaging period -> no damage and no painchance draw"
        );
    }

    /// Regression for the DEMO1 tic-32 spurious-damage bug: vanilla's
    /// `P_PlayerInSpecialSector` runs in `P_PlayerThink`, BEFORE the
    /// player mobj's z is integrated for the tic, so a player still descending a
    /// stair onto a nukage floor has `z != floorheight` and is NOT damaged that
    /// tic — even on a damaging period. `p_player_in_special_sector` reproduces
    /// this with its "falling, not all the way down yet" early return; combined
    /// with the tic ordering (`tick_player` checks before the player's own
    /// thinker integrates z), it prevents applying floor damage one tic early.
    #[test]
    fn special_sector_no_damage_while_still_descending() {
        let mut gs = GameState::new("TEST");
        let handle = make_actor_at_z(&mut gs, 0);
        gs.player = crate::player::PlayerState::pistol_start(handle);
        // Player is above the nukage floor (mid-descent): z(8) != floorheight(0).
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .z = Fixed16_16::from_int(8);
        let mut level = make_damage_level(0, 7);

        gs.stats.level_time = 32; // damaging period, but player not on floor yet
        p_player_in_special_sector(&mut gs, &mut level);

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.health, 100,
            "no floor damage while the player is still above the sector floor"
        );
    }

    // =======================================================================
    // Scrolling walls + conveyor belt tests
    // =======================================================================

    /// Build a level with linedefs having the given special types.
    /// Each linedef has a right sidedef pointing at sector 0.
    fn make_scrolling_level(specials: &[u16]) -> doom_map::Level {
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");

        let sectors = vec![doom_map::Sector {
            floor_height: doom_types::Fixed16_16::from_int(0),
            ceil_height: doom_types::Fixed16_16::from_int(128),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: 0,
        }];

        let vertexes = vec![
            doom_map::Vertex { x: 0, y: 0 },
            doom_map::Vertex { x: 64, y: 0 },
        ];

        let sidedefs = vec![doom_map::Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"\0\0\0\0\0\0\0\0",
            lower_texture: *b"\0\0\0\0\0\0\0\0",
            middle_texture: *b"\0\0\0\0\0\0\0\0",
            sector: 0,
        }];

        let linedefs: Vec<doom_map::Linedef> = specials
            .iter()
            .map(|&sp| doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0,
                special: sp,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: SIDEDEF_NONE,
            })
            .collect();

        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors,
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    /// Build a level with a conveyor linedef (type 253) with the given sidedef offsets.
    fn make_conveyor_level(line_type: u16, x_offset: i16, y_offset: i16) -> doom_map::Level {
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");

        let sectors = vec![doom_map::Sector {
            floor_height: doom_types::Fixed16_16::from_int(0),
            ceil_height: doom_types::Fixed16_16::from_int(128),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: 0,
        }];

        let vertexes = vec![
            doom_map::Vertex { x: 0, y: 0 },
            doom_map::Vertex { x: 64, y: 0 },
        ];

        let sidedefs = vec![doom_map::Sidedef {
            x_offset,
            y_offset,
            upper_texture: *b"\0\0\0\0\0\0\0\0",
            lower_texture: *b"\0\0\0\0\0\0\0\0",
            middle_texture: *b"\0\0\0\0\0\0\0\0",
            sector: 0,
        }];

        let linedefs = vec![doom_map::Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0,
            special: line_type,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: SIDEDEF_NONE,
        }];

        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors,
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    // -----------------------------------------------------------------------
    // Test 1: ScrollingWall creation with correct fields
    // -----------------------------------------------------------------------
    #[test]
    fn scrolling_wall_creation_correct_fields() {
        use crate::state::ScrollingWall;
        let sw = ScrollingWall {
            linedef_index: 7,
            speed_x: 1,
            speed_y: -2,
            accumulated_x: 0,
            accumulated_y: 0,
        };
        assert_eq!(sw.linedef_index, 7);
        assert_eq!(sw.speed_x, 1);
        assert_eq!(sw.speed_y, -2);
        assert_eq!(sw.accumulated_x, 0);
        assert_eq!(sw.accumulated_y, 0);
    }

    // -----------------------------------------------------------------------
    // Test 2: tick_scrollers advances accumulated_x
    // -----------------------------------------------------------------------
    #[test]
    fn tick_scrollers_advances_accumulated_x() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: 1,
            speed_y: 0,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_scrollers(&mut gs);

        assert_eq!(
            gs.movers.scrolling_walls[0].accumulated_x, 1,
            "accumulated_x must advance by speed_x each tic"
        );
    }

    // -----------------------------------------------------------------------
    // Test 3: tick_scrollers advances accumulated_y (vertical scroll)
    // -----------------------------------------------------------------------
    #[test]
    fn tick_scrollers_advances_accumulated_y() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: 0,
            speed_y: 3,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_scrollers(&mut gs);

        assert_eq!(
            gs.movers.scrolling_walls[0].accumulated_y, 3,
            "accumulated_y must advance by speed_y each tic"
        );
    }

    // -----------------------------------------------------------------------
    // Test 4: Scroll left (type 48) has positive speed_x
    // -----------------------------------------------------------------------
    #[test]
    fn scroll_left_type_48_positive_speed_x() {
        let mut gs = GameState::new("TEST");
        let level = make_scrolling_level(&[48]);
        init_scrolling_walls(&mut gs, &level);

        assert_eq!(gs.movers.scrolling_walls.len(), 1);
        assert_eq!(
            gs.movers.scrolling_walls[0].speed_x, 1,
            "line type 48 (scroll left) must have speed_x = 1"
        );
        assert_eq!(gs.movers.scrolling_walls[0].speed_y, 0);
    }

    // -----------------------------------------------------------------------
    // Test 5: Scroll right (type 85) has negative speed_x
    // -----------------------------------------------------------------------
    #[test]
    fn scroll_right_type_85_negative_speed_x() {
        let mut gs = GameState::new("TEST");
        let level = make_scrolling_level(&[85]);
        init_scrolling_walls(&mut gs, &level);

        assert_eq!(gs.movers.scrolling_walls.len(), 1);
        assert_eq!(
            gs.movers.scrolling_walls[0].speed_x, -1,
            "line type 85 (scroll right) must have speed_x = -1"
        );
        assert_eq!(gs.movers.scrolling_walls[0].speed_y, 0);
    }

    // -----------------------------------------------------------------------
    // Test 6: get_scroll_offset returns correct values after ticking
    // -----------------------------------------------------------------------
    #[test]
    fn get_scroll_offset_correct_after_ticking() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 5,
            speed_x: 2,
            speed_y: -1,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_scrollers(&mut gs);
        tick_scrollers(&mut gs);
        tick_scrollers(&mut gs);

        let (ox, oy) = gs.get_scroll_offset(5);
        assert_eq!(ox, 6, "3 tics * speed_x=2 = 6");
        assert_eq!(oy, -3, "3 tics * speed_y=-1 = -3");
    }

    // -----------------------------------------------------------------------
    // Test 7: get_scroll_offset returns (0,0) for non-scrolling linedef
    // -----------------------------------------------------------------------
    #[test]
    fn get_scroll_offset_zero_for_non_scrolling() {
        let gs = GameState::new("TEST");
        let (ox, oy) = gs.get_scroll_offset(99);
        assert_eq!(ox, 0, "non-scrolling linedef must return x=0");
        assert_eq!(oy, 0, "non-scrolling linedef must return y=0");
    }

    // -----------------------------------------------------------------------
    // Test 8: Multiple scrolling walls tick independently
    // -----------------------------------------------------------------------
    #[test]
    fn multiple_scrolling_walls_tick_independently() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: 1,
            speed_y: 0,
            accumulated_x: 0,
            accumulated_y: 0,
        });
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 1,
            speed_x: -3,
            speed_y: 2,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_scrollers(&mut gs);
        tick_scrollers(&mut gs);

        assert_eq!(
            gs.movers.scrolling_walls[0].accumulated_x, 2,
            "wall 0: 2 tics * speed_x=1"
        );
        assert_eq!(gs.movers.scrolling_walls[0].accumulated_y, 0);
        assert_eq!(
            gs.movers.scrolling_walls[1].accumulated_x, -6,
            "wall 1: 2 tics * speed_x=-3"
        );
        assert_eq!(
            gs.movers.scrolling_walls[1].accumulated_y, 4,
            "wall 1: 2 tics * speed_y=2"
        );
    }

    // -----------------------------------------------------------------------
    // Test 9: Accumulated offset grows linearly over multiple tics
    // -----------------------------------------------------------------------
    #[test]
    fn accumulated_offset_grows_linearly() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: 5,
            speed_y: 0,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        for expected_tic in 1..=100 {
            tick_scrollers(&mut gs);
            assert_eq!(
                gs.movers.scrolling_walls[0].accumulated_x,
                expected_tic * 5,
                "offset must grow linearly: {expected_tic} tics * 5"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Test 10: ConveyorBelt creation with correct fields
    // -----------------------------------------------------------------------
    #[test]
    fn conveyor_belt_creation_correct_fields() {
        use crate::state::ConveyorBelt;
        let cb = ConveyorBelt {
            sector_index: 3,
            push_x: 100,
            push_y: -50,
            direction: 45,
            speed: 100,
        };
        assert_eq!(cb.sector_index, 3);
        assert_eq!(cb.push_x, 100);
        assert_eq!(cb.push_y, -50);
        assert_eq!(cb.direction, 45);
        assert_eq!(cb.speed, 100);
    }

    // -----------------------------------------------------------------------
    // Test 11: init_scrolling_walls finds all type-48 linedefs
    // -----------------------------------------------------------------------
    #[test]
    fn init_scrolling_walls_finds_all_type_48() {
        let mut gs = GameState::new("TEST");
        let level = make_scrolling_level(&[48, 0, 48, 48, 0]);
        init_scrolling_walls(&mut gs, &level);

        assert_eq!(
            gs.movers.scrolling_walls.len(),
            3,
            "must find exactly 3 type-48 linedefs out of 5"
        );
        assert_eq!(gs.movers.scrolling_walls[0].linedef_index, 0);
        assert_eq!(gs.movers.scrolling_walls[1].linedef_index, 2);
        assert_eq!(gs.movers.scrolling_walls[2].linedef_index, 3);
    }

    // -----------------------------------------------------------------------
    // Test 12: init_scrolling_walls skips non-scrolling linedefs
    // -----------------------------------------------------------------------
    #[test]
    fn init_scrolling_walls_skips_non_scrolling() {
        let mut gs = GameState::new("TEST");
        let level = make_scrolling_level(&[0, 1, 2, 26, 97, 100]);
        init_scrolling_walls(&mut gs, &level);

        assert_eq!(
            gs.movers.scrolling_walls.len(),
            0,
            "none of these line types are scrolling walls"
        );
    }

    // -----------------------------------------------------------------------
    // Test 13: init_conveyors creates conveyors for type 253
    // -----------------------------------------------------------------------
    #[test]
    fn init_conveyors_creates_for_type_253() {
        let mut gs = GameState::new("TEST");
        let level = make_conveyor_level(253, 10, 5);
        init_conveyors(&mut gs, &level);

        assert_eq!(
            gs.movers.conveyors.len(),
            1,
            "must create 1 conveyor for type 253"
        );
        assert_eq!(gs.movers.conveyors[0].sector_index, 0);
        assert_eq!(gs.movers.conveyors[0].push_x, 10);
        assert_eq!(gs.movers.conveyors[0].push_y, 5);
    }

    // -----------------------------------------------------------------------
    // Test 14: tick_conveyors applies push force (simplified test)
    // -----------------------------------------------------------------------
    #[test]
    fn tick_conveyors_applies_push_force() {
        use crate::state::ConveyorBelt;
        let mut gs = GameState::new("TEST");
        let level = make_conveyor_level(253, 0, 0);

        // Create an actor at z=0 (matching sector 0 floor_height=0).
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        let handle = gs.mobjslab.alloc(mo);

        // Manually add a conveyor with known push values.
        gs.movers.conveyors.push(ConveyorBelt {
            sector_index: 0,
            push_x: 256, // 256 raw = a small push
            push_y: 128,
            direction: 0,
            speed: 1,
        });

        tick_conveyors(&mut gs, Some(&level));

        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(
            mo.x,
            Fixed16_16::from_raw(256),
            "actor x must be pushed by push_x"
        );
        assert_eq!(
            mo.y,
            Fixed16_16::from_raw(128),
            "actor y must be pushed by push_y"
        );
    }

    // -----------------------------------------------------------------------
    // Test 15: GameState clone includes scrolling_walls and conveyors
    // -----------------------------------------------------------------------
    #[test]
    fn game_state_clone_includes_scrolling_walls_and_conveyors() {
        use crate::state::{ConveyorBelt, ScrollingWall};
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: 1,
            speed_y: 0,
            accumulated_x: 42,
            accumulated_y: 0,
        });
        gs.movers.conveyors.push(ConveyorBelt {
            sector_index: 3,
            push_x: 10,
            push_y: 20,
            direction: 0,
            speed: 10,
        });

        let gs2 = gs.clone();

        assert_eq!(gs2.movers.scrolling_walls.len(), 1);
        assert_eq!(gs2.movers.scrolling_walls[0].accumulated_x, 42);
        assert_eq!(gs2.movers.conveyors.len(), 1);
        assert_eq!(gs2.movers.conveyors[0].push_x, 10);

        // Ensure independence.
        gs.movers.scrolling_walls[0].accumulated_x = 999;
        assert_eq!(
            gs2.movers.scrolling_walls[0].accumulated_x, 42,
            "clone must be independent"
        );
    }

    // -----------------------------------------------------------------------
    // Test 16: Save/load roundtrip for ScrollingWall
    // -----------------------------------------------------------------------
    #[test]
    fn save_load_roundtrip_scrolling_wall() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("E1M1");
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(100),
            Fixed16_16::from_int(200),
            Bam(0x4000_0000),
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player = crate::player::PlayerState::pistol_start(handle);

        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 7,
            speed_x: -2,
            speed_y: 3,
            accumulated_x: 1234,
            accumulated_y: -5678,
        });

        let mut level_name = [0u8; 8];
        level_name[..4].copy_from_slice(b"E1M1");
        let data = crate::savegame::save_game(&gs, &level_name, 2, "test");
        let loaded = crate::savegame::load_game(&data).expect("value must exist in test");

        assert_eq!(loaded.state.movers.scrolling_walls.len(), 1);
        let sw = &loaded.state.movers.scrolling_walls[0];
        assert_eq!(sw.linedef_index, 7);
        assert_eq!(sw.speed_x, -2);
        assert_eq!(sw.speed_y, 3);
        assert_eq!(sw.accumulated_x, 1234);
        assert_eq!(sw.accumulated_y, -5678);
    }

    // -----------------------------------------------------------------------
    // Test 17: Save/load roundtrip for ConveyorBelt
    // -----------------------------------------------------------------------
    #[test]
    fn save_load_roundtrip_conveyor_belt() {
        use crate::state::ConveyorBelt;
        let mut gs = GameState::new("E1M1");
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(100),
            Fixed16_16::from_int(200),
            Bam(0x4000_0000),
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player = crate::player::PlayerState::pistol_start(handle);

        gs.movers.conveyors.push(ConveyorBelt {
            sector_index: 5,
            push_x: -999,
            push_y: 777,
            direction: 90,
            speed: 50,
        });

        let mut level_name = [0u8; 8];
        level_name[..4].copy_from_slice(b"E1M1");
        let data = crate::savegame::save_game(&gs, &level_name, 2, "test");
        let loaded = crate::savegame::load_game(&data).expect("value must exist in test");

        assert_eq!(loaded.state.movers.conveyors.len(), 1);
        let cb = &loaded.state.movers.conveyors[0];
        assert_eq!(cb.sector_index, 5);
        assert_eq!(cb.push_x, -999);
        assert_eq!(cb.push_y, 777);
        assert_eq!(cb.direction, 90);
        assert_eq!(cb.speed, 50);
    }

    // -----------------------------------------------------------------------
    // Test 18: Scroll offset wrapping / large values don't overflow
    // -----------------------------------------------------------------------
    #[test]
    fn scroll_offset_large_values_no_overflow() {
        use crate::state::ScrollingWall;
        let mut gs = GameState::new("TEST");
        gs.movers.scrolling_walls.push(ScrollingWall {
            linedef_index: 0,
            speed_x: i16::MAX,
            speed_y: i16::MIN,
            accumulated_x: i32::MAX - 100,
            accumulated_y: i32::MIN + 100,
        });

        // This must not panic — wrapping_add handles overflow gracefully.
        tick_scrollers(&mut gs);

        // The values should have wrapped around via wrapping_add.
        let sw = &gs.movers.scrolling_walls[0];
        let expected_x = (i32::MAX - 100).wrapping_add(i32::from(i16::MAX));
        let expected_y = (i32::MIN + 100).wrapping_add(i32::from(i16::MIN));
        assert_eq!(
            sw.accumulated_x, expected_x,
            "wrapping_add must handle overflow"
        );
        assert_eq!(
            sw.accumulated_y, expected_y,
            "wrapping_add must handle underflow"
        );
    }

    // -----------------------------------------------------------------------
    // Test 19: init_scrolling_walls handles mixed types (48 + 85)
    // -----------------------------------------------------------------------
    #[test]
    fn init_scrolling_walls_mixed_types_48_and_85() {
        let mut gs = GameState::new("TEST");
        let level = make_scrolling_level(&[48, 85, 0, 48]);
        init_scrolling_walls(&mut gs, &level);

        assert_eq!(gs.movers.scrolling_walls.len(), 3);
        // Linedef 0: type 48 → speed_x = 1
        assert_eq!(gs.movers.scrolling_walls[0].speed_x, 1);
        // Linedef 1: type 85 → speed_x = -1
        assert_eq!(gs.movers.scrolling_walls[1].speed_x, -1);
        // Linedef 3: type 48 → speed_x = 1
        assert_eq!(gs.movers.scrolling_walls[2].speed_x, 1);
    }

    // -----------------------------------------------------------------------
    // Test 20: init_conveyors handles types 254 and 255
    // -----------------------------------------------------------------------
    #[test]
    fn init_conveyors_handles_type_254_and_255() {
        let mut gs = GameState::new("TEST");
        let level_254 = make_conveyor_level(254, 20, 10);
        init_conveyors(&mut gs, &level_254);
        assert_eq!(
            gs.movers.conveyors.len(),
            1,
            "type 254 must create a conveyor"
        );
        assert_eq!(gs.movers.conveyors[0].push_x, 20);

        let mut gs2 = GameState::new("TEST");
        let level_255 = make_conveyor_level(255, -5, 15);
        init_conveyors(&mut gs2, &level_255);
        assert_eq!(
            gs2.movers.conveyors.len(),
            1,
            "type 255 must create a conveyor"
        );
        assert_eq!(gs2.movers.conveyors[0].push_x, -5);
        assert_eq!(gs2.movers.conveyors[0].push_y, 15);
    }

    // -----------------------------------------------------------------------
    // Tests: Floor Specials Completion (Batch 21)
    // -----------------------------------------------------------------------

    #[test]
    fn raise_to_nearest_and_change_clears_damaging_special() {
        use crate::linedef_dispatch::{classify_trigger, dispatch_linedef};

        // Type 47 (raiseToNearestAndChange): vanilla clears the raised sector's
        // damaging special ("NO MORE DAMAGE, IF APPLICABLE", p_plats.c).
        let mut gs = GameState::new("TEST");
        let mut level = make_multi_sector_level([10, 0, 32], [128, 128, 128], [0, 1, 0], 47, 1);
        level.sectors[1].special = 7; // 5% nukage
        let actor = gs.player.handle;
        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            47,
            classify_trigger(47).unwrap(),
            actor,
            0,
        );
        assert_eq!(gs.movers.active_plats.len(), 1, "plat spawned on sector 1");
        assert_eq!(
            level.sectors[1].special, 0,
            "raiseToNearestAndChange must clear the sector's damaging special"
        );

        // Type 66 (raiseAndChange): vanilla does NOT clear the special.
        let mut gs = GameState::new("TEST");
        let mut level = make_multi_sector_level([0, 0, 0], [128, 128, 128], [0, 1, 0], 66, 1);
        level.sectors[1].special = 7;
        let actor = gs.player.handle;
        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            66,
            classify_trigger(66).unwrap(),
            actor,
            0,
        );
        assert_eq!(
            level.sectors[1].special, 7,
            "raiseAndChange must NOT clear the sector's damaging special"
        );
    }
}
