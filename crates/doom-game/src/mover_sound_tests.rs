//! Tests for vanilla moving-sector sounds (`stnmov`, `pstart`, `pstop`,
//! door open/close).

use super::*;
use crate::sound_prop::{SectorId, SoundOrigin};
use crate::specials;
use doom_types::Fixed16_16;

const TAG: u16 = 7;
/// The tagged (moving) sector in [`two_sector_level`].
const MOVER: usize = 1;

fn minimal_blockmap() -> doom_map::Blockmap {
    let mut bm = vec![0u8; 14];
    bm[4..6].copy_from_slice(&1u16.to_le_bytes());
    bm[6..8].copy_from_slice(&1u16.to_le_bytes());
    bm[8..10].copy_from_slice(&5u16.to_le_bytes());
    bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
    doom_map::Blockmap::parse_lump(&bm).expect("minimal blockmap parses")
}

fn sector(floor: i32, ceil: i32, tag: u16) -> doom_map::Sector {
    doom_map::Sector {
        floor_height: Fixed16_16::from_int(floor),
        ceil_height: Fixed16_16::from_int(ceil),
        floor_flat: *b"FLAT1\0\0\0",
        ceil_flat: *b"FLAT2\0\0\0",
        light_level: 192,
        special: 0,
        tag,
    }
}

fn sidedef(sector: u16) -> doom_map::Sidedef {
    doom_map::Sidedef {
        x_offset: 0,
        y_offset: 0,
        upper_texture: [0; 8],
        lower_texture: [0; 8],
        middle_texture: [0; 8],
        sector,
    }
}

/// Sector 0 (`outer`) and the tagged sector 1 (`mover`) joined by one
/// two-sided line from (0, 0) to (64, 32).
fn two_sector_level(outer: (i32, i32), mover: (i32, i32)) -> Level {
    doom_map::Level {
        name: "TEST".to_string(),
        things: vec![],
        linedefs: vec![doom_map::Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0x0004,
            special: 0,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: 1,
        }],
        sidedefs: vec![sidedef(0), sidedef(1)],
        vertexes: vec![
            doom_map::Vertex { x: 0, y: 0 },
            doom_map::Vertex { x: 64, y: 32 },
        ],
        segs: vec![],
        ssectors: vec![],
        nodes: vec![],
        sectors: vec![sector(outer.0, outer.1, 0), sector(mover.0, mover.1, TAG)],
        reject: doom_map::Reject::parse_lump(&[0u8], 2).expect("reject parses"),
        blockmap: minimal_blockmap(),
    }
}

/// Every mover thinker, in `tick_world` order.
fn tick_movers(gs: &mut GameState, level: &mut Level) {
    specials::tick_doors(gs, level);
    crate::ceiling::tick_ceilings(gs, level);
    specials::tick_floors(gs, level);
    specials::tick_lifts(gs, level);
    specials::tick_platforms(gs, level);
}

fn movers_active(gs: &GameState) -> bool {
    let m = &gs.movers;
    !(m.active_doors.is_empty()
        && m.active_ceilings.is_empty()
        && m.active_floors.is_empty()
        && m.lifts.is_empty()
        && m.active_platforms.is_empty())
}

/// Drain the queued sector sounds as `(level_time, sfx)`.
fn drain(gs: &mut GameState) -> Vec<(u32, SfxId)> {
    let t = gs.stats.level_time;
    gs.sound
        .sound_queue
        .drain(..)
        .map(|req| {
            assert_eq!(
                req.origin(),
                Some(SoundOrigin::Sector(SectorId::from_index(MOVER))),
                "mover sounds come from the moving sector"
            );
            (t, req.sfx())
        })
        .collect()
}

/// Run movers for at most `max_tics` tics or until none is left, advancing
/// `level_time` after each tic as `tick_world` does. Returns the sounds and
/// the `level_time` of the last tic run.
fn run(gs: &mut GameState, level: &mut Level, max_tics: u32) -> (Vec<(u32, SfxId)>, u32) {
    let mut out = drain(gs);
    let mut last = gs.stats.level_time;
    for _ in 0..max_tics {
        if !movers_active(gs) {
            break;
        }
        last = gs.stats.level_time;
        tick_movers(gs, level);
        out.extend(drain(gs));
        gs.stats.level_time += 1;
    }
    (out, last)
}

fn only(events: &[(u32, SfxId)], sfx: SfxId) -> Vec<u32> {
    events
        .iter()
        .filter(|&&(_, s)| s == sfx)
        .map(|&(t, _)| t)
        .collect()
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

#[test]
fn stnmov_plays_every_eighth_tic() {
    for t in 0..64u32 {
        assert_eq!(stnmov_due(t), t % 8 == 0, "level_time {t}");
    }
    assert!(!stnmov_due(u32::MAX));
    assert!(stnmov_due(u32::MAX - 7));
}

#[test]
fn only_the_silent_crusher_stops_with_pstop() {
    for ty in [
        CeilingType::LowerToFloor,
        CeilingType::CrushAndRaise,
        CeilingType::LowerAndCrush,
        CeilingType::FastCrushAndRaise,
        CeilingType::RaiseToHighest,
    ] {
        assert!(!ceiling_is_silent(ty));
        assert_eq!(ceiling_stop_sfx(ty), None);
    }
    assert!(ceiling_is_silent(CeilingType::SilentCrush));
    assert_eq!(
        ceiling_stop_sfx(CeilingType::SilentCrush),
        Some(SfxId::PSTOP)
    );
}

#[test]
fn sector_sound_comes_from_the_sector_sound_origin() {
    let level = two_sector_level((0, 128), (64, 192));
    let mut gs = GameState::new("TEST");
    start_sector_sound(&mut gs, &level, MOVER, SfxId::NONE);
    start_sector_sound(&mut gs, &level, MOVER, SfxId::PSTOP);
    assert_eq!(
        gs.sound.sound_queue,
        vec![SoundRequest::SectorSfx(
            SfxId::PSTOP,
            SectorId(1),
            Fixed16_16::from_int(32),
            Fixed16_16::from_int(16),
        )]
    );
    let req = gs.sound.sound_queue[0];
    assert_eq!(req.origin_handle(), None);
    assert_eq!(
        req.emitter(),
        Some((Fixed16_16::from_int(32), Fixed16_16::from_int(16)))
    );
}

// ---------------------------------------------------------------------------
// Floors (T_MoveFloor)
// ---------------------------------------------------------------------------

#[test]
fn lowering_floor_grinds_every_8_tics_then_stops() {
    let mut level = two_sector_level((0, 128), (64, 192));
    let mut gs = GameState::new("TEST");
    specials::ev_floor_lower_to_lowest(&mut gs, &level, TAG, Fixed16_16::from_int(1));
    let (events, last) = run(&mut gs, &mut level, 200);

    assert_eq!(level.sectors[MOVER].floor_height, Fixed16_16::ZERO);
    assert!(!movers_active(&gs));
    let expected: Vec<u32> = (0..=last).filter(|t| t % 8 == 0).collect();
    assert_eq!(only(&events, SfxId::STNMOV), expected);
    assert_eq!(events.last(), Some(&(last, SfxId::PSTOP)));
    assert_eq!(only(&events, SfxId::PSTOP).len(), 1);
    assert_eq!(only(&events, SfxId::PSTART), Vec::<u32>::new());
}

#[test]
fn raising_floor_grinds_and_stops() {
    let mut level = two_sector_level((40, 128), (0, 128));
    let mut gs = GameState::new("TEST");
    gs.stats.level_time = 3;
    specials::ev_floor_raise_to_nearest(&mut gs, &level, TAG, Fixed16_16::from_int(1));
    let (events, last) = run(&mut gs, &mut level, 200);

    assert_eq!(level.sectors[MOVER].floor_height, Fixed16_16::from_int(40));
    let expected: Vec<u32> = (3..=last).filter(|t| t % 8 == 0).collect();
    assert_eq!(only(&events, SfxId::STNMOV), expected);
    assert_eq!(events.last(), Some(&(last, SfxId::PSTOP)));
}

#[test]
fn pstop_follows_stnmov_on_the_arrival_tic() {
    // Eight units at one unit per tic, starting at level_time 0: the floor
    // lands on 0 at level_time 7 and arrives (`pastdest`) on the tic that
    // runs at level_time 8, which is also a stnmov tic. Vanilla plays stnmov
    // first and pstop cuts it off.
    let mut level = two_sector_level((0, 128), (8, 128));
    let mut gs = GameState::new("TEST");
    specials::ev_floor_lower_to_lowest(&mut gs, &level, TAG, Fixed16_16::from_int(1));
    let (events, last) = run(&mut gs, &mut level, 50);
    assert_eq!(last, 8);
    assert_eq!(
        events,
        vec![(0, SfxId::STNMOV), (8, SfxId::STNMOV), (8, SfxId::PSTOP)]
    );
}

#[test]
fn stairs_grind_like_floors() {
    let mut level = two_sector_level((0, 128), (0, 128));
    let mut gs = GameState::new("TEST");
    specials::ev_build_stairs(
        &mut gs,
        &level,
        MOVER,
        specials::StairType::Build8,
        crate::state::CrushBehavior::NoCrush,
    );
    let (events, last) = run(&mut gs, &mut level, 50);
    assert_eq!(level.sectors[MOVER].floor_height, Fixed16_16::from_int(8));
    let expected: Vec<u32> = (0..=last).filter(|t| t % 8 == 0).collect();
    assert_eq!(only(&events, SfxId::STNMOV), expected);
    assert_eq!(events.last(), Some(&(last, SfxId::PSTOP)));
}

// ---------------------------------------------------------------------------
// Ceilings (T_MoveCeiling)
// ---------------------------------------------------------------------------

#[test]
fn lowering_ceiling_grinds_and_stops_silently() {
    let mut level = two_sector_level((0, 128), (0, 64));
    let mut gs = GameState::new("TEST");
    crate::ceiling::ev_do_ceiling(&mut gs, &level, TAG, CeilingType::LowerToFloor);
    let (events, last) = run(&mut gs, &mut level, 200);

    assert_eq!(level.sectors[MOVER].ceil_height, Fixed16_16::ZERO);
    let expected: Vec<u32> = (0..=last).filter(|t| t % 8 == 0).collect();
    assert_eq!(only(&events, SfxId::STNMOV), expected);
    assert_eq!(only(&events, SfxId::PSTOP), Vec::<u32>::new(), "{events:?}");
}

#[test]
fn crusher_grinds_both_ways_without_pstop() {
    let mut level = two_sector_level((0, 128), (0, 32));
    let mut gs = GameState::new("TEST");
    crate::ceiling::ev_do_ceiling(&mut gs, &level, TAG, CeilingType::CrushAndRaise);
    let (events, _) = run(&mut gs, &mut level, 120);

    let expected: Vec<u32> = (0..120).filter(|t| t % 8 == 0).collect();
    assert_eq!(only(&events, SfxId::STNMOV), expected);
    assert_eq!(only(&events, SfxId::PSTOP), Vec::<u32>::new());
}

#[test]
fn silent_crusher_only_plays_pstop_at_each_end() {
    let mut level = two_sector_level((0, 128), (0, 32));
    let mut gs = GameState::new("TEST");
    crate::ceiling::ev_do_ceiling(&mut gs, &level, TAG, CeilingType::SilentCrush);
    assert_eq!(
        gs.movers.active_ceilings[0].speed,
        Fixed16_16::from_int(1),
        "vanilla silentCrushAndRaise moves at CEILSPEED"
    );
    let (events, _) = run(&mut gs, &mut level, 120);

    assert_eq!(
        only(&events, SfxId::STNMOV),
        Vec::<u32>::new(),
        "{events:?}"
    );
    let stops = only(&events, SfxId::PSTOP);
    assert!(stops.len() >= 2, "bottom and top of the stroke: {events:?}");
    assert_eq!(events.len(), stops.len());
}

#[test]
fn line_141_starts_the_silent_crusher() {
    let mut level = two_sector_level((0, 128), (0, 32));
    level.linedefs[0].special = 141;
    level.linedefs[0].tag = TAG;
    let mut gs = GameState::new("TEST");
    assert!(crate::linedef_dispatch::dispatch_linedef(
        &mut gs,
        &mut level,
        0,
        141,
        crate::linedef_dispatch::TriggerType::WalkOnce,
        crate::mobj::MobjHandle::NULL,
        0,
    ));
    assert_eq!(
        gs.movers.active_ceilings[0].ceiling_type,
        CeilingType::SilentCrush
    );
}

// ---------------------------------------------------------------------------
// Platforms and lifts (T_PlatRaise)
// ---------------------------------------------------------------------------

#[test]
fn lift_plays_pstart_and_pstop_each_leg_and_never_grinds() {
    let mut level = two_sector_level((0, 128), (64, 192));
    let mut gs = GameState::new("TEST");
    assert_eq!(
        specials::ev_do_lift(&mut gs, &level, TAG, Fixed16_16::from_int(4), 105),
        1
    );
    let (events, _) = run(&mut gs, &mut level, 400);

    let sfx: Vec<SfxId> = events.iter().map(|&(_, s)| s).collect();
    assert_eq!(
        sfx,
        vec![SfxId::PSTART, SfxId::PSTOP, SfxId::PSTART, SfxId::PSTOP],
        "{events:?}"
    );
    assert_eq!(level.sectors[MOVER].floor_height, Fixed16_16::from_int(64));
}

#[test]
fn perpetual_platform_restarts_with_pstart_after_each_wait() {
    let mut level = two_sector_level((0, 128), (32, 160));
    let mut gs = GameState::new("TEST");
    specials::ev_perpetual_platform(&mut gs, &level, TAG, Fixed16_16::from_int(8));
    let (events, _) = run(&mut gs, &mut level, 300);

    let sfx: Vec<SfxId> = events.iter().map(|&(_, s)| s).collect();
    assert!(sfx.len() >= 5, "{events:?}");
    for (i, s) in sfx.iter().enumerate() {
        let want = if i % 2 == 0 {
            SfxId::PSTART
        } else {
            SfxId::PSTOP
        };
        assert_eq!(*s, want, "event {i} of {events:?}");
    }
}

#[test]
fn raise_and_change_platform_grinds_from_the_start() {
    for special in [22u16, 66] {
        let mut level = two_sector_level((24, 128), (0, 128));
        level.linedefs[0].tag = TAG;
        let mut gs = GameState::new("TEST");
        gs.stats.level_time = 5;
        let trigger = crate::linedef_dispatch::classify_trigger(special).expect("plat trigger");
        assert!(crate::linedef_dispatch::dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            special,
            trigger,
            crate::mobj::MobjHandle::NULL,
            0,
        ));
        assert_eq!(
            drain(&mut gs),
            vec![(5, SfxId::STNMOV)],
            "EV_DoPlat plays stnmov for special {special}"
        );
        let (events, last) = run(&mut gs, &mut level, 200);
        assert_eq!(level.sectors[MOVER].floor_height, Fixed16_16::from_int(24));
        let expected: Vec<u32> = (5..=last).filter(|t| t % 8 == 0).collect();
        assert_eq!(only(&events, SfxId::STNMOV), expected);
        assert_eq!(events.last(), Some(&(last, SfxId::PSTOP)));
    }
}

// ---------------------------------------------------------------------------
// Doors (T_VerticalDoor)
// ---------------------------------------------------------------------------

fn door_cycle(speed: crate::linedef_dispatch::DoorSpeed) -> Vec<SfxId> {
    let mut level = two_sector_level((0, 128), (0, 0));
    let mut gs = GameState::new("TEST");
    crate::linedef_dispatch::ev_do_door_by_tag(
        &mut gs,
        &level,
        TAG,
        crate::linedef_dispatch::DoorBehavior::OpenWaitClose,
        speed,
    );
    let (events, _) = run(&mut gs, &mut level, 600);
    assert_eq!(level.sectors[MOVER].ceil_height, Fixed16_16::ZERO);
    events.into_iter().map(|(_, s)| s).collect()
}

#[test]
fn normal_door_opens_and_closes_without_grinding() {
    assert_eq!(
        door_cycle(crate::linedef_dispatch::DoorSpeed::Normal),
        vec![SfxId::DOROPN, SfxId::DORCLS]
    );
}

#[test]
fn blazing_door_slams_shut_with_a_second_bdcls() {
    assert_eq!(
        door_cycle(crate::linedef_dispatch::DoorSpeed::Blazing),
        vec![SfxId::BDOPN, SfxId::BDCLS, SfxId::BDCLS]
    );
}

#[test]
fn tagged_door_that_is_already_open_starts_silently() {
    // Open height is the lowest neighbouring ceiling - 4 = 124.
    let level = two_sector_level((0, 128), (0, 124));
    let mut gs = GameState::new("TEST");
    crate::linedef_dispatch::ev_do_door_by_tag(
        &mut gs,
        &level,
        TAG,
        crate::linedef_dispatch::DoorBehavior::OpenStay,
        crate::linedef_dispatch::DoorSpeed::Normal,
    );
    assert_eq!(gs.movers.active_doors.len(), 1);
    assert_eq!(gs.sound.sound_queue, Vec::new());
}
