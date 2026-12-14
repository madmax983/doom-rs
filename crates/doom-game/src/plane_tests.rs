//! Tests for [`super`]: vanilla `T_MovePlane` / `P_ChangeSector`, and the
//! movers that use them (doors, floors, lifts, perpetual platforms).

use super::*;
use crate::mobj::{Mobj, MobjHandle};
use crate::sound_prop::SoundRequest;
use crate::state::{DoorMover, FloorMover, FloorType, LiftMover, LiftStatus, MoveDirection};
use crate::state::{PerpetualPlatform, PlatformStatus};
use doom_types::Bam;
use doom_types::sfx::SfxId;

pub const LIFT: usize = 1;

pub fn fx(v: i32) -> Fixed16_16 {
    Fixed16_16::from_int(v)
}

/// [`make_lift_bsp_level`] plus a `GameState` whose thing blockmap matches it,
/// so allocated things are linked where `P_ChangeSector` looks for them.
pub fn setup(right_floor: i16, left_floor: i16) -> (GameState, Level) {
    let level = make_lift_bsp_level(right_floor, left_floor);
    let mut gs = GameState::new("TEST");
    let bm = &level.blockmap;
    gs.mobjslab
        .setup_blockmap(bm.x_origin, bm.y_origin, bm.x_count, bm.y_count);
    (gs, level)
}

pub fn sector_sounds(gs: &GameState) -> Vec<SfxId> {
    gs.sound
        .sound_queue
        .iter()
        .filter(|r| matches!(r, SoundRequest::SectorSfx(..)))
        .map(SoundRequest::sfx)
        .collect()
}

fn step(
    gs: &mut GameState,
    level: &mut Level,
    speed: i32,
    dest: i32,
    crush: bool,
    surface: Surface,
    up: bool,
) -> PlaneResult {
    t_move_plane(gs, level, LIFT, fx(speed), fx(dest), crush, surface, up)
}

/// Two-sector BSP level split by a vertical two-sided line at x=64.
/// Sector 0 (right, x>64) has floor `right_floor`; sector 1 (left, x<64) is
/// the "lift" with floor `left_floor`.  Includes BSP nodes + a blockmap so
/// `support_state_at` resolves real floor heights (not the fallback).
fn make_lift_bsp_level(right_floor: i16, left_floor: i16) -> doom_map::Level {
    use doom_map::{
        Blockmap, FLAG_TWO_SIDED, Linedef, Reject, Sector, Seg, Sidedef, Ssector, Vertex,
    };
    const NODE_SUBSECTOR_BIT: u16 = 0x8000;

    let vertexes = vec![
        Vertex { x: 64, y: -128 },
        Vertex { x: 64, y: 128 },
        Vertex { x: 0, y: -128 },
        Vertex { x: 0, y: 128 },
    ];
    let linedefs = vec![
        Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: FLAG_TWO_SIDED,
            special: 0,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: 1,
        },
        Linedef {
            from_vertex: 2,
            to_vertex: 3,
            flags: FLAG_TWO_SIDED,
            special: 0,
            tag: 0,
            right_sidedef: 0,
            left_sidedef: 1,
        },
    ];
    let sidedefs = vec![
        Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"UPPER\0\0\0",
            lower_texture: *b"LOWER\0\0\0",
            middle_texture: *b"-\0\0\0\0\0\0\0",
            sector: 0,
        },
        Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"UPPER\0\0\0",
            lower_texture: *b"LOWER\0\0\0",
            middle_texture: *b"-\0\0\0\0\0\0\0",
            sector: 1,
        },
    ];
    let sectors = vec![
        Sector {
            floor_height: doom_types::Fixed16_16::from_int(i32::from(right_floor)),
            ceil_height: doom_types::Fixed16_16::from_int(128),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: 0,
        },
        Sector {
            floor_height: doom_types::Fixed16_16::from_int(i32::from(left_floor)),
            ceil_height: doom_types::Fixed16_16::from_int(128),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: 0,
        },
    ];
    let segs = vec![
        Seg {
            from_vertex: 0,
            to_vertex: 1,
            angle: 0,
            linedef: 0,
            direction: 0,
            offset: 0,
        },
        Seg {
            from_vertex: 3,
            to_vertex: 2,
            angle: 0,
            linedef: 1,
            direction: 1,
            offset: 0,
        },
    ];
    let ssectors = vec![
        Ssector {
            seg_count: 1,
            first_seg: 0,
        },
        Ssector {
            seg_count: 1,
            first_seg: 1,
        },
    ];
    let nodes = vec![doom_map::Node {
        x: 64,
        y: 0,
        dx: 0,
        dy: 1,
        right_bbox: doom_map::NodeBBox {
            ymax: 128,
            ymin: -128,
            xmin: 64,
            xmax: 256,
        },
        left_bbox: doom_map::NodeBBox {
            ymax: 128,
            ymin: -128,
            xmin: -128,
            xmax: 64,
        },
        right_child: NODE_SUBSECTOR_BIT,
        left_child: NODE_SUBSECTOR_BIT | 1,
    }];

    // Blockmap: 2 columns x 1 row, 128-unit blocks, origin (0,0). Both the
    // x=64 line (col 0) and the x=0 line (col 0) live in the left block.
    let mut bm_data = Vec::new();
    bm_data.extend_from_slice(&0i16.to_le_bytes()); // x origin
    bm_data.extend_from_slice(&0i16.to_le_bytes()); // y origin
    bm_data.extend_from_slice(&2u16.to_le_bytes()); // columns
    bm_data.extend_from_slice(&1u16.to_le_bytes()); // rows
    let data_start = 4u16 + 2;
    bm_data.extend_from_slice(&data_start.to_le_bytes()); // offset for block 0
    bm_data.extend_from_slice(&(data_start + 4).to_le_bytes()); // offset for block 1
    // Block 0: linedefs 0 and 1.
    bm_data.extend_from_slice(&0u16.to_le_bytes());
    bm_data.extend_from_slice(&0u16.to_le_bytes());
    bm_data.extend_from_slice(&1u16.to_le_bytes());
    bm_data.extend_from_slice(&0xFFFFu16.to_le_bytes());
    // Block 1: empty.
    bm_data.extend_from_slice(&0u16.to_le_bytes());
    bm_data.extend_from_slice(&0xFFFFu16.to_le_bytes());
    let blockmap = Blockmap::parse_lump(&bm_data).expect("blockmap must parse");
    let reject = Reject::parse_lump(&[0u8; 1], 2).expect("reject must parse");

    doom_map::Level {
        name: "LIFT".to_string(),
        things: vec![],
        linedefs,
        sidedefs,
        vertexes,
        segs,
        ssectors,
        nodes,
        sectors,
        reject,
        blockmap,
    }
}

/// A shootable imp-sized thing at `(x, y, z)` whose `floorz`/`ceilingz` are
/// those of its box there, as its last `P_TryMove` would have left them.
pub fn add_thing(gs: &mut GameState, level: &Level, x: i32, y: i32, z: i32) -> MobjHandle {
    let mut mo = Mobj::new(
        MobjKind::Imp,
        Fixed16_16::from_int(x),
        Fixed16_16::from_int(y),
        Bam::ZERO,
    );
    mo.health = 60;
    mo.flags = crate::mobj::flags::MF_SOLID | crate::mobj::flags::MF_SHOOTABLE;
    mo.radius = Fixed16_16::from_int(16);
    mo.height = Fixed16_16::from_int(56);
    mo.z = Fixed16_16::from_int(z);
    let handle = gs.mobjslab.alloc(mo);
    crate::movement::store_tm_heights(&mut gs.mobjslab, handle, level);
    handle
}

/// Turn a live actor into a resting corpse (vanilla `P_KillMobj`: height >> 2,
/// health <= 0).
pub fn make_corpse(gs: &mut GameState, handle: MobjHandle) {
    let mo = gs.mobjslab.get_mut(handle).unwrap();
    mo.health = -60;
    mo.height = Fixed16_16(mo.height.raw() >> 2); // 56 -> 14
}

// ---------------------------------------------------------------------------
// T_MovePlane: arrival timing
// ---------------------------------------------------------------------------

#[test]
fn exact_landing_is_ok_and_pastdest_comes_next_tic() {
    let (mut gs, mut level) = setup(0, 8);
    // 8 -> 0 at speed 4: two exact steps, then `pastdest`.
    assert_eq!(
        step(&mut gs, &mut level, 4, 0, false, Surface::Floor, false),
        PlaneResult::Ok
    );
    assert_eq!(
        step(&mut gs, &mut level, 4, 0, false, Surface::Floor, false),
        PlaneResult::Ok
    );
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
    assert_eq!(
        step(&mut gs, &mut level, 4, 0, false, Surface::Floor, false),
        PlaneResult::PastDest
    );
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
}

#[test]
fn rising_exact_landing_is_ok_then_pastdest() {
    let (mut gs, mut level) = setup(0, 0);
    assert_eq!(
        step(&mut gs, &mut level, 8, 8, false, Surface::Floor, true),
        PlaneResult::Ok
    );
    assert_eq!(level.sectors[LIFT].floor_height, fx(8));
    assert_eq!(
        step(&mut gs, &mut level, 8, 8, false, Surface::Floor, true),
        PlaneResult::PastDest
    );
}

#[test]
fn ceiling_overshoot_returns_pastdest_at_dest() {
    let (mut gs, mut level) = setup(0, 0);
    // Ceiling 128 -> 125 at speed 4: 124 < 125, so pastdest on the first tic.
    assert_eq!(
        step(&mut gs, &mut level, 4, 125, false, Surface::Ceiling, false),
        PlaneResult::PastDest
    );
    assert_eq!(level.sectors[LIFT].ceil_height, fx(125));
}

#[test]
fn out_of_range_sector_is_pastdest() {
    let (mut gs, mut level) = setup(0, 0);
    let res = t_move_plane(
        &mut gs,
        &mut level,
        99,
        fx(1),
        fx(0),
        false,
        Surface::Floor,
        false,
    );
    assert_eq!(res, PlaneResult::PastDest);
}

// ---------------------------------------------------------------------------
// P_ThingHeightClip: riders and floaters
// ---------------------------------------------------------------------------

#[test]
fn lowering_floor_drags_riders_but_not_floaters() {
    let (mut gs, mut level) = setup(0, 64);
    let rider = add_thing(&mut gs, &level, 32, 0, 64);
    // Origin in the low sector, bbox over the lift edge: it stands on the lift.
    let edge_rider = add_thing(&mut gs, &level, 72, 0, 64);
    // Floating at z 60 (head at 116, under the 128 ceiling).
    let floater = add_thing(&mut gs, &level, 32, 96, 60);

    assert_eq!(
        step(&mut gs, &mut level, 24, 0, false, Surface::Floor, false),
        PlaneResult::Ok
    );

    assert_eq!(level.sectors[LIFT].floor_height, fx(40));
    assert_eq!(gs.mobjslab.get(rider).unwrap().z, fx(40));
    assert_eq!(gs.mobjslab.get(edge_rider).unwrap().z, fx(40));
    assert_eq!(gs.mobjslab.get(floater).unwrap().z, fx(60));
}

#[test]
fn rising_floor_carries_rider_up() {
    let (mut gs, mut level) = setup(0, 32);
    let rider = add_thing(&mut gs, &level, 32, 0, 32);
    assert_eq!(
        step(&mut gs, &mut level, 24, 64, false, Surface::Floor, true),
        PlaneResult::Ok
    );
    assert_eq!(gs.mobjslab.get(rider).unwrap().z, fx(56));
}

#[test]
fn lowering_ceiling_pushes_a_floater_down() {
    let (mut gs, mut level) = setup(0, 0);
    // Floating at z 60 with height 56: top at 116.
    let floater = add_thing(&mut gs, &level, 32, 0, 60);
    assert_eq!(
        step(&mut gs, &mut level, 20, 0, false, Surface::Ceiling, false),
        PlaneResult::Ok
    );
    assert_eq!(level.sectors[LIFT].ceil_height, fx(108));
    assert_eq!(gs.mobjslab.get(floater).unwrap().z, fx(52));
}

#[test]
fn noblockmap_things_are_not_reclipped() {
    let (mut gs, mut level) = setup(0, 64);
    let mut mo = Mobj::new(MobjKind::Blood, fx(32), fx(0), Bam::ZERO);
    mo.flags = flags::MF_NOBLOCKMAP;
    mo.z = fx(64);
    let blood = gs.mobjslab.alloc(mo);
    step(&mut gs, &mut level, 8, 0, false, Surface::Floor, false);
    assert_eq!(gs.mobjslab.get(blood).unwrap().z, fx(64));
}

// ---------------------------------------------------------------------------
// PIT_ChangeSector: crunching and nofit
// ---------------------------------------------------------------------------

#[test]
fn closing_ceiling_gibs_a_corpse() {
    let (mut gs, mut level) = setup(0, 0);
    let body = add_thing(&mut gs, &level, 32, 0, 0);
    make_corpse(&mut gs, body);
    // 128 -> 10 in one step: below the corpse's height of 14.
    let res = step(&mut gs, &mut level, 118, 0, false, Surface::Ceiling, false);
    assert_eq!(res, PlaneResult::Ok, "corpses never block a plane");
    assert_eq!(level.sectors[LIFT].ceil_height, fx(10));
    let mo = gs.mobjslab.get(body).unwrap();
    assert_eq!(mo.state, crate::mobj::StateNum(crate::states::ids::S_GIBS));
    assert_eq!(mo.height, Fixed16_16::ZERO);
    assert_eq!(mo.radius, Fixed16_16::ZERO);
    assert_eq!(mo.flags & flags::MF_SOLID, 0);
}

#[test]
fn a_fitting_corpse_is_left_alone() {
    let (mut gs, mut level) = setup(0, 0);
    let body = add_thing(&mut gs, &level, 32, 0, 0);
    make_corpse(&mut gs, body);
    let before = gs.mobjslab.get(body).unwrap().state;
    step(&mut gs, &mut level, 8, 0, false, Surface::Ceiling, false);
    let mo = gs.mobjslab.get(body).unwrap();
    assert_eq!(mo.state, before);
    assert_ne!(mo.height, Fixed16_16::ZERO);
}

#[test]
fn dropped_items_that_do_not_fit_are_removed() {
    let (mut gs, mut level) = setup(0, 0);
    let mut mo = Mobj::new(MobjKind::Clip, fx(32), fx(0), Bam::ZERO);
    mo.flags = flags::MF_SPECIAL | flags::MF_DROPPED;
    mo.health = 1000; // mobjinfo spawnhealth for items
    mo.radius = fx(20);
    mo.height = fx(16);
    let clip = gs.mobjslab.alloc(mo);
    assert_eq!(
        step(&mut gs, &mut level, 120, 0, false, Surface::Ceiling, false),
        PlaneResult::Ok
    );
    assert!(gs.mobjslab.get(clip).is_none());
}

#[test]
fn ceiling_onto_a_live_thing_reverts_and_reports_crushed() {
    let (mut gs, mut level) = setup(0, 0);
    let live = add_thing(&mut gs, &level, 32, 0, 0); // height 56
    let before = gs.mobjslab.get(live).unwrap().state;
    // 128 -> 50: the imp no longer fits.
    let res = step(&mut gs, &mut level, 78, 0, false, Surface::Ceiling, false);
    assert_eq!(res, PlaneResult::Crushed);
    assert_eq!(level.sectors[LIFT].ceil_height, fx(128), "plane goes back");
    let mo = gs.mobjslab.get(live).unwrap();
    assert_eq!(mo.state, before, "live things are never gibbed");
    assert_eq!(mo.health, 60, "no damage without crush");
    assert_ne!(mo.flags & flags::MF_SOLID, 0);
}

#[test]
fn crushing_ceiling_keeps_moving_and_damages_every_fourth_tic() {
    let (mut gs, mut level) = setup(0, 0);
    let live = add_thing(&mut gs, &level, 32, 0, 0);
    gs.stats.level_time = 4;
    let res = step(&mut gs, &mut level, 78, 0, true, Surface::Ceiling, false);
    assert_eq!(res, PlaneResult::Crushed);
    assert_eq!(
        level.sectors[LIFT].ceil_height,
        fx(50),
        "a crusher keeps going"
    );
    assert_eq!(gs.mobjslab.get(live).unwrap().health, 50, "10 damage");
    let blood = gs
        .mobjslab
        .iter_handles()
        .filter(|&h| {
            gs.mobjslab
                .get(h)
                .is_some_and(|m| m.kind == MobjKind::Blood)
        })
        .count();
    assert_eq!(blood, 1, "one blood spray per crushed thing");

    // Not a multiple of 4: still crushed, no damage.
    gs.stats.level_time = 5;
    let res = step(&mut gs, &mut level, 1, 0, true, Surface::Ceiling, false);
    assert_eq!(res, PlaneResult::Crushed);
    assert_eq!(gs.mobjslab.get(live).unwrap().health, 50);
}

#[test]
fn floor_rising_into_a_thing_reverts_unless_it_crushes() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(64);
    let live = add_thing(&mut gs, &level, 32, 0, 0); // height 56: 8 units of room
    let res = step(&mut gs, &mut level, 16, 64, false, Surface::Floor, true);
    assert_eq!(res, PlaneResult::Crushed);
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
    assert_eq!(
        gs.mobjslab.get(live).unwrap().z,
        fx(0),
        "rider goes back too"
    );

    let res = step(&mut gs, &mut level, 16, 64, true, Surface::Floor, true);
    assert_eq!(res, PlaneResult::Crushed);
    assert_eq!(
        level.sectors[LIFT].floor_height,
        fx(16),
        "a crushing floor keeps going"
    );
}

#[test]
fn pastdest_that_does_not_fit_goes_back_but_still_arrives() {
    let (mut gs, mut level) = setup(0, 0);
    let _live = add_thing(&mut gs, &level, 32, 0, 0);
    // Dest 40 is below the imp's head; the step passes it.
    let res = step(&mut gs, &mut level, 100, 40, false, Surface::Ceiling, false);
    assert_eq!(res, PlaneResult::PastDest, "vanilla `//return crushed;`");
    assert_eq!(level.sectors[LIFT].ceil_height, fx(128));
}

#[test]
fn a_rising_ceiling_never_reports_crushed() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(40);
    let _stuck = add_thing(&mut gs, &level, 32, 0, 0); // already does not fit
    assert_eq!(
        step(&mut gs, &mut level, 8, 128, false, Surface::Ceiling, true),
        PlaneResult::Ok
    );
    assert_eq!(level.sectors[LIFT].ceil_height, fx(48));
}

// ---------------------------------------------------------------------------
// Movers: doors
// ---------------------------------------------------------------------------

fn closing_door(gs: &mut GameState, wait_tics: i32, reopen_height: i32) {
    gs.movers.active_doors.push(DoorMover {
        sector: LIFT,
        target_height: fx(124),
        current_height: fx(128),
        speed: fx(-2),
        is_ceiling: true,
        wait_tics,
        countdown: -1,
        reopen_height: fx(reopen_height),
        reopen_countdown: -1,
    });
}

/// A door sector whose ceiling is just above an imp's head (z 0, height 56).
fn door_over_imp() -> (GameState, Level, MobjHandle) {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(57);
    let imp = add_thing(&mut gs, &level, 32, 0, 0);
    (gs, level, imp)
}

#[test]
fn closing_door_goes_back_up_on_a_live_thing() {
    let (mut gs, mut level, _imp) = door_over_imp();
    closing_door(&mut gs, 150, 0);
    crate::specials::tick_doors(&mut gs, &mut level);

    assert_eq!(
        level.sectors[LIFT].ceil_height,
        fx(57),
        "the step is undone"
    );
    let door = &gs.movers.active_doors[0];
    assert_eq!(door.speed, fx(2), "the door now opens");
    assert_eq!(door.target_height, fx(124), "back to its top");
    assert_eq!(sector_sounds(&gs), vec![SfxId::DOROPN]);

    crate::specials::tick_doors(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].ceil_height, fx(59));
}

#[test]
fn close_only_door_keeps_pressing_without_reversing() {
    let (mut gs, mut level, imp) = door_over_imp();
    closing_door(&mut gs, -1, 0);
    for _ in 0..5 {
        crate::specials::tick_doors(&mut gs, &mut level);
    }
    assert_eq!(level.sectors[LIFT].ceil_height, fx(57));
    assert_eq!(
        gs.movers.active_doors[0].speed,
        fx(-2),
        "vld_close never goes back up"
    );
    assert_eq!(
        gs.mobjslab.get(imp).unwrap().health,
        60,
        "doors never crush"
    );
    assert_eq!(sector_sounds(&gs), Vec::<SfxId>::new());
}

#[test]
fn close30_door_blocked_reopens_to_its_old_ceiling_and_stops() {
    let (mut gs, mut level, _imp) = door_over_imp();
    closing_door(&mut gs, -1, 57);
    crate::specials::tick_doors(&mut gs, &mut level);
    let door = &gs.movers.active_doors[0];
    assert_eq!(door.speed, fx(2));
    assert_eq!(door.target_height, fx(57));
    // 57 + 2 > 57: `pastdest`, and close30ThenOpen is done.
    crate::specials::tick_doors(&mut gs, &mut level);
    assert!(gs.movers.active_doors.is_empty());
}

#[test]
fn door_waits_from_the_pastdest_tic_and_turns_without_moving() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(120);
    gs.movers.active_doors.push(DoorMover {
        sector: LIFT,
        target_height: fx(124),
        current_height: fx(120),
        speed: fx(2),
        is_ceiling: true,
        wait_tics: 3,
        countdown: -1,
        reopen_height: fx(0),
        reopen_countdown: -1,
    });
    // Tics 1-2: 122, 124 (exact landing, `ok`). Tic 3: `pastdest`, wait 3.
    for _ in 0..3 {
        crate::specials::tick_doors(&mut gs, &mut level);
    }
    assert_eq!(level.sectors[LIFT].ceil_height, fx(124));
    assert_eq!(gs.movers.active_doors[0].countdown, 3);
    // Tics 4-6 count down; tic 6 turns the door with `dorcls` but does not move.
    for _ in 0..3 {
        crate::specials::tick_doors(&mut gs, &mut level);
    }
    assert_eq!(level.sectors[LIFT].ceil_height, fx(124));
    assert_eq!(gs.movers.active_doors[0].speed, fx(-2));
    assert_eq!(sector_sounds(&gs), vec![SfxId::DORCLS]);
    // Tic 7: first step down.
    crate::specials::tick_doors(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].ceil_height, fx(122));
}

// ---------------------------------------------------------------------------
// Movers: floors, lifts, platforms
// ---------------------------------------------------------------------------

#[test]
fn floor_arrives_one_tic_after_an_exact_landing() {
    let (mut gs, mut level) = setup(0, 0);
    gs.movers.active_floors.push(FloorMover {
        sector_index: LIFT,
        target_height: fx(16),
        speed: fx(8),
        direction: MoveDirection::Up,
        wait_tics: -1,
        return_height: fx(0),
        waiting: false,
        wait_remaining: 0,
        crush: crate::state::CrushBehavior::NoCrush,
        tag: 0,
        floor_type: FloorType::RaiseToNearest,
    });
    gs.stats.level_time = 1; // keep stnmov out of the way
    crate::specials::tick_floors(&mut gs, &mut level);
    crate::specials::tick_floors(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(16));
    assert_eq!(gs.movers.active_floors.len(), 1, "still moving: `ok`");
    assert_eq!(sector_sounds(&gs), Vec::<SfxId>::new());
    crate::specials::tick_floors(&mut gs, &mut level);
    assert!(gs.movers.active_floors.is_empty());
    assert_eq!(sector_sounds(&gs), vec![SfxId::PSTOP]);
}

#[test]
fn floor_stalls_under_a_thing_until_it_leaves() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(64);
    let imp = add_thing(&mut gs, &level, 32, 0, 0);
    gs.movers.active_floors.push(FloorMover {
        sector_index: LIFT,
        target_height: fx(32),
        speed: fx(16),
        direction: MoveDirection::Up,
        wait_tics: -1,
        return_height: fx(0),
        waiting: false,
        wait_remaining: 0,
        crush: crate::state::CrushBehavior::NoCrush,
        tag: 0,
        floor_type: FloorType::RaiseToNearest,
    });
    crate::specials::tick_floors(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
    assert_eq!(gs.movers.active_floors.len(), 1);

    gs.mobjslab.unset_thing_position(imp);
    gs.mobjslab.free(imp);
    crate::specials::tick_floors(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(16));
}

#[test]
fn lift_rising_into_a_thing_goes_back_down() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(64);
    let _imp = add_thing(&mut gs, &level, 32, 0, 0);
    gs.movers.lifts.push(LiftMover {
        sector_index: LIFT,
        low_height: fx(-64),
        high_height: fx(64),
        speed: fx(16),
        wait_tics: 105,
        wait_remaining: 0,
        status: LiftStatus::Raising,
    });
    crate::specials::tick_lifts(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
    assert_eq!(gs.movers.lifts[0].status, LiftStatus::Lowering);
    assert_eq!(sector_sounds(&gs), vec![SfxId::PSTART]);
    crate::specials::tick_lifts(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(-16));
}

#[test]
fn lift_is_removed_on_its_pastdest_tic() {
    let (mut gs, mut level) = setup(0, 48);
    gs.movers.lifts.push(LiftMover {
        sector_index: LIFT,
        low_height: fx(0),
        high_height: fx(64),
        speed: fx(16),
        wait_tics: 105,
        wait_remaining: 0,
        status: LiftStatus::Raising,
    });
    crate::specials::tick_lifts(&mut gs, &mut level); // 64, exact: ok
    assert_eq!(gs.movers.lifts.len(), 1);
    crate::specials::tick_lifts(&mut gs, &mut level); // pastdest
    assert!(gs.movers.lifts.is_empty());
    assert_eq!(sector_sounds(&gs), vec![SfxId::PSTOP]);
}

#[test]
fn perpetual_platform_rising_into_a_thing_goes_back_down() {
    let (mut gs, mut level) = setup(0, 0);
    level.sectors[LIFT].ceil_height = fx(64);
    let _imp = add_thing(&mut gs, &level, 32, 0, 0);
    gs.movers.active_platforms.push(PerpetualPlatform {
        sector_index: LIFT,
        low_height: fx(-64),
        high_height: fx(64),
        speed: fx(16),
        wait_tics: 105,
        wait_remaining: 0,
        status: PlatformStatus::Up,
        tag: 0,
    });
    crate::specials::tick_platforms(&mut gs, &mut level);
    assert_eq!(level.sectors[LIFT].floor_height, fx(0));
    assert_eq!(gs.movers.active_platforms[0].status, PlatformStatus::Down);
    assert_eq!(sector_sounds(&gs), vec![SfxId::PSTART]);
}

/// Executable twin of the Verus `lemma_steps_to_pastdest`: an unblocked
/// floor reports `pastdest` on step `(h - dest) / speed + 1`.
#[test]
fn unblocked_floor_arrives_after_distance_over_speed_plus_one_steps() {
    for start in [1, 7, 8, 15, 16, 64, 100] {
        for speed in [1, 2, 3, 4, 8, 16] {
            let (mut gs, mut level) = setup(0, i16::try_from(start).unwrap());
            let mut steps = 0;
            loop {
                steps += 1;
                let res = step(&mut gs, &mut level, speed, 0, false, Surface::Floor, false);
                assert!(level.sectors[LIFT].floor_height >= fx(0), "never past dest");
                if res == PlaneResult::PastDest {
                    break;
                }
            }
            assert_eq!(steps, start / speed + 1, "start {start} speed {speed}");
        }
    }
}
