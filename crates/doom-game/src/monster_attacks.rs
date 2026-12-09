//! Vanilla ports of the monster action functions that drive the Doom II
//! bestiary and the episode bosses (`p_enemy.c`).
//!
//! Every function here is a line-for-line port of the Chocolate Doom code
//! pointer of the same name. Ordering of `P_Random` draws, `P_SpawnMobj`
//! calls (each of which draws `lastlook`) and state transitions follows the C
//! source exactly, because all of these sit on the playsim RNG stream that
//! demo sync depends on.
//!
//! The state chains that call these actions live in [`crate::states`] and are
//! checked against vanilla `info.c` by the chain-parity test in
//! `tests/vanilla_monster_chains.rs`.

use doom_map::Level;
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, Fixed16_16};

use crate::actions::{
    a_chase, a_face_target, a_fall, get_existing_target, p_check_melee_range, sight_or_local,
};
use crate::geom::{fine_cosine, fine_sine, fixed_mul, p_aprox_distance, r_point_to_angle2};
use crate::mobj::{MobjHandle, StateNum, flags};
use crate::sound_prop::{ActorSfx, SoundRequest};
use crate::state::GameState;
use crate::states::ids;

/// `FRACUNIT` as a raw 16.16 value.
const FRACUNIT: i32 = 1 << 16;
/// Mancubus fireball spread (`FATSPREAD = ANG90/8`).
const FATSPREAD: u32 = 0x4000_0000 / 8;
/// Revenant tracer turn rate per adjustment (`TRACEANGLE`).
const TRACEANGLE: u32 = 0x0c00_0000;
/// Lost-soul charge speed (`SKULLSPEED = 20*FRACUNIT`).
const SKULLSPEED: i32 = 20 * FRACUNIT;
/// Largest thing radius, used to widen blockmap searches (`MAXRADIUS`).
const MAXRADIUS: i32 = 32 * FRACUNIT;
/// `MAPBLOCKSHIFT = FRACBITS + 7` (128-unit blockmap cells).
const MAPBLOCKSHIFT: i32 = 16 + 7;
/// `EV_DoFloor` floor speed (`FLOORSPEED = FRACUNIT`).
const FLOORSPEED: Fixed16_16 = Fixed16_16(FRACUNIT);
/// Vanilla `xspeed[]`/`yspeed[]` (`p_enemy.c`), indexed by `dirtype_t`.
const XSPEED: [i32; 8] = [FRACUNIT, 47000, 0, -47000, -FRACUNIT, -47000, 0, 47000];
/// See [`XSPEED`].
const YSPEED: [i32; 8] = [0, 47000, FRACUNIT, 47000, 0, -47000, -FRACUNIT, -47000];

/// Queue a fixed sound emitted by `handle` (vanilla `S_StartSound(mo, sfx)`).
fn start_sound(gs: &mut GameState, handle: MobjHandle, sfx: ActorSfx) {
    if let Some(mo) = gs.mobjslab.get(handle) {
        let (x, y) = (mo.x, mo.y);
        gs.sound
            .sound_queue
            .push(SoundRequest::ActorSfx(sfx, handle, x, y));
    }
}

/// Vanilla `P_SetMobjState`, removing the actor when it reaches `S_NULL`.
fn set_state(gs: &mut GameState, handle: MobjHandle, state: u16, level: Option<&Level>) {
    if !crate::tic::p_set_mobj_state(gs, handle, StateNum(state), level) {
        gs.mobjslab.unset_thing_position(handle);
        gs.mobjslab.free(handle);
    }
}

/// `actor->info->speed` for a missile kind, as raw 16.16.
fn missile_speed(kind: MobjKind) -> i32 {
    crate::projectile::projectile_info(kind).map_or(0, |i| i.speed.raw())
}

/// Re-aim a freshly spawned missile along its (adjusted) `angle`:
/// `momx = FixedMul(speed, finecosine[an]); momy = FixedMul(speed, finesine[an])`.
fn reaim_missile(gs: &mut GameState, missile: MobjHandle, angle: u32) {
    if let Some(mo) = gs.mobjslab.get_mut(missile) {
        let speed = missile_speed(mo.kind);
        mo.angle = Bam(angle);
        mo.momx = Fixed16_16::from_raw(fixed_mul(speed, fine_cosine(angle)));
        mo.momy = Fixed16_16::from_raw(fixed_mul(speed, fine_sine(angle)));
    }
}

// ---------------------------------------------------------------------------
// Sounds-only and chase wrappers
// ---------------------------------------------------------------------------

/// `A_Pain`: play the actor's pain sound (no RNG).
pub(crate) fn a_pain(gs: &mut GameState, handle: MobjHandle) {
    if let Some(mo) = gs.mobjslab.get(handle) {
        let (kind, x, y) = (mo.kind, mo.x, mo.y);
        gs.sound
            .sound_queue
            .push(SoundRequest::MonsterPain(kind, handle, x, y));
    }
}

/// `A_Metal`: Cyberdemon footstep, then `A_Chase`.
pub(crate) fn a_metal(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    start_sound(gs, handle, ActorSfx::Metal);
    a_chase(gs, handle, level);
}

/// `A_BabyMetal`: Arachnotron footstep, then `A_Chase`.
pub(crate) fn a_baby_metal(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    start_sound(gs, handle, ActorSfx::BabyWalk);
    a_chase(gs, handle, level);
}

/// `A_Hoof`: Cyberdemon hoof step, then `A_Chase`.
pub(crate) fn a_hoof(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    start_sound(gs, handle, ActorSfx::Hoof);
    a_chase(gs, handle, level);
}

// ---------------------------------------------------------------------------
// Refire (chaingunner / spider / arachnotron)
// ---------------------------------------------------------------------------

/// Shared body of `A_CPosRefire` / `A_SpidRefire`: keep firing unless the
/// target died or left line of sight; `threshold` is the `P_Random()` cutoff
/// below which the monster keeps firing unconditionally.
fn refire(gs: &mut GameState, handle: MobjHandle, threshold: u8, level: Option<&Level>) {
    a_face_target(gs, handle);
    if gs.p_random() < threshold {
        return;
    }
    let target = gs
        .mobjslab
        .get(handle)
        .map_or(MobjHandle::NULL, |m| m.target);
    let alive = gs.mobjslab.get(target).is_some_and(|t| t.health > 0);
    if target == MobjHandle::NULL || !alive || !sight_or_local(gs, handle, target, level) {
        let see = gs.mobjslab.get(handle).map_or(0, |m| {
            crate::tables::mobjinfo()[m.kind as usize].see_state.0
        });
        set_state(gs, handle, see, level);
    }
}

/// `A_CPosRefire`: chaingunner keeps firing 40/256 of the time regardless.
pub(crate) fn a_cpos_refire(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_CPosRefire");
    refire(gs, handle, 40, level);
}

/// `A_SpidRefire`: spider/arachnotron keep firing 10/256 of the time regardless.
pub(crate) fn a_spid_refire(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_SpidRefire");
    refire(gs, handle, 10, level);
}

// ---------------------------------------------------------------------------
// Missile attacks
// ---------------------------------------------------------------------------

/// `A_HeadAttack`: cacodemon bite in melee range, otherwise a fireball.
pub(crate) fn a_head_attack(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_HeadAttack");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    if p_check_melee_range(gs, handle, level) {
        let damage = (i32::from(gs.p_random()) % 6 + 1) * 10;
        crate::combat::damage_mobj(gs, target, handle, damage);
        return;
    }
    crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::CacoFireball);
}

/// `A_BruisAttack`: baron / hell knight claw in melee range, else a plasma ball.
/// Note vanilla does **not** face the target here (the preceding
/// `A_FaceTarget` states do).
pub(crate) fn a_bruis_attack(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_BruisAttack");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    if p_check_melee_range(gs, handle, level) {
        start_sound(gs, handle, ActorSfx::Claw);
        let damage = (i32::from(gs.p_random()) % 8 + 1) * 10;
        crate::combat::damage_mobj(gs, target, handle, damage);
        return;
    }
    crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::BaronBall);
}

/// `A_CyberAttack`: one rocket per call (the state chain fires three).
pub(crate) fn a_cyber_attack(gs: &mut GameState, handle: MobjHandle) {
    let _rng = crate::random::rng_ctx("A_CyberAttack");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::Rocket);
}

/// `A_BspiAttack`: arachnotron plasma bolt.
pub(crate) fn a_bspi_attack(gs: &mut GameState, handle: MobjHandle) {
    let _rng = crate::random::rng_ctx("A_BspiAttack");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::ArachPlaz);
}

/// `A_SkelMissile`: revenant homing missile, spawned 16 units higher and
/// pre-stepped one tic along its path, homing on the current target.
pub(crate) fn a_skel_missile(gs: &mut GameState, handle: MobjHandle) {
    let _rng = crate::random::rng_ctx("A_SkelMissile");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.z += Fixed16_16::from_int(16);
    }
    let missile = crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::Tracer);
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.z -= Fixed16_16::from_int(16);
    }
    if let Some(m) = missile.and_then(|h| gs.mobjslab.get_mut(h)) {
        m.x += m.momx;
        m.y += m.momy;
        m.tracer = target;
    }
}

/// `A_Tracer`: every fourth game tic, leave a puff + smoke trail and steer the
/// revenant missile toward its `tracer`.
pub(crate) fn a_tracer(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_Tracer");
    if gs.tic_num & 3 != 0 {
        return;
    }
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (x, y, z, momx, momy) = (mo.x, mo.y, mo.z, mo.momx, mo.momy);

    // Spawn a puff of smoke behind the rocket.
    crate::combat::p_spawn_puff(
        gs,
        level,
        x.raw(),
        y.raw(),
        z.raw(),
        crate::combat::MISSILERANGE.raw(),
    );
    let smoke = crate::spawn::p_spawn_mobj(gs, level, x - momx, y - momy, z, MobjKind::SmokeTrail);
    let r = i16::from(gs.p_random() & 3);
    if let Some(th) = gs.mobjslab.get_mut(smoke) {
        th.momz = Fixed16_16::from_raw(FRACUNIT);
        th.tics -= r;
        if th.tics < 1 {
            th.tics = 1;
        }
    }

    // Adjust direction toward a live tracer target.
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (dest, angle, z, momz) = (mo.tracer, mo.angle.0, mo.z, mo.momz);
    let Some(d) = gs.mobjslab.get(dest) else {
        return;
    };
    if d.health <= 0 {
        return;
    }
    let (dx, dy, dz) = (d.x, d.y, d.z);
    let exact = r_point_to_angle2(x.raw(), y.raw(), dx.raw(), dy.raw());
    let angle = steer_toward(angle, exact);
    let speed = missile_speed(MobjKind::Tracer);
    let dist = (p_aprox_distance((dx - x).raw(), (dy - y).raw()) / speed).max(1);
    let slope = (dz.raw() + 40 * FRACUNIT - z.raw()) / dist;
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.angle = Bam(angle);
        mo.momx = Fixed16_16::from_raw(fixed_mul(speed, fine_cosine(angle)));
        mo.momy = Fixed16_16::from_raw(fixed_mul(speed, fine_sine(angle)));
        mo.momz = if slope < momz.raw() {
            momz - Fixed16_16::from_raw(FRACUNIT / 8)
        } else {
            momz + Fixed16_16::from_raw(FRACUNIT / 8)
        };
    }
}

/// `A_Tracer`'s turn step: rotate `angle` by at most [`TRACEANGLE`] toward
/// `exact`, snapping onto `exact` when the step would overshoot it.
#[must_use]
pub const fn steer_toward(angle: u32, exact: u32) -> u32 {
    if exact == angle {
        return angle;
    }
    if exact.wrapping_sub(angle) > 0x8000_0000 {
        let a = angle.wrapping_sub(TRACEANGLE);
        if exact.wrapping_sub(a) < 0x8000_0000 {
            exact
        } else {
            a
        }
    } else {
        let a = angle.wrapping_add(TRACEANGLE);
        if exact.wrapping_sub(a) > 0x8000_0000 {
            exact
        } else {
            a
        }
    }
}

/// `A_SkelWhoosh`: revenant wind-up swing sound.
pub(crate) fn a_skel_whoosh(gs: &mut GameState, handle: MobjHandle) {
    if get_existing_target(gs, handle).is_none() {
        return;
    }
    a_face_target(gs, handle);
    start_sound(gs, handle, ActorSfx::SkelSwing);
}

/// `A_SkelFist`: revenant punch when in melee range.
pub(crate) fn a_skel_fist(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_SkelFist");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    if p_check_melee_range(gs, handle, level) {
        let damage = (i32::from(gs.p_random()) % 10 + 1) * 6;
        start_sound(gs, handle, ActorSfx::SkelPunch);
        crate::combat::damage_mobj(gs, target, handle, damage);
    }
}

/// `A_FatRaise`: mancubus wind-up.
pub(crate) fn a_fat_raise(gs: &mut GameState, handle: MobjHandle) {
    a_face_target(gs, handle);
    start_sound(gs, handle, ActorSfx::MancubusAttack);
}

/// Which `A_FatAttack*` volley to fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FatVolley {
    /// `A_FatAttack1`: turn `+FATSPREAD`, shots at `0` and `+FATSPREAD`.
    First,
    /// `A_FatAttack2`: turn `-FATSPREAD`, shots at `0` and `-2*FATSPREAD`.
    Second,
    /// `A_FatAttack3`: no turn, shots at `-FATSPREAD/2` and `+FATSPREAD/2`.
    Third,
}

/// `A_FatAttack1/2/3`: one two-fireball mancubus volley.
///
/// Vanilla fires even with no target (`P_SubstNullMobj` aims at a dummy at the
/// origin); doom-rs requires an existing target, which every caller has.
pub(crate) fn a_fat_attack(gs: &mut GameState, handle: MobjHandle, volley: FatVolley) {
    let _rng = crate::random::rng_ctx("A_FatAttack");
    a_face_target(gs, handle);
    let (turn, first_extra, second_extra): (u32, Option<u32>, u32) = match volley {
        FatVolley::First => (FATSPREAD, None, FATSPREAD),
        FatVolley::Second => (
            0u32.wrapping_sub(FATSPREAD),
            None,
            0u32.wrapping_sub(FATSPREAD * 2),
        ),
        FatVolley::Third => (0, Some(0u32.wrapping_sub(FATSPREAD / 2)), FATSPREAD / 2),
    };
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.angle = Bam(mo.angle.0.wrapping_add(turn));
    }
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    let first = crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::FatShot);
    if let (Some(off), Some(h)) = (first_extra, first) {
        let a = gs
            .mobjslab
            .get(h)
            .map_or(0, |m| m.angle.0)
            .wrapping_add(off);
        reaim_missile(gs, h, a);
    }
    if let Some(h) = crate::projectile::p_spawn_missile(gs, handle, target, MobjKind::FatShot) {
        let a = gs
            .mobjslab
            .get(h)
            .map_or(0, |m| m.angle.0)
            .wrapping_add(second_extra);
        reaim_missile(gs, h, a);
    }
}

// ---------------------------------------------------------------------------
// Lost soul / pain elemental
// ---------------------------------------------------------------------------

/// `A_SkullAttack`: launch a lost soul at its target at `SKULLSPEED`.
pub(crate) fn a_skull_attack(gs: &mut GameState, handle: MobjHandle) {
    let _rng = crate::random::rng_ctx("A_SkullAttack");
    let Some(dest) = get_existing_target(gs, handle) else {
        return;
    };
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.flags |= flags::MF_SKULLFLY;
    }
    start_sound(gs, handle, ActorSfx::SkullAttack);
    a_face_target(gs, handle);
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (an, x, y, z) = (mo.angle.0, mo.x.raw(), mo.y.raw(), mo.z.raw());
    let Some(d) = gs.mobjslab.get(dest) else {
        return;
    };
    let (dx, dy, dz, dh) = (d.x.raw(), d.y.raw(), d.z.raw(), d.height.raw());
    let dist = (p_aprox_distance(dx - x, dy - y) / SKULLSPEED).max(1);
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.momx = Fixed16_16::from_raw(fixed_mul(SKULLSPEED, fine_cosine(an)));
        mo.momy = Fixed16_16::from_raw(fixed_mul(SKULLSPEED, fine_sine(an)));
        mo.momz = Fixed16_16::from_raw((dz + (dh >> 1) - z) / dist);
    }
}

/// `A_PainShootSkull`: spit a lost soul out along `angle`, unless more than 20
/// are already on the level. A soul spawned inside a wall is killed at once.
fn a_pain_shoot_skull(gs: &mut GameState, handle: MobjHandle, angle: u32, level: Option<&Level>) {
    let count = gs
        .mobjslab
        .iter_handles()
        .filter(|h| {
            gs.mobjslab
                .get(*h)
                .is_some_and(|m| m.kind == MobjKind::LostSoul)
        })
        .count();
    if count > 20 {
        return;
    }
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (ax, ay, az, kind, target) = (mo.x, mo.y, mo.z, mo.kind, mo.target);
    let prestep = 4 * FRACUNIT
        + 3 * (crate::tables::mobjinfo()[kind as usize].radius.raw()
            + crate::tables::mobjinfo()[MobjKind::LostSoul as usize]
                .radius
                .raw())
            / 2;
    let x = ax + Fixed16_16::from_raw(fixed_mul(prestep, fine_cosine(angle)));
    let y = ay + Fixed16_16::from_raw(fixed_mul(prestep, fine_sine(angle)));
    let z = az + Fixed16_16::from_int(8);
    let skull = crate::spawn::p_spawn_mobj(gs, level, x, y, z, MobjKind::LostSoul);

    let fits = level
        .is_none_or(|lv| crate::movement::p_try_move_commit(&mut gs.mobjslab, skull, x, y, lv));
    if !fits {
        // Kill it immediately.
        crate::combat::damage_mobj(gs, skull, handle, 10000);
        return;
    }
    if let Some(s) = gs.mobjslab.get_mut(skull) {
        s.target = target;
    }
    a_skull_attack(gs, skull);
}

/// `A_PainAttack`: spit one lost soul straight ahead.
pub(crate) fn a_pain_attack(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_PainAttack");
    if get_existing_target(gs, handle).is_none() {
        return;
    }
    a_face_target(gs, handle);
    let angle = gs.mobjslab.get(handle).map_or(0, |m| m.angle.0);
    a_pain_shoot_skull(gs, handle, angle, level);
}

/// `A_PainDie`: fall, then spit three lost souls at 90/180/270 degrees.
pub(crate) fn a_pain_die(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_PainDie");
    a_fall(gs, handle);
    let angle = gs.mobjslab.get(handle).map_or(0, |m| m.angle.0);
    for quarter in 1..=3u32 {
        a_pain_shoot_skull(gs, handle, angle.wrapping_add(quarter * 0x4000_0000), level);
    }
}

// ---------------------------------------------------------------------------
// Arch-vile
// ---------------------------------------------------------------------------

/// `PIT_VileCheck`: is `thing` a raisable corpse touching `(tryx, tryy)` with
/// room to stand back up?
fn vile_check(
    gs: &mut GameState,
    thing: MobjHandle,
    tryx: i32,
    tryy: i32,
    level: Option<&Level>,
) -> bool {
    let Some(t) = gs.mobjslab.get(thing) else {
        return false;
    };
    if t.flags & flags::MF_CORPSE == 0 || t.tics != -1 {
        return false;
    }
    let info = &crate::tables::mobjinfo()[t.kind as usize];
    if info.raise_state == StateNum::NULL {
        return false;
    }
    let maxdist = info.radius.raw()
        + crate::tables::mobjinfo()[MobjKind::ArchVile as usize]
            .radius
            .raw();
    if (t.x.raw() - tryx).abs() > maxdist || (t.y.raw() - tryy).abs() > maxdist {
        return false;
    }
    let (x, y) = (t.x, t.y);
    if let Some(t) = gs.mobjslab.get_mut(thing) {
        t.momx = Fixed16_16::ZERO;
        t.momy = Fixed16_16::ZERO;
        t.height = Fixed16_16::from_raw(t.height.raw() << 2);
    }
    let check = level
        .is_none_or(|lv| crate::movement::p_check_position(&gs.mobjslab, thing, x, y, lv, false));
    if let Some(t) = gs.mobjslab.get_mut(thing) {
        t.height = Fixed16_16::from_raw(t.height.raw() >> 2);
    }
    check
}

/// Find the first raisable corpse in blockmap order around `(tryx, tryy)`,
/// exactly as vanilla's `P_BlockThingsIterator(PIT_VileCheck)` walk does.
fn find_vile_corpse(
    gs: &mut GameState,
    tryx: i32,
    tryy: i32,
    level: Option<&Level>,
) -> Option<MobjHandle> {
    let (orgx, orgy) = (gs.mobjslab.bmap_orgx(), gs.mobjslab.bmap_orgy());
    let xl = (tryx - orgx - MAXRADIUS * 2) >> MAPBLOCKSHIFT;
    let xh = (tryx - orgx + MAXRADIUS * 2) >> MAPBLOCKSHIFT;
    let yl = (tryy - orgy - MAXRADIUS * 2) >> MAPBLOCKSHIFT;
    let yh = (tryy - orgy + MAXRADIUS * 2) >> MAPBLOCKSHIFT;
    for bx in xl..=xh {
        for by in yl..=yh {
            let mut h = gs.mobjslab.block_things_head(bx, by);
            while h != MobjHandle::NULL {
                let next = gs.mobjslab.get(h).map_or(MobjHandle::NULL, |m| m.bnext);
                if vile_check(gs, h, tryx, tryy, level) {
                    return Some(h);
                }
                h = next;
            }
        }
    }
    None
}

/// `A_VileChase`: look one step ahead for a corpse to resurrect; otherwise
/// behave like `A_Chase`.
pub(crate) fn a_vile_chase(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_VileChase");
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let movedir = usize::from(mo.movedir);
    if movedir < 8 {
        let speed = crate::tables::mobjinfo()[mo.kind as usize].speed;
        let tryx = mo.x.raw().wrapping_add(speed.wrapping_mul(XSPEED[movedir]));
        let tryy = mo.y.raw().wrapping_add(speed.wrapping_mul(YSPEED[movedir]));
        if let Some(corpse) = find_vile_corpse(gs, tryx, tryy, level) {
            // Face the corpse without losing the real target.
            let temp = gs
                .mobjslab
                .get(handle)
                .map_or(MobjHandle::NULL, |m| m.target);
            if let Some(m) = gs.mobjslab.get_mut(handle) {
                m.target = corpse;
            }
            a_face_target(gs, handle);
            if let Some(m) = gs.mobjslab.get_mut(handle) {
                m.target = temp;
            }
            set_state(gs, handle, ids::S_VILE_HEAL1, level);
            start_sound(gs, corpse, ActorSfx::Slop);
            let kind = gs
                .mobjslab
                .get(corpse)
                .map_or(MobjKind::Trooper, |m| m.kind);
            let info = crate::tables::mobjinfo()[kind as usize];
            set_state(gs, corpse, info.raise_state.0, level);
            if let Some(c) = gs.mobjslab.get_mut(corpse) {
                // Vanilla quadruples the height again here (the famous
                // "ghost monster" source when the corpse had been crushed).
                c.height = Fixed16_16::from_raw(c.height.raw() << 2);
                c.flags = info.flags;
                c.health = info.spawn_health;
                c.target = MobjHandle::NULL;
            }
            return;
        }
    }
    a_chase(gs, handle, level);
}

/// `A_VileStart`: attack wind-up sound.
pub(crate) fn a_vile_start(gs: &mut GameState, handle: MobjHandle) {
    start_sound(gs, handle, ActorSfx::VileAttack);
}

/// `A_StartFire`: fire ignition sound, then `A_Fire`.
pub(crate) fn a_start_fire(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    start_sound(gs, handle, ActorSfx::FlameStart);
    a_fire(gs, handle, level);
}

/// `A_FireCrackle`: fire crackle sound, then `A_Fire`.
pub(crate) fn a_fire_crackle(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    start_sound(gs, handle, ActorSfx::Flame);
    a_fire(gs, handle, level);
}

/// `A_Fire`: keep the arch-vile fire 24 units in front of its victim while the
/// vile can still see the victim.
pub(crate) fn a_fire(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (dest, owner) = (mo.tracer, mo.target);
    let Some(d) = gs.mobjslab.get(dest) else {
        return;
    };
    let (dx, dy, dz, an) = (d.x, d.y, d.z, d.angle.0);
    // `P_SubstNullMobj(actor->target)`: with no owner the sight check runs
    // from a dummy at the origin; a missing owner is treated as no sight.
    if gs.mobjslab.get(owner).is_none() || !sight_or_local(gs, owner, dest, level) {
        return;
    }
    gs.mobjslab.unset_thing_position(handle);
    if let Some(f) = gs.mobjslab.get_mut(handle) {
        f.x = dx + Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_cosine(an)));
        f.y = dy + Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_sine(an)));
        f.z = dz;
    }
    gs.mobjslab.set_thing_position(handle);
}

/// `A_VileTarget`: spawn the fire column on the target.
///
/// Reproduces vanilla's `P_SpawnMobj(target->x, target->x, ...)` typo (x used
/// for both coordinates); `A_Fire` immediately moves the fire into place.
pub(crate) fn a_vile_target(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_VileTarget");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    let Some(t) = gs.mobjslab.get(target) else {
        return;
    };
    let (tx, tz) = (t.x, t.z);
    let fog = crate::spawn::p_spawn_mobj(gs, level, tx, tx, tz, MobjKind::VileFire);
    if let Some(v) = gs.mobjslab.get_mut(handle) {
        v.tracer = fog;
    }
    if let Some(f) = gs.mobjslab.get_mut(fog) {
        f.target = handle;
        f.tracer = target;
    }
    a_fire(gs, fog, level);
}

/// `A_VileAttack`: 20 direct damage, a vertical launch, and a 70-point blast
/// centred on the fire between the vile and its victim.
pub(crate) fn a_vile_attack(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_VileAttack");
    let Some(target) = get_existing_target(gs, handle) else {
        return;
    };
    a_face_target(gs, handle);
    if !sight_or_local(gs, handle, target, level) {
        return;
    }
    start_sound(gs, handle, ActorSfx::BarrelExplode);
    crate::combat::damage_mobj(gs, target, handle, 20);
    if let Some(t) = gs.mobjslab.get_mut(target) {
        let mass = crate::tables::mobjinfo()[t.kind as usize].mass.max(1);
        t.momz = Fixed16_16::from_raw(1000 * FRACUNIT / mass);
    }
    let Some(v) = gs.mobjslab.get(handle) else {
        return;
    };
    let (an, fire) = (v.angle.0, v.tracer);
    let Some(t) = gs.mobjslab.get(target) else {
        return;
    };
    let (tx, ty) = (t.x, t.y);
    if gs.mobjslab.get(fire).is_none() {
        return;
    }
    // Vanilla moves the fire without relinking it (it is MF_NOBLOCKMAP).
    if let Some(f) = gs.mobjslab.get_mut(fire) {
        f.x = tx - Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_cosine(an)));
        f.y = ty - Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_sine(an)));
    }
    crate::combat::p_radius_attack(gs, fire, handle, 70, level);
}

// ---------------------------------------------------------------------------
// BFG
// ---------------------------------------------------------------------------

/// `ANG90/40`: the angular step between the 40 BFG tracer rays.
const BFG_RAY_STEP: u32 = 0x4000_0000 / 40;

/// `A_BFGSpray` (`p_pspr.c`): when the BFG ball lands, fire 40 autoaim rays
/// from the player who shot it across a 90-degree fan centred on the ball's
/// flight angle. Each ray that finds a target leaves an `MT_EXTRABFG` flash
/// on it and deals 15d8 damage, credited to the player.
///
/// Vanilla dereferences `mo->target` unconditionally; a ball with no shooter
/// does nothing here.
pub(crate) fn a_bfg_spray(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let _rng = crate::random::rng_ctx("A_BFGSpray");
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (angle, shooter) = (mo.angle.0, mo.target);
    if gs.mobjslab.get(shooter).is_none() {
        return;
    }
    for i in 0..40u32 {
        let an = angle
            .wrapping_sub(0x4000_0000 / 2)
            .wrapping_add(BFG_RAY_STEP.wrapping_mul(i));
        // mo->target is the originator (player) of the missile.
        let aim = crate::combat::p_aim_line_attack(
            gs,
            shooter,
            Bam(an),
            Fixed16_16::from_int(16 * 64),
            level,
        );
        let Some(victim) = aim.linetarget else {
            continue;
        };
        let Some(v) = gs.mobjslab.get(victim) else {
            continue;
        };
        let (vx, vy, vz) = (v.x, v.y, v.z + Fixed16_16::from_raw(v.height.raw() >> 2));
        crate::spawn::p_spawn_mobj(gs, level, vx, vy, vz, MobjKind::BfgExtra);
        let damage: i32 = (0..15).map(|_| i32::from(gs.p_random() & 7) + 1).sum();
        crate::combat::damage_mobj(gs, victim, shooter, damage);
    }
}

// ---------------------------------------------------------------------------
// Boss deaths
// ---------------------------------------------------------------------------

/// What `A_BossDeath` does once every boss of the dying type is dead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BossDeathEffect {
    /// Nothing (not a boss map / not this map's boss type).
    None,
    /// `EV_DoFloor(tag 666, lowerFloorToLowest)`.
    LowerFloor666,
    /// `EV_DoFloor(tag 667, raiseToTexture)`.
    RaiseFloor667,
    /// `EV_DoDoor(tag 666, vld_blazeOpen)`.
    BlazeOpenDoor666,
    /// `G_ExitLevel()`.
    ExitLevel,
}

/// The game-version-dependent part of `A_BossDeath` / `CheckBossEnd`: which
/// effect killing the last `kind` on this map triggers.
///
/// `commercial` is Doom II; `ultimate` selects the Ultimate Doom (`exe_ultimate`
/// and later) boss rules, under which each episode only reacts to its own boss.
#[must_use]
pub const fn boss_death_effect(
    commercial: bool,
    ultimate: bool,
    episode: u8,
    map: u8,
    kind: MobjKind,
) -> BossDeathEffect {
    if commercial {
        return match (map, kind) {
            (7, MobjKind::Mancubus) => BossDeathEffect::LowerFloor666,
            (7, MobjKind::Arachnotron) => BossDeathEffect::RaiseFloor667,
            _ => BossDeathEffect::None,
        };
    }
    let boss_end = if ultimate {
        match episode {
            1 => map == 8 && matches!(kind, MobjKind::BaronOfHell),
            2 => map == 8 && matches!(kind, MobjKind::Cyberdemon),
            3 => map == 8 && matches!(kind, MobjKind::SpiderMastermind),
            4 => {
                (map == 6 && matches!(kind, MobjKind::Cyberdemon))
                    || (map == 8 && matches!(kind, MobjKind::SpiderMastermind))
            }
            _ => map == 8,
        }
    } else {
        map == 8 && !(matches!(kind, MobjKind::BaronOfHell) && episode != 1)
    };
    if !boss_end {
        return BossDeathEffect::None;
    }
    match (episode, map) {
        (1, _) | (4, 8) => BossDeathEffect::LowerFloor666,
        (4, 6) => BossDeathEffect::BlazeOpenDoor666,
        _ => BossDeathEffect::ExitLevel,
    }
}

/// Is any *other* mobj of `kind` still alive? (vanilla's thinker scan).
fn other_alive(gs: &GameState, handle: MobjHandle, kind: MobjKind) -> bool {
    gs.mobjslab.iter_handles().any(|h| {
        h != handle
            && gs
                .mobjslab
                .get(h)
                .is_some_and(|m| m.kind == kind && m.health > 0)
    })
}

/// `A_BossDeath`: when the last boss of the map's boss type dies, open the
/// exit (E1M8, E4M6, E4M8, MAP07) or end the level (E2M8, E3M8).
pub(crate) fn a_boss_death(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let Some(kind) = gs.mobjslab.get(handle).map(|m| m.kind) else {
        return;
    };
    let Some(map) = crate::phase::MapId::from_name(&gs.level_name) else {
        return;
    };
    let effect = boss_death_effect(
        map.is_doom2(),
        gs.ultimate_boss_rules,
        map.episode,
        map.map,
        kind,
    );
    if effect == BossDeathEffect::None {
        return;
    }
    // Make sure there is a player alive for victory.
    let player_alive = gs
        .mobjslab
        .get(gs.player.handle)
        .is_some_and(|p| p.health > 0);
    if !player_alive || other_alive(gs, handle, kind) {
        return;
    }
    match (effect, level) {
        (BossDeathEffect::LowerFloor666, Some(lv)) => {
            crate::specials::ev_floor_lower_to_lowest(gs, lv, 666, FLOORSPEED);
        }
        (BossDeathEffect::RaiseFloor667, Some(lv)) => {
            crate::specials::ev_floor_raise_by_texture(gs, lv, 667, FLOORSPEED);
        }
        (BossDeathEffect::BlazeOpenDoor666, Some(lv)) => {
            crate::linedef_dispatch::ev_do_door_by_tag(
                gs,
                lv,
                666,
                crate::linedef_dispatch::DoorBehavior::OpenStay,
                crate::linedef_dispatch::DoorSpeed::Blazing,
            );
        }
        (BossDeathEffect::ExitLevel, _) => {
            gs.exit_request = Some(crate::state::ExitRequest::Normal);
        }
        _ => {}
    }
}

/// `A_KeenDie`: fall, and when the last Commander Keen dies open tag 666.
pub(crate) fn a_keen_die(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    a_fall(gs, handle);
    let Some(kind) = gs.mobjslab.get(handle).map(|m| m.kind) else {
        return;
    };
    if other_alive(gs, handle, kind) {
        return;
    }
    if let Some(lv) = level {
        crate::linedef_dispatch::ev_do_door_by_tag(
            gs,
            lv,
            666,
            crate::linedef_dispatch::DoorBehavior::OpenStay,
            crate::linedef_dispatch::DoorSpeed::Normal,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::Mobj;
    use crate::player::PlayerState;
    use crate::state::ExitRequest;

    /// A game state with a live player at the origin.
    fn game(level_name: &str) -> GameState {
        Bam::init_trig_tables();
        let mut gs = GameState::new(level_name);
        gs.mobjslab.setup_blockmap(-1024, -1024, 16, 16);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
        mo.height = Fixed16_16::from_int(56);
        mo.radius = Fixed16_16::from_int(16);
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    /// Spawn `kind` at `(x, y)` with full `mobjinfo` defaults, targeting the player.
    fn spawn(gs: &mut GameState, kind: MobjKind, x: i32, y: i32) -> MobjHandle {
        let h = crate::spawn::p_spawn_mobj(
            gs,
            None,
            Fixed16_16::from_int(x),
            Fixed16_16::from_int(y),
            Fixed16_16::ZERO,
            kind,
        );
        let player = gs.player.handle;
        if let Some(m) = gs.mobjslab.get_mut(h) {
            m.target = player;
        }
        h
    }

    fn count(gs: &GameState, kind: MobjKind) -> usize {
        gs.mobjslab
            .iter_handles()
            .filter(|h| gs.mobjslab.get(*h).is_some_and(|m| m.kind == kind))
            .count()
    }

    fn of_kind(gs: &GameState, kind: MobjKind) -> Vec<MobjHandle> {
        gs.mobjslab
            .iter_handles()
            .filter(|h| gs.mobjslab.get(*h).is_some_and(|m| m.kind == kind))
            .collect()
    }

    fn state_of(gs: &GameState, h: MobjHandle) -> u16 {
        gs.mobjslab.get(h).expect("mobj must exist").state.0
    }

    fn health_of(gs: &GameState, h: MobjHandle) -> i32 {
        gs.mobjslab.get(h).expect("mobj must exist").health
    }

    fn queued_actor_sfx(gs: &GameState, sfx: ActorSfx) -> bool {
        gs.sound
            .sound_queue
            .iter()
            .any(|r| matches!(r, SoundRequest::ActorSfx(s, ..) if *s == sfx))
    }

    /// Point the RNG at the first index whose next draw satisfies `pred`.
    fn rng_where(gs: &mut GameState, pred: impl Fn(u8) -> bool) {
        for idx in 0..=255u32 {
            gs.rng.set_index(idx);
            if pred(gs.rng.clone().next_byte()) {
                return;
            }
        }
        panic!("no RNG index satisfies the predicate");
    }

    // --- steer_toward -------------------------------------------------------

    #[test]
    fn steer_toward_is_identity_when_on_course() {
        assert_eq!(steer_toward(0x1234_5678, 0x1234_5678), 0x1234_5678);
    }

    #[test]
    fn steer_toward_snaps_onto_a_close_heading() {
        assert_eq!(steer_toward(0, TRACEANGLE / 2), TRACEANGLE / 2);
        assert_eq!(
            steer_toward(0, 0u32.wrapping_sub(TRACEANGLE / 2)),
            0u32.wrapping_sub(TRACEANGLE / 2)
        );
    }

    #[test]
    fn steer_toward_turns_at_most_traceangle_each_way() {
        assert_eq!(steer_toward(0, 0x4000_0000), TRACEANGLE);
        assert_eq!(steer_toward(0, 0xC000_0000), 0u32.wrapping_sub(TRACEANGLE));
        // Wraps across angle 0 going counter-clockwise.
        assert_eq!(
            steer_toward(0xF000_0000, 0x1000_0000),
            0xF000_0000u32.wrapping_add(TRACEANGLE)
        );
    }

    // --- boss_death_effect --------------------------------------------------

    #[test]
    fn doom2_map07_bosses_lower_and_raise_floors() {
        use BossDeathEffect as E;
        assert_eq!(
            boss_death_effect(true, false, 1, 7, MobjKind::Mancubus),
            E::LowerFloor666
        );
        assert_eq!(
            boss_death_effect(true, false, 1, 7, MobjKind::Arachnotron),
            E::RaiseFloor667
        );
        assert_eq!(
            boss_death_effect(true, false, 1, 7, MobjKind::Cyberdemon),
            E::None
        );
        assert_eq!(
            boss_death_effect(true, false, 1, 8, MobjKind::Mancubus),
            E::None
        );
    }

    #[test]
    fn pre_ultimate_rules_fire_on_any_map_eight_boss_except_stray_barons() {
        use BossDeathEffect as E;
        assert_eq!(
            boss_death_effect(false, false, 1, 8, MobjKind::BaronOfHell),
            E::LowerFloor666
        );
        assert_eq!(
            boss_death_effect(false, false, 2, 8, MobjKind::BaronOfHell),
            E::None
        );
        assert_eq!(
            boss_death_effect(false, false, 2, 8, MobjKind::Cyberdemon),
            E::ExitLevel
        );
        assert_eq!(
            boss_death_effect(false, false, 3, 8, MobjKind::SpiderMastermind),
            E::ExitLevel
        );
        // 1.9 has no E4M6 special: the cyberdemon there does nothing.
        assert_eq!(
            boss_death_effect(false, false, 4, 6, MobjKind::Cyberdemon),
            E::None
        );
        assert_eq!(
            boss_death_effect(false, false, 1, 7, MobjKind::BaronOfHell),
            E::None
        );
    }

    #[test]
    fn ultimate_rules_tie_each_episode_to_its_own_boss() {
        use BossDeathEffect as E;
        assert_eq!(
            boss_death_effect(false, true, 1, 8, MobjKind::BaronOfHell),
            E::LowerFloor666
        );
        assert_eq!(
            boss_death_effect(false, true, 1, 8, MobjKind::Cyberdemon),
            E::None
        );
        assert_eq!(
            boss_death_effect(false, true, 2, 8, MobjKind::SpiderMastermind),
            E::None
        );
        assert_eq!(
            boss_death_effect(false, true, 2, 8, MobjKind::Cyberdemon),
            E::ExitLevel
        );
        assert_eq!(
            boss_death_effect(false, true, 3, 8, MobjKind::SpiderMastermind),
            E::ExitLevel
        );
        assert_eq!(
            boss_death_effect(false, true, 4, 6, MobjKind::Cyberdemon),
            E::BlazeOpenDoor666
        );
        assert_eq!(
            boss_death_effect(false, true, 4, 8, MobjKind::SpiderMastermind),
            E::LowerFloor666
        );
        assert_eq!(
            boss_death_effect(false, true, 4, 8, MobjKind::Cyberdemon),
            E::None
        );
        assert_eq!(
            boss_death_effect(false, true, 5, 8, MobjKind::Cyberdemon),
            E::ExitLevel
        );
    }

    #[test]
    fn boss_death_exits_e2m8_when_last_cyberdemon_dies() {
        let mut gs = game("E2M8");
        let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 500, 0);
        gs.mobjslab.get_mut(cyber).expect("cyber").health = 0;
        a_boss_death(&mut gs, cyber, None);
        assert_eq!(gs.exit_request, Some(ExitRequest::Normal));
    }

    #[test]
    fn boss_death_waits_for_every_boss_of_the_type() {
        let mut gs = game("E2M8");
        let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 500, 0);
        let _other = spawn(&mut gs, MobjKind::Cyberdemon, -500, 0);
        gs.mobjslab.get_mut(cyber).expect("cyber").health = 0;
        a_boss_death(&mut gs, cyber, None);
        assert_eq!(gs.exit_request, None);
    }

    #[test]
    fn boss_death_needs_a_living_player() {
        let mut gs = game("E3M8");
        let spider = spawn(&mut gs, MobjKind::SpiderMastermind, 500, 0);
        let player = gs.player.handle;
        gs.mobjslab.get_mut(player).expect("player").health = 0;
        a_boss_death(&mut gs, spider, None);
        assert_eq!(gs.exit_request, None);
    }

    #[test]
    fn boss_death_ignores_non_boss_maps_and_unknown_names() {
        for name in ["E2M7", "test"] {
            let mut gs = game(name);
            let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 500, 0);
            a_boss_death(&mut gs, cyber, None);
            assert_eq!(gs.exit_request, None, "{name}");
        }
    }

    // --- sounds -------------------------------------------------------------

    #[test]
    fn footstep_and_windup_pointers_queue_their_sounds() {
        let mut gs = game("MAP01");
        let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 500, 0);
        a_metal(&mut gs, cyber, None);
        a_hoof(&mut gs, cyber, None);
        let baby = spawn(&mut gs, MobjKind::Arachnotron, 300, 300);
        a_baby_metal(&mut gs, baby, None);
        let fatso = spawn(&mut gs, MobjKind::Mancubus, -300, 0);
        a_fat_raise(&mut gs, fatso);
        let vile = spawn(&mut gs, MobjKind::ArchVile, 0, 400);
        a_vile_start(&mut gs, vile);
        for sfx in [
            ActorSfx::Metal,
            ActorSfx::Hoof,
            ActorSfx::BabyWalk,
            ActorSfx::MancubusAttack,
            ActorSfx::VileAttack,
        ] {
            assert!(queued_actor_sfx(&gs, sfx), "{sfx:?} not queued");
        }
    }

    #[test]
    fn a_pain_queues_the_monster_pain_sound() {
        let mut gs = game("MAP01");
        let imp = spawn(&mut gs, MobjKind::Imp, 200, 0);
        a_pain(&mut gs, imp);
        assert!(gs.sound.sound_queue.iter().any(|r| matches!(
            r,
            SoundRequest::MonsterPain(MobjKind::Imp, h, ..) if *h == imp
        )));
    }

    // --- refire -------------------------------------------------------------

    #[test]
    fn cpos_refire_keeps_firing_on_a_low_roll() {
        let mut gs = game("MAP01");
        let cpos = spawn(&mut gs, MobjKind::Chaingunner, 200, 0);
        set_state(&mut gs, cpos, ids::S_CPOS_ATK4, None);
        let player = gs.player.handle;
        gs.mobjslab.get_mut(player).expect("player").health = 0;
        rng_where(&mut gs, |b| b < 40);
        a_cpos_refire(&mut gs, cpos, None);
        assert_eq!(state_of(&gs, cpos), ids::S_CPOS_ATK4);
    }

    #[test]
    fn cpos_refire_stops_when_the_target_is_dead() {
        let mut gs = game("MAP01");
        let cpos = spawn(&mut gs, MobjKind::Chaingunner, 200, 0);
        set_state(&mut gs, cpos, ids::S_CPOS_ATK4, None);
        let player = gs.player.handle;
        gs.mobjslab.get_mut(player).expect("player").health = 0;
        rng_where(&mut gs, |b| b >= 40);
        a_cpos_refire(&mut gs, cpos, None);
        assert_eq!(state_of(&gs, cpos), ids::S_CPOS_RUN1);
    }

    #[test]
    fn spid_refire_keeps_firing_at_a_live_visible_target() {
        let mut gs = game("MAP01");
        let spid = spawn(&mut gs, MobjKind::SpiderMastermind, 300, 0);
        set_state(&mut gs, spid, ids::S_SPID_ATK4, None);
        rng_where(&mut gs, |b| b >= 10);
        a_spid_refire(&mut gs, spid, None);
        assert_eq!(state_of(&gs, spid), ids::S_SPID_ATK4);
    }

    #[test]
    fn spid_refire_stops_without_a_target() {
        let mut gs = game("MAP01");
        let spid = spawn(&mut gs, MobjKind::SpiderMastermind, 300, 0);
        set_state(&mut gs, spid, ids::S_SPID_ATK4, None);
        gs.mobjslab.get_mut(spid).expect("spid").target = MobjHandle::NULL;
        rng_where(&mut gs, |b| b >= 10);
        a_spid_refire(&mut gs, spid, None);
        assert_eq!(state_of(&gs, spid), ids::S_SPID_RUN1);
    }

    // --- melee / missile ----------------------------------------------------

    #[test]
    fn head_attack_bites_in_melee_range() {
        let mut gs = game("MAP01");
        let caco = spawn(&mut gs, MobjKind::Cacodemon, 40, 0);
        let player = gs.player.handle;
        a_head_attack(&mut gs, caco, None);
        let lost = 100 - health_of(&gs, player);
        assert!(lost > 0, "bite must hurt");
        assert_eq!(count(&gs, MobjKind::CacoFireball), 0);
    }

    #[test]
    fn head_attack_spits_a_fireball_at_range() {
        let mut gs = game("MAP01");
        let caco = spawn(&mut gs, MobjKind::Cacodemon, 600, 0);
        a_head_attack(&mut gs, caco, None);
        assert_eq!(count(&gs, MobjKind::CacoFireball), 1);
    }

    #[test]
    fn bruis_attack_claws_in_melee_and_throws_at_range() {
        let mut gs = game("MAP01");
        let baron = spawn(&mut gs, MobjKind::BaronOfHell, 40, 0);
        let player = gs.player.handle;
        a_bruis_attack(&mut gs, baron, None);
        assert!(health_of(&gs, player) < 100);
        assert!(queued_actor_sfx(&gs, ActorSfx::Claw));
        assert_eq!(count(&gs, MobjKind::BaronBall), 0);

        let knight = spawn(&mut gs, MobjKind::HellKnight, 600, 0);
        a_bruis_attack(&mut gs, knight, None);
        assert_eq!(count(&gs, MobjKind::BaronBall), 1);
    }

    #[test]
    fn missile_attackers_spawn_their_projectiles() {
        let mut gs = game("MAP01");
        let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 600, 0);
        a_cyber_attack(&mut gs, cyber);
        let baby = spawn(&mut gs, MobjKind::Arachnotron, -600, 0);
        a_bspi_attack(&mut gs, baby);
        assert_eq!(count(&gs, MobjKind::Rocket), 1);
        assert_eq!(count(&gs, MobjKind::ArachPlaz), 1);
    }

    #[test]
    fn attacks_without_a_target_do_nothing() {
        let mut gs = game("MAP01");
        let skel = spawn(&mut gs, MobjKind::Revenant, 600, 0);
        gs.mobjslab.get_mut(skel).expect("skel").target = MobjHandle::NULL;
        let before = gs.mobjslab.iter_handles().count();
        a_skel_missile(&mut gs, skel);
        a_skel_fist(&mut gs, skel, None);
        a_skel_whoosh(&mut gs, skel);
        a_cyber_attack(&mut gs, skel);
        a_bspi_attack(&mut gs, skel);
        a_head_attack(&mut gs, skel, None);
        a_bruis_attack(&mut gs, skel, None);
        a_skull_attack(&mut gs, skel);
        a_pain_attack(&mut gs, skel, None);
        a_vile_target(&mut gs, skel, None);
        a_vile_attack(&mut gs, skel, None);
        a_fat_attack(&mut gs, skel, FatVolley::First);
        assert_eq!(gs.mobjslab.iter_handles().count(), before);
    }

    #[test]
    fn skel_missile_homes_on_the_target_from_a_raised_prestep() {
        let mut gs = game("MAP01");
        let skel = spawn(&mut gs, MobjKind::Revenant, 600, 0);
        let player = gs.player.handle;
        a_skel_missile(&mut gs, skel);
        let tracers = of_kind(&gs, MobjKind::Tracer);
        assert_eq!(tracers.len(), 1);
        let m = gs.mobjslab.get(tracers[0]).expect("tracer");
        assert_eq!(m.tracer, player);
        // P_SpawnMissile raises by 32 and A_SkelMissile adds 16 more; then
        // P_CheckMissileSpawn steps half a tic down toward the player.
        assert!(m.z < Fixed16_16::from_int(48) && m.z > Fixed16_16::from_int(40));
        // Pre-stepped one tic toward the player (west).
        assert!(m.x < Fixed16_16::from_int(600));
        // The revenant itself is put back on the floor.
        assert_eq!(gs.mobjslab.get(skel).expect("skel").z, Fixed16_16::ZERO);
    }

    #[test]
    fn tracer_only_steers_on_every_fourth_tic() {
        let mut gs = game("MAP01");
        let skel = spawn(&mut gs, MobjKind::Revenant, 600, 0);
        a_skel_missile(&mut gs, skel);
        let tracer = of_kind(&gs, MobjKind::Tracer)[0];
        let before = gs.mobjslab.iter_handles().count();
        gs.tic_num = 1;
        a_tracer(&mut gs, tracer, None);
        assert_eq!(gs.mobjslab.iter_handles().count(), before);
    }

    #[test]
    fn tracer_leaves_smoke_and_turns_toward_its_target() {
        let mut gs = game("MAP01");
        let skel = spawn(&mut gs, MobjKind::Revenant, 600, 0);
        a_skel_missile(&mut gs, skel);
        let tracer = of_kind(&gs, MobjKind::Tracer)[0];
        // Knock the missile off course: heading due north.
        gs.mobjslab.get_mut(tracer).expect("tracer").angle = Bam(0x4000_0000);
        gs.tic_num = 4;
        a_tracer(&mut gs, tracer, None);
        assert_eq!(count(&gs, MobjKind::SmokeTrail), 1);
        assert_eq!(count(&gs, MobjKind::BulletPuff), 1);
        let smoke = of_kind(&gs, MobjKind::SmokeTrail)[0];
        let s = gs.mobjslab.get(smoke).expect("smoke");
        assert_eq!(s.momz, Fixed16_16::from_raw(FRACUNIT));
        assert!(s.tics >= 1);
        // The player is to the west (ANG180), so it turns counter-clockwise.
        let m = gs.mobjslab.get(tracer).expect("tracer");
        assert_eq!(m.angle.0, 0x4000_0000 + TRACEANGLE);
    }

    #[test]
    fn skel_fist_punches_only_in_melee_range() {
        let mut gs = game("MAP01");
        let player = gs.player.handle;
        let far = spawn(&mut gs, MobjKind::Revenant, 600, 0);
        a_skel_fist(&mut gs, far, None);
        assert_eq!(health_of(&gs, player), 100);
        assert!(!queued_actor_sfx(&gs, ActorSfx::SkelPunch));

        let near = spawn(&mut gs, MobjKind::Revenant, 40, 0);
        a_skel_whoosh(&mut gs, near);
        a_skel_fist(&mut gs, near, None);
        assert!(health_of(&gs, player) < 100);
        assert!(queued_actor_sfx(&gs, ActorSfx::SkelSwing));
        assert!(queued_actor_sfx(&gs, ActorSfx::SkelPunch));
    }

    /// Fire one volley; return `(aim, facing_after, shot_angles)` where `aim`
    /// is the bearing `A_FaceTarget` computes from the mancubus to the player.
    fn fat_volley_angles(volley: FatVolley) -> (u32, u32, Vec<u32>) {
        let mut gs = game("MAP01");
        let fatso = spawn(&mut gs, MobjKind::Mancubus, 600, 0);
        let aim = r_point_to_angle2(600 * FRACUNIT, 0, 0, 0);
        a_fat_attack(&mut gs, fatso, volley);
        let facing = gs.mobjslab.get(fatso).expect("fatso").angle.0;
        let shots = of_kind(&gs, MobjKind::FatShot)
            .into_iter()
            .map(|h| gs.mobjslab.get(h).expect("shot").angle.0)
            .collect();
        (aim, facing, shots)
    }

    #[test]
    fn fat_attack_volleys_spread_like_vanilla() {
        // P_SpawnMissile re-aims each shot at the target, so the first shot
        // flies straight at the player whatever the mancubus' facing.
        let (aim, facing, shots) = fat_volley_angles(FatVolley::First);
        assert_eq!(facing, aim.wrapping_add(FATSPREAD));
        assert_eq!(shots, vec![aim, aim.wrapping_add(FATSPREAD)]);

        let (aim, facing, shots) = fat_volley_angles(FatVolley::Second);
        assert_eq!(facing, aim.wrapping_sub(FATSPREAD));
        assert_eq!(shots, vec![aim, aim.wrapping_sub(FATSPREAD * 2)]);

        let (aim, facing, shots) = fat_volley_angles(FatVolley::Third);
        assert_eq!(facing, aim);
        assert_eq!(
            shots,
            vec![
                aim.wrapping_sub(FATSPREAD / 2),
                aim.wrapping_add(FATSPREAD / 2)
            ]
        );
    }

    #[test]
    fn fat_shots_fly_along_their_reaimed_angle() {
        let mut gs = game("MAP01");
        let fatso = spawn(&mut gs, MobjKind::Mancubus, 600, 0);
        a_fat_attack(&mut gs, fatso, FatVolley::Third);
        for h in of_kind(&gs, MobjKind::FatShot) {
            let m = gs.mobjslab.get(h).expect("shot");
            let speed = missile_speed(MobjKind::FatShot);
            assert_eq!(m.momx.raw(), fixed_mul(speed, fine_cosine(m.angle.0)));
            assert_eq!(m.momy.raw(), fixed_mul(speed, fine_sine(m.angle.0)));
        }
    }

    // --- lost soul / pain elemental ----------------------------------------

    #[test]
    fn skull_attack_charges_at_skullspeed() {
        let mut gs = game("MAP01");
        let skull = spawn(&mut gs, MobjKind::LostSoul, -400, 0);
        a_skull_attack(&mut gs, skull);
        let m = gs.mobjslab.get(skull).expect("skull");
        assert_ne!(m.flags & flags::MF_SKULLFLY, 0);
        assert_eq!(m.momx.raw(), fixed_mul(SKULLSPEED, fine_cosine(m.angle.0)));
        assert_eq!(m.momy.raw(), fixed_mul(SKULLSPEED, fine_sine(m.angle.0)));
        assert!(
            m.momx.raw() > 19 * FRACUNIT,
            "charges east at ~20 units/tic"
        );
        assert!(queued_actor_sfx(&gs, ActorSfx::SkullAttack));
    }

    #[test]
    fn pain_attack_spits_a_charging_lost_soul() {
        let mut gs = game("MAP01");
        let pain = spawn(&mut gs, MobjKind::PainElemental, 400, 0);
        let player = gs.player.handle;
        a_pain_attack(&mut gs, pain, None);
        let souls = of_kind(&gs, MobjKind::LostSoul);
        assert_eq!(souls.len(), 1);
        let s = gs.mobjslab.get(souls[0]).expect("soul");
        assert_eq!(s.target, player);
        assert_ne!(s.flags & flags::MF_SKULLFLY, 0);
        // Pre-stepped 4 + 3*(31+16)/2 units in front of the elemental.
        assert!(s.x < Fixed16_16::from_int(400 - 70));
        assert_eq!(s.z, Fixed16_16::from_int(8));
    }

    #[test]
    fn pain_attack_stops_above_twenty_lost_souls() {
        let mut gs = game("MAP01");
        for i in 0..21 {
            spawn(&mut gs, MobjKind::LostSoul, -900, i * 40);
        }
        let pain = spawn(&mut gs, MobjKind::PainElemental, 400, 0);
        a_pain_attack(&mut gs, pain, None);
        assert_eq!(count(&gs, MobjKind::LostSoul), 21);
    }

    #[test]
    fn pain_attack_spawns_at_exactly_twenty_lost_souls() {
        let mut gs = game("MAP01");
        for i in 0..20 {
            spawn(&mut gs, MobjKind::LostSoul, -900, i * 40);
        }
        let pain = spawn(&mut gs, MobjKind::PainElemental, 400, 0);
        a_pain_attack(&mut gs, pain, None);
        assert_eq!(count(&gs, MobjKind::LostSoul), 21);
    }

    #[test]
    fn pain_die_falls_and_spits_three_souls() {
        let mut gs = game("MAP01");
        let pain = spawn(&mut gs, MobjKind::PainElemental, 400, 0);
        a_pain_die(&mut gs, pain, None);
        assert_eq!(count(&gs, MobjKind::LostSoul), 3);
        let m = gs.mobjslab.get(pain).expect("pain");
        assert_eq!(m.flags & flags::MF_SOLID, 0, "A_Fall clears MF_SOLID");
    }

    // --- arch-vile -----------------------------------------------------------

    /// The point 24 units from the origin along `an` (vanilla fixed point).
    fn ahead(an: u32) -> (Fixed16_16, Fixed16_16) {
        (
            Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_cosine(an))),
            Fixed16_16::from_raw(fixed_mul(24 * FRACUNIT, fine_sine(an))),
        )
    }

    fn corpse(gs: &mut GameState, kind: MobjKind, x: i32, y: i32) -> MobjHandle {
        let h = spawn(gs, kind, x, y);
        let death = crate::tables::mobjinfo()[kind as usize].death_state.0;
        set_state(gs, h, death, None);
        if let Some(m) = gs.mobjslab.get_mut(h) {
            m.flags = (m.flags & !flags::MF_SOLID) | flags::MF_CORPSE;
            m.health = 0;
            m.tics = -1;
        }
        h
    }

    #[test]
    fn vile_chase_raises_a_corpse_one_step_ahead() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 300, 300);
        gs.mobjslab.get_mut(vile).expect("vile").movedir = 0;
        let body = corpse(&mut gs, MobjKind::Trooper, 315, 300);
        let player = gs.player.handle;

        a_vile_chase(&mut gs, vile, None);

        assert_eq!(state_of(&gs, vile), ids::S_VILE_HEAL1);
        assert_eq!(gs.mobjslab.get(vile).expect("vile").target, player);
        let c = gs.mobjslab.get(body).expect("body");
        let info = &crate::tables::mobjinfo()[MobjKind::Trooper as usize];
        assert_eq!(c.state, info.raise_state);
        assert_eq!(c.health, info.spawn_health);
        assert_eq!(c.flags, info.flags);
        assert_eq!(c.target, MobjHandle::NULL);
        assert!(queued_actor_sfx(&gs, ActorSfx::Slop));
    }

    #[test]
    fn vile_chase_skips_corpses_that_cannot_be_raised() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 300, 300);
        gs.mobjslab.get_mut(vile).expect("vile").movedir = 0;
        // Still falling (tics != -1).
        let falling = corpse(&mut gs, MobjKind::Trooper, 315, 300);
        gs.mobjslab.get_mut(falling).expect("falling").tics = 5;
        // Lost souls have no raise state.
        let _soul = corpse(&mut gs, MobjKind::LostSoul, 320, 300);
        // Out of reach of the next step.
        let _far = corpse(&mut gs, MobjKind::Imp, 700, 700);

        a_vile_chase(&mut gs, vile, None);
        assert_ne!(state_of(&gs, vile), ids::S_VILE_HEAL1);
    }

    #[test]
    fn vile_chase_without_a_direction_just_chases() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 300, 300);
        gs.mobjslab.get_mut(vile).expect("vile").movedir = 8; // DI_NODIR
        let _body = corpse(&mut gs, MobjKind::Trooper, 300, 300);
        a_vile_chase(&mut gs, vile, None);
        assert_ne!(state_of(&gs, vile), ids::S_VILE_HEAL1);
    }

    #[test]
    fn vile_target_lights_a_fire_in_front_of_the_victim() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 400, 0);
        let player = gs.player.handle;
        a_vile_target(&mut gs, vile, None);
        let fires = of_kind(&gs, MobjKind::VileFire);
        assert_eq!(fires.len(), 1);
        let f = gs.mobjslab.get(fires[0]).expect("fire");
        assert_eq!(f.target, vile);
        assert_eq!(f.tracer, player);
        assert_eq!(gs.mobjslab.get(vile).expect("vile").tracer, fires[0]);
        // The player faces east (angle 0): fire sits 24 units east of them.
        assert_eq!(f.x, ahead(0).0);
        assert_eq!(f.y, ahead(0).1);
    }

    #[test]
    fn fire_stays_put_when_its_owner_is_gone() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 400, 0);
        a_vile_target(&mut gs, vile, None);
        let fire = of_kind(&gs, MobjKind::VileFire)[0];
        gs.mobjslab.get_mut(fire).expect("fire").target = MobjHandle::NULL;
        let player = gs.player.handle;
        gs.mobjslab.get_mut(player).expect("player").x = Fixed16_16::from_int(100);
        a_start_fire(&mut gs, fire, None);
        a_fire_crackle(&mut gs, fire, None);
        assert_eq!(gs.mobjslab.get(fire).expect("fire").x, ahead(0).0);
        assert!(queued_actor_sfx(&gs, ActorSfx::FlameStart));
        assert!(queued_actor_sfx(&gs, ActorSfx::Flame));
    }

    #[test]
    fn fire_follows_the_victim_while_the_vile_can_see_it() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 400, 0);
        a_vile_target(&mut gs, vile, None);
        let fire = of_kind(&gs, MobjKind::VileFire)[0];
        let player = gs.player.handle;
        gs.mobjslab.get_mut(player).expect("player").y = Fixed16_16::from_int(50);
        a_fire(&mut gs, fire, None);
        let f = gs.mobjslab.get(fire).expect("fire");
        let (x, y) = ahead(0);
        assert_eq!((f.x, f.y), (x, y + Fixed16_16::from_int(50)));
    }

    #[test]
    fn vile_attack_hurts_and_launches_the_victim() {
        let mut gs = game("MAP01");
        let vile = spawn(&mut gs, MobjKind::ArchVile, 400, 0);
        let player = gs.player.handle;
        a_vile_target(&mut gs, vile, None);
        a_vile_attack(&mut gs, vile, None);
        // 20 direct, plus the 70-point blast centred 24 units away.
        assert!(health_of(&gs, player) <= 80);
        let mass = crate::tables::mobjinfo()[MobjKind::Player as usize].mass;
        assert_eq!(
            gs.mobjslab.get(player).expect("player").momz,
            Fixed16_16::from_raw(1000 * FRACUNIT / mass)
        );
        assert!(queued_actor_sfx(&gs, ActorSfx::BarrelExplode));
        // The fire is moved between the vile and its victim: 24 units back
        // from the victim along the vile's facing (west, so it lands east).
        let fire = of_kind(&gs, MobjKind::VileFire)[0];
        let an = gs.mobjslab.get(vile).expect("vile").angle.0;
        let f = gs.mobjslab.get(fire).expect("fire");
        assert_eq!(f.x.raw(), -fixed_mul(24 * FRACUNIT, fine_cosine(an)));
    }

    // --- BFG ----------------------------------------------------------------

    #[test]
    fn bfg_spray_tears_into_targets_in_front_of_the_shooter() {
        let mut gs = game("MAP01");
        let player = gs.player.handle;
        // A BFG ball that flew east from the player.
        let ball = spawn(&mut gs, MobjKind::BfgBall, 64, 0);
        gs.mobjslab.get_mut(ball).expect("ball").target = player;
        let cyber = spawn(&mut gs, MobjKind::Cyberdemon, 300, 0);
        let behind = spawn(&mut gs, MobjKind::Imp, -300, 0);

        a_bfg_spray(&mut gs, ball, None);

        let hp = health_of(&gs, cyber);
        assert!(hp < 4000, "the tracers must hurt the cyberdemon");
        // 15d8 per ray: every hit is in 15..=120.
        let rays = of_kind(&gs, MobjKind::BfgExtra).len();
        assert!(rays >= 1);
        let lost = 4000 - hp;
        let rays = i32::try_from(rays).expect("few rays");
        assert!(lost >= 15 * rays && lost <= 120 * rays);
        assert_eq!(health_of(&gs, behind), 60, "nothing behind the fan is hit");
        assert_eq!(gs.mobjslab.get(cyber).expect("cyber").target, player);
    }

    #[test]
    fn bfg_spray_without_a_shooter_does_nothing() {
        let mut gs = game("MAP01");
        let ball = spawn(&mut gs, MobjKind::BfgBall, 64, 0);
        gs.mobjslab.get_mut(ball).expect("ball").target = MobjHandle::NULL;
        let imp = spawn(&mut gs, MobjKind::Imp, 300, 0);
        a_bfg_spray(&mut gs, ball, None);
        assert_eq!(health_of(&gs, imp), 60);
        assert_eq!(of_kind(&gs, MobjKind::BfgExtra), Vec::<MobjHandle>::new());
    }

    #[test]
    fn keen_die_falls() {
        let mut gs = game("MAP32");
        let keen = spawn(&mut gs, MobjKind::CommanderKeen, 100, 100);
        a_keen_die(&mut gs, keen, None);
        let k = gs.mobjslab.get(keen).expect("keen");
        assert_eq!(k.flags & flags::MF_SOLID, 0);
    }
}
