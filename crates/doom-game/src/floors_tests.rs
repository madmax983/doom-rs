//! Tests for [`super`]: vanilla `EV_DoFloor`, `EV_BuildStairs`, `EV_DoDonut`
//! and `T_MoveFloor`.

use super::*;
use crate::test_levels::{
    col, flip, fx, game, joined_columns, mover_tic, take_sector_sounds, thing,
};
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;

const TAG: u16 = 7;
/// The moving sector of [`three`].
const MOVER: usize = 1;

/// The tagged sector (floor 8) between a low room and a high one.
fn three() -> (GameState, Level) {
    let level = joined_columns(&[col(-16, 100, 0), col(8, 128, TAG), col(40, 160, 0)]);
    let gs = game(&level, "E1M1");
    (gs, level)
}

fn floor(level: &Level, sector: usize) -> Fixed16_16 {
    level.sectors[sector].floor_height
}

/// Run movers until every floor has arrived; returns the tics it took.
fn run_out(gs: &mut GameState, level: &mut Level) -> u32 {
    let mut tics = 0;
    while !gs.movers.active_floors.is_empty() {
        assert!(tics < 2000, "floor never arrives");
        mover_tic(gs, level);
        tics += 1;
    }
    tics
}

// ---------------------------------------------------------------------------
// EV_DoFloor
// ---------------------------------------------------------------------------

#[test]
fn ev_do_floor_starts_vanilla_floors() {
    use MoveDirection::{Down, Up};
    for (kind, dir, speed, dest) in [
        (FloorType::LowerFloor, Down, 1, 40),
        (FloorType::LowerFloorToLowest, Down, 1, -16),
        (FloorType::LowerAndChange, Down, 1, -16),
        (FloorType::TurboLower, Down, 4, 48),
        (FloorType::RaiseFloor, Up, 1, 100),
        (FloorType::RaiseFloorCrush, Up, 1, 92),
        (FloorType::RaiseFloorToNearest, Up, 1, 40),
        (FloorType::RaiseFloorTurbo, Up, 4, 40),
        (FloorType::RaiseFloor24, Up, 1, 32),
        (FloorType::RaiseFloor24AndChange, Up, 1, 32),
        (FloorType::RaiseFloor512, Up, 1, 520),
    ] {
        let (mut gs, level) = three();
        assert!(ev_do_floor(&mut gs, &level, TAG, kind), "{kind:?}");
        let mover = &gs.movers.active_floors[0];
        assert_eq!(mover.sector_index, MOVER);
        assert_eq!(mover.floor_type, kind);
        assert_eq!(mover.direction, dir, "{kind:?}");
        assert_eq!(mover.speed, fx(speed), "{kind:?}");
        assert_eq!(mover.dest_height, fx(dest), "{kind:?}");
        let crush = if kind == FloorType::RaiseFloorCrush {
            CrushBehavior::Crush
        } else {
            CrushBehavior::NoCrush
        };
        assert_eq!(mover.crush, crush, "{kind:?}");
    }
}

#[test]
fn turbo_lower_onto_its_own_height_does_not_add_8() {
    let (mut gs, mut level) = three();
    level.sectors[MOVER].floor_height = fx(40);
    ev_do_floor(&mut gs, &level, TAG, FloorType::TurboLower);
    assert_eq!(gs.movers.active_floors[0].dest_height, fx(40));
}

#[test]
fn raise_floor_stops_at_its_own_ceiling_when_that_is_lower() {
    let (mut gs, mut level) = three();
    level.sectors[MOVER].ceil_height = fx(72);
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloor);
    assert_eq!(gs.movers.active_floors[0].dest_height, fx(72));
}

#[test]
fn raise_to_texture_climbs_by_the_shortest_lower_texture() {
    let (mut gs, mut level) = three();
    for side in &mut level.sidedefs {
        side.lower_texture = [0; 8];
    }
    assert_eq!(shortest_lower_texture(&level, MOVER), 0, "no texture");
    // The side of line 0 that faces the mover.
    let side = usize::from(level.linedefs[0].left_sidedef);
    level.sidedefs[side].lower_texture = *b"STEP1\0\0\0";
    assert_eq!(shortest_lower_texture(&level, MOVER), 128);
    level.sidedefs[side].y_offset = -16;
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseToTexture);
    assert_eq!(gs.movers.active_floors[0].dest_height, fx(8 + 16));
}

#[test]
fn only_a_donut_line_starts_a_donut_ring() {
    let (mut gs, level) = three();
    ev_do_floor(&mut gs, &level, TAG, FloorType::DonutRaise);
    assert_eq!(gs.movers.active_floors.len(), 0);
}

#[test]
fn ev_do_floor_skips_a_sector_that_has_a_mover() {
    let (mut gs, mut level) = three();
    assert!(ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloor));
    assert!(!ev_do_floor(&mut gs, &level, TAG, FloorType::LowerFloor));
    assert_eq!(gs.movers.active_floors.len(), 1);

    // A door owns the sector as well, and a skipped sector keeps its flat.
    let (mut gs, _) = three();
    level.linedefs[0].tag = TAG;
    level.sectors[0].floor_flat = *b"NUKAGE1\0";
    crate::doors::ev_do_door(&mut gs, &level, TAG, crate::state::DoorKind::Normal);
    assert!(!ev_do_floor_line(
        &mut gs,
        &mut level,
        0,
        FloorType::RaiseFloor24AndChange
    ));
    assert_eq!(&level.sectors[MOVER].floor_flat, b"FLAT1\0\0\0");
}

#[test]
fn raise_24_and_change_takes_the_front_sector_at_the_start() {
    let (mut gs, mut level) = three();
    level.linedefs[0].tag = TAG;
    level.sectors[0].floor_flat = *b"NUKAGE1\0";
    level.sectors[0].special = 5;
    assert!(ev_do_floor_line(
        &mut gs,
        &mut level,
        0,
        FloorType::RaiseFloor24AndChange
    ));
    assert_eq!(&level.sectors[MOVER].floor_flat, b"NUKAGE1\0");
    assert_eq!(level.sectors[MOVER].special, 5);
    assert_eq!(floor(&level, MOVER), fx(8), "still at the bottom");
    assert!(!ev_do_floor_line(
        &mut gs,
        &mut level,
        999,
        FloorType::RaiseFloor
    ));
}

// ---------------------------------------------------------------------------
// T_MoveFloor
// ---------------------------------------------------------------------------

#[test]
fn a_floor_arrives_one_tic_after_an_exact_landing() {
    let (mut gs, mut level) = three();
    gs.stats.level_time = 1;
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloorTurbo);
    // 8 -> 40 at 4 a tic: eight exact steps.
    for _ in 0..8 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(floor(&level, MOVER), fx(40));
    assert_eq!(gs.movers.active_floors.len(), 1, "still `ok`");
    let _ = take_sector_sounds(&mut gs);
    gs.stats.level_time = 9; // not a `stnmov` tic
    mover_tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_floors.len(), 0);
    assert_eq!(take_sector_sounds(&mut gs), vec![SfxId::PSTOP]);
}

#[test]
fn a_floor_that_overshoots_arrives_on_that_tic() {
    let (mut gs, mut level) = three();
    level.sectors[2].floor_height = fx(39);
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloorTurbo);
    assert_eq!(run_out(&mut gs, &mut level), 8);
    assert_eq!(floor(&level, MOVER), fx(39));
}

#[test]
fn a_floor_waits_under_a_thing_that_does_not_fit() {
    let (mut gs, mut level) = three();
    level.sectors[MOVER].ceil_height = fx(66);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 384, 128, Bam::ZERO);
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloorTurbo);
    for _ in 0..5 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(floor(&level, MOVER), fx(8), "56 tall under 58 of room");
    gs.mobjslab.unset_thing_position(imp);
    gs.mobjslab.free(imp);
    mover_tic(&mut gs, &mut level);
    assert_eq!(floor(&level, MOVER), fx(12));
}

#[test]
fn a_floor_on_a_missing_sector_is_dropped() {
    let (mut gs, mut level) = three();
    ev_do_floor(&mut gs, &level, TAG, FloorType::RaiseFloor);
    gs.movers.active_floors[0].sector_index = 99;
    mover_tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_floors.len(), 0);
}

// ---------------------------------------------------------------------------
// lowerAndChange
// ---------------------------------------------------------------------------

/// The gap this milestone closes: the new flat and special come with the
/// arrival, not with the switch.
#[test]
fn lower_and_change_changes_on_arrival() {
    let (mut gs, mut level) = three();
    level.sectors[0].floor_flat = *b"NUKAGE1\0";
    level.sectors[0].special = 7;
    ev_do_floor(&mut gs, &level, TAG, FloorType::LowerAndChange);
    // 8 -> -16: 24 exact steps, `pastdest` on the 25th.
    for _ in 0..24 {
        mover_tic(&mut gs, &mut level);
        assert_eq!(&level.sectors[MOVER].floor_flat, b"FLAT1\0\0\0");
        assert_eq!(level.sectors[MOVER].special, 0);
    }
    assert_eq!(floor(&level, MOVER), fx(-16));
    mover_tic(&mut gs, &mut level);
    assert_eq!(&level.sectors[MOVER].floor_flat, b"NUKAGE1\0");
    assert_eq!(level.sectors[MOVER].special, 7);
    assert_eq!(gs.movers.active_floors.len(), 0);
}

#[test]
fn lower_and_change_looks_through_either_side_of_a_line() {
    for flipped in [false, true] {
        let (_, mut level) = three();
        if flipped {
            flip(&mut level, 0);
        }
        assert_eq!(change_model(&level, MOVER, fx(-16)), Some(0));
    }
}

#[test]
fn lower_and_change_without_a_model_keeps_its_own_flat_and_special() {
    // The sector is its own lowest: no neighbour is at that height.
    let (mut gs, mut level) = three();
    level.sectors[MOVER].floor_height = fx(-32);
    level.sectors[MOVER].special = 9;
    ev_do_floor(&mut gs, &level, TAG, FloorType::LowerAndChange);
    run_out(&mut gs, &mut level);
    assert_eq!(&level.sectors[MOVER].floor_flat, b"FLAT1\0\0\0");
    assert_eq!(level.sectors[MOVER].special, 9);
}

/// Vanilla's loop takes its line count from the neighbour it just looked at.
#[test]
fn a_neighbour_with_few_lines_ends_the_model_search() {
    // Sector 1's lines: join 0, join 1, its wall. The low room is behind join
    // 1. Room 0 has two lines (join 0 and a wall), enough to reach join 1.
    let mut level = joined_columns(&[col(40, 128, 0), col(8, 128, TAG), col(-16, 100, 0)]);
    assert_eq!(change_model(&level, MOVER, fx(-16)), Some(2));
    // With only the join left, the search stops before join 1.
    let wall = level.linedefs.len() - 3;
    level.linedefs[wall].right_sidedef = SIDEDEF_NONE;
    assert_eq!(change_model(&level, MOVER, fx(-16)), None);
}

// ---------------------------------------------------------------------------
// EV_BuildStairs
// ---------------------------------------------------------------------------

fn staircase() -> (GameState, Level) {
    let level = joined_columns(&[
        col(0, 256, 0),
        col(0, 256, TAG),
        col(0, 256, 0),
        col(0, 256, 0),
        col(0, 256, 0),
    ]);
    let gs = game(&level, "E1M8");
    (gs, level)
}

fn steps(gs: &GameState) -> Vec<(usize, i32)> {
    gs.movers
        .active_floors
        .iter()
        .map(|f| (f.sector_index, f.dest_height.to_int()))
        .collect()
}

#[test]
fn stairs_climb_through_matching_flats() {
    for (kind, speed, rise) in [
        (StairType::Build8, FLOORSPEED_STAIRS, 8),
        (StairType::Turbo16, FLOORSPEED_TURBO, 16),
    ] {
        let (mut gs, mut level) = staircase();
        level.sectors[4].floor_flat = *b"OTHER\0\0\0";
        assert!(ev_build_stairs(&mut gs, &level, TAG, kind));
        assert_eq!(steps(&gs), vec![(1, rise), (2, 2 * rise), (3, 3 * rise)]);
        assert!(gs.movers.active_floors.iter().all(|f| f.speed == speed));
        run_out(&mut gs, &mut level);
        assert_eq!(floor(&level, 3), fx(3 * rise), "{kind:?}");
        assert_eq!(floor(&level, 4), fx(0));
    }
}

#[test]
fn stairs_only_follow_the_front_of_a_line() {
    let (mut gs, mut level) = staircase();
    flip(&mut level, 2);
    ev_build_stairs(&mut gs, &level, TAG, StairType::Build8);
    assert_eq!(steps(&gs), vec![(1, 8), (2, 16)]);
}

#[test]
fn a_busy_step_ends_the_climb_and_a_busy_start_starts_nothing() {
    let (mut gs, mut level) = staircase();
    level.sectors[3].tag = 9;
    ev_do_floor(&mut gs, &level, 9, FloorType::RaiseFloor512);
    ev_build_stairs(&mut gs, &level, TAG, StairType::Build8);
    assert_eq!(steps(&gs), vec![(3, 512), (1, 8), (2, 16)]);
    assert!(!ev_build_stairs(&mut gs, &level, TAG, StairType::Build8));
}

/// The step after a busy one still counts it: `height += stairsize` comes
/// before the `specialdata` check.
#[test]
fn a_busy_neighbour_still_adds_to_the_height() {
    let (mut gs, mut level) = staircase();
    // Sector 1 meets the busy sector 4 on line 0 before sector 2 on line 1.
    let (front, back) = (
        usize::from(level.linedefs[0].right_sidedef),
        usize::from(level.linedefs[0].left_sidedef),
    );
    level.sidedefs[front].sector = 1;
    level.sidedefs[back].sector = 4;
    level.sectors[4].tag = 9;
    level.sectors[3].floor_flat = *b"OTHER\0\0\0";
    ev_do_floor(&mut gs, &level, 9, FloorType::RaiseFloor512);
    ev_build_stairs(&mut gs, &level, TAG, StairType::Build8);
    assert_eq!(steps(&gs), vec![(4, 512), (1, 8), (2, 24)]);
}

/// The unset `crush` of a stair step: it hurts what it squeezes and goes back.
#[test]
fn a_blocked_step_hurts_and_goes_back() {
    let (mut gs, mut level) = staircase();
    level.sectors[MOVER].ceil_height = fx(56);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 384, 128, Bam::ZERO);
    let health = gs.mobjslab.get(imp).expect("imp").health;
    ev_build_stairs(&mut gs, &level, TAG, StairType::Turbo16);
    gs.stats.level_time = 4;
    mover_tic(&mut gs, &mut level);
    assert_eq!(floor(&level, MOVER), fx(0));
    assert_eq!(gs.mobjslab.get(imp).expect("imp").health, health - 10);
}

// ---------------------------------------------------------------------------
// EV_DoDonut
// ---------------------------------------------------------------------------

/// Pillar 0 (tagged, floor 32), ring 1 (nukage at -16), model 2 (floor 8).
fn donut() -> (GameState, Level) {
    let mut level = joined_columns(&[col(32, 128, TAG), col(-16, 128, 0), col(8, 128, 0)]);
    flip(&mut level, 0); // front: the ring
    level.sectors[1].floor_flat = *b"NUKAGE1\0";
    level.sectors[1].special = 7;
    level.sectors[2].floor_flat = *b"MFLR8_1\0";
    let gs = game(&level, "E2M2");
    (gs, level)
}

/// The gap this milestone closes: the ring's flat and special change when it
/// arrives.
#[test]
fn a_donut_ring_changes_on_arrival() {
    let (mut gs, mut level) = donut();
    assert!(ev_do_donut(&mut gs, &level, TAG));
    let movers = &gs.movers.active_floors;
    assert_eq!(
        movers
            .iter()
            .map(|f| (f.sector_index, f.floor_type, f.direction, f.dest_height))
            .collect::<Vec<_>>(),
        vec![
            (1, FloorType::DonutRaise, MoveDirection::Up, fx(8)),
            (0, FloorType::LowerFloor, MoveDirection::Down, fx(8)),
        ]
    );
    assert!(movers.iter().all(|f| f.speed == FLOORSPEED_DONUT));

    // 24 units each at half a unit a tic: 48 exact steps.
    for _ in 0..48 {
        mover_tic(&mut gs, &mut level);
        assert_eq!(&level.sectors[1].floor_flat, b"NUKAGE1\0");
        assert_eq!(level.sectors[1].special, 7);
    }
    assert_eq!((floor(&level, 0), floor(&level, 1)), (fx(8), fx(8)));
    mover_tic(&mut gs, &mut level);
    assert_eq!(&level.sectors[1].floor_flat, b"MFLR8_1\0");
    assert_eq!(level.sectors[1].special, 0);
    assert_eq!(
        &level.sectors[0].floor_flat, b"FLAT1\0\0\0",
        "the pillar keeps its flat"
    );
    assert_eq!(gs.movers.active_floors.len(), 0);
}

#[test]
fn a_donut_needs_a_free_pillar_with_a_ring() {
    let (mut gs, mut level) = donut();
    assert!(ev_do_donut(&mut gs, &level, TAG));
    assert!(
        !ev_do_donut(&mut gs, &level, TAG),
        "the pillar moves already"
    );

    // The pillar's first line is one-sided: started, but nothing moves.
    let (mut gs, _) = donut();
    level.linedefs[0].flags = 0;
    assert!(ev_do_donut(&mut gs, &level, TAG));
    assert_eq!(gs.movers.active_floors.len(), 0);
}

#[test]
fn a_donut_ring_that_ends_at_a_wall_goes_to_height_zero() {
    let (mut gs, mut level) = donut();
    level.linedefs[1].left_sidedef = SIDEDEF_NONE;
    assert!(ev_do_donut(&mut gs, &level, TAG));
    let ring = &gs.movers.active_floors[0];
    assert_eq!(ring.dest_height, fx(0));
    assert_eq!(&ring.texture, b"NUKAGE1\0");
}
