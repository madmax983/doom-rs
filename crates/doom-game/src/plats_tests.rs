//! Tests for [`super`]: vanilla `EV_DoPlat`, `EV_StopPlat`,
//! `P_ActivateInStasis` and `T_PlatRaise`.

use super::*;
use crate::prelude::*;
use crate::test_levels::{col, fx, game, joined_columns, mover_tic, take_sector_sounds, thing};
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;

const TAG: u16 = 7;
/// The platform sector, between a floor at 0 and one at 96.
const LIFT: usize = 1;
const LINE: usize = 0;

fn shaft() -> (GameState, Level) {
    let mut level = joined_columns(&[col(0, 256, 0), col(64, 256, TAG), col(96, 256, 0)]);
    level.linedefs[LINE].tag = TAG;
    let gs = game(&level, "E1M3");
    (gs, level)
}

fn floor(level: &Level) -> Fixed16_16 {
    level.sectors[LIFT].floor_height
}

fn status(gs: &GameState) -> PlatStatus {
    gs.movers.active_plats[0].status
}

fn start(gs: &mut GameState, level: &mut Level, kind: PlatType) {
    assert!(ev_do_plat(gs, level, LINE, kind, 24), "{kind:?}");
}

// ---------------------------------------------------------------------------
// EV_DoPlat
// ---------------------------------------------------------------------------

#[test]
fn ev_do_plat_starts_vanilla_platforms() {
    let half = Fixed16_16::from_raw(0x8000);
    for (kind, speed, low, high, wait, status, sfx) in [
        (
            PlatType::DownWaitUpStay,
            fx(4),
            0,
            64,
            105,
            PlatStatus::Down,
            SfxId::PSTART,
        ),
        (
            PlatType::BlazeDwus,
            fx(8),
            0,
            64,
            105,
            PlatStatus::Down,
            SfxId::PSTART,
        ),
        (
            PlatType::RaiseAndChange,
            half,
            64,
            88,
            0,
            PlatStatus::Up,
            SfxId::STNMOV,
        ),
        (
            PlatType::RaiseToNearestAndChange,
            half,
            64,
            96,
            0,
            PlatStatus::Up,
            SfxId::STNMOV,
        ),
    ] {
        let (mut gs, mut level) = shaft();
        start(&mut gs, &mut level, kind);
        let plat = &gs.movers.active_plats[0];
        assert_eq!(plat.sector_index, LIFT);
        assert_eq!(plat.speed, speed, "{kind:?}");
        assert_eq!((plat.low, plat.high), (fx(low), fx(high)), "{kind:?}");
        assert_eq!((plat.wait, plat.status), (wait, status), "{kind:?}");
        assert_eq!(plat.tag, TAG);
        assert_eq!(take_sector_sounds(&mut gs), vec![sfx], "{kind:?}");
    }
}

#[test]
fn raising_platforms_take_the_front_flat_at_the_start() {
    for (kind, special_after) in [
        (PlatType::RaiseAndChange, 7),
        (PlatType::RaiseToNearestAndChange, 0),
    ] {
        let (mut gs, mut level) = shaft();
        level.sectors[0].floor_flat = *b"FLOOR4_8";
        level.sectors[LIFT].special = 7;
        start(&mut gs, &mut level, kind);
        assert_eq!(&level.sectors[LIFT].floor_flat, b"FLOOR4_8", "{kind:?}");
        assert_eq!(level.sectors[LIFT].special, special_after, "{kind:?}");
    }
}

#[test]
fn a_perpetual_platform_draws_its_first_direction() {
    let mut seen = Vec::new();
    for index in 0..16 {
        let (mut gs, mut level) = shaft();
        gs.rng.set_index(index);
        let mut expected = gs.clone();
        start(&mut gs, &mut level, PlatType::PerpetualRaise);
        let want = if expected.p_random() & 1 == 0 {
            PlatStatus::Up
        } else {
            PlatStatus::Down
        };
        assert_eq!(status(&gs), want, "rng index {index}");
        assert_eq!(gs.rng.index(), expected.rng.index(), "one draw");
        let plat = &gs.movers.active_plats[0];
        assert_eq!((plat.low, plat.high), (fx(0), fx(96)));
        if !seen.contains(&want) {
            seen.push(want);
        }
    }
    assert_eq!(seen.len(), 2, "both directions happen");
}

#[test]
fn a_perpetual_platform_above_its_neighbours_stops_at_its_own_height() {
    let (mut gs, mut level) = shaft();
    level.sectors[LIFT].floor_height = fx(128);
    start(&mut gs, &mut level, PlatType::PerpetualRaise);
    assert_eq!(gs.movers.active_plats[0].high, fx(128));
}

#[test]
fn ev_do_plat_skips_a_sector_that_has_a_mover() {
    let (mut gs, mut level) = shaft();
    start(&mut gs, &mut level, PlatType::DownWaitUpStay);
    assert!(!ev_do_plat(
        &mut gs,
        &mut level,
        LINE,
        PlatType::RaiseAndChange,
        24
    ));
    assert_eq!(gs.movers.active_plats.len(), 1);

    let (mut gs, mut level) = shaft();
    crate::floors::ev_do_floor(&mut gs, &level, TAG, crate::state::FloorType::RaiseFloor);
    assert!(!ev_do_plat(
        &mut gs,
        &mut level,
        LINE,
        PlatType::DownWaitUpStay,
        0
    ));
    assert!(!ev_do_plat(
        &mut gs,
        &mut level,
        999,
        PlatType::DownWaitUpStay,
        0
    ));
    assert_eq!(gs.movers.active_plats.len(), 0);
}

// ---------------------------------------------------------------------------
// T_PlatRaise
// ---------------------------------------------------------------------------

#[test]
fn a_lift_goes_down_waits_three_seconds_and_comes_back() {
    let (mut gs, mut level) = shaft();
    start(&mut gs, &mut level, PlatType::DownWaitUpStay);
    // 64 units at 4 a tic: 16 exact steps, `pastdest` on the 17th.
    for _ in 0..16 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!((floor(&level), status(&gs)), (fx(0), PlatStatus::Down));
    mover_tic(&mut gs, &mut level);
    assert_eq!(status(&gs), PlatStatus::Waiting);
    for _ in 0..105 {
        assert_eq!(status(&gs), PlatStatus::Waiting);
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!((floor(&level), status(&gs)), (fx(0), PlatStatus::Up));
    for _ in 0..16 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(floor(&level), fx(64));
    assert_eq!(gs.movers.active_plats.len(), 1);
    mover_tic(&mut gs, &mut level);
    assert_eq!(
        gs.movers.active_plats.len(),
        0,
        "gone on the `pastdest` tic"
    );
    assert_eq!(
        take_sector_sounds(&mut gs),
        vec![SfxId::PSTART, SfxId::PSTOP, SfxId::PSTART, SfxId::PSTOP]
    );
}

#[test]
fn a_platform_rising_into_a_thing_goes_back_down() {
    for kind in [PlatType::DownWaitUpStay, PlatType::PerpetualRaise] {
        let (mut gs, mut level) = shaft();
        start(&mut gs, &mut level, kind);
        level.sectors[LIFT].floor_height = fx(32);
        level.sectors[LIFT].ceil_height = fx(88);
        let _imp = thing(&mut gs, &level, MobjKind::Imp, 384, 128, Bam::ZERO);
        gs.movers.active_plats[0].status = PlatStatus::Up;
        let _ = take_sector_sounds(&mut gs);
        mover_tic(&mut gs, &mut level);
        assert_eq!(floor(&level), fx(32), "{kind:?}");
        assert_eq!(status(&gs), PlatStatus::Down, "{kind:?}");
        assert_eq!(take_sector_sounds(&mut gs), vec![SfxId::PSTART]);
        mover_tic(&mut gs, &mut level);
        assert!(floor(&level) < fx(32), "{kind:?}");
    }
}

#[test]
fn a_perpetual_platform_keeps_going() {
    let (mut gs, mut level) = shaft();
    start(&mut gs, &mut level, PlatType::PerpetualRaise);
    let (mut lows, mut highs) = (0, 0);
    let mut last = floor(&level);
    for _ in 0..1000 {
        mover_tic(&mut gs, &mut level);
        let now = floor(&level);
        lows += u32::from(now == fx(0) && last != now);
        highs += u32::from(now == fx(96) && last != now);
        last = now;
    }
    assert!(lows >= 2 && highs >= 2, "{lows} lows, {highs} highs");
    assert_eq!(gs.movers.active_plats.len(), 1);
}

#[test]
fn a_platform_on_a_missing_sector_is_dropped() {
    let (mut gs, mut level) = shaft();
    start(&mut gs, &mut level, PlatType::DownWaitUpStay);
    gs.movers.active_plats[0].sector_index = 99;
    mover_tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_plats.len(), 0);
}

// ---------------------------------------------------------------------------
// EV_StopPlat and P_ActivateInStasis
// ---------------------------------------------------------------------------

#[test]
fn a_stopped_platform_keeps_its_sector_until_it_is_restarted() {
    let (mut gs, mut level) = shaft();
    start(&mut gs, &mut level, PlatType::PerpetualRaise);
    mover_tic(&mut gs, &mut level);
    let before = status(&gs);
    let height = floor(&level);

    ev_stop_plat(&mut gs, TAG + 1);
    assert_eq!(status(&gs), before, "another tag");
    ev_stop_plat(&mut gs, TAG);
    ev_stop_plat(&mut gs, TAG); // a second stop does not forget the status
    for _ in 0..50 {
        mover_tic(&mut gs, &mut level);
    }
    assert_eq!(status(&gs), PlatStatus::InStasis);
    assert_eq!(floor(&level), height);
    assert!(gs.movers.sector_has_mover(LIFT));

    // The start line restarts it, starts no second one and draws no random.
    let rng = gs.rng.index();
    assert!(!ev_do_plat(
        &mut gs,
        &mut level,
        LINE,
        PlatType::PerpetualRaise,
        0
    ));
    assert_eq!(gs.rng.index(), rng);
    assert_eq!(status(&gs), before);
    mover_tic(&mut gs, &mut level);
    assert_ne!(floor(&level), height);
}
