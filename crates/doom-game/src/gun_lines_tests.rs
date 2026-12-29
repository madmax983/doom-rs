//! Tests for `P_ShootSpecialLine`: lines 24, 46 and 47, shot for real through
//! `P_LineAttack` on a level of joined columns.

use super::*;
use crate::combat::{MELEERANGE, MISSILERANGE, p_line_attack};
use crate::sound_prop::SoundRequest;
use crate::test_levels::{col, flip, fx, game, joined_columns, player, thing};
use crate::tic::tick_world;
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;
use doom_types::sfx::SfxId;

/// Columns: the shooter's, one behind the gun line (line 0, which faces the
/// shooter), a tagged one, and one with a higher floor and ceiling. The gun
/// line is at x = 256 and shots go on past it.
fn range(special: u16) -> (GameState, Level) {
    let mut level = joined_columns(&[
        col(0, 128, 0),
        col(0, 128, 0),
        col(0, 100, 7),
        col(24, 128, 0),
    ]);
    // `joined_columns` puts the front on the west: already facing us.
    level.linedefs[0].special = special;
    level.linedefs[0].tag = 7;
    let side = usize::from(level.linedefs[0].right_sidedef);
    level.sidedefs[side].upper_texture = *b"SW1BRN1\0";
    let mut gs = game(&level, "E1M1");
    player(&mut gs, &level, 200, 64);
    (gs, level)
}

fn shoot(
    gs: &mut GameState,
    level: &mut Level,
    shooter: MobjHandle,
    range: doom_types::Fixed16_16,
) {
    p_line_attack(gs, shooter, Bam::ZERO, range, 0, 5, Some(level));
    dispatch_pending_shot_lines(gs, level);
}

fn switch(level: &Level) -> &[u8] {
    let side = usize::from(level.linedefs[0].right_sidedef);
    &level.sidedefs[side].upper_texture[..3]
}

fn movers(gs: &GameState) -> [usize; 3] {
    [
        gs.movers.active_floors.len(),
        gs.movers.active_doors.len(),
        gs.movers.active_plats.len(),
    ]
}

#[test]
fn the_player_starts_each_gun_line_by_shooting_through_it() {
    for (special, want, left) in [(24, [1, 0, 0], 0), (46, [0, 1, 0], 46), (47, [0, 0, 1], 0)] {
        let (mut gs, mut level) = range(special);
        let me = gs.player.handle;
        shoot(&mut gs, &mut level, me, MISSILERANGE);
        assert_eq!(movers(&gs), want, "line {special}");
        assert_eq!(level.linedefs[0].special, left, "line {special}");
        assert_eq!(switch(&level), b"SW2", "line {special}");
        assert_eq!(gs.movers.buttons.len(), usize::from(special == 46));
        assert_eq!(gs.pending_shot_lines, Vec::new());
    }
}

/// "Impacts that other things can activate": only line 46.
#[test]
fn a_monster_only_opens_the_door() {
    for (special, want) in [(24, [0, 0, 0]), (46, [0, 1, 0]), (47, [0, 0, 0])] {
        let (mut gs, mut level) = range(special);
        let trooper = thing(&mut gs, &level, MobjKind::Trooper, 100, 200, Bam::ZERO);
        shoot(&mut gs, &mut level, trooper, MISSILERANGE);
        assert_eq!(movers(&gs), want, "line {special}");
        assert_eq!(level.linedefs[0].special, special);
        let flipped = if special == 46 { b"SW2" } else { b"SW1" };
        assert_eq!(switch(&level), flipped, "line {special}");
    }
}

/// Unlike the use key, a shot works from the back too, and flips the switch
/// even when no sector starts to move.
#[test]
fn neither_the_side_nor_the_outcome_matters() {
    let (mut gs, mut level) = range(24);
    flip(&mut level, 0);
    level.linedefs[0].tag = 99;
    let side = usize::from(level.linedefs[0].right_sidedef);
    level.sidedefs[side].middle_texture = *b"SW1EXIT\0";
    let me = gs.player.handle;
    shoot(&mut gs, &mut level, me, MISSILERANGE);
    assert_eq!(movers(&gs), [0, 0, 0]);
    assert_eq!(level.linedefs[0].special, 0);
    assert_eq!(&level.sidedefs[side].middle_texture, b"SW2EXIT\0");
}

/// Every pellet that reaches a GR line flips its switch; a G1 line is spent
/// after the first.
#[test]
fn each_pellet_flips_a_repeatable_switch() {
    for (special, clicks, texture) in [(46, 7, b"SW2"), (24, 1, b"SW2")] {
        let (mut gs, mut level) = range(special);
        let me = gs.player.handle;
        for _ in 0..7 {
            p_line_attack(&mut gs, me, Bam::ZERO, MISSILERANGE, 0, 5, Some(&level));
        }
        dispatch_pending_shot_lines(&mut gs, &mut level);
        let heard = gs.sound.sound_queue.iter();
        assert_eq!(heard.filter(|s| s.sfx() == SfxId::SWTCHN).count(), clicks);
        assert_eq!(switch(&level), texture);
        assert_eq!(movers(&gs).iter().sum::<usize>(), 1);
    }
}

/// A fist reaches a gun line within 64 units and no further, though the line
/// 65 units away is in the last blockmap cell of the swing.
#[test]
fn a_punch_works_a_gun_line_in_reach_only() {
    for (x, reached) in [(193, true), (191, false)] {
        let (mut gs, mut level) = range(46);
        let me = gs.player.handle;
        gs.mobjslab.get_mut(me).expect("player").x = fx(x);
        shoot(&mut gs, &mut level, me, MELEERANGE);
        assert_eq!(movers(&gs)[1] == 1, reached, "x = {x}");
    }
}

/// `P_TraverseIntercepts` stops at the end of the trace: a barrel past the
/// reach of a fist is neither aimed at nor hit.
#[test]
fn a_punch_misses_an_actor_out_of_reach() {
    for (x, hit) in [(60, true), (70, false)] {
        let (mut gs, level) = range(0);
        let me = gs.player.handle;
        gs.mobjslab.get_mut(me).expect("player").x = fx(4);
        let barrel = thing(&mut gs, &level, MobjKind::Barrel, x, 64, Bam::ZERO);
        let aim = crate::combat::p_aim_line_attack(&gs, me, Bam::ZERO, MELEERANGE, Some(&level));
        let target = p_line_attack(&mut gs, me, Bam::ZERO, MELEERANGE, 0, 5, Some(&level));
        assert_eq!(aim.linetarget, hit.then_some(barrel), "x = {x}");
        assert_eq!(target, hit.then_some(barrel), "x = {x}");
    }
}

/// Through the tic: the door the player shot moves on the same tic, and the
/// switch pops back at the end of the 35th.
#[test]
fn a_shot_door_line_runs_through_the_tic() {
    let (mut gs, mut level) = range(46);
    let me = gs.player.handle;
    shoot(&mut gs, &mut level, me, MISSILERANGE);
    for tic in 1..=crate::switch::BUTTONTIME {
        gs.sound.sound_queue.clear();
        assert_eq!(switch(&level), b"SW2", "tic {tic}");
        tick_world(&mut gs, Some(&mut level));
        if tic == 1 {
            assert_eq!(level.sectors[2].ceil_height, fx(102));
        }
    }
    assert_eq!(switch(&level), b"SW1");
    assert!(
        gs.sound
            .sound_queue
            .contains(&SoundRequest::ButtonRelease(0))
    );
}
