//! Tests for the player's eye height: `P_CalcHeight`, the hard-landing squat
//! and grunt, the smooth step-up and the death view.

use super::*;
use crate::mobj::{Mobj, flags};
use crate::player::PlayerState;
use crate::sound_prop::SoundRequest;
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, TicCmd};

const FLOOR: i32 = 0;
const CEIL: i32 = 256;

fn unit(n: i32) -> Fixed16_16 {
    Fixed16_16::from_int(n)
}

fn minimal_blockmap() -> doom_map::Blockmap {
    let mut bm = vec![0u8; 14];
    bm[4..6].copy_from_slice(&1u16.to_le_bytes());
    bm[6..8].copy_from_slice(&1u16.to_le_bytes());
    bm[8..10].copy_from_slice(&5u16.to_le_bytes());
    bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
    doom_map::Blockmap::parse_lump(&bm).expect("minimal blockmap parses")
}

/// One open sector, floor 0, ceiling `ceil`: a single subsector (no BSP
/// nodes) bounded by one wall far from the player.
fn room(ceil: i32) -> doom_map::Level {
    use doom_map::{Linedef, Seg, Sidedef, Ssector, Vertex};
    doom_map::Level {
        name: "TEST".to_string(),
        things: vec![],
        linedefs: vec![Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0x0001,
            special: 0,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: doom_map::SIDEDEF_NONE,
        }],
        sidedefs: vec![Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: [0; 8],
            lower_texture: [0; 8],
            middle_texture: *b"WALL\0\0\0\0",
            sector: 0,
        }],
        vertexes: vec![Vertex { x: -128, y: -128 }, Vertex { x: -128, y: 128 }],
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
        sectors: vec![doom_map::Sector {
            floor_height: unit(FLOOR),
            ceil_height: unit(ceil),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: 0,
        }],
        reject: doom_map::Reject::parse_lump(&[0u8], 1).expect("reject parses"),
        blockmap: minimal_blockmap(),
    }
}

#[test]
fn test_room_has_a_floor_under_the_player() {
    let level = room(CEIL);
    assert_eq!(level.floor_at(0, 0), Some(unit(FLOOR)));
}

/// A living player standing at height `z`.
fn player_at(z: i32) -> GameState {
    let mut gs = GameState::new("TEST");
    let mut mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    mo.health = 100;
    mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
    mo.z = unit(z);
    let handle = gs.mobjslab.alloc(mo);
    gs.player = PlayerState::pistol_start(handle);
    crate::weapons::setup_psprites(&mut gs.player);
    reset_view(&mut gs, unit(z));
    gs
}

fn oofs(gs: &GameState) -> usize {
    gs.sound
        .sound_queue
        .iter()
        .filter(|r| matches!(r, SoundRequest::Sfx(SfxId::OOF, ..)))
        .count()
}

/// Tick the player once (as `GameState::tick` does) and advance `level_time`.
fn tic(gs: &mut GameState, level: &mut doom_map::Level) {
    // The player never moves sideways here, so its cached floor and ceiling
    // are those of the room.
    crate::movement::store_tm_heights(&mut gs.mobjslab, gs.player.handle, level);
    crate::tic::tick_player(gs, TicCmd::default(), Some(level));
    crate::tic::think_player_mobj(gs, Some(level));
    gs.stats.level_time += 1;
}

fn player_z(gs: &GameState) -> Fixed16_16 {
    gs.mobjslab.get(gs.player.handle).expect("player").z
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

#[test]
fn standing_view_is_at_rest() {
    assert_eq!(move_viewheight(VIEWHEIGHT.raw(), 0), (VIEWHEIGHT.raw(), 0));
}

#[test]
fn view_recovers_from_the_deepest_squat_and_stays_in_bounds() {
    let (mut vh, mut d) = (
        VIEWHEIGHT.raw(),
        landing_squat(unit(-30)).expect("hard").raw(),
    );
    let mut tics = 0;
    while (vh, d) != (VIEWHEIGHT.raw(), 0) {
        let prev_d = d;
        (vh, d) = move_viewheight(vh, d);
        assert!(
            (MIN_VIEWHEIGHT.raw()..=VIEWHEIGHT.raw()).contains(&vh),
            "vh {vh}"
        );
        assert!(
            d == 0 || d > prev_d,
            "delta must keep rising: {prev_d} -> {d}"
        );
        tics += 1;
        assert!(tics < 100, "view never recovered");
    }
}

#[test]
fn a_too_low_view_is_clamped_and_pushed_up() {
    let (vh, d) = move_viewheight(0, -unit(5).raw());
    assert_eq!(vh, MIN_VIEWHEIGHT.raw());
    assert_eq!(d, 1 + FRACUNIT / 4);
}

#[test]
fn delta_that_would_cancel_out_becomes_one() {
    let (_, d) = move_viewheight(unit(30).raw(), -FRACUNIT / 4);
    assert_eq!(d, 1);
}

#[test]
fn only_falls_faster_than_8_units_a_tic_squat() {
    assert_eq!(landing_squat(unit(-8)), None);
    assert_eq!(landing_squat(unit(-2)), None);
    assert_eq!(landing_squat(Fixed16_16::ZERO), None);
    let just_over = Fixed16_16::from_raw(-HARD_LANDING_SPEED.raw() - 1);
    assert_eq!(
        landing_squat(just_over),
        Some(Fixed16_16::from_raw(just_over.raw() >> 3))
    );
    assert_eq!(landing_squat(unit(-24)), Some(unit(-3)));
}

#[test]
fn dead_view_sinks_one_unit_a_tic_to_six() {
    assert_eq!(sink_dead_viewheight(VIEWHEIGHT), unit(40));
    assert_eq!(sink_dead_viewheight(unit(7)), DEAD_VIEWHEIGHT);
    assert_eq!(
        sink_dead_viewheight(Fixed16_16::from_raw(unit(6).raw() + 0x8000)),
        DEAD_VIEWHEIGHT
    );
    assert_eq!(sink_dead_viewheight(DEAD_VIEWHEIGHT), DEAD_VIEWHEIGHT);
    assert_eq!(sink_dead_viewheight(unit(2)), DEAD_VIEWHEIGHT);
}

#[test]
fn bob_is_quarter_speed_squared_capped_at_maxbob() {
    assert_eq!(bob_amplitude(Fixed16_16::ZERO, Fixed16_16::ZERO), 0);
    assert_eq!(bob_amplitude(unit(4), Fixed16_16::ZERO), unit(4).raw());
    assert_eq!(bob_amplitude(unit(30), unit(30)), MAXBOB);
}

// ---------------------------------------------------------------------------
// Through the player tick
// ---------------------------------------------------------------------------

#[test]
fn spawned_player_sees_from_41_units_up() {
    let gs = player_at(16);
    assert_eq!(gs.player.viewheight, VIEWHEIGHT);
    assert_eq!(gs.player.deltaviewheight, Fixed16_16::ZERO);
    assert_eq!(gs.player.viewz, unit(16) + VIEWHEIGHT);
}

#[test]
fn standing_still_view_is_z_plus_41() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR);
    for _ in 0..5 {
        tic(&mut gs, &mut level);
        assert_eq!(gs.player.viewz, unit(FLOOR) + VIEWHEIGHT);
    }
}

#[test]
fn hard_landing_grunts_once_and_dips_the_view() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR + 160);
    let mut landed = None;
    for t in 0..60 {
        tic(&mut gs, &mut level);
        if player_z(&gs) == unit(FLOOR) && landed.is_none() {
            landed = Some(t);
            assert_eq!(oofs(&gs), 1, "the landing tic grunts");
            assert!(
                gs.player.deltaviewheight < Fixed16_16::ZERO,
                "a hard landing starts the squat"
            );
        }
    }
    let landed = landed.expect("player reached the floor");
    assert!(landed > 0);
    assert_eq!(oofs(&gs), 1, "only one grunt per landing");
    // The squat has played out and the view is back at rest.
    assert_eq!(gs.player.viewheight, VIEWHEIGHT);
    assert_eq!(gs.player.deltaviewheight, Fixed16_16::ZERO);
    assert_eq!(gs.player.viewz, unit(FLOOR) + VIEWHEIGHT);
}

#[test]
fn hard_landing_view_dips_below_standing_then_recovers() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR + 160);
    let mut lowest = VIEWHEIGHT;
    for _ in 0..60 {
        tic(&mut gs, &mut level);
        if player_z(&gs) == unit(FLOOR) {
            lowest = lowest.min(gs.player.viewheight);
            assert!(gs.player.viewheight >= MIN_VIEWHEIGHT);
        }
    }
    assert!(lowest < VIEWHEIGHT, "the view must dip: lowest {lowest:?}");
    assert_eq!(gs.player.viewheight, VIEWHEIGHT);
}

#[test]
fn a_short_drop_lands_silently() {
    let mut level = room(CEIL);
    // 16 units: momz reaches -2, -3, -4, -5, -6 at most, never past -8.
    let mut gs = player_at(FLOOR + 16);
    for _ in 0..20 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(player_z(&gs), unit(FLOOR));
    assert_eq!(oofs(&gs), 0);
    assert_eq!(gs.player.viewheight, VIEWHEIGHT);
}

#[test]
fn airborne_view_follows_z_without_bob() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR + 100);
    tic(&mut gs, &mut level); // first tic: still on the start height
    tic(&mut gs, &mut level);
    // Off the ground at the start of the tic: viewz = z + viewheight, from
    // the z before this tic's fall.
    let z_after = player_z(&gs);
    assert!(z_after < unit(FLOOR + 100));
    assert!(
        gs.player.viewz > z_after + VIEWHEIGHT,
        "view uses start-of-tic z"
    );
}

#[test]
fn low_ceiling_holds_the_view_4_units_under_it() {
    let mut level = room(40);
    let mut gs = player_at(FLOOR);
    // `P_SpawnPlayer` seeds the cached ceiling `P_CalcHeight` reads.
    let mo = gs.mobjslab.get_mut(gs.player.handle).expect("player");
    crate::spawn::seed_floor_ceiling(&level, mo);
    tic(&mut gs, &mut level);
    assert_eq!(gs.player.viewz, unit(36));
}

#[test]
fn stepping_up_lowers_the_view_by_the_step_and_eases_back() {
    let mut gs = player_at(FLOOR);
    step_up(&mut gs, unit(FLOOR), unit(FLOOR + 16));
    assert_eq!(gs.player.viewheight, VIEWHEIGHT - unit(16));
    assert_eq!(
        gs.player.deltaviewheight,
        Fixed16_16::from_raw(unit(16).raw() >> 3)
    );
    // Not below the floor: nothing to smooth.
    let before = (gs.player.viewheight, gs.player.deltaviewheight);
    step_up(&mut gs, unit(20), unit(16));
    assert_eq!((gs.player.viewheight, gs.player.deltaviewheight), before);
}

#[test]
fn dead_player_view_sinks_to_six_units() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR);
    gs.player.apply_damage(200);
    assert!(gs.player.is_dead());
    tic(&mut gs, &mut level);
    assert_eq!(gs.player.viewheight, unit(40));
    for _ in 0..60 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(gs.player.viewheight, DEAD_VIEWHEIGHT);
    assert_eq!(gs.player.viewz, unit(FLOOR) + DEAD_VIEWHEIGHT);
}

#[test]
fn reset_view_of_a_dead_player_starts_sunk() {
    let mut gs = player_at(FLOOR);
    gs.player.apply_damage(200);
    reset_view(&mut gs, unit(8));
    assert_eq!(gs.player.viewheight, DEAD_VIEWHEIGHT);
    assert_eq!(gs.player.viewz, unit(8) + DEAD_VIEWHEIGHT);
}

// ---------------------------------------------------------------------------
// `onground` while a teleport's reactiontime skips P_MovePlayer
// ---------------------------------------------------------------------------

/// Put the player's feet at `z` and freeze it for `tics`, as `EV_Teleport`
/// does.
fn freeze_at(gs: &mut GameState, z: i32, tics: i32) {
    let handle = gs.player.handle;
    let mo = gs.mobjslab.get_mut(handle).expect("player");
    mo.z = unit(z);
    mo.momz = Fixed16_16::ZERO;
    mo.reactiontime = tics;
}

#[test]
fn a_player_teleported_in_mid_air_keeps_its_airborne_view_while_frozen() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR + 64);
    tic(&mut gs, &mut level); // P_MovePlayer: not on the ground
    gs.player.viewheight = unit(30);
    gs.player.deltaviewheight = unit(1);
    freeze_at(&mut gs, FLOOR, 3);

    for frozen in 0..3 {
        tic(&mut gs, &mut level);
        assert_eq!(gs.player.viewheight, unit(30), "frozen tic {frozen}");
        assert_eq!(gs.player.viewz, unit(FLOOR + 30));
    }
    tic(&mut gs, &mut level);
    assert_eq!(
        gs.player.viewheight,
        unit(31),
        "P_MovePlayer sees the floor again"
    );
}

#[test]
fn a_grounded_player_lifted_while_frozen_still_counts_as_on_the_ground() {
    let mut level = room(CEIL);
    let mut gs = player_at(FLOOR);
    tic(&mut gs, &mut level);
    gs.player.viewheight = unit(30);
    gs.player.deltaviewheight = unit(1);
    freeze_at(&mut gs, FLOOR + 64, 1);

    tic(&mut gs, &mut level);
    assert_eq!(gs.player.viewheight, unit(31), "still recovering");
    let (vh, z) = (gs.player.viewheight, player_z(&gs));
    assert!(z > unit(FLOOR), "in the air by now");
    tic(&mut gs, &mut level);
    assert_eq!(gs.player.viewheight, vh, "airborne once P_MovePlayer runs");
}
