//! Tests for vanilla `P_ZMovement` and the thinker plumbing around it
//! (`floorz`/`ceilingz` caching, the `P_MobjThinker` gate, same-tic spawns,
//! `P_Move` floating, spawn floors and the player's return to `S_PLAY`).
//!
//! The level is the two-sector plane-test level: sector [`LIFT`] (x < 64)
//! and sector 0 (x > 64), both with ceiling 128.

use super::*;
use crate::actions::FLOATSPEED;
use crate::mobj::{Mobj, MobjHandle, UNSET_FLOORZ};
use crate::plane::tests::{LIFT, fx, setup};
use doom_types::Bam;
use proptest::prelude::*;

const G: i32 = 1 << 16;

fn zm(z: i32, momz: i32, flags: u32) -> ZMove {
    ZMove {
        z: Fixed16_16(z),
        momz: Fixed16_16(momz),
        flags,
        floorz: fx(0),
        ceilingz: fx(128),
        height: fx(16),
    }
}

/// A thing of `kind` with its mobjinfo defaults at `(x, y, z)`, its
/// `floorz`/`ceilingz` as a committed move there would leave them.
fn spawn_at(
    gs: &mut GameState,
    level: &Level,
    kind: MobjKind,
    x: i32,
    y: i32,
    z: i32,
) -> MobjHandle {
    let mut mo = Mobj::new(kind, fx(x), fx(y), Bam::ZERO);
    crate::spawn::apply_mobjinfo_defaults(&mut mo);
    mo.z = fx(z);
    let handle = gs.mobjslab.alloc(mo);
    crate::movement::store_tm_heights(&mut gs.mobjslab, handle, level);
    handle
}

fn z_of(gs: &GameState, h: MobjHandle) -> Fixed16_16 {
    gs.mobjslab.get(h).expect("mobj exists").z
}

// ---------------------------------------------------------------------------
// z_movement_step: the P_ZMovement arithmetic
// ---------------------------------------------------------------------------

#[test]
fn a_thing_starting_to_fall_gets_two_gravities_then_one_per_tic() {
    let mut m = zm(64 * G, 0, 0);
    assert_eq!(z_movement_step(&mut m, None, false), ZOutcome::Done);
    // z += 0, then the first-tic kick.
    assert_eq!((m.z, m.momz), (fx(64), Fixed16_16(-2 * G)));
    z_movement_step(&mut m, None, false);
    assert_eq!((m.z, m.momz), (fx(62), Fixed16_16(-3 * G)));
    z_movement_step(&mut m, None, false);
    assert_eq!((m.z, m.momz), (fx(59), Fixed16_16(-4 * G)));
}

#[test]
fn a_falling_thing_lands_on_its_floor_and_stops() {
    let mut m = zm(3 * G, -8 * G, 0);
    z_movement_step(&mut m, None, false);
    assert_eq!((m.z, m.momz), (fx(0), Fixed16_16::ZERO));
}

#[test]
fn a_thing_resting_on_its_floor_does_not_move() {
    let mut m = zm(0, 0, 0);
    let before = m;
    z_movement_step(&mut m, None, true);
    assert_eq!(m, before);
}

#[test]
fn a_nogravity_puff_rises_by_its_momentum_without_slowing() {
    let mut m = zm(40 * G, G, flags::MF_NOGRAVITY);
    for tic in 1..=5 {
        z_movement_step(&mut m, None, false);
        assert_eq!((m.z, m.momz), (fx(40 + tic), Fixed16_16(G)));
    }
}

#[test]
fn rising_into_the_ceiling_clamps_and_kills_upward_momentum() {
    let mut m = zm(110 * G, 4 * G, flags::MF_NOGRAVITY);
    z_movement_step(&mut m, None, false);
    assert_eq!((m.z, m.momz), (fx(112), Fixed16_16::ZERO));
}

#[test]
fn a_missile_explodes_on_the_floor_and_the_ceiling_but_not_in_between() {
    let missile = flags::MF_MISSILE | flags::MF_NOGRAVITY;
    let mut floor = zm(2 * G, -4 * G, missile);
    assert_eq!(z_movement_step(&mut floor, None, false), ZOutcome::Explode);
    assert_eq!(floor.z, fx(0));
    let mut ceiling = zm(111 * G, 4 * G, missile);
    assert_eq!(
        z_movement_step(&mut ceiling, None, false),
        ZOutcome::Explode
    );
    assert_eq!(ceiling.z, fx(112));
    let mut free = zm(50 * G, 4 * G, missile);
    assert_eq!(z_movement_step(&mut free, None, false), ZOutcome::Done);
    assert_eq!(free.z, fx(54));
}

#[test]
fn a_noclip_missile_never_explodes() {
    let mut m = zm(
        2 * G,
        -4 * G,
        flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOCLIP,
    );
    assert_eq!(z_movement_step(&mut m, None, false), ZOutcome::Done);
    assert_eq!(m.z, fx(0));
}

#[test]
fn a_charging_lost_soul_bounces_off_the_floor_only_from_ultimate_doom_on() {
    let skull = flags::MF_SKULLFLY | flags::MF_NOGRAVITY | flags::MF_FLOAT;
    // Ultimate / Final Doom: momz is negated before the floor clip.
    let mut ultimate = zm(2 * G, -5 * G, skull);
    z_movement_step(&mut ultimate, None, true);
    assert_eq!((ultimate.z, ultimate.momz), (fx(0), Fixed16_16(5 * G)));
    // Doom 1.9 / Doom II: zeroed first, so the "bounce" negates zero.
    let mut doom19 = zm(2 * G, -5 * G, skull);
    z_movement_step(&mut doom19, None, false);
    assert_eq!((doom19.z, doom19.momz), (fx(0), Fixed16_16::ZERO));
}

#[test]
fn a_charging_lost_soul_bounces_off_the_ceiling() {
    let mut m = zm(110 * G, 5 * G, flags::MF_SKULLFLY | flags::MF_NOGRAVITY);
    z_movement_step(&mut m, None, false);
    // momz is zeroed (it was rising), then negated: it stops dead.
    assert_eq!((m.z, m.momz), (fx(112), Fixed16_16::ZERO));
    // Above the ceiling and sinking: clamped, and the momentum reversed.
    let mut falling = zm(114 * G, -G, flags::MF_SKULLFLY | flags::MF_NOGRAVITY);
    z_movement_step(&mut falling, None, false);
    assert_eq!((falling.z, falling.momz), (fx(112), Fixed16_16(G)));
}

#[test]
fn a_floater_closes_in_on_a_nearby_target_by_floatspeed() {
    let floater = flags::MF_FLOAT | flags::MF_NOGRAVITY;
    // Target 40 units up and 32 away: 32 < 3 * (40 + 8 - 0), so climb.
    let near_above = FloatTarget {
        dist: fx(32),
        z: fx(40),
    };
    let mut m = zm(0, 0, floater);
    z_movement_step(&mut m, Some(near_above), false);
    assert_eq!(m.z, FLOATSPEED);
    // Target below: sink (the floor stops it at 0 here, so start higher).
    let near_below = FloatTarget {
        dist: fx(32),
        z: fx(0),
    };
    let mut m = zm(60 * G, 0, floater);
    z_movement_step(&mut m, Some(near_below), false);
    assert_eq!(m.z, fx(60) - FLOATSPEED);
    // Far away: no adjustment.
    let far = FloatTarget {
        dist: fx(1000),
        z: fx(40),
    };
    let mut m = zm(0, 0, floater);
    z_movement_step(&mut m, Some(far), false);
    assert_eq!(m.z, fx(0));
}

#[test]
fn a_floater_already_adjusting_or_charging_does_not_float_toward_its_target() {
    let near_above = FloatTarget {
        dist: fx(32),
        z: fx(40),
    };
    for extra in [flags::MF_INFLOAT, flags::MF_SKULLFLY] {
        let mut m = zm(0, 0, flags::MF_FLOAT | flags::MF_NOGRAVITY | extra);
        z_movement_step(&mut m, Some(near_above), false);
        assert_eq!(m.z, fx(0), "flags {extra:#x}");
    }
}

proptest! {
    /// Complements the Verus `lemma_z_step_stays_in_opening`: whatever the
    /// momentum, flags and float pull, an actor that fits its opening ends
    /// inside it.
    #[test]
    fn z_step_keeps_a_fitting_actor_inside_its_opening(
        z in -200i32..300,
        momz in -64i32..64,
        floor in -100i32..100,
        gap in 0i32..200,
        height in 0i32..120,
        flag_bits in 0u32..32,
        dist in 0i32..2000,
        tz in -200i32..300,
        float in any::<bool>(),
        bounce in any::<bool>(),
    ) {
        prop_assume!(gap >= height);
        let pick = [
            flags::MF_NOGRAVITY,
            flags::MF_SKULLFLY,
            flags::MF_INFLOAT,
            flags::MF_MISSILE,
            flags::MF_NOCLIP,
        ];
        let flags = pick
            .iter()
            .enumerate()
            .filter(|(i, _)| flag_bits & (1 << i) != 0)
            .fold(0, |acc, (_, f)| acc | f);
        let mut m = ZMove {
            z: fx(z),
            momz: fx(momz),
            flags,
            floorz: fx(floor),
            ceilingz: fx(floor + gap),
            height: fx(height),
        };
        let target = float.then_some(FloatTarget { dist: fx(dist), z: fx(tz) });
        z_movement_step(&mut m, target, bounce);
        prop_assert!(m.z >= m.floorz);
        prop_assert!(m.z + m.height <= m.ceilingz);
    }
}

// ---------------------------------------------------------------------------
// P_MobjThinker: gating, falling things, same-tic spawns
// ---------------------------------------------------------------------------

#[test]
fn blood_spawned_mid_air_rises_then_falls_back_to_the_floor() {
    let (mut gs, mut level) = setup(0, 0);
    let blood = crate::spawn::p_spawn_mobj(
        &mut gs,
        Some(&level),
        fx(32),
        fx(0),
        fx(40),
        MobjKind::Blood,
    );
    {
        let mo = gs.mobjslab.get_mut(blood).unwrap();
        mo.momz = fx(2);
        mo.tics = 100;
    }
    assert_eq!(
        gs.mobjslab.get(blood).unwrap().floorz,
        fx(0),
        "spawn seeds floorz"
    );
    let mut heights = Vec::new();
    for _ in 0..12 {
        tick_mobj(&mut gs, blood, Some(&mut level));
        heights.push(z_of(&gs, blood).to_int());
    }
    // +2 (momz 2 -> 1), +1 (1 -> 0), +0 (0 -> -2), -2, -3, ...
    assert_eq!(&heights[..6], &[42, 43, 43, 41, 38, 34]);
    assert_eq!(*heights.last().unwrap(), 0, "it lands on the floor");
    assert_eq!(gs.mobjslab.get(blood).unwrap().momz, Fixed16_16::ZERO);
}

#[test]
fn a_puff_with_no_horizontal_momentum_still_rises() {
    // Before the thinker gate, `P_ZMovement` only ran alongside xy movement,
    // so a puff (MF_NOGRAVITY, momz 1) never rose.
    let (mut gs, mut level) = setup(0, 0);
    let puff = crate::spawn::p_spawn_mobj(
        &mut gs,
        Some(&level),
        fx(32),
        fx(0),
        fx(40),
        MobjKind::BulletPuff,
    );
    gs.mobjslab.get_mut(puff).unwrap().momz = fx(1);
    tick_mobj(&mut gs, puff, Some(&mut level));
    tick_mobj(&mut gs, puff, Some(&mut level));
    assert_eq!(z_of(&gs, puff), fx(42));
}

#[test]
fn a_thing_on_its_cached_floor_is_not_moved_even_if_the_sector_differs() {
    // Vanilla falls to the *cached* floorz; a thing whose cache says it is on
    // the floor skips P_ZMovement entirely.
    let (mut gs, mut level) = setup(0, 32);
    let item = spawn_at(&mut gs, &level, MobjKind::Clip, 32, 0, 32);
    gs.mobjslab.get_mut(item).unwrap().floorz = fx(32);
    gs.mobjslab.get_mut(item).unwrap().tics = -1;
    tick_mobj(&mut gs, item, Some(&mut level));
    assert_eq!(z_of(&gs, item), fx(32));
}

#[test]
fn a_cacodemon_killed_in_the_air_falls_to_the_floor() {
    let (mut gs, mut level) = setup(0, 0);
    let caco = spawn_at(&mut gs, &level, MobjKind::Cacodemon, 32, 0, 60);
    // Alive, it floats: no gravity.
    tick_mobj(&mut gs, caco, Some(&mut level));
    assert_eq!(z_of(&gs, caco), fx(60));
    crate::combat::damage_mobj_source(&mut gs, caco, MobjHandle::NULL, MobjHandle::NULL, 10_000);
    let mo = gs.mobjslab.get(caco).unwrap();
    assert_eq!(
        mo.flags & (flags::MF_NOGRAVITY | flags::MF_FLOAT),
        0,
        "P_KillMobj drops both"
    );
    for _ in 0..20 {
        tick_mobj(&mut gs, caco, Some(&mut level));
    }
    assert_eq!(z_of(&gs, caco), fx(0));
}

#[test]
fn a_rocket_flying_into_the_floor_explodes() {
    let (mut gs, mut level) = setup(0, 0);
    let rocket = spawn_at(&mut gs, &level, MobjKind::Rocket, 32, 0, 6);
    gs.mobjslab.get_mut(rocket).unwrap().momz = fx(-8);
    tick_mobj(&mut gs, rocket, Some(&mut level));
    let mo = gs.mobjslab.get(rocket).unwrap();
    assert_eq!(mo.z, fx(0));
    assert_eq!(
        mo.flags & flags::MF_MISSILE,
        0,
        "P_ExplodeMissile clears MF_MISSILE"
    );
    let death = crate::tables::mobjinfo()[MobjKind::Rocket as usize].death_state;
    assert_eq!(mo.state, death);
}

#[test]
fn things_spawned_during_the_thinker_pass_think_on_the_same_tic() {
    let (mut gs, mut level) = setup(0, 0);
    let initial = gs.mobjslab.next_generation();
    // As if a monster's hitscan spawned it during this tic's pass.
    let puff = crate::spawn::p_spawn_mobj(
        &mut gs,
        Some(&level),
        fx(32),
        fx(0),
        fx(40),
        MobjKind::BulletPuff,
    );
    {
        let mo = gs.mobjslab.get_mut(puff).unwrap();
        mo.momz = fx(1);
        mo.tics = 4;
    }
    run_new_thinkers(&mut gs, Some(&mut level), initial);
    let mo = gs.mobjslab.get(puff).unwrap();
    assert_eq!((mo.z, mo.tics), (fx(41), 3));
}

// ---------------------------------------------------------------------------
// Spawn floors: P_SpawnMobj seeds and ONFLOORZ without a level
// ---------------------------------------------------------------------------

#[test]
fn an_item_dropped_without_a_level_lands_on_the_centre_floor() {
    let (mut gs, level) = setup(0, 24);
    // A zombie dies on the lift (floor 24); P_DamageMobj has no level.
    let clip =
        crate::spawn::p_spawn_mobj_on_floor(&mut gs, None, fx(32), fx(0), fx(30), MobjKind::Clip);
    assert_eq!(gs.mobjslab.get(clip).unwrap().floorz, UNSET_FLOORZ);
    crate::spawn::resolve_pending_spawns(&mut gs, &level);
    let mo = gs.mobjslab.get(clip).unwrap();
    assert_eq!((mo.z, mo.floorz, mo.ceilingz), (fx(24), fx(24), fx(128)));
    assert_eq!(gs.pending_spawns, Vec::new());
}

#[test]
fn an_on_floor_spawn_with_a_level_stands_on_the_floor_at_once() {
    let (mut gs, level) = setup(16, 0);
    let clip = crate::spawn::p_spawn_mobj_on_floor(
        &mut gs,
        Some(&level),
        fx(96),
        fx(0),
        fx(50),
        MobjKind::Clip,
    );
    assert_eq!(z_of(&gs, clip), fx(16));
    assert_eq!(gs.pending_spawns, Vec::new());
}

#[test]
fn tick_world_resolves_drops_before_anything_thinks() {
    let (mut gs, mut level) = setup(0, 24);
    let clip =
        crate::spawn::p_spawn_mobj_on_floor(&mut gs, None, fx(32), fx(0), fx(30), MobjKind::Clip);
    tick_world(&mut gs, Some(&mut level));
    // Without the resolve the clip would have fallen from 30 under gravity
    // toward an unset floor.
    assert_eq!(z_of(&gs, clip), fx(24));
}

// ---------------------------------------------------------------------------
// P_CheckPosition's tmfloorz / tmceilingz
// ---------------------------------------------------------------------------

#[test]
fn tm_heights_take_the_highest_floor_under_the_box() {
    let (mut gs, level) = setup(0, 40);
    // Centre over sector 0 (floor 0), box over the lift edge (floor 40).
    let h = spawn_at(&mut gs, &level, MobjKind::Clip, 70, 0, 0);
    assert_eq!(
        crate::movement::tm_heights(&gs.mobjslab, h, fx(70), fx(0), &level),
        Some((fx(40), fx(128)))
    );
}

#[test]
fn tm_heights_stop_at_the_seed_when_a_solid_thing_overlaps() {
    let (mut gs, level) = setup(0, 40);
    let item = spawn_at(&mut gs, &level, MobjKind::Clip, 70, 0, 0);
    let _blocker = spawn_at(&mut gs, &level, MobjKind::Barrel, 76, 0, 0);
    // The thing pass fails before the lines are looked at, so only the
    // centre sector counts (P_ThingHeightClip stores exactly this).
    assert_eq!(
        crate::movement::tm_heights(&gs.mobjslab, item, fx(70), fx(0), &level),
        Some((fx(0), fx(128)))
    );
}

#[test]
fn tm_heights_stop_at_the_seed_for_a_noclip_thing() {
    let (mut gs, level) = setup(0, 40);
    let item = spawn_at(&mut gs, &level, MobjKind::Clip, 70, 0, 0);
    gs.mobjslab.get_mut(item).unwrap().flags |= flags::MF_NOCLIP;
    assert_eq!(
        crate::movement::tm_heights(&gs.mobjslab, item, fx(70), fx(0), &level),
        Some((fx(0), fx(128)))
    );
}

#[test]
fn a_height_clip_blocked_by_a_solid_thing_drops_to_the_centre_floor() {
    // Vanilla `P_ThingHeightClip` stores whatever `P_CheckPosition` left in
    // tmfloorz. When a solid thing overlaps, the check stops before the line
    // pass, so a medikit whose box rested on a raised neighbour falls to its
    // own sector's floor (DEMO3/E1M7 lt 707: the player stood on it).
    let (mut gs, mut level) = setup(0, 64);
    // Centre over sector 0 (floor 0), box over the lift (floor 64).
    let medikit = spawn_at(&mut gs, &level, MobjKind::Medikit, 76, 0, 64);
    let lone = spawn_at(&mut gs, &level, MobjKind::Medikit, 76, 100, 64);
    let _barrel = spawn_at(&mut gs, &level, MobjKind::Barrel, 88, 0, 0);
    assert_eq!(gs.mobjslab.get(medikit).unwrap().floorz, fx(64));
    crate::plane::t_move_plane(
        &mut gs,
        &mut level,
        LIFT,
        fx(8),
        fx(0),
        crate::state::CrushBehavior::NoCrush,
        crate::plane::Surface::Floor,
        false,
    );
    // Lift 64 -> 56. The lone medikit rides down with it; the one touching
    // the barrel takes the centre floor.
    assert_eq!(z_of(&gs, lone), fx(56));
    assert_eq!(z_of(&gs, medikit), fx(0));
    assert_eq!(gs.mobjslab.get(medikit).unwrap().floorz, fx(0));
}

// ---------------------------------------------------------------------------
// P_Move: walkers snap to the floor, floaters climb
// ---------------------------------------------------------------------------

fn chaser(gs: &mut GameState, level: &Level, kind: MobjKind, x: i32, z: i32) -> MobjHandle {
    let h = spawn_at(gs, level, kind, x, 0, z);
    gs.mobjslab.get_mut(h).unwrap().movedir = crate::actions::DI_WEST;
    h
}

#[test]
fn a_floater_blocked_by_a_high_step_climbs_floatspeed_instead() {
    // Sector 0 floor 0, lift floor 64: a 64-unit step up going west.
    let (mut gs, level) = setup(0, 64);
    let caco = chaser(&mut gs, &level, MobjKind::Cacodemon, 100, 0);
    assert!(
        crate::actions::p_move(&mut gs, caco, Some(&level)),
        "counts as moved"
    );
    let mo = gs.mobjslab.get(caco).unwrap();
    assert_eq!(mo.x, fx(100), "it did not move sideways");
    assert_eq!(mo.z, FLOATSPEED);
    assert_ne!(mo.flags & flags::MF_INFLOAT, 0);
}

#[test]
fn a_walker_blocked_by_a_high_step_does_not_climb() {
    let (mut gs, level) = setup(0, 64);
    let imp = chaser(&mut gs, &level, MobjKind::Imp, 90, 0);
    assert!(!crate::actions::p_move(&mut gs, imp, Some(&level)));
    assert_eq!(z_of(&gs, imp), fx(0));
}

#[test]
fn a_floater_that_moves_keeps_its_height_and_drops_infloat() {
    let (mut gs, level) = setup(0, 0);
    let caco = chaser(&mut gs, &level, MobjKind::Cacodemon, 120, 40);
    gs.mobjslab.get_mut(caco).unwrap().flags |= flags::MF_INFLOAT;
    assert!(crate::actions::p_move(&mut gs, caco, Some(&level)));
    let mo = gs.mobjslab.get(caco).unwrap();
    assert!(mo.x < fx(120));
    assert_eq!(mo.z, fx(40));
    assert_eq!(mo.flags & flags::MF_INFLOAT, 0);
}

#[test]
fn a_walker_that_steps_down_stands_on_the_new_floor() {
    let (mut gs, level) = setup(16, 0);
    // Imp on sector 0 (floor 16) walking west onto the lift (floor 0).
    let imp = chaser(&mut gs, &level, MobjKind::Imp, 100, 16);
    for _ in 0..8 {
        crate::actions::p_move(&mut gs, imp, Some(&level));
    }
    let mo = gs.mobjslab.get(imp).unwrap();
    assert!(
        mo.x + mo.radius < fx(64),
        "fully on the lift (x={:?})",
        mo.x
    );
    assert_eq!((mo.z, mo.floorz), (fx(0), fx(0)));
}

// ---------------------------------------------------------------------------
// The player's stop-moving check
// ---------------------------------------------------------------------------

#[test]
fn a_player_coming_to_rest_leaves_the_run_cycle() {
    let (mut gs, mut level) = setup(0, 0);
    let mut mo = Mobj::new(MobjKind::Player, fx(96), fx(0), Bam::ZERO);
    crate::spawn::apply_mobjinfo_defaults(&mut mo);
    let handle = gs.mobjslab.alloc(mo);
    gs.player = crate::player::PlayerState::pistol_start(handle);
    crate::movement::store_tm_heights(&mut gs.mobjslab, handle, &level);
    p_set_mobj_state(
        &mut gs,
        handle,
        StateNum(crate::states::ids::S_PLAY_RUN2),
        None,
    );
    // Coasting just under STOPSPEED with no input.
    gs.mobjslab.get_mut(handle).unwrap().momx = Fixed16_16(0x0800);
    gs.player.cmd = TicCmd::default();
    tick_mobj(&mut gs, handle, Some(&mut level));
    let mo = gs.mobjslab.get(handle).unwrap();
    assert_eq!(mo.momx, Fixed16_16::ZERO);
    assert_eq!(mo.state, StateNum(crate::states::ids::S_PLAY));
}

#[test]
fn a_still_player_in_a_run_frame_is_left_alone() {
    // Vanilla only runs P_XYMovement (and the check) while there is momentum.
    let (mut gs, mut level) = setup(0, 0);
    let mut mo = Mobj::new(MobjKind::Player, fx(96), fx(0), Bam::ZERO);
    crate::spawn::apply_mobjinfo_defaults(&mut mo);
    let handle = gs.mobjslab.alloc(mo);
    gs.player = crate::player::PlayerState::pistol_start(handle);
    crate::movement::store_tm_heights(&mut gs.mobjslab, handle, &level);
    p_set_mobj_state(
        &mut gs,
        handle,
        StateNum(crate::states::ids::S_PLAY_RUN2),
        None,
    );
    gs.player.cmd = TicCmd::default();
    tick_mobj(&mut gs, handle, Some(&mut level));
    let state = gs.mobjslab.get(handle).unwrap().state;
    assert_eq!(state, StateNum(crate::states::ids::S_PLAY_RUN2));
}
