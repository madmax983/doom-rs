//! Tests for the player's vanilla thinker split: `P_PlayerThink` (input,
//! weapons) in [`super::tick_player`], and the player's own
//! `P_MobjThinker` (movement, item touches, line crossings) run at its place
//! in the thinker list.

use super::*;
use crate::mobj::Mobj;
use crate::test_levels::*;
use doom_map::{Linedef, Sidedef, Vertex};

fn level_of(cols: &[Col]) -> Level {
    column_level(cols, &[])
}

fn ammo_bullets(gs: &GameState) -> u32 {
    gs.player
        .ammo(doom_types::weapons::AmmoType::Bullets as usize)
}

// ---------------------------------------------------------------------------
// P_PlayerThink only sets momentum
// ---------------------------------------------------------------------------

#[test]
fn player_think_thrusts_but_the_thinker_loop_moves() {
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);
    let cmd = TicCmd {
        forward_move: 50,
        ..TicCmd::default()
    };

    tick_player(&mut gs, cmd, Some(&mut level));
    let mo = gs.mobjslab.get(p).expect("player");
    assert_eq!(xy(&gs, p), (64, 128), "P_PlayerThink does not move");
    assert!(mo.momx > Fixed16_16::ZERO, "but it thrusts");

    tick_world(&mut gs, Some(&mut level));
    assert!(xy(&gs, p).0 > 64, "the player's own thinker moves it");
}

#[test]
fn the_player_moves_at_its_place_in_the_thinker_list() {
    // A zombieman standing on the destination is telefragged by the
    // player's move. Created before the player, it already thought this tic
    // when the stomp lands (its fresh death frame is untouched); created
    // after, it counts that frame down on the same tic.
    let run = |victim_first: bool| {
        let mut level = four_rooms();
        add_line(&mut level, (128, 256), (128, 0), 97, 2);
        let mut gs = game(&level, "E1M1");
        dest(&mut gs, &level, 640, 64, 0);
        let spawn_victim =
            |gs: &mut GameState| thing(gs, &level, MobjKind::Trooper, 640, 64, Bam::ZERO);
        let (victim, p) = if victim_first {
            let v = spawn_victim(&mut gs);
            (v, player(&mut gs, &level, 120, 128))
        } else {
            let p = player(&mut gs, &level, 120, 128);
            (spawn_victim(&mut gs), p)
        };
        if let Some(mo) = gs.mobjslab.get_mut(p) {
            mo.momx = fx(10);
        }
        gs.tick(TicCmd::default(), Some(&mut level));
        assert_eq!(xy(&gs, p), (640, 64), "teleported");
        let mo = gs.mobjslab.get(victim).expect("corpse");
        assert!(mo.health <= 0);
        (gs, level, victim)
    };

    let (mut early, mut level, victim) = run(true);
    let (late, _, late_victim) = run(false);
    let fresh = early.mobjslab.get(victim).map(|m| (m.state, m.tics));
    // One more think of the early corpse catches it up with the late one.
    let _ = tick_mobj(&mut early, victim, Some(&mut level));
    let caught_up = early.mobjslab.get(victim).map(|m| (m.state, m.tics));
    let late_state = late.mobjslab.get(late_victim).map(|m| (m.state, m.tics));
    assert_ne!(fresh, late_state, "thinker order is observable");
    assert_eq!(caught_up, late_state);
}

// ---------------------------------------------------------------------------
// Chainsaw lunge and the dead player's damage fade
// ---------------------------------------------------------------------------

#[test]
fn a_chainsaw_hit_replaces_the_command_with_a_lunge() {
    Bam::init_trig_tables();
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.flags |= flags::MF_JUSTATTACKED;
    }
    let cmd = TicCmd {
        forward_move: -50,
        side_move: 40,
        angle_turn: 0x400,
        ..TicCmd::default()
    };
    tick_player(&mut gs, cmd, Some(&mut level));
    let mo = gs.mobjslab.get(p).expect("player");
    assert_eq!(mo.flags & flags::MF_JUSTATTACKED, 0, "consumed");
    assert_eq!(mo.angle, Bam::ZERO, "no turn");
    // forwardmove 0xc800/512 = 100: a full 100*2048 thrust straight east.
    let mut expect = Mobj::new(MobjKind::Player, fx(0), fx(0), Bam::ZERO);
    p_thrust(&mut expect, Bam::ZERO, CHAINSAW_LUNGE_MOVE);
    assert_eq!((mo.momx, mo.momy), (expect.momx, expect.momy));
    assert_eq!(gs.player.cmd.forward_move, CHAINSAW_LUNGE_MOVE);
}

#[test]
fn a_dead_player_with_no_killer_fades_its_damage_flash() {
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    player(&mut gs, &level, 64, 128);
    gs.player.apply_damage(200);
    gs.player.damage_count = 3;
    tick_player(&mut gs, TicCmd::default(), Some(&mut level));
    assert_eq!(gs.player.damage_count, 2);
}

// ---------------------------------------------------------------------------
// Item touches: every P_CheckPosition probe, in blockmap order
// ---------------------------------------------------------------------------

#[test]
fn a_split_move_touches_items_at_its_first_half() {
    // momx 30 > MAXMOVE/2 steps 15 + 15. A clip whose box only overlaps the
    // first half-step's is still picked up.
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);
    let clip = thing(&mut gs, &level, MobjKind::Clip, 45, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.momx = fx(30);
    }
    let before = ammo_bullets(&gs);
    think_player_mobj(&mut gs, Some(&mut level));
    assert_eq!(xy(&gs, p), (94, 128));
    assert!(gs.mobjslab.get(clip).is_none(), "touched at x=79");
    assert!(ammo_bullets(&gs) > before);
}

#[test]
fn a_solid_thing_first_in_the_block_shields_the_items_behind_it() {
    // A block's thing list runs newest-linked first; PIT_CheckThing stops at
    // the first solid thing it overlaps.
    for barrel_last in [true, false] {
        let level = four_rooms();
        let mut gs = game(&level, "E1M1");
        player(&mut gs, &level, 64, 128);
        let (clip, _barrel) = if barrel_last {
            let c = thing(&mut gs, &level, MobjKind::Clip, 80, 128, Bam::ZERO);
            (
                c,
                thing(&mut gs, &level, MobjKind::Barrel, 90, 140, Bam::ZERO),
            )
        } else {
            let b = thing(&mut gs, &level, MobjKind::Barrel, 90, 140, Bam::ZERO);
            (
                thing(&mut gs, &level, MobjKind::Clip, 80, 128, Bam::ZERO),
                b,
            )
        };
        crate::pickups::p_touch_specials_at(&mut gs, fx(70), fx(128));
        assert_eq!(
            gs.mobjslab.get(clip).is_some(),
            barrel_last,
            "barrel linked last shields the clip: {barrel_last}"
        );
    }
}

#[test]
fn a_noclip_move_probes_nothing() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);
    let mut events = Vec::new();
    assert!(crate::movement::p_try_move_commit_tracked(
        &mut gs.mobjslab,
        p,
        fx(70),
        fx(128),
        &level,
        &mut events
    ));
    assert_eq!(
        events,
        vec![crate::movement::MoveEvent::Probe {
            x: fx(70),
            y: fx(128)
        }]
    );
    events.clear();
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.flags |= flags::MF_NOCLIP;
    }
    assert!(crate::movement::p_try_move_commit_tracked(
        &mut gs.mobjslab,
        p,
        fx(76),
        fx(128),
        &level,
        &mut events
    ));
    assert!(
        events.is_empty(),
        "P_CheckPosition returns before the thing pass"
    );
}

#[test]
fn a_moving_floor_makes_a_resting_player_touch_what_it_stands_on() {
    // P_ChangeSector -> P_ThingHeightClip -> P_CheckPosition: the thing pass
    // touches items even though the player never moved.
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    // Row 0 of the blockmap: the sector's blockbox (its south wall) covers it.
    let p = player(&mut gs, &level, 64, 64);
    let stim = thing(&mut gs, &level, MobjKind::Stimpack, 64, 64, Bam::ZERO);
    gs.player.apply_damage(50);

    gs.tick(TicCmd::default(), Some(&mut level));
    assert!(gs.mobjslab.get(stim).is_some(), "at rest: untouched");

    crate::plane::t_move_plane(
        &mut gs,
        &mut level,
        0,
        fx(1),
        fx(-8),
        crate::state::CrushBehavior::NoCrush,
        crate::plane::Surface::Floor,
        false,
    );
    assert!(
        gs.mobjslab.get(stim).is_none(),
        "the height clip touched it"
    );
    assert_eq!(gs.player.health(), 60);
    assert_eq!(gs.mobjslab.get(p).expect("player").z, fx(-1));
}

// ---------------------------------------------------------------------------
// Missiles blocked under a sky ceiling vanish
// ---------------------------------------------------------------------------

/// Two rooms split at x = 256 by a two-sided line whose front is room 0 and
/// back is room 1 (ceiling 40, optionally sky).
fn sky_rooms(sky: bool) -> Level {
    let mut level = level_of(&[col(0, 128, 0), col(0, 40, 0)]);
    if sky {
        level.sectors[1].ceil_flat = *b"F_SKY1\0\0";
    }
    let v = level.vertexes.len() as u16;
    level.vertexes.push(Vertex { x: 256, y: 256 });
    level.vertexes.push(Vertex { x: 256, y: 0 });
    let side = level.sidedefs.len() as u16;
    for sector in [0, 1] {
        level.sidedefs.push(Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"-\0\0\0\0\0\0\0",
            lower_texture: *b"-\0\0\0\0\0\0\0",
            middle_texture: *b"-\0\0\0\0\0\0\0",
            sector,
        });
    }
    level.linedefs.push(Linedef {
        from_vertex: v,
        to_vertex: v + 1,
        flags: doom_map::FLAG_TWO_SIDED,
        special: 0,
        tag: 0,
        right_sidedef: side,
        left_sidedef: side + 1,
    });
    let n = level.sectors.len();
    let lines: Vec<Linedef> = level.linedefs[n..].to_vec();
    level.blockmap = blockmap_for(&level.vertexes, &lines, n, (2 * n) as u16);
    level
}

fn fire_into_low_ceiling(sky: bool) -> (GameState, MobjHandle, u32) {
    let mut level = sky_rooms(sky);
    let mut gs = game(&level, "E1M1");
    player(&mut gs, &level, 64, 128);
    let ball = thing(&mut gs, &level, MobjKind::ImpFireball, 240, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(ball) {
        mo.z = fx(64);
        mo.momx = fx(12);
    }
    let rng = gs.rng.index();
    let _ = tick_mobj(&mut gs, ball, Some(&mut level));
    (gs, ball, rng)
}

#[test]
fn the_low_line_is_the_missiles_ceilingline() {
    let level = sky_rooms(true);
    let mut gs = game(&level, "E1M1");
    let ball = thing(&mut gs, &level, MobjKind::ImpFireball, 240, 128, Bam::ZERO);
    let line = crate::movement::missile_ceilingline(&gs.mobjslab, ball, fx(252), fx(128), &level);
    assert_eq!(line, Some(level.linedefs.len() - 1));
    assert!(crate::movement::back_ceiling_is_sky(
        &level,
        level.linedefs.len() - 1
    ));
    assert!(!crate::movement::back_ceiling_is_sky(
        &sky_rooms(false),
        level.linedefs.len() - 1
    ));
}

#[test]
fn a_missile_blocked_under_a_sky_ceiling_is_removed_silently() {
    let (gs, ball, rng) = fire_into_low_ceiling(true);
    assert!(gs.mobjslab.get(ball).is_none(), "removed, not exploded");
    assert_eq!(gs.rng.index(), rng, "no P_ExplodeMissile random");
    assert!(gs.sound.sound_queue.is_empty(), "no death sound");
}

#[test]
fn a_missile_blocked_under_a_normal_ceiling_explodes() {
    let (gs, ball, rng) = fire_into_low_ceiling(false);
    let mo = gs.mobjslab.get(ball).expect("exploding");
    assert_eq!(
        mo.flags & flags::MF_MISSILE,
        0,
        "P_ExplodeMissile clears it"
    );
    assert_ne!(gs.rng.index(), rng);
}
