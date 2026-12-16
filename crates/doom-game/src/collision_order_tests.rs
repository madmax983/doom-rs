//! Tests for vanilla collision order: `P_SlideMove` fires each `P_TryMove`'s
//! touches and crossings before its next try, and every `P_CheckPosition`
//! thing pass walks the blockmap (`P_BlockThingsIterator`) in vanilla order,
//! with `PIT_CheckThing`'s missile and lost-soul branches.

use super::*;
use crate::mobj::{MAXRADIUS, Mobj};
use crate::test_levels::*;
use doom_map::{Linedef, Sidedef, Vertex};

/// Add a one-sided wall from `a` to `b` (front on the right) to `level`'s
/// blockmap.
fn add_wall(level: &mut Level, a: (i16, i16), b: (i16, i16)) {
    let v = level.vertexes.len() as u16;
    level.vertexes.push(Vertex { x: a.0, y: a.1 });
    level.vertexes.push(Vertex { x: b.0, y: b.1 });
    let sector = level
        .sector_index_at(i32::from(a.0), i32::from(a.1))
        .expect("wall inside a sector") as u16;
    let side = level.sidedefs.len() as u16;
    level.sidedefs.push(Sidedef {
        x_offset: 0,
        y_offset: 0,
        upper_texture: *b"-\0\0\0\0\0\0\0",
        lower_texture: *b"-\0\0\0\0\0\0\0",
        middle_texture: *b"STARTAN3",
        sector,
    });
    level.linedefs.push(Linedef {
        from_vertex: v,
        to_vertex: v + 1,
        flags: doom_map::lumps::FLAG_BLOCKING,
        special: 0,
        tag: 0,
        right_sidedef: side,
        left_sidedef: doom_map::SIDEDEF_NONE,
    });
    let n = level.sectors.len();
    let lines: Vec<Linedef> = level.linedefs[n..].to_vec();
    level.blockmap = blockmap_for(&level.vertexes, &lines, n, (2 * n) as u16);
}

// ---------------------------------------------------------------------------
// P_SlideMove: every try fires before the next
// ---------------------------------------------------------------------------

/// The player at (108, 140) moving (12, 12) into a wall at y = 160 slides:
/// its first try (up to the wall) crosses a WR teleporter at x = 110 to
/// sector 2; the slide's second try, along the wall, would cross a WR
/// teleporter at x = 118 to sector 1.
fn slide_into_teleporters() -> (GameState, Level, MobjHandle) {
    let mut level = four_rooms();
    add_line(&mut level, (110, 256), (110, 0), 97, 2);
    add_line(&mut level, (118, 256), (118, 0), 97, 1);
    add_wall(&mut level, (0, 160), (240, 160));
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 384, 64, 0);
    dest(&mut gs, &level, 640, 64, 0);
    let p = player(&mut gs, &level, 108, 140);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.momx = fx(12);
        mo.momy = fx(12);
    }
    (gs, level, p)
}

#[test]
fn a_slide_without_teleporters_runs_along_the_wall() {
    let mut level = four_rooms();
    add_wall(&mut level, (0, 160), (240, 160));
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 108, 140);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.momx = fx(12);
        mo.momy = fx(12);
    }
    think_player_mobj(&mut gs, Some(&mut level));
    let (x, y) = xy(&gs, p);
    assert!(x > 118, "slid along the wall past x = 118: {x}");
    assert_eq!(y, 143, "stopped just short of the wall");
}

#[test]
fn a_teleport_fired_mid_slide_ends_the_slide_at_the_destination() {
    // Vanilla P_TryMove crosses x = 110 inside the slide's first try and
    // EV_Teleport zeroes the momentum, so the slide's remainder is a zero
    // move at the destination: the line at x = 118 is never crossed.
    let (mut gs, mut level, p) = slide_into_teleporters();
    think_player_mobj(&mut gs, Some(&mut level));
    assert_eq!(xy(&gs, p), (640, 64), "kept at the sector 2 destination");
    let mo = gs.mobjslab.get(p).expect("player");
    assert_eq!((mo.momx, mo.momy), (Fixed16_16::ZERO, Fixed16_16::ZERO));
}

/// A [`crate::movement::MoveWorld`] that logs each try's events as one
/// batch, to check that the slide hands them over one try at a time.
struct BatchWorld<'a> {
    slab: &'a mut crate::mobj::MobjSlab,
    level: &'a Level,
    batches: Vec<Vec<crate::movement::MoveEvent>>,
}

impl crate::movement::MoveWorld for BatchWorld<'_> {
    fn parts(&mut self) -> (&mut crate::mobj::MobjSlab, &Level) {
        (self.slab, self.level)
    }

    fn after_try(&mut self, _handle: MobjHandle, events: &mut Vec<crate::movement::MoveEvent>) {
        self.batches.push(core::mem::take(events));
    }
}

#[test]
fn the_slide_hands_over_each_try_before_the_next() {
    use crate::movement::MoveEvent;
    let (mut gs, level, p) = slide_into_teleporters();
    let mut world = BatchWorld {
        slab: &mut gs.mobjslab,
        level: &level,
        batches: Vec::new(),
    };
    crate::movement::p_slide_move_vanilla(&mut world, p);
    // Nothing fired, so the slide runs on along the wall: two tries, each
    // a probe followed by the crossings of that try alone.
    assert_eq!(world.batches.len(), 2, "{:?}", world.batches);
    for batch in &world.batches {
        assert!(matches!(batch.first(), Some(MoveEvent::Probe { .. })));
        assert!(
            batch[1..].iter().all(|e| matches!(e, MoveEvent::Cross(_))),
            "{batch:?}"
        );
    }
    let crossed = |b: &Vec<MoveEvent>| -> Vec<usize> {
        b.iter()
            .filter_map(|e| match e {
                MoveEvent::Cross(c) => Some(c.line),
                MoveEvent::Probe { .. } => None,
            })
            .collect()
    };
    let x110 = level.linedefs.len() - 3;
    let x118 = level.linedefs.len() - 2;
    assert_eq!(crossed(&world.batches[0]), vec![x110]);
    assert_eq!(crossed(&world.batches[1]), vec![x118]);
}

#[test]
fn the_recording_world_keeps_every_event_in_order() {
    let (mut gs, level, p) = slide_into_teleporters();
    let mut world = crate::movement::RecordingWorld {
        slab: &mut gs.mobjslab,
        level: &level,
        log: Vec::new(),
    };
    crate::movement::p_slide_move_vanilla(&mut world, p);
    let probes = world
        .log
        .iter()
        .filter(|e| matches!(e, crate::movement::MoveEvent::Probe { .. }))
        .count();
    assert_eq!(probes, 2);
    assert_eq!(world.log.len(), 4, "two probes, two crossings");
}

// ---------------------------------------------------------------------------
// P_BlockThingsIterator order
// ---------------------------------------------------------------------------

#[test]
fn things_near_walks_columns_then_rows_newest_first() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    // Cells are 128 units: (0,0) holds a and b, (0,1) holds c, (1,0) holds d.
    let a = thing(&mut gs, &level, MobjKind::Clip, 40, 40, Bam::ZERO);
    let b = thing(&mut gs, &level, MobjKind::Clip, 60, 60, Bam::ZERO);
    let c = thing(&mut gs, &level, MobjKind::Clip, 40, 140, Bam::ZERO);
    let d = thing(&mut gs, &level, MobjKind::Clip, 140, 40, Bam::ZERO);
    let order: Vec<MobjHandle> = gs.mobjslab.things_near(fx(100), fx(100), fx(16)).collect();
    assert_eq!(order, vec![b, a, c, d]);
}

#[test]
fn things_near_skips_cells_past_the_widened_box() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let near = thing(&mut gs, &level, MobjKind::Clip, 200, 100, Bam::ZERO);
    let far = thing(&mut gs, &level, MobjKind::Clip, 300, 100, Bam::ZERO);
    // Box x 0..32 widened by MAXRADIUS reaches x = 64: cell 0 only.
    let order: Vec<MobjHandle> = gs.mobjslab.things_near(fx(16), fx(100), fx(16)).collect();
    assert!(order.is_empty(), "{order:?}");
    // Box x 80..112 widened reaches x = 144: cells 0 and 1.
    let order: Vec<MobjHandle> = gs.mobjslab.things_near(fx(96), fx(100), fx(16)).collect();
    assert_eq!(order, vec![near]);
    assert!(!order.contains(&far));
    assert_eq!(MAXRADIUS, 32 << 16);
}

#[test]
fn things_near_without_a_blockmap_visits_every_slot_in_order() {
    let mut gs = GameState::new("E1M1");
    let a = gs
        .mobjslab
        .alloc(Mobj::new(MobjKind::Clip, fx(0), fx(0), Bam::ZERO));
    let b = gs
        .mobjslab
        .alloc(Mobj::new(MobjKind::Clip, fx(5000), fx(0), Bam::ZERO));
    let order: Vec<MobjHandle> = gs.mobjslab.things_near(fx(0), fx(0), fx(16)).collect();
    assert_eq!(order, vec![a, b]);
}

#[test]
fn a_solid_thing_not_in_the_blockmap_does_not_block() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let mover = thing(&mut gs, &level, MobjKind::Trooper, 64, 128, Bam::ZERO);
    let mut ghost = Mobj::new(MobjKind::Barrel, fx(96), fx(128), Bam::ZERO);
    crate::spawn::apply_mobjinfo_defaults(&mut ghost);
    ghost.flags |= flags::MF_NOBLOCKMAP;
    gs.mobjslab.alloc(ghost);
    assert!(!crate::movement::thing_blocks_position(
        &gs.mobjslab,
        mover,
        fx(90),
        fx(128)
    ));
    thing(&mut gs, &level, MobjKind::Barrel, 96, 128, Bam::ZERO);
    assert!(crate::movement::thing_blocks_position(
        &gs.mobjslab,
        mover,
        fx(90),
        fx(128)
    ));
}

#[test]
fn a_wide_thing_centred_outside_the_widened_box_does_not_block() {
    // Vanilla only finds things whose centre cell the box widened by
    // MAXRADIUS reaches, so a thing wider than 32 units can be overlapped.
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let mover = thing(&mut gs, &level, MobjKind::Trooper, 30, 128, Bam::ZERO);
    let wide = thing(&mut gs, &level, MobjKind::Barrel, 180, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(wide) {
        mo.radius = fx(150);
    }
    assert!(!crate::movement::thing_blocks_position(
        &gs.mobjslab,
        mover,
        fx(30),
        fx(128)
    ));
}

#[test]
fn block_monster_lines_block_every_non_player() {
    // `!tmthing->player`: a barrel sliding on thrust is blocked too.
    let mut level = four_rooms();
    let line = add_line(&mut level, (128, 256), (128, 0), 0, 0);
    level.linedefs[line].flags |= doom_map::lumps::FLAG_BLOCKMONSTERS;
    let mut gs = game(&level, "E1M1");
    let barrel = thing(&mut gs, &level, MobjKind::Barrel, 100, 200, Bam::ZERO);
    let p = player(&mut gs, &level, 100, 60);
    assert!(!crate::movement::p_try_move(
        &gs.mobjslab,
        barrel,
        fx(120),
        fx(200),
        &level
    ));
    assert!(crate::movement::p_try_move(
        &gs.mobjslab,
        p,
        fx(120),
        fx(60),
        &level
    ));
}

// ---------------------------------------------------------------------------
// PIT_CheckThing: missiles and charging lost souls
// ---------------------------------------------------------------------------

#[test]
fn a_missile_flies_past_an_item_to_hit_the_monster_behind_it() {
    // `return !(thing->flags & MF_SOLID)` ends only that thing's visit: an
    // item first in the walk does not stop the missile seeing the imp.
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let imp = thing(&mut gs, &level, MobjKind::Imp, 120, 128, Bam::ZERO);
    let item = thing(&mut gs, &level, MobjKind::Clip, 110, 128, Bam::ZERO);
    let mut ball = Mobj::new(MobjKind::Rocket, fx(100), fx(128), Bam::ZERO);
    crate::spawn::apply_mobjinfo_defaults(&mut ball);
    ball.z = fx(16);
    let ball = gs.mobjslab.alloc(ball);
    let order: Vec<MobjHandle> = gs.mobjslab.things_near(fx(100), fx(128), fx(11)).collect();
    assert!(order.iter().position(|&h| h == item) < order.iter().position(|&h| h == imp));
    let before = gs.mobjslab.get(imp).expect("imp").health;
    assert!(!missile_check_things(&mut gs, ball, fx(100), fx(128)));
    assert!(gs.mobjslab.get(imp).expect("imp").health < before);
}

#[test]
fn a_charging_lost_soul_slams_into_the_first_thing_it_meets() {
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let imp = thing(&mut gs, &level, MobjKind::Imp, 120, 128, Bam::ZERO);
    let soul = thing(&mut gs, &level, MobjKind::LostSoul, 70, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(soul) {
        mo.flags |= flags::MF_SKULLFLY;
        mo.momx = fx(20);
    }
    let rng = gs.rng.index();
    let before = gs.mobjslab.get(imp).expect("imp").health;
    tick_mobj(&mut gs, soul, Some(&mut level));
    let mo = gs.mobjslab.get(soul).expect("soul");
    assert_eq!(mo.flags & flags::MF_SKULLFLY, 0, "the charge is over");
    assert_eq!(
        (mo.momx, mo.momy, mo.momz),
        (Fixed16_16::ZERO, Fixed16_16::ZERO, Fixed16_16::ZERO)
    );
    // momx 20 splits into two steps of 10: the first, to x = 80, is clear;
    // the second overlaps the imp and slams.
    assert_eq!(xy(&gs, soul), (80, 128), "the slam blocks the second step");
    assert!(
        gs.mobjslab.get(imp).expect("imp").health < before,
        "the imp is hurt"
    );
    assert_ne!(gs.rng.index(), rng, "(P_Random()%8+1)*damage");
}

#[test]
fn a_charging_lost_soul_with_nothing_ahead_keeps_flying() {
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let soul = thing(&mut gs, &level, MobjKind::LostSoul, 70, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(soul) {
        mo.flags |= flags::MF_SKULLFLY;
        mo.momx = fx(20);
    }
    tick_mobj(&mut gs, soul, Some(&mut level));
    let mo = gs.mobjslab.get(soul).expect("soul");
    assert_ne!(mo.flags & flags::MF_SKULLFLY, 0);
    assert_eq!(xy(&gs, soul), (90, 128));
}
