//! Tests for [`super`]: vanilla `EV_DoDoor`, `EV_VerticalDoor`, the timed door
//! specials and `T_VerticalDoor`.

use super::*;
use crate::prelude::*;
use crate::state::{PlatMover, PlatStatus, PlatType};
use crate::test_levels::{
    col, fx, game, joined_columns, mover_tic, player, take_sector_sounds, thing,
};
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;

const TAG: u16 = 7;
/// The door sector, between two rooms with ceilings 128 and 160.
const DOOR: usize = 1;
/// The line between room 0 (its front) and the door.
const LINE: usize = 0;

/// Two rooms and a door between them with its ceiling at `ceil`.
fn doorway(ceil: i16) -> (GameState, Level) {
    let level = joined_columns(&[col(0, 128, 0), col(0, ceil, TAG), col(0, 160, 0)]);
    let gs = game(&level, "E1M1");
    (gs, level)
}

/// [`doorway`] with a manual door line and the player in front of it.
fn manual(special: u16, ceil: i16) -> (GameState, Level, MobjHandle) {
    let (mut gs, mut level) = doorway(ceil);
    level.linedefs[LINE].special = special;
    let me = player(&mut gs, &level, 128, 128);
    (gs, level, me)
}

fn ceil(level: &Level) -> Fixed16_16 {
    level.sectors[DOOR].ceil_height
}

fn direction(gs: &GameState) -> DoorDirection {
    gs.movers.active_doors[0].direction
}

/// Run movers until none is left; returns the tics it took.
fn run_out(gs: &mut GameState, level: &mut Level, limit: u32) -> u32 {
    let mut tics = 0;
    while !gs.movers.active_doors.is_empty() {
        assert!(tics < limit, "door still running after {limit} tics");
        mover_tic(gs, level);
        tics += 1;
    }
    tics
}

// ---------------------------------------------------------------------------
// EV_DoDoor
// ---------------------------------------------------------------------------

#[test]
fn ev_do_door_starts_vanilla_doors() {
    use DoorDirection::{Down, Up};
    // Open height: the lowest neighbouring ceiling (128) less 4.
    for (kind, speed, top, dir, sfx) in [
        (DoorKind::Normal, 2, 124, Up, SfxId::DOROPN),
        (DoorKind::Open, 2, 124, Up, SfxId::DOROPN),
        (DoorKind::Close, 2, 124, Down, SfxId::DORCLS),
        (DoorKind::Close30ThenOpen, 2, 64, Down, SfxId::DORCLS),
        (DoorKind::BlazeRaise, 8, 124, Up, SfxId::BDOPN),
        (DoorKind::BlazeOpen, 8, 124, Up, SfxId::BDOPN),
        (DoorKind::BlazeClose, 8, 124, Down, SfxId::BDCLS),
    ] {
        let (mut gs, level) = doorway(64);
        assert!(ev_do_door(&mut gs, &level, TAG, kind), "{kind:?}");
        let door = &gs.movers.active_doors[0];
        assert_eq!(door.sector_index, DOOR, "{kind:?}");
        assert_eq!(door.kind, kind);
        assert_eq!(door.speed, fx(speed), "{kind:?}");
        assert_eq!(door.top_height, fx(top), "{kind:?}");
        assert_eq!(door.direction, dir, "{kind:?}");
        assert_eq!(door.top_wait, VDOORWAIT, "{kind:?}");
        assert_eq!(take_sector_sounds(&mut gs), vec![sfx], "{kind:?}");
    }
}

#[test]
fn ev_do_door_skips_a_sector_that_has_a_mover() {
    let (mut gs, level) = doorway(0);
    assert!(ev_do_door(&mut gs, &level, TAG, DoorKind::Normal));
    let _ = take_sector_sounds(&mut gs);
    assert!(!ev_do_door(&mut gs, &level, TAG, DoorKind::Close));
    assert_eq!(gs.movers.active_doors.len(), 1);
    assert_eq!(take_sector_sounds(&mut gs), Vec::new());
}

#[test]
fn ev_do_door_without_a_tagged_sector_does_nothing() {
    let (mut gs, level) = doorway(0);
    assert!(!ev_do_door(&mut gs, &level, TAG + 1, DoorKind::Normal));
    assert_eq!(gs.movers.active_doors.len(), 0);
}

#[test]
fn a_door_that_is_already_open_starts_silently() {
    let (mut gs, level) = doorway(124);
    assert!(ev_do_door(&mut gs, &level, TAG, DoorKind::Open));
    assert_eq!(take_sector_sounds(&mut gs), Vec::new());
}

// ---------------------------------------------------------------------------
// T_VerticalDoor
// ---------------------------------------------------------------------------

#[test]
fn a_normal_door_opens_waits_150_tics_and_closes() {
    let (mut gs, mut level) = doorway(0);
    ev_do_door(&mut gs, &level, TAG, DoorKind::Normal);
    // 124 units at 2 a tic: 62 exact steps, then `pastdest`.
    for _ in 0..62 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(124));
    assert_eq!(direction(&gs), DoorDirection::Up, "exact landing is `ok`");
    mover_tic(&mut gs, &mut level);
    assert_eq!(direction(&gs), DoorDirection::Waiting);
    assert_eq!(gs.movers.active_doors[0].top_countdown, 150);
    for _ in 0..149 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(direction(&gs), DoorDirection::Waiting);
    // The tic the wait ends only turns the door round.
    mover_tic(&mut gs, &mut level);
    assert_eq!(direction(&gs), DoorDirection::Down);
    assert_eq!(ceil(&level), fx(124));
    assert_eq!(run_out(&mut gs, &mut level, 100), 63);
    assert_eq!(ceil(&level), fx(0));
    assert_eq!(
        take_sector_sounds(&mut gs),
        vec![SfxId::DOROPN, SfxId::DORCLS]
    );
}

#[test]
fn a_blazing_door_slams_with_a_second_bdcls() {
    let (mut gs, mut level) = doorway(0);
    ev_do_door(&mut gs, &level, TAG, DoorKind::BlazeRaise);
    run_out(&mut gs, &mut level, 400);
    assert_eq!(
        take_sector_sounds(&mut gs),
        vec![SfxId::BDOPN, SfxId::BDCLS, SfxId::BDCLS]
    );
}

#[test]
fn open_doors_stay_open_and_free_their_sector() {
    for kind in [DoorKind::Open, DoorKind::BlazeOpen] {
        let (mut gs, mut level) = doorway(0);
        ev_do_door(&mut gs, &level, TAG, kind);
        run_out(&mut gs, &mut level, 100);
        assert_eq!(ceil(&level), fx(124), "{kind:?}");
        assert!(!gs.movers.sector_has_mover(DOOR));
    }
}

#[test]
fn close_30_then_open_goes_back_to_where_it_was() {
    let (mut gs, mut level) = doorway(100);
    ev_do_door(&mut gs, &level, TAG, DoorKind::Close30ThenOpen);
    for _ in 0..51 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(0));
    assert_eq!(gs.movers.active_doors[0].top_countdown, DOOR_30_SECONDS);
    assert_eq!(run_out(&mut gs, &mut level, 1200), 1050 + 51);
    assert_eq!(ceil(&level), fx(100));
    assert_eq!(
        take_sector_sounds(&mut gs),
        vec![SfxId::DORCLS, SfxId::DOROPN]
    );
}

#[test]
fn a_closing_door_goes_back_up_on_a_live_thing() {
    for (kind, reopens) in [
        (DoorKind::Normal, true),
        (DoorKind::Close30ThenOpen, true),
        (DoorKind::BlazeRaise, true),
        (DoorKind::Close, false),
        (DoorKind::BlazeClose, false),
    ] {
        let (mut gs, mut level) = doorway(57);
        let imp = thing(&mut gs, &level, MobjKind::Imp, 384, 128, Bam::ZERO);
        let health = gs.mobjslab.get(imp).expect("imp").health;
        add_door(&mut gs, DOOR, kind, fx(124), DoorDirection::Down, 0);
        mover_tic(&mut gs, &mut level);
        assert_eq!(ceil(&level), fx(57), "{kind:?}: the step is undone");
        if reopens {
            assert_eq!(direction(&gs), DoorDirection::Up, "{kind:?}");
            assert_eq!(take_sector_sounds(&mut gs), vec![SfxId::DOROPN]);
        } else {
            for _ in 0..5 {
                mover_tic(&mut gs, &mut level);
            }
            assert_eq!(direction(&gs), DoorDirection::Down, "{kind:?}");
            assert_eq!(ceil(&level), fx(57), "{kind:?}: keeps pressing");
            assert_eq!(take_sector_sounds(&mut gs), Vec::new());
        }
        assert_eq!(
            gs.mobjslab.get(imp).expect("imp").health,
            health,
            "doors never hurt"
        );
    }
}

#[test]
fn a_door_on_a_missing_sector_is_dropped() {
    let (mut gs, mut level) = doorway(0);
    add_door(&mut gs, 99, DoorKind::Normal, fx(1), DoorDirection::Up, 0);
    mover_tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_doors.len(), 0);
}

// ---------------------------------------------------------------------------
// EV_VerticalDoor
// ---------------------------------------------------------------------------

#[test]
fn manual_lines_open_the_sector_behind_them() {
    for (special, kind, sfx) in [
        (1, DoorKind::Normal, SfxId::DOROPN),
        (26, DoorKind::Normal, SfxId::DOROPN),
        (27, DoorKind::Normal, SfxId::DOROPN),
        (28, DoorKind::Normal, SfxId::DOROPN),
        (31, DoorKind::Open, SfxId::DOROPN),
        (32, DoorKind::Open, SfxId::DOROPN),
        (33, DoorKind::Open, SfxId::DOROPN),
        (34, DoorKind::Open, SfxId::DOROPN),
        (117, DoorKind::BlazeRaise, SfxId::BDOPN),
        (118, DoorKind::BlazeOpen, SfxId::BDOPN),
    ] {
        let (mut gs, level, me) = manual(special, 0);
        assert!(ev_vertical_door(&mut gs, &level, LINE, me), "{special}");
        let door = &gs.movers.active_doors[0];
        assert_eq!((door.sector_index, door.kind), (DOOR, kind), "{special}");
        assert_eq!(door.top_height, fx(124), "{special}");
        assert_eq!(take_sector_sounds(&mut gs), vec![sfx], "{special}");
    }
}

/// The gap this milestone closes: using an open DR door shuts it at once,
/// without a sound at the press.
#[test]
fn using_an_open_door_again_closes_it() {
    let (mut gs, mut level, me) = manual(1, 0);
    ev_vertical_door(&mut gs, &level, LINE, me);
    for _ in 0..70 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(direction(&gs), DoorDirection::Waiting);
    let _ = take_sector_sounds(&mut gs);

    assert!(ev_vertical_door(&mut gs, &level, LINE, me));
    assert_eq!(gs.movers.active_doors.len(), 1, "the same door");
    assert_eq!(direction(&gs), DoorDirection::Down);
    assert_eq!(take_sector_sounds(&mut gs), Vec::new());
    mover_tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(122));
}

#[test]
fn each_use_turns_a_moving_door_round() {
    for special in [1, 26, 27, 28, 117] {
        let (mut gs, mut level, me) = manual(special, 0);
        ev_vertical_door(&mut gs, &level, LINE, me);
        mover_tic(&mut gs, &mut level);
        assert!(ev_vertical_door(&mut gs, &level, LINE, me));
        assert_eq!(direction(&gs), DoorDirection::Down, "{special}");
        assert!(ev_vertical_door(&mut gs, &level, LINE, me));
        assert_eq!(direction(&gs), DoorDirection::Up, "{special}");
        assert_eq!(gs.movers.active_doors.len(), 1, "{special}");
    }
}

#[test]
fn monsters_reopen_doors_but_never_close_them() {
    let (mut gs, mut level, me) = manual(1, 0);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 200, 128, Bam::ZERO);
    ev_vertical_door(&mut gs, &level, LINE, me);
    mover_tic(&mut gs, &mut level);
    assert!(!ev_vertical_door(&mut gs, &level, LINE, imp));
    assert_eq!(direction(&gs), DoorDirection::Up);
    gs.movers.active_doors[0].direction = DoorDirection::Down;
    assert!(ev_vertical_door(&mut gs, &level, LINE, imp));
    assert_eq!(direction(&gs), DoorDirection::Up);
}

/// "ONLY FOR RAISE DOORS, NOT OPENs": an open-and-stay line starts a second
/// thinker, as in vanilla.
#[test]
fn an_open_door_line_does_not_look_for_a_mover() {
    let (mut gs, level, me) = manual(31, 0);
    assert!(ev_vertical_door(&mut gs, &level, LINE, me));
    assert!(ev_vertical_door(&mut gs, &level, LINE, me));
    assert_eq!(gs.movers.active_doors.len(), 2);
}

/// Vanilla writes `door->direction` through a `plat_t`, which hits
/// `plat->wait`.
#[test]
fn using_a_door_line_on_a_platform_changes_its_wait() {
    let (mut gs, level, me) = manual(1, 0);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 200, 128, Bam::ZERO);
    gs.movers.active_plats.push(PlatMover {
        thinker: 1,
        sector_index: DOOR,
        plat_type: PlatType::DownWaitUpStay,
        speed: fx(4),
        low: fx(0),
        high: fx(0),
        wait: 105,
        count: 0,
        status: PlatStatus::Down,
        old_status: PlatStatus::Up,
        tag: TAG,
    });
    assert!(!ev_vertical_door(&mut gs, &level, LINE, imp));
    assert_eq!(gs.movers.active_plats[0].wait, 105);
    assert!(ev_vertical_door(&mut gs, &level, LINE, me));
    assert_eq!(gs.movers.active_plats[0].wait, -1);
    assert!(ev_vertical_door(&mut gs, &level, LINE, imp));
    assert_eq!(gs.movers.active_plats[0].wait, 1);
    assert_eq!(gs.movers.active_doors.len(), 0);
}

#[test]
fn a_door_line_leaves_a_moving_floor_alone() {
    let (mut gs, level, me) = manual(1, 0);
    assert!(crate::floors::ev_do_floor(
        &mut gs,
        &level,
        TAG,
        crate::state::FloorType::RaiseFloor24
    ));
    assert!(!ev_vertical_door(&mut gs, &level, LINE, me));
    assert_eq!(gs.movers.active_doors.len(), 0);
}

#[test]
fn lines_that_are_not_doors_do_nothing() {
    let (mut gs, mut level, me) = manual(11, 0);
    assert!(!ev_vertical_door(&mut gs, &level, LINE, me));
    assert!(!ev_vertical_door(&mut gs, &level, 999, me));
    // One-sided: vanilla stops with an error.
    level.linedefs[LINE].special = 1;
    level.linedefs[LINE].left_sidedef = doom_map::SIDEDEF_NONE;
    assert!(!ev_vertical_door(&mut gs, &level, LINE, me));
    assert_eq!(gs.movers.active_doors.len(), 0);
}

// ---------------------------------------------------------------------------
// Sector specials 10 and 14
// ---------------------------------------------------------------------------

#[test]
fn special_14_opens_after_five_minutes_then_acts_like_a_normal_door() {
    let (mut gs, mut level) = doorway(0);
    level.sectors[DOOR].special = 14;
    spawn_door_specials(&mut gs, &mut level);
    assert_eq!(level.sectors[DOOR].special, 0);
    assert!(gs.movers.sector_has_mover(DOOR), "it owns its sector");

    for _ in 0..10_499 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(0));
    assert_eq!(take_sector_sounds(&mut gs), Vec::new());
    mover_tic(&mut gs, &mut level);
    assert_eq!(take_sector_sounds(&mut gs), vec![SfxId::DOROPN]);
    assert_eq!(ceil(&level), fx(0), "it moves on the next tic");
    assert_eq!(gs.movers.active_doors[0].kind, DoorKind::Normal);
    // Open (63), wait (150), close (63).
    assert_eq!(run_out(&mut gs, &mut level, 400), 63 + 150 + 63);
    assert_eq!(ceil(&level), fx(0));
}

#[test]
fn special_10_closes_after_thirty_seconds() {
    let (mut gs, mut level) = doorway(100);
    level.sectors[DOOR].special = 10;
    level.sectors[0].special = 9; // a secret: not a door
    spawn_door_specials(&mut gs, &mut level);
    assert_eq!(level.sectors[DOOR].special, 0);
    assert_eq!(level.sectors[0].special, 9);
    assert_eq!(gs.movers.active_doors.len(), 1);

    for _ in 0..1050 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(100));
    assert_eq!(take_sector_sounds(&mut gs), vec![SfxId::DORCLS]);
    assert_eq!(run_out(&mut gs, &mut level, 100), 51);
    assert_eq!(ceil(&level), fx(0));
}
