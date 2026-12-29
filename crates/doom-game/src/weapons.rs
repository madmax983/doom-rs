//! Weapon firing — maps `WeaponType` to attack parameters and fires.
//!
//! Port of Doom's `p_pspr.c` weapon state machine.
//!
//! Each weapon dispatches to either `p_line_attack` (hitscan) or
//! `p_radius_attack` (splash) from `combat.rs`.

use doom_map::Level;

use crate::mobj::StateNum;
use crate::player::{PlayerState, psprite_slots};
use crate::state::GameState;
use crate::states::ids;
use doom_types::sfx::SfxId;
use doom_types::weapons::WeaponType;
use doom_types::{TicCmd, bt};

/// Normal fully-raised (resting) psprite Y offset.
///
/// `FRACUNIT`.
const FRACUNIT: i32 = 1 << 16;

/// Vanilla `WEAPONTOP = 32*FRACUNIT` (`p_pspr.c`): the weapon rests 32 units
/// down, not at 0.  This is load-bearing for demo sync — the raise/lower
/// animations travel `WEAPON_BOTTOM - WEAPON_TOP = 96` units at 6 units/tic
/// (16 tics), exactly as in vanilla `A_Raise`/`A_Lower`.  Using 0 here made the
/// travel 128 units (~22 tics), delaying every weapon switch by ~13 tics.
///
/// Stored in 16.16 fixed point (vanilla `WEAPONTOP = 32*FRACUNIT`).  The
/// weapon psprite `sy` is fixed point so that the fractional bob offset left by
/// `A_WeaponReady` survives into the following lower/raise, reproducing
/// vanilla's exact per-tic fire cadence (an integer `sy` pinned at 32 loses the
/// sub-pixel bob and lowers one tic too slowly).
pub const WEAPON_TOP: i32 = 32 << 16;
/// Fully-lowered psprite Y offset (vanilla `WEAPONBOTTOM = 128*FRACUNIT`).
pub const WEAPON_BOTTOM: i32 = 128 << 16;
/// Vanilla `RAISESPEED = FRACUNIT*6`.
const RAISE_SPEED: i32 = 6 << 16;
/// Vanilla `LOWERSPEED = FRACUNIT*6`.
const LOWER_SPEED: i32 = 6 << 16;
/// `FINEMASK` = `FINEANGLES - 1` (8191); masks a fine-angle index.
const FINEMASK: u32 = 8191;
/// Shift from a fine-angle index to BAM (`ANGLETOFINESHIFT` = 19), so a raw
/// `finesine`/`finecosine` table index can reuse the BAM-indexed trig helpers.
const FINE_TO_BAM_SHIFT: u32 = 19;

/// The live (`DeHackEd`-patchable) `weaponinfo[]` entry for `weapon`.
fn weapon_info(weapon: WeaponType) -> &'static crate::tables::WeaponInfo {
    &crate::tables::weaponinfo()[weapon as usize]
}

fn init_psprite_state(player: &mut PlayerState, slot: usize, state: StateNum) {
    let psprite = &mut player.psprites[slot];
    psprite.state = state;
    if state == StateNum::NULL {
        psprite.tics = 0;
        return;
    }

    let Some(entry) = crate::tables::states().get(state.0 as usize) else {
        psprite.state = StateNum::NULL;
        psprite.tics = 0;
        return;
    };

    psprite.tics = i32::from(entry.tics);
}

pub(crate) fn set_psprite_state(
    gs: &mut GameState,
    slot: usize,
    mut state: StateNum,
    cmd: TicCmd,
    level: Option<&Level>,
) {
    loop {
        if state == StateNum::NULL {
            gs.player.psprites[slot].state = StateNum::NULL;
            gs.player.psprites[slot].tics = 0;
            return;
        }

        let Some(entry) = crate::tables::states().get(state.0 as usize) else {
            gs.player.psprites[slot].state = StateNum::NULL;
            gs.player.psprites[slot].tics = 0;
            return;
        };

        gs.player.psprites[slot].state = state;
        gs.player.psprites[slot].tics = i32::from(entry.tics);

        // Vanilla `P_SetPsprite`: a state with a non-zero `misc1` places the
        // psprite at `(misc1, misc2)` ("coordinate set"). No vanilla state
        // does; `DeHackEd` `Unknown 1`/`Unknown 2` can. Both are 16.16.
        if entry.misc1 != 0 {
            gs.player.psprites[slot].sx = entry.misc1 << 16;
            gs.player.psprites[slot].sy = entry.misc2 << 16;
        }

        if entry.action != crate::actions::Action::NoAction as u8 {
            dispatch_psprite_action(gs, entry.action, cmd, level);
            if gs.player.psprites[slot].state != state {
                return;
            }
        }

        if gs.player.psprites[slot].tics != 0 {
            return;
        }

        state = entry.next_state;
    }
}

fn bring_up_weapon(player: &mut PlayerState) {
    let weapon = player.pending_weapon.take().unwrap_or(player.weapon);
    let up = weapon_info(weapon).upstate;
    player.weapon = weapon;
    // Vanilla `P_BringUpWeapon` sets sy = WEAPONBOTTOM and then immediately runs
    // the up-state's action (A_Raise) via `P_SetPsprite`, which decrements sy by
    // one RAISESPEED step on this very tic.  `init_psprite_state` does not run
    // the action, so replicate that first step here — otherwise the raise takes
    // one extra tic, delaying every weapon bring-up (and thus the first shot
    // after a weapon switch) by a tic.  The step never reaches WEAPONTOP
    // (128-6 > 32), so no ready transition happens this tic, exactly as vanilla.
    // A `DeHackEd` up-state with another action gets no pre-step.
    let raises = crate::tables::states()
        .get(up.0 as usize)
        .is_some_and(|entry| entry.action == crate::actions::Action::Raise as u8);
    player.psprites[psprite_slots::WEAPON].sy = if raises {
        WEAPON_BOTTOM - RAISE_SPEED
    } else {
        WEAPON_BOTTOM
    };
    init_psprite_state(player, psprite_slots::WEAPON, up);
}

/// Vanilla `P_DropWeapon` (`p_pspr.c`), called from `P_KillMobj` when the
/// player dies: the weapon psprite jumps straight to its lowering state,
/// cutting short any firing frame. No level is needed: the vanilla down
/// states only run `A_Lower`.
pub(crate) fn drop_weapon(gs: &mut GameState) {
    begin_lower_weapon(gs, TicCmd::default(), None);
}

fn begin_lower_weapon(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    let down = weapon_info(gs.player.weapon).downstate;
    set_psprite_state(gs, psprite_slots::WEAPON, down, cmd, level);
}

/// Vanilla `P_CheckAmmo` (`p_pspr.c`): `true` when the ready weapon has
/// enough ammo for one shot; otherwise pick the replacement weapon by the
/// fixed vanilla preferences and start lowering the current one.
fn check_ammo(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) -> bool {
    if crate::weapon_fire::has_ammo(&gs.player, gs.player.weapon) {
        return true;
    }
    // Vanilla `P_CheckAmmo` (p_pspr.c) does NOT reset `player->refire`: the reset
    // lives solely in `A_ReFire`'s else-branch. When the gun runs dry mid-burst
    // (`A_ReFire` refires on the last shell → `P_FireWeapon` → `P_CheckAmmo`
    // fails), the refire count is carried into the replacement weapon, so its
    // first shot is INACCURATE (`A_FirePistol`/`A_FireCGun` pass `!refire` to
    // `P_GunShot`, drawing the two extra `P_SubRandom` spread bytes vanilla draws).
    // Zeroing it here made that first shot spuriously accurate, dropping two
    // P_Random draws versus vanilla.
    gs.player.pending_weapon = Some(crate::weapon_fire::select_next_weapon(gs));
    begin_lower_weapon(gs, cmd, level);
    false
}

/// Vanilla `S_StartSound(player->mo, sfx)` from a weapon action.
///
/// Only the sound: monster alerting (`P_NoiseAlert`) happens earlier, in
/// `p_fire_weapon` (vanilla `P_FireWeapon`), the tic the trigger is pulled.
fn player_sound(gs: &mut GameState, sfx: SfxId) {
    let handle = gs.player.handle;
    crate::sound_prop::start_sound(gs, handle, sfx);
}

fn set_player_mobj_state(gs: &mut GameState, state: StateNum) {
    let tics = crate::tables::states()
        .get(state.0 as usize)
        .map_or(0, |entry| entry.tics);
    if let Some(player_mobj) = gs.mobjslab.get_mut(gs.player.handle) {
        player_mobj.state = state;
        player_mobj.tics = tics;
    }
}

fn ensure_player_mobj_state(gs: &mut GameState) {
    let needs_init = gs
        .mobjslab
        .get(gs.player.handle)
        .is_some_and(|mo| mo.state == StateNum::NULL);
    if needs_init {
        set_player_mobj_state(gs, StateNum(ids::S_PLAY));
    }
}

fn restore_player_ready_state(gs: &mut GameState) {
    gs.player.extra_light = 0;
    let state = gs.mobjslab.get(gs.player.handle).map(|mo| mo.state);
    if matches!(state, Some(StateNum(ids::S_PLAY_ATK1 | ids::S_PLAY_ATK2))) {
        set_player_mobj_state(gs, StateNum(ids::S_PLAY));
    }
}

fn begin_player_weapon_attack(gs: &mut GameState) {
    ensure_player_mobj_state(gs);
    set_player_mobj_state(gs, StateNum(ids::S_PLAY_ATK1));
}

/// Vanilla `P_SetPsprite(player, ps_flash, state)` as the `A_Fire*` and
/// `A_GunFlash` actions call it. The flash psprite's position follows the
/// weapon's at the end of every [`tick_psprites`].
fn set_flash(gs: &mut GameState, state: StateNum, cmd: TicCmd, level: Option<&Level>) {
    set_psprite_state(gs, psprite_slots::FLASH, state, cmd, level);
}

/// `weaponinfo[readyweapon].flashstate + offset`, the arithmetic vanilla's
/// plasma rifle and chaingun use to pick between their two flash frames.
fn flash_state_plus(gs: &GameState, offset: u16) -> StateNum {
    StateNum(
        weapon_info(gs.player.weapon)
            .flashstate
            .0
            .wrapping_add(offset),
    )
}

fn apply_pending_weapon_change(gs: &mut GameState, cmd: TicCmd) {
    if cmd.buttons & bt::BT_CHANGE == 0 {
        return;
    }
    let weapon_num = ((cmd.buttons & bt::BT_WEAPONMASK) >> 3) as usize;
    if let Some(weapon) = WeaponType::from_num(weapon_num)
        && gs.player.weapons[weapon as usize]
        && weapon != gs.player.weapon
    {
        gs.player.pending_weapon = Some(weapon);
    }
}

fn a_weapon_ready(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    ensure_player_mobj_state(gs);
    restore_player_ready_state(gs);

    // The chainsaw's idle rumble, once per pass through its first ready frame.
    if gs.player.weapon == WeaponType::Chainsaw
        && gs.player.psprites[psprite_slots::WEAPON].state == StateNum(ids::S_SAW)
    {
        player_sound(gs, SfxId::SAWIDL);
    }

    // Vanilla lowers only for a pending change or a dead player; running out
    // of ammo is caught by `P_CheckAmmo` when the trigger is pulled.
    if gs.player.pending_weapon.is_some() || gs.player.health() == 0 {
        begin_lower_weapon(gs, cmd, level);
        return;
    }

    let attack_held = cmd.buttons & bt::BT_ATTACK != 0;
    if !attack_held {
        gs.player.attack_down = false;
        gs.player.refire = 0;
        a_weapon_ready_bob(gs);
        return;
    }

    let may_fire =
        !gs.player.attack_down || crate::weapon_fire::weapon_allows_hold_fire(gs.player.weapon);
    if !may_fire {
        a_weapon_ready_bob(gs);
        return;
    }

    gs.player.attack_down = true;

    // Vanilla `A_WeaponReady` fires without touching `refire`: the first shot of
    // a burst therefore runs with `refire == 0` (accurate — `A_FirePistol`/
    // `A_FireCGun` pass `!refire` to `P_GunShot`).  The counter is advanced only
    // by `A_ReFire` on the refire state.  Incrementing here made every first
    // shot inaccurate, drawing two extra `P_SubRandom` bytes and shifting the
    // per-tic RNG stream off vanilla.
    p_fire_weapon(gs, cmd, level);
}

/// Weapon-sway tail of vanilla `A_WeaponReady` (`p_pspr.c`):
///
/// ```c
/// angle = (128*leveltime)&FINEMASK;
/// psp->sx = FRACUNIT + FixedMul(player->bob, finecosine[angle]);
/// angle &= FINEANGLES/2-1;
/// psp->sy = WEAPONTOP + FixedMul(player->bob, finesine[angle]);
/// ```
///
/// `sy` is load-bearing for demo sync: the resting `sy` (WEAPONTOP plus a
/// fractional bob offset) is frozen through the fire states and carried into
/// the next lower/raise, where it sets the exact tic the weapon reaches the
/// bottom/top, and thus the tic the next shot fires. `sx` only moves the
/// weapon sprite sideways (`R_DrawPSprite`).
fn a_weapon_ready_bob(gs: &mut GameState) {
    let bob = gs.player.bob;
    // angle = (128 * leveltime) & FINEMASK — a raw fine-angle index (0..8191).
    let angle = 128u32.wrapping_mul(gs.stats.level_time) & FINEMASK;
    // sy uses finesine[angle & (FINEANGLES/2-1)] (always the positive half, so
    // the weapon only ever sways *down* from WEAPONTOP).
    let sx_off = crate::geom::fixed_mul(bob, crate::geom::fine_cosine(angle << FINE_TO_BAM_SHIFT));
    gs.player.psprites[psprite_slots::WEAPON].sx = FRACUNIT + sx_off;
    let sy_angle = angle & (FINEMASK >> 1);
    let sy_off = crate::geom::fixed_mul(bob, crate::geom::fine_sine(sy_angle << FINE_TO_BAM_SHIFT));
    gs.player.psprites[psprite_slots::WEAPON].sy = WEAPON_TOP + sy_off;
}

/// Port of `P_FireWeapon` (`p_pspr.c`): puts the weapon into its attack state
/// and, crucially, calls `P_NoiseAlert` the instant the trigger is pulled —
/// several tics **before** the muzzle-flash frame actually fires the shot.
/// Vanilla wakes nearby monsters at trigger-pull time, not at bullet time, so
/// the sound-propagation cascade must start here, not in `A_Fire*`.
pub(crate) fn p_fire_weapon(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    // Vanilla `P_FireWeapon` (p_pspr.c) checks ammo BEFORE entering the attack
    // state: `if (!P_CheckAmmo(player)) return;`.  When ammo is insufficient
    // (e.g. `A_ReFire` pulls the trigger on the last shell), `P_CheckAmmo`
    // immediately begins lowering the weapon to switch to the next one.  Omitting
    // this let doom-rs enter the attack state anyway and only discover the ammo
    // shortage a few tics later (when the fire action no-op'd and A_WeaponReady
    // lowered), delaying every out-of-ammo weapon switch — and thus the first
    // shot of the replacement weapon — by the attack state's lead tics.
    if !check_ammo(gs, cmd, level) {
        return;
    }
    begin_player_weapon_attack(gs);
    let attack = weapon_info(gs.player.weapon).atkstate;
    set_psprite_state(gs, psprite_slots::WEAPON, attack, cmd, level);
    if let Some(lv) = level {
        let handle = gs.player.handle;
        crate::sound::p_noise_alert(gs, lv, handle, handle);
    }
}

fn a_lower(gs: &mut GameState) {
    let weapon = &mut gs.player.psprites[psprite_slots::WEAPON];
    weapon.sy = (weapon.sy + LOWER_SPEED).min(WEAPON_BOTTOM);
    if weapon.sy < WEAPON_BOTTOM {
        return;
    }
    // Vanilla `A_Lower`: a dead player (`PST_DEAD`, which `P_KillMobj` sets
    // whenever health reaches 0) keeps the weapon parked at the bottom,
    // still in its lowering state, so it is never brought back up. The
    // following `!player->health` branch (`S_NULL`) is unreachable for the
    // same reason and is not ported.
    if gs.player.is_dead() {
        gs.player.psprites[psprite_slots::WEAPON].sy = WEAPON_BOTTOM;
        return;
    }
    // Vanilla `P_BringUpWeapon`: `if (player->pendingweapon == wp_chainsaw)
    // S_StartSound (player->mo, sfx_sawup);`
    if gs.player.pending_weapon == Some(WeaponType::Chainsaw) {
        player_sound(gs, SfxId::SAWUP);
    }
    bring_up_weapon(&mut gs.player);
}

fn a_raise(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    let weapon = &mut gs.player.psprites[psprite_slots::WEAPON];
    weapon.sy = (weapon.sy - RAISE_SPEED).max(WEAPON_TOP);
    if weapon.sy == WEAPON_TOP {
        let ready = weapon_info(gs.player.weapon).readystate;
        set_psprite_state(gs, psprite_slots::WEAPON, ready, cmd, level);
    }
}

/// Vanilla `A_GunFlash`: the rocket launcher and BFG muzzle flash.
fn a_gun_flash(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    set_player_mobj_state(gs, StateNum(ids::S_PLAY_ATK2));
    let flash = weapon_info(gs.player.weapon).flashstate;
    set_flash(gs, flash, cmd, level);
}

fn a_refire(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    let attack_held = cmd.buttons & bt::BT_ATTACK != 0;
    if attack_held && gs.player.pending_weapon.is_none() && !gs.player.is_dead() {
        gs.player.refire = gs.player.refire.saturating_add(1);
        p_fire_weapon(gs, cmd, level);
        return;
    }

    gs.player.refire = 0;
    let _ = check_ammo(gs, cmd, level);
}

fn a_check_reload(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    let _ = check_ammo(gs, cmd, level);
}

fn a_open_shotgun2(gs: &mut GameState) {
    player_sound(gs, SfxId::DBOPN);
}

fn a_load_shotgun2(gs: &mut GameState) {
    player_sound(gs, SfxId::DBLOAD);
}

fn a_close_shotgun2(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    player_sound(gs, SfxId::DBCLS);
    a_refire(gs, cmd, level);
}

const fn a_light0(gs: &mut GameState) {
    gs.player.extra_light = 0;
}

const fn a_light1(gs: &mut GameState) {
    gs.player.extra_light = 1;
}

const fn a_light2(gs: &mut GameState) {
    gs.player.extra_light = 2;
}

/// Vanilla `A_Punch`: the punch sound plays only when the fist connects.
fn a_punch(gs: &mut GameState, _cmd: TicCmd, level: Option<&Level>) {
    if crate::weapon_fire::p_fire_fist(gs, level) {
        player_sound(gs, SfxId::PUNCH);
    }
}

/// Vanilla `DecreaseAmmo(player, weaponinfo[readyweapon].ammo, amount)`.
fn decrease_ammo(gs: &mut GameState, amount: u32) {
    let ammo = crate::weapon_fire::weapon_ammo(gs.player.weapon);
    gs.player.decrease_ammo_slot(ammo, amount);
}

/// The shared opening of vanilla `A_FirePistol`, `A_FireShotgun` and
/// `A_FireShotgun2`: fire sound, `S_PLAY_ATK2`, `DecreaseAmmo`, then the
/// muzzle flash, all before the shot itself.
fn begin_hitscan_shot(
    gs: &mut GameState,
    sound: SfxId,
    ammo_used: u32,
    cmd: TicCmd,
    level: Option<&Level>,
) {
    player_sound(gs, sound);
    set_player_mobj_state(gs, StateNum(ids::S_PLAY_ATK2));
    decrease_ammo(gs, ammo_used);
    let flash = weapon_info(gs.player.weapon).flashstate;
    set_flash(gs, flash, cmd, level);
}

/// Vanilla `A_FirePistol`.
fn a_fire_pistol(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    begin_hitscan_shot(gs, SfxId::PISTOL, 1, cmd, level);
    crate::weapon_fire::p_fire_pistol(gs, level);
}

/// Vanilla `A_FireShotgun`.
fn a_fire_shotgun(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    begin_hitscan_shot(gs, SfxId::SHOTGN, 1, cmd, level);
    crate::weapon_fire::p_fire_shotgun(gs, level);
}

/// Vanilla `A_FireShotgun2`.
fn a_fire_shotgun2(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    begin_hitscan_shot(gs, SfxId::DSHTGN, 2, cmd, level);
    crate::weapon_fire::p_fire_super_shotgun(gs, level);
}

/// Vanilla `A_FireCGun`: plays the sound, then does nothing more when the
/// ready weapon's ammo is empty. The flash frame follows the firing frame:
/// `flashstate + (psp->state - S_CHAIN1)`.
fn a_fire_cgun(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    player_sound(gs, SfxId::PISTOL);
    let ammo = crate::weapon_fire::weapon_ammo(gs.player.weapon);
    if gs.player.ammo_slot(ammo) == 0 {
        return;
    }
    set_player_mobj_state(gs, StateNum(ids::S_PLAY_ATK2));
    decrease_ammo(gs, 1);
    let offset = gs.player.psprites[psprite_slots::WEAPON]
        .state
        .0
        .wrapping_sub(ids::S_CHAIN1);
    let flash = flash_state_plus(gs, offset);
    set_flash(gs, flash, cmd, level);
    crate::weapon_fire::p_fire_chaingun(gs, level);
}

/// Vanilla `A_FireMissile`: no flash of its own (the launcher's `A_GunFlash`
/// frame comes first) and no sound (the rocket's `seesound` plays on spawn).
fn a_fire_missile(gs: &mut GameState, _cmd: TicCmd, level: Option<&Level>) {
    decrease_ammo(gs, 1);
    crate::weapon_fire::p_fire_rocket(gs, level);
}

/// Vanilla `A_FirePlasma`: the flash frame is `flashstate + (P_Random()&1)`,
/// drawn BEFORE the missile spawns (whose own `P_Random` follows).
fn a_fire_plasma(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    decrease_ammo(gs, 1);
    let offset = u16::from(gs.p_random() & 1);
    let flash = flash_state_plus(gs, offset);
    set_flash(gs, flash, cmd, level);
    crate::weapon_fire::p_fire_plasma(gs, level);
}

/// Vanilla `A_BFGsound`: the BFG's charge-up sound.
fn a_bfg_sound(gs: &mut GameState) {
    player_sound(gs, SfxId::BFG);
}

/// Vanilla `A_FireBFG`: uses `BFG cells/shot` from the Misc table and sets
/// no flash (the BFG's `A_GunFlash` frame comes first).
fn a_fire_bfg(gs: &mut GameState, _cmd: TicCmd, level: Option<&Level>) {
    let cells = u32::try_from(crate::tables::misc().bfg_cells_per_shot).unwrap_or(0);
    decrease_ammo(gs, cells);
    crate::weapon_fire::p_fire_bfg(gs, level);
}

/// Vanilla `A_Saw`: `sfx_sawful` on a miss, `sfx_sawhit` on a hit.
fn a_saw(gs: &mut GameState, _cmd: TicCmd, level: Option<&Level>) {
    let sound = if crate::weapon_fire::p_fire_chainsaw(gs, level) {
        SfxId::SAWHIT
    } else {
        SfxId::SAWFUL
    };
    player_sound(gs, sound);
}

fn dispatch_psprite_action(gs: &mut GameState, action: u8, cmd: TicCmd, level: Option<&Level>) {
    if let Some(a) = crate::actions::Action::from_repr(action) {
        match a {
            crate::actions::Action::WeaponReady => a_weapon_ready(gs, cmd, level),
            crate::actions::Action::Lower => a_lower(gs),
            crate::actions::Action::Raise => a_raise(gs, cmd, level),
            crate::actions::Action::GunFlash => a_gun_flash(gs, cmd, level),
            crate::actions::Action::Punch => a_punch(gs, cmd, level),
            crate::actions::Action::FirePistol => a_fire_pistol(gs, cmd, level),
            crate::actions::Action::FireShotgun => a_fire_shotgun(gs, cmd, level),
            crate::actions::Action::FireShotgun2 => a_fire_shotgun2(gs, cmd, level),
            crate::actions::Action::FireCgun => a_fire_cgun(gs, cmd, level),
            crate::actions::Action::FireMissile => a_fire_missile(gs, cmd, level),
            crate::actions::Action::FirePlasma => a_fire_plasma(gs, cmd, level),
            crate::actions::Action::BfgSound => a_bfg_sound(gs),
            crate::actions::Action::FireBfg => a_fire_bfg(gs, cmd, level),
            crate::actions::Action::Saw => a_saw(gs, cmd, level),
            crate::actions::Action::Refire => a_refire(gs, cmd, level),
            crate::actions::Action::CheckReload => a_check_reload(gs, cmd, level),
            crate::actions::Action::OpenShotgun2 => a_open_shotgun2(gs),
            crate::actions::Action::LoadShotgun2 => a_load_shotgun2(gs),
            crate::actions::Action::CloseShotgun2 => a_close_shotgun2(gs, cmd, level),
            crate::actions::Action::Light0 => a_light0(gs),
            crate::actions::Action::Light1 => a_light1(gs),
            crate::actions::Action::Light2 => a_light2(gs),
            _ => {}
        }
    }
}

fn tick_psprite_slot(gs: &mut GameState, slot: usize, cmd: TicCmd, level: Option<&Level>) {
    let state = gs.player.psprites[slot].state;
    if state == StateNum::NULL {
        return;
    }

    let tics = gs.player.psprites[slot].tics;
    if tics == -1 {
        return;
    }
    if tics > 0 {
        gs.player.psprites[slot].tics -= 1;
    }
    if gs.player.psprites[slot].tics != 0 {
        return;
    }

    let next_state = crate::tables::states()
        .get(state.0 as usize)
        .map_or(StateNum::NULL, |entry| entry.next_state);
    set_psprite_state(gs, slot, next_state, cmd, level);
}

/// Initialize player psprites for a freshly-spawned or restored player.
pub fn setup_psprites(player: &mut PlayerState) {
    player.refire = 0;
    player.extra_light = 0;
    // `P_SetupPsprites` clears only the states: the weapon rises where the
    // last level's bob left it.
    for psprite in &mut player.psprites {
        psprite.state = StateNum::NULL;
    }
    player.pending_weapon = Some(player.weapon);
    bring_up_weapon(player);
    init_psprite_state(player, psprite_slots::FLASH, StateNum::NULL);
}

/// Tick the player's weapon and flash psprites for one game tic.
pub fn tick_psprites(gs: &mut GameState, cmd: TicCmd, level: Option<&Level>) {
    if !gs.player.is_dead() {
        ensure_player_mobj_state(gs);
    }
    if gs.player.psprites[psprite_slots::WEAPON].state == StateNum::NULL && !gs.player.is_dead() {
        setup_psprites(&mut gs.player);
    }
    if !gs.player.is_dead() {
        apply_pending_weapon_change(gs, cmd);
    }
    // Vanilla order: `ps_weapon` (0) before `ps_flash` (1), so a flash the
    // weapon state starts this tic is already one tic shorter when drawn.
    tick_psprite_slot(gs, psprite_slots::WEAPON, cmd, level);
    tick_psprite_slot(gs, psprite_slots::FLASH, cmd, level);
    // End of vanilla `P_MovePsprites`: the flash is drawn where the weapon is.
    let weapon = gs.player.psprites[psprite_slots::WEAPON];
    gs.player.psprites[psprite_slots::FLASH].sx = weapon.sx;
    gs.player.psprites[psprite_slots::FLASH].sy = weapon.sy;
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Returns `true` if the ready weapon has enough ammo for one shot
/// (vanilla `P_CheckAmmo`'s test, using the live weapon and Misc tables).
///
/// Always `true` for weapons whose ammo type is `am_noammo` (fist, chainsaw).
#[must_use]
pub fn player_can_fire(gs: &GameState) -> bool {
    crate::weapon_fire::has_ammo(&gs.player, gs.player.weapon)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::{Mobj, flags};
    use crate::player::{PlayerState, psprite_slots};
    use crate::state::GameState;
    use crate::states::ids;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::weapons::{AmmoType, WeaponType};
    use doom_types::{Bam, Fixed16_16};
    use doom_types::{TicCmd, bt};

    /// Build a minimal `GameState` with a live player Mobj at the origin.
    ///
    /// Mirrors the pattern used in `actions.rs` tests.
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
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    fn cmd_with_buttons(buttons: u8) -> TicCmd {
        TicCmd {
            buttons,
            ..Default::default()
        }
    }

    fn ready_player_psprites(gs: &mut GameState) {
        setup_psprites(&mut gs.player);
        for _ in 0..24 {
            tick_psprites(gs, TicCmd::default(), None);
        }
    }

    fn count_mobjs_of_kind(gs: &GameState, kind: MobjKind) -> usize {
        gs.mobjslab
            .iter_handles()
            .filter_map(|handle| gs.mobjslab.get(handle))
            .filter(|mo| mo.kind == kind)
            .count()
    }

    fn flash_state(gs: &GameState) -> StateNum {
        gs.player.psprites[psprite_slots::FLASH].state
    }

    #[test]
    fn a_fire_pistol_uses_one_bullet_and_sets_the_table_flash() {
        let mut gs = make_game_state();
        let before = gs.player.ammo(AmmoType::Bullets as usize);
        a_fire_pistol(&mut gs, TicCmd::default(), None);
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), before - 1);
        assert_eq!(flash_state(&gs), StateNum(ids::S_PISTOLFLASH));
        let mobj_state = gs.mobjslab.get(gs.player.handle).map(|mo| mo.state);
        assert_eq!(mobj_state, Some(StateNum(ids::S_PLAY_ATK2)));
    }

    /// The sounds the player's mobj queued.
    fn player_sounds(gs: &GameState) -> Vec<SfxId> {
        let player = gs.player.handle;
        gs.sound
            .sound_queue
            .iter()
            .filter(|r| r.origin_handle() == Some(player))
            .map(crate::sound_prop::SoundRequest::sfx)
            .collect()
    }

    #[test]
    fn hitscan_weapons_play_their_vanilla_sounds() {
        for (fire, sfx) in [
            (
                a_fire_pistol as fn(&mut GameState, TicCmd, Option<&Level>),
                SfxId::PISTOL,
            ),
            (a_fire_shotgun, SfxId::SHOTGN),
            (a_fire_shotgun2, SfxId::DSHTGN),
            (a_fire_cgun, SfxId::PISTOL),
        ] {
            let mut gs = make_game_state();
            gs.player.give_ammo(AmmoType::Shells as usize, 4);
            fire(&mut gs, TicCmd::default(), None);
            assert_eq!(player_sounds(&gs).first(), Some(&sfx));
        }
    }

    #[test]
    fn missile_weapons_leave_the_sound_to_the_missile() {
        let mut gs = make_game_state();
        gs.player.give_ammo(AmmoType::Rockets as usize, 2);
        gs.player.give_ammo(AmmoType::Cells as usize, 40);
        a_fire_missile(&mut gs, TicCmd::default(), None);
        a_fire_plasma(&mut gs, TicCmd::default(), None);
        assert_eq!(player_sounds(&gs), Vec::<SfxId>::new());
        let launched: Vec<SfxId> = gs
            .sound
            .sound_queue
            .iter()
            .map(crate::sound_prop::SoundRequest::sfx)
            .collect();
        assert_eq!(launched, vec![SfxId::RLAUNC, SfxId::PLASMA]);
        a_bfg_sound(&mut gs);
        assert_eq!(player_sounds(&gs), vec![SfxId::BFG]);
    }

    #[test]
    fn melee_misses_play_only_the_chainsaw_whine() {
        let mut gs = make_game_state();
        a_punch(&mut gs, TicCmd::default(), None);
        assert_eq!(
            player_sounds(&gs),
            Vec::<SfxId>::new(),
            "a missed punch is silent"
        );
        a_saw(&mut gs, TicCmd::default(), None);
        assert_eq!(player_sounds(&gs), vec![SfxId::SAWFUL]);
    }

    #[test]
    fn chainsaw_revs_up_on_switch_and_idles_when_ready() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Chainsaw as usize] = true;
        ready_player_psprites(&mut gs);
        gs.sound.sound_queue.clear();
        gs.player.pending_weapon = Some(WeaponType::Chainsaw);
        let mut heard = Vec::new();
        for _ in 0..60 {
            tick_psprites(&mut gs, TicCmd::default(), None);
            heard.append(&mut player_sounds(&gs));
            gs.sound.sound_queue.clear();
        }
        assert_eq!(heard.first(), Some(&SfxId::SAWUP));
        assert!(heard.contains(&SfxId::SAWIDL), "{heard:?}");
    }

    #[test]
    fn fist_and_chainsaw_never_use_ammo() {
        let mut gs = make_game_state();
        let before = gs.player.ammo(AmmoType::Bullets as usize);
        gs.player.weapon = WeaponType::Fist;
        a_punch(&mut gs, TicCmd::default(), None);
        gs.player.weapon = WeaponType::Chainsaw;
        a_saw(&mut gs, TicCmd::default(), None);
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), before);
    }

    #[test]
    fn a_fire_shotgun_uses_one_shell_and_ssg_two() {
        let mut gs = make_game_state();
        gs.player.give_ammo(AmmoType::Shells as usize, 10);
        gs.player.weapon = WeaponType::Shotgun;
        a_fire_shotgun(&mut gs, TicCmd::default(), None);
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), 9);
        assert_eq!(flash_state(&gs), StateNum(ids::S_SGUNFLASH1));
        gs.player.weapon = WeaponType::SuperShotgun;
        a_fire_shotgun2(&mut gs, TicCmd::default(), None);
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), 7);
        assert_eq!(flash_state(&gs), StateNum(ids::S_DSGUNFLASH1));
    }

    #[test]
    fn a_fire_bfg_uses_cells_per_shot_and_sets_no_flash() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Bfg;
        gs.player.give_ammo(AmmoType::Cells as usize, 100);
        a_fire_bfg(&mut gs, TicCmd::default(), None);
        let cells = u32::try_from(crate::tables::misc().bfg_cells_per_shot).unwrap_or(0);
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), 100 - cells);
        assert_eq!(flash_state(&gs), StateNum::NULL, "A_FireBFG sets no flash");
        assert_eq!(count_mobjs_of_kind(&gs, MobjKind::BfgBall), 1);
    }

    #[test]
    fn a_fire_missile_uses_one_rocket_and_sets_no_flash() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::RocketLauncher;
        gs.player.give_ammo(AmmoType::Rockets as usize, 5);
        a_fire_missile(&mut gs, TicCmd::default(), None);
        assert_eq!(gs.player.ammo(AmmoType::Rockets as usize), 4);
        assert_eq!(flash_state(&gs), StateNum::NULL);
        assert_eq!(count_mobjs_of_kind(&gs, MobjKind::Rocket), 1);
    }

    #[test]
    fn a_gun_flash_sets_the_ready_weapons_flash_state() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::RocketLauncher;
        a_gun_flash(&mut gs, TicCmd::default(), None);
        assert_eq!(flash_state(&gs), StateNum(ids::S_MISSILEFLASH1));
        gs.player.weapon = WeaponType::Bfg;
        a_gun_flash(&mut gs, TicCmd::default(), None);
        assert_eq!(flash_state(&gs), StateNum(ids::S_BFGFLASH1));
    }

    #[test]
    fn a_fire_plasma_draws_the_flash_random_before_the_missile() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::PlasmaRifle;
        gs.player.give_ammo(AmmoType::Cells as usize, 10);
        // The first P_Random byte picks the flash frame, as in vanilla.
        let mut probe = gs.rng.clone();
        let first = probe.next_byte();
        a_fire_plasma(&mut gs, TicCmd::default(), None);
        let expected = if first & 1 == 0 {
            ids::S_PLASMAFLASH1
        } else {
            ids::S_PLASMAFLASH2
        };
        assert_eq!(flash_state(&gs), StateNum(expected));
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), 9);
    }

    #[test]
    fn a_fire_cgun_flash_follows_the_firing_frame() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Chaingun;
        gs.player.psprites[psprite_slots::WEAPON].state = StateNum(ids::S_CHAIN2);
        a_fire_cgun(&mut gs, TicCmd::default(), None);
        assert_eq!(flash_state(&gs), StateNum(ids::S_CHAINFLASH2));
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 49);
    }

    #[test]
    fn a_fire_cgun_with_no_bullets_does_nothing_but_the_sound() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Chaingun;
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        let rng_before = gs.rng.clone();
        a_fire_cgun(&mut gs, TicCmd::default(), None);
        assert_eq!(flash_state(&gs), StateNum::NULL);
        assert_eq!(format!("{:?}", gs.rng), format!("{rng_before:?}"));
    }

    #[test]
    fn trigger_with_too_few_cells_switches_instead_of_firing() {
        let mut gs = make_game_state();
        ready_player_psprites(&mut gs);
        gs.player.weapon = WeaponType::Bfg;
        gs.player.weapons[WeaponType::Bfg as usize] = true;
        gs.player.give_ammo(AmmoType::Cells as usize, 5);
        p_fire_weapon(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), 5);
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Pistol));
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum(ids::S_BFGDOWN)
        );
    }

    #[test]
    fn weapon_ready_does_not_lower_an_empty_weapon_until_the_trigger() {
        // Vanilla `A_WeaponReady` only lowers for a pending change or a dead
        // player; an empty gun waits for `P_CheckAmmo` at the trigger.
        let mut gs = make_game_state();
        ready_player_psprites(&mut gs);
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        tick_psprites(&mut gs, TicCmd::default(), None);
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum(ids::S_PISTOL)
        );
        assert_eq!(gs.player.pending_weapon, None);
    }

    #[test]
    fn lowering_a_dead_players_weapon_parks_it_at_the_bottom() {
        let mut gs = make_game_state();
        ready_player_psprites(&mut gs);
        gs.player.apply_damage(1000);
        drop_weapon(&mut gs);
        let lowering = gs.player.psprites[psprite_slots::WEAPON].state;
        assert_eq!(lowering, weapon_info(WeaponType::Pistol).downstate);
        for _ in 0..40 {
            a_lower(&mut gs);
        }
        let weapon = gs.player.psprites[psprite_slots::WEAPON];
        // Vanilla `A_Lower` under `PST_DEAD`: no S_NULL and no raise.
        assert_eq!(weapon.state, lowering);
        assert_eq!(weapon.sy, WEAPON_BOTTOM);
        assert_eq!(gs.player.weapon, WeaponType::Pistol);
    }

    #[test]
    fn flash_psprite_follows_the_weapon_position() {
        let mut gs = make_game_state();
        ready_player_psprites(&mut gs);
        gs.player.psprites[psprite_slots::WEAPON].sx = 7;
        tick_psprites(&mut gs, TicCmd::default(), None);
        let weapon = gs.player.psprites[psprite_slots::WEAPON];
        let flash = gs.player.psprites[psprite_slots::FLASH];
        assert_eq!((flash.sx, flash.sy), (weapon.sx, weapon.sy));
    }

    #[test]
    fn player_can_fire_returns_false_when_no_ammo() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Pistol;
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        assert!(!player_can_fire(&gs));
    }

    #[test]
    fn player_can_fire_returns_true_for_fist_always() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Fist;
        gs.player.set_ammo(AmmoType::Bullets as usize, 0);
        assert!(player_can_fire(&gs));
    }

    // -----------------------------------------------------------------------
    // Additional: player_can_fire with chainsaw always true
    // -----------------------------------------------------------------------

    #[test]
    fn player_can_fire_chainsaw_always_true() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Chainsaw;
        let _ = gs.player.use_ammo(AmmoType::Bullets as usize, 200);
        assert!(player_can_fire(&gs), "chainsaw must always be fireable");
    }

    #[test]
    fn setup_psprites_starts_with_weapon_raise_state() {
        let mut gs = make_game_state();

        setup_psprites(&mut gs.player);

        let weapon = gs.player.psprites[psprite_slots::WEAPON];
        assert_eq!(
            weapon.state,
            crate::mobj::StateNum(ids::S_PISTOLUP),
            "setup must begin by raising the ready weapon from the bottom"
        );
        // Vanilla `P_BringUpWeapon` sets sy = WEAPONBOTTOM and immediately runs
        // A_Raise once (via P_SetPsprite), so the very first tic already steps
        // the weapon up by one RAISESPEED.
        assert_eq!(
            weapon.sy,
            WEAPON_BOTTOM - RAISE_SPEED,
            "weapon should start lowered, minus the immediate first A_Raise step"
        );
    }

    /// Pin the shotgun psprite fire chain tics/nextstate to vanilla `info.c`
    /// (`S_SGUN1..S_SGUN9`).  A wrong tic value anywhere in the pump/refire loop
    /// desyncs the shotgun cadence from vanilla demos.
    #[test]
    fn shotgun_fire_chain_tics_match_infoc() {
        // (state, tics, next_state) per chocolate-doom info.c:
        //   S_SGUN1 0/3 -> S_SGUN2, S_SGUN2 0/7 (A_FireShotgun) -> S_SGUN3,
        //   S_SGUN3 1/5 -> S_SGUN4, S_SGUN4 2/5 -> S_SGUN5, S_SGUN5 3/4 -> S_SGUN6,
        //   S_SGUN6 2/5 -> S_SGUN7, S_SGUN7 1/5 -> S_SGUN8, S_SGUN8 0/3 -> S_SGUN9,
        //   S_SGUN9 0/7 (A_ReFire) -> S_SGUN (ready).
        let expected: [(u16, i16, u16); 9] = [
            (ids::S_SGUN1, 3, ids::S_SGUN2),
            (ids::S_SGUN2, 7, ids::S_SGUN3),
            (ids::S_SGUN3, 5, ids::S_SGUN4),
            (ids::S_SGUN4, 5, ids::S_SGUN5),
            (ids::S_SGUN5, 4, ids::S_SGUN6),
            (ids::S_SGUN6, 5, ids::S_SGUN7),
            (ids::S_SGUN7, 5, ids::S_SGUN8),
            (ids::S_SGUN8, 3, ids::S_SGUN9),
            (ids::S_SGUN9, 7, ids::S_SGUN),
        ];
        for (state, tics, next) in expected {
            let entry = &crate::tables::states()[state as usize];
            assert_eq!(entry.tics, tics, "state {state} tics must match info.c");
            assert_eq!(
                entry.next_state,
                crate::mobj::StateNum(next),
                "state {state} nextstate must match info.c"
            );
        }
        // The full fire+pump+refire loop must sum to vanilla's 44 tics.
        let total: i32 = expected.iter().map(|(_, t, _)| i32::from(*t)).sum();
        assert_eq!(total, 44, "shotgun fire cycle must be 44 tics (vanilla)");
    }

    /// A held-attack shotgun must re-fire directly via `A_ReFire` on `S_SGUN9`
    /// (consuming a second shell 44 tics after the first shot) instead of
    /// dropping back through the ready state, which would add the ready->fire
    /// latency to every shot.
    #[test]
    fn held_shotgun_refires_after_vanilla_cycle() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Shotgun;
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.give_ammo(AmmoType::Shells as usize, 8);
        ready_player_psprites(&mut gs);
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum(ids::S_SGUN),
            "shotgun should be at ready after raising"
        );

        let attack = cmd_with_buttons(bt::BT_ATTACK);
        let before = gs.player.ammo(AmmoType::Shells as usize);

        // First shot: A_FireShotgun runs on S_SGUN2, 3 tics after leaving ready.
        for _ in 0..4 {
            tick_psprites(&mut gs, attack, None);
        }
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            before - 1,
            "first shell must be consumed as the fire state begins"
        );

        // Hold through the pump/refire loop; A_ReFire on S_SGUN9 must fire again.
        for _ in 0..44 {
            tick_psprites(&mut gs, attack, None);
        }
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            before - 2,
            "held attack must re-fire via A_ReFire, consuming a second shell"
        );
    }

    /// Vanilla `P_FireWeapon` checks ammo BEFORE entering the attack state
    /// (`if (!P_CheckAmmo(player)) return;`).  When `A_ReFire` pulls the trigger
    /// on the last shell, the gun must begin lowering to switch weapons the same
    /// tic — not enter the attack state (`S_SGUN1`) and discover the empty magazine
    /// several tics later, which would delay every out-of-ammo weapon switch (and
    /// the first shot of the replacement weapon) by the attack-state lead tics.
    #[test]
    fn refire_on_last_shell_begins_lower_immediately() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Shotgun;
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        // A fallback weapon to switch down to (pistol needs a bullet to be
        // selectable, but the switch is triggered regardless).
        gs.player.weapons[WeaponType::Pistol as usize] = true;
        gs.player.give_ammo(AmmoType::Bullets as usize, 20);
        // Exactly one shell: enough for the first shot, empty on the refire.
        gs.player.give_ammo(AmmoType::Shells as usize, 1);
        ready_player_psprites(&mut gs);

        let attack = cmd_with_buttons(bt::BT_ATTACK);
        // Fire the single shell (S_SGUN1 legitimately entered with ammo).
        for _ in 0..6 {
            tick_psprites(&mut gs, attack, None);
        }
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            0,
            "the one shell should have been consumed by the first shot"
        );
        // Hold through the pump loop until A_ReFire fires on the now-empty gun.
        // The empty refire must begin lowering (S_SGUNDOWN) the same tic — never
        // re-entering the shotgun attack chain (S_SGUN1) with zero shells.
        let mut began_lower = false;
        for _ in 0..60 {
            tick_psprites(&mut gs, attack, None);
            let st = gs.player.psprites[psprite_slots::WEAPON].state;
            if st == StateNum(ids::S_SGUNDOWN) {
                began_lower = true;
                break;
            }
            assert_ne!(
                st,
                StateNum(ids::S_SGUN1),
                "shotgun must not re-enter the attack state with no shells left"
            );
        }
        assert!(
            began_lower,
            "out-of-ammo refire must begin lowering the weapon (vanilla P_CheckAmmo)"
        );
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            0,
            "only the one shell should have been consumed (no extra empty fire)"
        );
        // Vanilla P_CheckAmmo does NOT reset refire (only A_ReFire's else-branch
        // does). The empty refire ran A_ReFire's IF-branch (refire++), so the
        // count must be carried into the replacement weapon — making its first
        // shot inaccurate, matching vanilla's spread P_Random draws.
        assert!(
            gs.player.refire > 0,
            "refire must survive the out-of-ammo switch (P_CheckAmmo must not zero it)"
        );
    }

    #[test]
    fn tick_psprites_raise_reaches_ready_state() {
        let mut gs = make_game_state();
        setup_psprites(&mut gs.player);

        for _ in 0..24 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        let weapon = gs.player.psprites[psprite_slots::WEAPON];
        assert_eq!(
            weapon.state,
            crate::mobj::StateNum(ids::S_PISTOL),
            "raising should settle on the ready state"
        );
        assert_eq!(weapon.sy, WEAPON_TOP, "ready weapon should be fully raised");
    }

    #[test]
    fn tick_psprites_attack_enters_fire_and_flash_states() {
        let mut gs = make_game_state();
        setup_psprites(&mut gs.player);
        for _ in 0..24 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_PISTOL1),
            "attack from ready should enter the pistol firing sequence"
        );

        // Vanilla A_FirePistol is on PISTOL2 (4 tics later); it starts the
        // muzzle-flash psprite when it runs.
        for _ in 0..4 {
            tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);
        }
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_PISTOL2),
            "the fire action runs on PISTOL2"
        );
        assert_eq!(
            gs.player.psprites[psprite_slots::FLASH].state,
            crate::mobj::StateNum(ids::S_PISTOLFLASH),
            "A_FirePistol should start the muzzle-flash psprite"
        );
        // P_MovePsprites ticks ps_weapon before ps_flash, so the flash the
        // weapon just started has already lost a tic this frame.
        let flash_tics = crate::tables::states()[ids::S_PISTOLFLASH as usize].tics;
        assert_eq!(
            gs.player.psprites[psprite_slots::FLASH].tics,
            i32::from(flash_tics) - 1
        );
    }

    #[test]
    fn pistol_attack_sets_player_attack_state_and_extra_light() {
        let mut gs = make_game_state();
        ready_player_psprites(&mut gs);

        // Fire, then advance to PISTOL2 where vanilla A_FirePistol runs and
        // starts the muzzle flash (A_Light1 sets extra_light).
        for _ in 0..5 {
            tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);
        }

        let player_mobj = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player mobj must exist");
        assert_eq!(
            player_mobj.state,
            crate::mobj::StateNum(ids::S_PLAY_ATK2),
            "pistol attack should leave the player mobj in the flash attack state"
        );
        assert_eq!(
            gs.player.extra_light, 1,
            "pistol flash should apply the first extra-light level"
        );
    }

    #[test]
    fn fist_attack_uses_player_attack_state_without_extra_light_and_ready_resets_both() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Fist;
        gs.player.weapons[WeaponType::Fist as usize] = true;
        ready_player_psprites(&mut gs);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);

        let player_mobj = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player mobj must exist");
        assert_eq!(
            player_mobj.state,
            crate::mobj::StateNum(ids::S_PLAY_ATK1),
            "melee attacks should put the player mobj into the primary attack state"
        );
        assert_eq!(
            gs.player.extra_light, 0,
            "melee attacks should not illuminate the scene"
        );

        for _ in 0..24 {
            tick_psprites(&mut gs, TicCmd::default(), None);
            if gs.player.psprites[psprite_slots::WEAPON].state
                == crate::mobj::StateNum(ids::S_PUNCH)
            {
                break;
            }
        }

        let player_mobj = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player mobj must still exist");
        assert_eq!(
            player_mobj.state,
            crate::mobj::StateNum(ids::S_PLAY),
            "returning to the ready loop should restore the normal player state"
        );
        assert_eq!(
            gs.player.extra_light, 0,
            "weapon ready should clear any lingering extra-light bonus"
        );
    }

    #[test]
    fn tick_psprites_weapon_change_lowers_then_raises_new_weapon() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.give_ammo(AmmoType::Shells as usize, 4);
        setup_psprites(&mut gs.player);
        for _ in 0..24 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_CHANGE | (2u8 << 3)), None);

        assert_eq!(
            gs.player.pending_weapon,
            Some(WeaponType::Shotgun),
            "weapon change should stage the requested weapon as pending"
        );
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_PISTOLDOWN),
            "switching should lower the current weapon first"
        );

        for _ in 0..48 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        assert_eq!(
            gs.player.weapon,
            WeaponType::Shotgun,
            "ready weapon should change only after the lower/raise transition"
        );
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_SGUN),
            "the new weapon should end in its ready state"
        );
    }

    #[test]
    fn tick_psprite_with_out_of_range_state_falls_back_to_null() {
        let mut gs = make_game_state();
        setup_psprites(&mut gs.player);
        // A state index past the end of STATES, with tics at 0 so this tic
        // transitions, must not panic and must clear the overlay.
        gs.player.psprites[psprite_slots::WEAPON].state = StateNum(u16::MAX);
        gs.player.psprites[psprite_slots::WEAPON].tics = 0;

        tick_psprite_slot(&mut gs, psprite_slots::WEAPON, TicCmd::default(), None);

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum::NULL
        );
    }

    #[test]
    fn plasma_attack_starts_flash_psprite() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::PlasmaRifle;
        gs.player.weapons[WeaponType::PlasmaRifle as usize] = true;
        gs.player.give_ammo(AmmoType::Cells as usize, 50);
        ready_player_psprites(&mut gs);

        let cells_before = gs.player.ammo(AmmoType::Cells as usize);
        let plasma_before = count_mobjs_of_kind(&gs, MobjKind::PlasmaBall);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_PLASMA1),
            "plasma attack should enter the first plasma fire state"
        );
        assert_ne!(
            gs.player.psprites[psprite_slots::FLASH].state,
            StateNum::NULL,
            "plasma attack should start a dedicated muzzle-flash psprite"
        );
        assert_eq!(
            gs.player.ammo(AmmoType::Cells as usize),
            cells_before - 1,
            "plasma attack should consume one cell on the firing tic"
        );
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::PlasmaBall),
            plasma_before + 1,
            "plasma attack should spawn a plasma ball on the firing tic"
        );
    }

    #[test]
    fn held_plasma_fires_a_second_shot_three_tics_later() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::PlasmaRifle;
        gs.player.weapons[WeaponType::PlasmaRifle as usize] = true;
        gs.player.give_ammo(AmmoType::Cells as usize, 50);
        ready_player_psprites(&mut gs);

        let cells_before = gs.player.ammo(AmmoType::Cells as usize);
        let plasma_before = count_mobjs_of_kind(&gs, MobjKind::PlasmaBall);
        let attack = cmd_with_buttons(bt::BT_ATTACK);

        // Vanilla: S_PLASMA1 fires and lasts 3 tics; S_PLASMA2's A_ReFire
        // then fires again while the trigger is held.
        tick_psprites(&mut gs, attack, None);
        for _ in 0..2 {
            tick_psprites(&mut gs, attack, None);
        }
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), cells_before - 1);
        tick_psprites(&mut gs, attack, None);

        assert_eq!(
            gs.player.ammo(AmmoType::Cells as usize),
            cells_before - 2,
            "held plasma should fire its second burst shot before returning to ready"
        );
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::PlasmaBall),
            plasma_before + 2,
            "held plasma should spawn a second plasma ball during the second firing state"
        );
    }

    #[test]
    fn chaingun_attack_cycle_fires_a_second_shot_before_returning_ready() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Chaingun;
        gs.player.weapons[WeaponType::Chaingun as usize] = true;
        gs.player.give_ammo(AmmoType::Bullets as usize, 50);
        ready_player_psprites(&mut gs);

        let bullets_before = gs.player.ammo(AmmoType::Bullets as usize);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);
        assert_eq!(
            gs.player.ammo(AmmoType::Bullets as usize),
            bullets_before - 1,
            "the first chaingun firing state should consume one bullet immediately"
        );

        for _ in 0..4 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        assert_eq!(
            gs.player.ammo(AmmoType::Bullets as usize),
            bullets_before - 2,
            "the second chaingun firing state should also fire before returning to ready"
        );
    }

    #[test]
    fn bfg_attack_delays_projectile_and_ammo_until_the_second_attack_state() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Bfg;
        gs.player.weapons[WeaponType::Bfg as usize] = true;
        gs.player.give_ammo(AmmoType::Cells as usize, 200);
        ready_player_psprites(&mut gs);

        let cells_before = gs.player.ammo(AmmoType::Cells as usize);
        let bfg_before = count_mobjs_of_kind(&gs, MobjKind::BfgBall);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_BFG1),
            "BFG attack should enter its windup state first"
        );
        assert_eq!(
            gs.player.ammo(AmmoType::Cells as usize),
            cells_before,
            "BFG windup should not consume ammo before the actual fire state"
        );
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::BfgBall),
            bfg_before,
            "BFG windup should not spawn the projectile yet"
        );

        // Vanilla: S_BFG1 (20 tics, A_BFGsound), S_BFG2 (10, A_GunFlash),
        // then S_BFG3 (A_FireBFG).
        for _ in 0..20 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_BFG2),
            "after the windup the BFG flashes first"
        );
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), cells_before);

        for _ in 0..10 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            crate::mobj::StateNum(ids::S_BFG3),
            "after the flash, the BFG should advance into the actual firing state"
        );
        assert_eq!(
            gs.player.ammo(AmmoType::Cells as usize),
            cells_before - 40,
            "the BFG should consume its 40 cells when the fire state begins"
        );
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::BfgBall),
            bfg_before + 1,
            "the BFG projectile should spawn when the fire state begins"
        );
    }

    #[test]
    fn super_shotgun_reload_sequence_queues_open_load_and_close_sounds() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::SuperShotgun;
        gs.player.weapons[WeaponType::SuperShotgun as usize] = true;
        gs.player.give_ammo(AmmoType::Shells as usize, 4);
        ready_player_psprites(&mut gs);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);
        gs.sound.sound_queue.clear();

        // Vanilla S_DSGUN1..10 tics 3,7,7,7,7,7,7,6,6,5: the open, load and
        // close actions start 24, 38 and 51 tics after the trigger.
        let reload = [SfxId::DBOPN, SfxId::DBLOAD, SfxId::DBCLS];
        let mut heard = Vec::new();
        for tic in 1..=60 {
            tick_psprites(&mut gs, TicCmd::default(), None);
            for request in gs.sound.sound_queue.drain(..) {
                if reload.contains(&request.sfx()) {
                    heard.push((tic, request.sfx()));
                }
            }
        }
        assert_eq!(
            heard,
            vec![(24, reload[0]), (38, reload[1]), (51, reload[2])]
        );
    }

    #[test]
    fn super_shotgun_empty_after_firing_lowers_at_reload_check() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::SuperShotgun;
        gs.player.weapons[WeaponType::SuperShotgun as usize] = true;
        gs.player.give_ammo(AmmoType::Shells as usize, 2);
        ready_player_psprites(&mut gs);

        tick_psprites(&mut gs, cmd_with_buttons(bt::BT_ATTACK), None);

        for _ in 0..17 {
            tick_psprites(&mut gs, TicCmd::default(), None);
        }

        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum(ids::S_DSGUNDOWN),
            "the super shotgun should begin lowering as soon as its reload check sees no shells left"
        );
        assert_eq!(
            gs.player.pending_weapon,
            Some(WeaponType::Pistol),
            "running the super shotgun dry should stage the next usable weapon"
        );
    }

    /// Regression (demo sync): the first shot of a burst held *across* the
    /// weapon raise must fire with `refire == 0` (accurate), exactly as vanilla
    /// `A_WeaponReady` — which never touches `refire`.  A previous version
    /// incremented `refire` whenever `attack_down` was already latched (the
    /// button held continuously through the raise), so the first `A_FirePistol`
    /// saw `refire == 1`, fired inaccurately, and drew two extra `P_SubRandom`
    /// bytes — shifting the per-tic RNG stream off the DEMO1 oracle.
    #[test]
    fn first_shot_of_held_burst_across_raise_keeps_refire_zero() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Pistol;
        gs.player.weapons[WeaponType::Pistol as usize] = true;
        setup_psprites(&mut gs.player); // weapon starts raising from the bottom

        let attack = cmd_with_buttons(bt::BT_ATTACK);
        let mut fired = false;
        // Hold the trigger through the entire raise; `attack_down` latches true
        // during the raise so the ready tic that finally fires has it set.
        for _ in 0..40 {
            tick_psprites(&mut gs, attack, None);
            if gs.player.psprites[psprite_slots::WEAPON].state == StateNum(ids::S_PISTOL1) {
                // Just left the ready state into the fire windup; `A_ReFire`
                // (on S_PISTOL4) has not run yet, so this is the pristine value
                // the first `A_FirePistol` will observe.
                assert_eq!(
                    gs.player.refire, 0,
                    "first held shot must fire with refire==0 (accurate), like vanilla A_WeaponReady"
                );
                fired = true;
                break;
            }
        }
        assert!(fired, "held pistol should fire from ready after raising");
    }

    /// Vanilla only looks at the trigger in `A_WeaponReady`, so letting go and
    /// pressing again during a rocket's recoil does not fire a second one.
    #[test]
    fn attack_down_only_changes_while_the_weapon_is_ready() {
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::RocketLauncher;
        gs.player.weapons[WeaponType::RocketLauncher as usize] = true;
        gs.player.give_ammo(AmmoType::Rockets as usize, 10);
        setup_psprites(&mut gs.player);
        let ready = weapon_info(WeaponType::RocketLauncher).readystate;
        let weapon_state = |gs: &GameState| gs.player.psprites[psprite_slots::WEAPON].state;
        let release = cmd_with_buttons(0);
        let attack = cmd_with_buttons(bt::BT_ATTACK);
        assert!(gs.player.attack_down, "a new player must let go first");
        for _ in 0..40 {
            tick_psprites(&mut gs, attack, None);
        }
        assert_eq!(weapon_state(&gs), ready, "held since spawn: no shot");
        tick_psprites(&mut gs, release, None);
        assert!(!gs.player.attack_down);

        tick_psprites(&mut gs, attack, None);
        assert_ne!(weapon_state(&gs), ready, "fires");
        while weapon_state(&gs) != ready {
            tick_psprites(&mut gs, release, None);
            if weapon_state(&gs) != ready {
                assert!(gs.player.attack_down, "still set during the attack");
            }
        }
    }

    /// Regression (demo sync): vanilla `A_WeaponReady` sways the weapon psprite
    /// each ready tic via `psp->sy = WEAPONTOP + FixedMul(player->bob, finesine[..])`.
    /// The resting `sy` (a fractional offset above WEAPONTOP) is frozen through
    /// the fire states and carried into the next lower/raise, where it sets the
    /// exact tic the weapon reaches the bottom — and thus the fire cadence.
    /// Omitting the bob pinned `sy` at WEAPONTOP and lowered one tic too slowly.
    #[test]
    fn weapon_ready_applies_movement_bob_to_resting_sy() {
        doom_types::Bam::init_trig_tables();
        let mut gs = make_game_state();
        gs.player.weapon = WeaponType::Pistol;
        gs.player.weapons[WeaponType::Pistol as usize] = true;
        ready_player_psprites(&mut gs);
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].state,
            StateNum(ids::S_PISTOL),
            "precondition: weapon is at the ready state"
        );

        // Zero movement bob: the weapon rests exactly at WEAPONTOP.
        gs.player.bob = 0;
        gs.stats.level_time = 1;
        tick_psprites(&mut gs, TicCmd::default(), None);
        assert_eq!(
            gs.player.psprites[psprite_slots::WEAPON].sy,
            WEAPON_TOP,
            "with zero bob the ready weapon must rest exactly at WEAPONTOP"
        );

        // Full movement bob at a positive-finesine tic: the weapon sways down,
        // so the resting sy sits strictly below WEAPONTOP (larger fixed-point y).
        gs.player.bob = 0x0010_0000; // MAXBOB
        gs.stats.level_time = 1; // angle = (128*1)&8191 = 128, finesine[128] > 0
        tick_psprites(&mut gs, TicCmd::default(), None);
        assert!(
            gs.player.psprites[psprite_slots::WEAPON].sy > WEAPON_TOP,
            "movement bob must sway the resting weapon below WEAPONTOP (sy > WEAPON_TOP)"
        );
    }
}
