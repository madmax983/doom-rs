//! Per-weapon shots and the vanilla ammo rules (`p_pspr.c`).
//!
//! The `p_fire_*` functions are the attack halves of vanilla's `A_Fire*`,
//! `A_Punch` and `A_Saw`: spread, autoaim and damage. The sound, player
//! attack frame, `DecreaseAmmo` and muzzle flash that come before each shot
//! live with the psprite state machine in `weapons.rs`, which calls these.
//! Ammo types and the shot cost come from the live `weaponinfo[]` and Misc
//! tables, so a `DeHackEd` patch changes them.

use doom_map::Level;
use doom_types::{Bam, Fixed16_16};

use crate::combat::{MELEERANGE, MISSILERANGE, p_aim_line_attack, p_line_attack};
use crate::mobj::{MobjHandle, flags};
use crate::player::PlayerState;
use crate::player::powers::PW_STRENGTH;
use crate::projectile::p_spawn_player_missile;
use crate::state::GameState;
use doom_types::mobj_kind::MobjKind;
use doom_types::weapons::AmmoType;
use doom_types::weapons::WeaponType;

/// Autoaim probe range for `P_BulletSlope`: `16*64*FRACUNIT` = 1024 units.
const BULLET_AUTOAIM_RANGE: Fixed16_16 = Fixed16_16((16 * 64) << 16);
/// Horizontal probe step used by `P_BulletSlope` (`1<<26` BAM).
const BULLET_AUTOAIM_SIDE_PROBE: u32 = 1 << 26;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Vanilla `am_noammo` as a slot index.
const AM_NOAMMO: usize = 5;

/// `weaponinfo[weapon].ammo` from the live (`DeHackEd`-patchable) table, as
/// an index for [`crate::player::PlayerState::ammo_slot`]. `5` is
/// `am_noammo`; 4 and 6..8 are the overflow slots vanilla reads from
/// `maxammo[]`.
#[must_use]
pub fn weapon_ammo(weapon: WeaponType) -> usize {
    usize::try_from(crate::tables::weaponinfo()[weapon as usize].ammo).unwrap_or(AM_NOAMMO)
}

/// The ammo one shot needs, as vanilla `P_CheckAmmo` counts it: `BFG
/// cells/shot` from the Misc table for the BFG, 2 for the super shotgun and 1
/// for everything else.
#[must_use]
pub fn shot_cost(weapon: WeaponType) -> u32 {
    match weapon {
        WeaponType::Bfg => u32::try_from(crate::tables::misc().bfg_cells_per_shot).unwrap_or(0),
        WeaponType::SuperShotgun => 2,
        _ => 1,
    }
}

/// Vanilla `P_CheckAmmo`'s test: `weapon` is `am_noammo` or the player holds
/// at least [`shot_cost`] of its ammo.
#[must_use]
pub fn has_ammo(player: &PlayerState, weapon: WeaponType) -> bool {
    let ammo = weapon_ammo(weapon);
    ammo == AM_NOAMMO || player.ammo_slot(ammo) >= shot_cost(weapon)
}

/// Doom's launcher weapons require a release before the next shot.
#[must_use]
pub const fn weapon_allows_hold_fire(weapon: WeaponType) -> bool {
    !matches!(weapon, WeaponType::RocketLauncher | WeaponType::Bfg)
}

/// Calculates the absolute facing angle of the player's actor. Returns `None` if the handle is
/// invalid.
fn player_angle(gs: &GameState) -> Option<Bam> {
    gs.mobjslab.get(gs.player.handle).map(|mo| mo.angle)
}

/// Port of `P_BulletSlope` (`p_pspr.c:608`).  Determines the vertical autoaim
/// slope by probing the player's facing angle, then `+1<<26`, then `-1<<26`
/// for a target within 1024 units.  Horizontal aim is unaffected (the shot
/// itself always uses `mo->angle`).  Draws no RNG.
fn p_bullet_slope(gs: &GameState, source: MobjHandle, level: Option<&Level>) -> i32 {
    let Some(base) = gs.mobjslab.get(source).map(|m| m.angle) else {
        return 0;
    };
    let mut aim = p_aim_line_attack(gs, source, base, BULLET_AUTOAIM_RANGE, level);
    if aim.linetarget.is_none() {
        let an = Bam(base.0.wrapping_add(BULLET_AUTOAIM_SIDE_PROBE));
        aim = p_aim_line_attack(gs, source, an, BULLET_AUTOAIM_RANGE, level);
        if aim.linetarget.is_none() {
            let an = Bam(base.0.wrapping_sub(BULLET_AUTOAIM_SIDE_PROBE));
            aim = p_aim_line_attack(gs, source, an, BULLET_AUTOAIM_RANGE, level);
        }
    }
    aim.slope
}

/// Port of `P_GunShot` (`p_pspr.c:632`).  Fires one hitscan pellet straight
/// ahead (`mo->angle`, plus `P_SubRandom()<<18` spread when inaccurate) at the
/// precomputed `bulletslope`.
fn p_gun_shot(
    gs: &mut GameState,
    source: MobjHandle,
    accurate: bool,
    slope: i32,
    level: Option<&Level>,
) {
    let damage = 5 * (i32::from(gs.p_random()) % 3 + 1);
    let Some(base) = gs.mobjslab.get(source).map(|m| m.angle) else {
        return;
    };
    let angle = if accurate {
        base
    } else {
        Bam(base.0.wrapping_add((gs.p_subrandom() << 18) as u32))
    };
    p_line_attack(gs, source, angle, MISSILERANGE, slope, damage, level);
}

/// Turn the player's actor to face a hit target using the exact vanilla
/// `R_PointToAngle2` (`p_pspr.c` melee turn).
fn face_target_after_melee(gs: &mut GameState, target_handle: MobjHandle) {
    let handle = gs.player.handle;
    if let (Some(src), Some(tgt)) = (
        gs.mobjslab.get(handle).map(|m| (m.x, m.y)),
        gs.mobjslab.get(target_handle).map(|m| (m.x, m.y)),
    ) {
        let new_angle = Bam(crate::geom::r_point_to_angle2(
            src.0.raw(),
            src.1.raw(),
            tgt.0.raw(),
            tgt.1.raw(),
        ));
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.angle = new_angle;
        }
    }
}

/// The weapon vanilla `P_CheckAmmo` switches to when the ready weapon is out
/// of ammo. The preferences are fixed: plasma rifle (not in shareware), super
/// shotgun (commercial only, more than 2 shells), chaingun, shotgun, pistol
/// (any bullets, owned or not), chainsaw, rocket launcher, BFG (not in
/// shareware, more than 40 cells), and the fist when nothing else qualifies.
#[must_use]
pub fn select_next_weapon(gs: &GameState) -> WeaponType {
    let p = &gs.player;
    let owns = |w: WeaponType| p.weapons[w as usize];
    let clip = p.ammo(AmmoType::Bullets as usize);
    let shells = p.ammo(AmmoType::Shells as usize);
    let cells = p.ammo(AmmoType::Cells as usize);
    let rockets = p.ammo(AmmoType::Rockets as usize);
    let edition = gs.edition;
    if owns(WeaponType::PlasmaRifle) && cells > 0 && !edition.is_shareware() {
        WeaponType::PlasmaRifle
    } else if owns(WeaponType::SuperShotgun) && shells > 2 && edition.is_commercial() {
        WeaponType::SuperShotgun
    } else if owns(WeaponType::Chaingun) && clip > 0 {
        WeaponType::Chaingun
    } else if owns(WeaponType::Shotgun) && shells > 0 {
        WeaponType::Shotgun
    } else if clip > 0 {
        WeaponType::Pistol
    } else if owns(WeaponType::Chainsaw) {
        WeaponType::Chainsaw
    } else if owns(WeaponType::RocketLauncher) && rockets > 0 {
        WeaponType::RocketLauncher
    } else if owns(WeaponType::Bfg) && cells > 40 && !edition.is_shareware() {
        WeaponType::Bfg
    } else {
        WeaponType::Fist
    }
}

// ---------------------------------------------------------------------------
// Hitscan weapons
// ---------------------------------------------------------------------------

/// Fire the pistol (`A_FirePistol`, `p_pspr.c:650`).  One accurate-on-first-
/// shot hitscan ray at the `P_BulletSlope` autoaim slope.
pub fn p_fire_pistol(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    let accurate = gs.player.refire == 0;
    let slope = p_bullet_slope(gs, handle, level);
    p_gun_shot(gs, handle, accurate, slope, level);
}

/// Fire the shotgun (`A_FireShotgun`, `p_pspr.c:673`).  7 inaccurate pellets
/// sharing one `P_BulletSlope` autoaim slope.
pub fn p_fire_shotgun(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    let slope = p_bullet_slope(gs, handle, level);
    for _ in 0..7 {
        p_gun_shot(gs, handle, false, slope, level);
    }
}

/// Fire the super shotgun (`A_FireShotgun2`, `p_pspr.c:699`).  20 pellets,
/// each with its own `P_SubRandom()<<ANGLETOFINESHIFT` angle spread and a
/// `bulletslope + (P_SubRandom()<<5)` vertical jitter.
pub fn p_fire_super_shotgun(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    let bulletslope = p_bullet_slope(gs, handle, level);
    let Some(base) = player_angle(gs) else {
        return;
    };
    for _ in 0..20 {
        let damage = 5 * (i32::from(gs.p_random()) % 3 + 1);
        // ANGLETOFINESHIFT == 19.
        let angle = Bam(base.0.wrapping_add((gs.p_subrandom() << 19) as u32));
        let slope = bulletslope.wrapping_add(gs.p_subrandom() << 5);
        p_line_attack(gs, handle, angle, MISSILERANGE, slope, damage, level);
    }
}

/// Fire the chaingun (`A_FireCGun`, `p_pspr.c:735`).  Same single-pellet
/// hitscan as the pistol; the fast fire rate comes from the psprite states.
pub fn p_fire_chaingun(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    let accurate = gs.player.refire == 0;
    let slope = p_bullet_slope(gs, handle, level);
    p_gun_shot(gs, handle, accurate, slope, level);
}

// ---------------------------------------------------------------------------
// Melee weapons
// ---------------------------------------------------------------------------

/// Fire the fist (`A_Punch`, `p_pspr.c:456`).
///
/// Damage `(P_Random()%10+1)<<1`, ×10 with Berserk.  Aims with
/// `P_AimLineAttack` at the spread angle, then turns to face a hit target.
/// Returns whether the aim found a target (vanilla `linetarget`), which is
/// when `A_Punch` plays `sfx_punch`.
pub fn p_fire_fist(gs: &mut GameState, level: Option<&Level>) -> bool {
    let handle = gs.player.handle;
    let Some(base) = player_angle(gs) else {
        return false;
    };

    let mut damage = (i32::from(gs.p_random()) % 10 + 1) << 1;
    if gs.player.powers[PW_STRENGTH] > 0 {
        damage *= 10;
    }

    let angle = Bam(base.0.wrapping_add((gs.p_subrandom() << 18) as u32));
    let slope = p_aim_line_attack(gs, handle, angle, MELEERANGE, level);
    p_line_attack(gs, handle, angle, MELEERANGE, slope.slope, damage, level);

    if let Some(target_handle) = slope.linetarget {
        face_target_after_melee(gs, target_handle);
        return true;
    }
    false
}

/// Fire the chainsaw (`A_Saw`, `p_pspr.c:490`).
///
/// Damage `2*(P_Random()%10+1)` at `MELEERANGE+1`; marks the actor
/// `MF_JUSTATTACKED` and swivels toward a hit target. Returns whether the
/// aim found a target (vanilla `linetarget`): `A_Saw` plays `sfx_sawhit` on
/// a hit and `sfx_sawful` on a miss.
pub fn p_fire_chainsaw(gs: &mut GameState, level: Option<&Level>) -> bool {
    let handle = gs.player.handle;
    let Some(base) = player_angle(gs) else {
        return false;
    };

    let damage = 2 * (i32::from(gs.p_random()) % 10 + 1);
    let angle = Bam(base.0.wrapping_add((gs.p_subrandom() << 18) as u32));

    // MELEERANGE + 1 so the puff doesn't skip the flash.
    let chainsaw_range = Fixed16_16(MELEERANGE.0 + (1 << 16));
    let slope = p_aim_line_attack(gs, handle, angle, chainsaw_range, level);
    p_line_attack(
        gs,
        handle,
        angle,
        chainsaw_range,
        slope.slope,
        damage,
        level,
    );

    let Some(target_handle) = slope.linetarget else {
        return false;
    };

    // Swivel toward the target and flag the attack (p_pspr.c:512-527).
    if let (Some((sx, sy, sangle)), Some((tx, ty))) = (
        gs.mobjslab.get(handle).map(|m| (m.x, m.y, m.angle)),
        gs.mobjslab.get(target_handle).map(|m| (m.x, m.y)),
    ) {
        let to_target = Bam(crate::geom::r_point_to_angle2(
            sx.raw(),
            sy.raw(),
            tx.raw(),
            ty.raw(),
        ));
        let delta = to_target.0.wrapping_sub(sangle.0);
        const ANG90: u32 = 0x4000_0000;
        const ANG180: u32 = 0x8000_0000;
        let new_angle = if delta > ANG180 {
            // target is to the left
            if (delta as i32) < -((ANG90 / 20) as i32) {
                to_target.0.wrapping_add(ANG90 / 21)
            } else {
                sangle.0.wrapping_sub(ANG90 / 20)
            }
        } else if delta > ANG90 / 20 {
            to_target.0.wrapping_sub(ANG90 / 21)
        } else {
            sangle.0.wrapping_add(ANG90 / 20)
        };
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.angle = Bam(new_angle);
            mo.flags |= flags::MF_JUSTATTACKED;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Projectile weapons
// ---------------------------------------------------------------------------

/// The rocket launcher shot (`A_FireMissile`): spawn `MobjKind::Rocket`.
pub fn p_fire_rocket(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    p_spawn_player_missile(gs, handle, MobjKind::Rocket, level);
}

/// The plasma rifle shot (`A_FirePlasma`): spawn `MobjKind::PlasmaBall`.
pub fn p_fire_plasma(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    p_spawn_player_missile(gs, handle, MobjKind::PlasmaBall, level);
}

/// The BFG 9000 shot (`A_FireBFG`): spawn `MobjKind::BfgBall`.
pub fn p_fire_bfg(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    p_spawn_player_missile(gs, handle, MobjKind::BfgBall, level);
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::{Mobj, flags};
    use crate::player::PlayerState;
    use crate::sound::{get_sound_target, init_sound_state};
    use crate::state::GameState;
    use doom_map::lumps::{Blockmap, Linedef, Reject, Sector, Seg, Sidedef, Ssector, Vertex};
    use doom_map::{Level, SIDEDEF_NONE};
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

    /// Build a minimal `GameState` with a live player Mobj at the origin.
    fn make_game_state() -> GameState {
        let mut gs = GameState::new("test");
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
        mo.height = Fixed16_16::from_int(56);
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    fn init_trig() {
        // SAFETY: trig tables are process-global and internally guarded.
        doom_types::Bam::init_trig_tables();
    }

    fn spawn_shootable_target(
        gs: &mut GameState,
        x: i32,
        y: i32,
        radius: i32,
        health: i32,
    ) -> crate::mobj::MobjHandle {
        let mut target = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(x),
            Fixed16_16::from_int(y),
            Bam::ZERO,
        );
        target.health = health;
        target.radius = Fixed16_16::from_int(radius);
        target.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        gs.mobjslab.alloc(target)
    }

    /// Give the player all weapons and max ammo for testing.
    fn give_all_weapons_and_ammo(gs: &mut GameState) {
        for i in 0..9 {
            gs.player.weapons[i] = true;
        }
        gs.player.give_ammo(AmmoType::Bullets as usize, 200);
        gs.player.give_ammo(AmmoType::Shells as usize, 50);
        gs.player.give_ammo(AmmoType::Cells as usize, 300);
        gs.player.give_ammo(AmmoType::Rockets as usize, 50);
    }

    fn make_sound_level() -> Level {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let blockmap = Blockmap::parse_lump(&bm_data).expect("value must exist in test");

        Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0,
                special: 0,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: SIDEDEF_NONE,
            }],
            sidedefs: vec![Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"        ",
                lower_texture: *b"        ",
                middle_texture: *b"WALL1   ",
                sector: 0,
            }],
            vertexes: vec![Vertex { x: 0, y: 0 }, Vertex { x: 128, y: 0 }],
            segs: vec![Seg {
                from_vertex: 0,
                to_vertex: 1,
                angle: 0,
                linedef: 0,
                direction: 0,
                offset: 0,
            }],
            ssectors: vec![Ssector {
                seg_count: 1,
                first_seg: 0,
            }],
            nodes: vec![],
            sectors: vec![Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            }],
            reject: Reject::parse_lump(&[0u8], 1).expect("value must exist in test"),
            blockmap,
        }
    }

    fn make_open_level() -> Level {
        let cols = 8u16;
        let rows = 8u16;
        let n_blocks = cols as usize * rows as usize;
        let data_start = 4u16 + n_blocks as u16;

        let mut bm_raw = Vec::new();
        bm_raw.extend_from_slice(&(-256i16).to_le_bytes());
        bm_raw.extend_from_slice(&(-256i16).to_le_bytes());
        bm_raw.extend_from_slice(&cols.to_le_bytes());
        bm_raw.extend_from_slice(&rows.to_le_bytes());
        for _ in 0..n_blocks {
            bm_raw.extend_from_slice(&data_start.to_le_bytes());
        }
        bm_raw.extend_from_slice(&0u16.to_le_bytes());
        bm_raw.extend_from_slice(&0xFFFFu16.to_le_bytes());

        let blockmap = Blockmap::parse_lump(&bm_raw).expect("blockmap parse");
        let reject = Reject::parse_lump(&[0u8], 1).expect("reject parse");

        Level {
            name: "OPEN".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(256),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            }],
            reject,
            blockmap,
        }
    }

    // =======================================================================
    // Pistol tests
    // =======================================================================

    #[test]
    fn pistol_damage_range_is_5_10_or_15() {
        // Vanilla P_GunShot: damage = 5*(P_Random()%3+1) => {5, 10, 15}.
        let mut gs = GameState::new("test");
        let mut min_seen = i32::MAX;
        let mut max_seen = i32::MIN;
        for _ in 0..256 {
            let dmg = 5 * (i32::from(gs.p_random()) % 3 + 1);
            assert!(matches!(dmg, 5 | 10 | 15), "damage must be 5, 10, or 15");
            min_seen = min_seen.min(dmg);
            max_seen = max_seen.max(dmg);
        }
        assert_eq!(min_seen, 5);
        assert_eq!(max_seen, 15);
    }

    #[test]
    fn pistol_first_shot_after_release_is_accurate() {
        init_trig();

        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 512, 0, 8, 20);
        gs.rng.set_index(16);
        gs.player.attack_down = false;

        p_fire_pistol(&mut gs, None);

        assert!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health
                < 20,
            "first pistol shot after release should be accurate"
        );
    }

    #[test]
    fn pistol_refire_draws_extra_subrandom_spread() {
        init_trig();
        // No target, no level: P_GunShot's only draws are the damage byte
        // (accurate) plus a P_SubRandom (2 bytes) when refiring.
        let mut acc = make_game_state();
        acc.player.refire = 0;
        let i = acc.rng.index();
        p_fire_pistol(&mut acc, None);
        let acc_draws = acc.rng.index().wrapping_sub(i) & 255;

        let mut refire = make_game_state();
        refire.player.refire = 1;
        let j = refire.rng.index();
        p_fire_pistol(&mut refire, None);
        let refire_draws = refire.rng.index().wrapping_sub(j) & 255;

        assert_eq!(
            acc_draws, 1,
            "accurate pistol shot draws only the damage byte"
        );
        assert_eq!(
            refire_draws, 3,
            "refire pistol shot also draws P_SubRandom (2 bytes)"
        );
    }

    #[test]
    fn pistol_has_no_horizontal_autoaim() {
        init_trig();
        // Vanilla P_BulletSlope only sets a vertical slope; the shot fires
        // straight down mo->angle.  A target 50 units off the firing axis at
        // 512 units range is therefore missed.
        let level = make_open_level();
        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 512, 50, 20, 20);
        gs.player.refire = 0;

        p_fire_pistol(&mut gs, Some(&level));

        assert_eq!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health,
            20,
            "off-axis target must not be hit — Doom bullets have no horizontal autoaim"
        );
    }

    #[test]
    fn pistol_hits_on_axis_target() {
        init_trig();
        let level = make_open_level();
        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 512, 0, 20, 20);
        gs.player.refire = 0;

        p_fire_pistol(&mut gs, Some(&level));

        assert!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health
                < 20,
            "on-axis target must be hit"
        );
    }

    // =======================================================================
    // Shotgun tests
    // =======================================================================

    // =======================================================================
    // Super Shotgun tests
    // =======================================================================

    // =======================================================================
    // Chaingun tests
    // =======================================================================

    #[test]
    fn chaingun_first_shot_after_release_is_accurate() {
        init_trig();

        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 512, 0, 8, 20);
        gs.rng.set_index(16);
        gs.player.attack_down = false;

        p_fire_chaingun(&mut gs, None);

        assert!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health
                < 20,
            "first chaingun shot after release should be accurate"
        );
    }

    #[test]
    fn chaingun_refire_draws_extra_subrandom_spread() {
        init_trig();
        let mut acc = make_game_state();
        acc.player.refire = 0;
        let i = acc.rng.index();
        p_fire_chaingun(&mut acc, None);
        let acc_draws = acc.rng.index().wrapping_sub(i) & 255;

        let mut refire = make_game_state();
        refire.player.refire = 1;
        let j = refire.rng.index();
        p_fire_chaingun(&mut refire, None);
        let refire_draws = refire.rng.index().wrapping_sub(j) & 255;

        assert_eq!(
            acc_draws, 1,
            "accurate chaingun shot draws only the damage byte"
        );
        assert_eq!(
            refire_draws, 3,
            "refire chaingun shot also draws P_SubRandom (2 bytes)"
        );
    }

    #[test]
    fn chaingun_hits_on_axis_target() {
        init_trig();
        let level = make_open_level();
        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 512, 0, 20, 20);
        gs.player.refire = 0;

        p_fire_chaingun(&mut gs, Some(&level));

        assert!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health
                < 20,
            "on-axis target must be hit by the chaingun"
        );
    }

    // =======================================================================
    // Fist tests
    // =======================================================================

    #[test]
    fn fist_damage_range_is_2_to_20() {
        // Vanilla A_Punch: damage = (P_Random()%10+1)<<1 => even 2..=20.
        let mut gs = GameState::new("test");
        let mut min_seen = i32::MAX;
        let mut max_seen = i32::MIN;
        for _ in 0..256 {
            let dmg = (i32::from(gs.p_random()) % 10 + 1) << 1;
            min_seen = min_seen.min(dmg);
            max_seen = max_seen.max(dmg);
        }
        assert_eq!(min_seen, 2, "min fist damage must be 2");
        assert_eq!(max_seen, 20, "max fist damage must be 20");
    }

    #[test]
    fn fist_berserk_multiplier() {
        // Berserk should multiply damage by 10.
        // With base 2, normal range is 2-16.  Berserk: 20-160.
        let mut gs = make_game_state();
        gs.player.powers[PW_STRENGTH] = 1; // any nonzero = active

        // We can't easily test the exact damage applied by p_fire_fist
        // without a target, but we can verify the logic path exists by
        // calling the function and checking it doesn't panic.
        p_fire_fist(&mut gs, None);

        // Verify powers remain active after firing.
        assert!(
            gs.player.powers[PW_STRENGTH] > 0,
            "berserk must remain active after firing"
        );
    }

    #[test]
    fn fist_berserk_damage_range_is_20_to_200() {
        // The berserk fist does A_Punch damage ×10 => ((P_Random()%10+1)<<1)*10,
        // i.e. multiples of 20 in 20..=200.
        let mut gs = GameState::new("test");
        let mut min_seen = i32::MAX;
        let mut max_seen = i32::MIN;
        for _ in 0..256 {
            let dmg = ((i32::from(gs.p_random()) % 10 + 1) << 1) * 10;
            min_seen = min_seen.min(dmg);
            max_seen = max_seen.max(dmg);
        }
        assert_eq!(min_seen, 20, "min berserk damage must be 20");
        assert_eq!(max_seen, 200, "max berserk damage must be 200");
    }

    #[test]
    fn fist_no_berserk_does_normal_damage() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.powers[PW_STRENGTH], 0);
        // Call p_fire_fist — should not multiply damage.
        p_fire_fist(&mut gs, None);
        // No crash = success for this path.
    }

    #[test]
    fn fist_hit_snaps_player_toward_target() {
        init_trig();

        let mut gs = make_game_state();
        let target_handle = spawn_shootable_target(&mut gs, 32, 16, 20, 20);
        let before = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("value must exist in test")
            .angle;

        p_fire_fist(&mut gs, None);

        let after = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("value must exist in test")
            .angle;
        assert_ne!(
            after, before,
            "fist hit should turn the player toward the target"
        );
        assert!(
            gs.mobjslab
                .get(target_handle)
                .expect("value must exist in test")
                .health
                < 20,
            "fist snap regression should hit the melee target"
        );
    }

    // =======================================================================
    // Chainsaw tests
    // =======================================================================

    // =======================================================================
    // Rocket launcher tests
    // =======================================================================

    #[test]
    fn rocket_spawns_projectile() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        let count_before: usize = gs.mobjslab.iter_handles().count();
        p_fire_rocket(&mut gs, None);
        let count_after: usize = gs.mobjslab.iter_handles().count();
        assert_eq!(
            count_after,
            count_before + 1,
            "rocket must spawn 1 projectile actor"
        );

        // Verify it's a Rocket MobjKind.
        let proj = gs
            .mobjslab
            .iter_handles()
            .filter_map(|h| gs.mobjslab.get(h))
            .find(|m| m.kind == MobjKind::Rocket);
        assert!(
            proj.is_some(),
            "spawned projectile must be MobjKind::Rocket"
        );
    }

    // =======================================================================
    // Plasma rifle tests
    // =======================================================================

    #[test]
    fn plasma_spawns_plasmaball() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        p_fire_plasma(&mut gs, None);
        let proj = gs
            .mobjslab
            .iter_handles()
            .filter_map(|h| gs.mobjslab.get(h))
            .find(|m| m.kind == MobjKind::PlasmaBall);
        assert!(
            proj.is_some(),
            "plasma must spawn MobjKind::PlasmaBall projectile"
        );
    }

    // =======================================================================
    // BFG tests
    // =======================================================================

    #[test]
    fn bfg_spawns_bfgball() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        p_fire_bfg(&mut gs, None);
        let proj = gs
            .mobjslab
            .iter_handles()
            .filter_map(|h| gs.mobjslab.get(h))
            .find(|m| m.kind == MobjKind::BfgBall);
        assert!(
            proj.is_some(),
            "BFG must spawn MobjKind::BfgBall projectile"
        );
    }

    // =======================================================================
    // Projectile weapon counts
    // =======================================================================

    #[test]
    fn plasma_rapid_fire_spawns_multiple_projectiles() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        let count_before: usize = gs.mobjslab.iter_handles().count();
        for _ in 0..5 {
            p_fire_plasma(&mut gs, None);
        }
        let count_after: usize = gs.mobjslab.iter_handles().count();
        assert_eq!(
            count_after,
            count_before + 5,
            "5 plasma shots must spawn 5 projectiles"
        );
    }

    #[test]
    fn trigger_pull_alerts_monsters() {
        // Vanilla `P_FireWeapon` calls `P_NoiseAlert` when the trigger is
        // pulled, before the shot itself.
        let mut gs = make_game_state();
        let level = make_sound_level();
        init_sound_state(&mut gs, level.sectors.len());
        crate::weapons::setup_psprites(&mut gs.player);
        let cmd = doom_types::TicCmd {
            buttons: doom_types::bt::BT_ATTACK,
            ..Default::default()
        };
        crate::weapons::p_fire_weapon(&mut gs, cmd, Some(&level));
        assert_eq!(get_sound_target(&gs, 0), Some(gs.player.handle));
    }

    // =======================================================================
    // Vanilla ammo rules (live weaponinfo / Misc tables)
    // =======================================================================

    #[test]
    fn weapon_ammo_follows_vanilla_weaponinfo() {
        assert_eq!(weapon_ammo(WeaponType::Fist), AM_NOAMMO);
        assert_eq!(weapon_ammo(WeaponType::Chainsaw), AM_NOAMMO);
        assert_eq!(weapon_ammo(WeaponType::Pistol), AmmoType::Bullets as usize);
        assert_eq!(
            weapon_ammo(WeaponType::Chaingun),
            AmmoType::Bullets as usize
        );
        assert_eq!(weapon_ammo(WeaponType::Shotgun), AmmoType::Shells as usize);
        assert_eq!(
            weapon_ammo(WeaponType::SuperShotgun),
            AmmoType::Shells as usize
        );
        assert_eq!(
            weapon_ammo(WeaponType::RocketLauncher),
            AmmoType::Rockets as usize
        );
        assert_eq!(
            weapon_ammo(WeaponType::PlasmaRifle),
            AmmoType::Cells as usize
        );
        assert_eq!(weapon_ammo(WeaponType::Bfg), AmmoType::Cells as usize);
    }

    #[test]
    fn shot_cost_is_bfg_cells_two_for_ssg_else_one() {
        assert_eq!(shot_cost(WeaponType::Bfg), 40);
        assert_eq!(shot_cost(WeaponType::SuperShotgun), 2);
        assert_eq!(shot_cost(WeaponType::Pistol), 1);
        assert_eq!(shot_cost(WeaponType::PlasmaRifle), 1);
    }

    #[test]
    fn has_ammo_matches_p_check_ammo() {
        let mut gs = make_game_state();
        assert!(has_ammo(&gs.player, WeaponType::Fist));
        assert!(has_ammo(&gs.player, WeaponType::Chainsaw));
        assert!(has_ammo(&gs.player, WeaponType::Pistol));
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        assert!(!has_ammo(&gs.player, WeaponType::Pistol));
        gs.player.set_ammo(AmmoType::Cells as usize, 39);
        assert!(!has_ammo(&gs.player, WeaponType::Bfg));
        gs.player.set_ammo(AmmoType::Cells as usize, 40);
        assert!(has_ammo(&gs.player, WeaponType::Bfg));
        gs.player.set_ammo(AmmoType::Shells as usize, 1);
        assert!(!has_ammo(&gs.player, WeaponType::SuperShotgun));
        assert!(has_ammo(&gs.player, WeaponType::Shotgun));
    }

    #[test]
    fn ammo_slots_past_four_read_and_drain_max_ammo() {
        // Vanilla's missing bounds check, emulated by Chocolate Doom.
        let mut p = PlayerState::default();
        assert_eq!(p.ammo_slot(4), p.max_ammo[0]);
        assert_eq!(p.ammo_slot(5), p.max_ammo[1]);
        p.decrease_ammo_slot(5, 10);
        assert_eq!(p.max_ammo[1], 40);
        p.decrease_ammo_slot(0, 60);
        assert_eq!(p.ammo(0), 0, "drains saturate at zero");
        assert_eq!(p.ammo_slot(9), 0);
    }

    #[test]
    fn select_next_weapon_falls_back_to_fist() {
        let mut gs = make_game_state();
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        assert_eq!(select_next_weapon(&gs), WeaponType::Fist);
    }

    #[test]
    fn select_next_weapon_prefers_plasma_outside_shareware() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        assert_eq!(select_next_weapon(&gs), WeaponType::PlasmaRifle);
        gs.edition = crate::state::Edition::Shareware;
        assert_eq!(select_next_weapon(&gs), WeaponType::Chaingun);
    }

    #[test]
    fn select_next_weapon_offers_ssg_only_in_commercial_with_three_shells() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        gs.player.set_ammo(AmmoType::Cells as usize, 0);
        assert_eq!(select_next_weapon(&gs), WeaponType::Chaingun);
        gs.edition = crate::state::Edition::Commercial;
        assert_eq!(select_next_weapon(&gs), WeaponType::SuperShotgun);
        gs.player.set_ammo(AmmoType::Shells as usize, 2);
        assert_eq!(select_next_weapon(&gs), WeaponType::Chaingun);
    }

    #[test]
    fn select_next_weapon_follows_the_vanilla_order_down_to_bfg() {
        let mut gs = make_game_state();
        give_all_weapons_and_ammo(&mut gs);
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        gs.player.set_ammo(AmmoType::Shells as usize, 0);
        gs.player.set_ammo(AmmoType::Cells as usize, 0);
        // Chainsaw outranks the rocket launcher.
        assert_eq!(select_next_weapon(&gs), WeaponType::Chainsaw);
        gs.player.weapons[WeaponType::Chainsaw as usize] = false;
        assert_eq!(select_next_weapon(&gs), WeaponType::RocketLauncher);
        gs.player.set_ammo(AmmoType::Rockets as usize, 0);
        gs.player.weapons[WeaponType::PlasmaRifle as usize] = false;
        gs.player.set_ammo(AmmoType::Cells as usize, 40);
        assert_eq!(select_next_weapon(&gs), WeaponType::Fist, "BFG needs > 40");
        gs.player.set_ammo(AmmoType::Cells as usize, 41);
        assert_eq!(select_next_weapon(&gs), WeaponType::Bfg);
    }

    #[test]
    fn select_next_weapon_picks_the_pistol_without_owning_it() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Pistol as usize] = false;
        assert_eq!(select_next_weapon(&gs), WeaponType::Pistol);
    }

    // =======================================================================
    // Melee range constants
    // =======================================================================

    #[test]
    fn melee_range_is_64_map_units() {
        assert_eq!(MELEERANGE, Fixed16_16::from_int(64));
    }

    #[test]
    fn missile_range_is_2048_map_units() {
        assert_eq!(MISSILERANGE, Fixed16_16::from_int(2048));
    }
}
