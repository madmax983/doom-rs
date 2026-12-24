//! Tests for `P_TryMove`'s height checks against what `P_CheckPosition`
//! accumulated over every line under the box (`tmfloorz`, `tmceilingz`,
//! `tmdropoffz`), rather than against each line on its own.

use super::*;
use crate::test_levels::*;
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;

/// Where every test probes: inside sector 0, straddling both test lines.
const PROBE: (i32, i32) = (120, 128);

/// Sectors 0, 1 and 2 with the given `(floor, ceiling)`. The probe's centre
/// is always in sector 0.
fn rooms(heights: [(i16, i16); 3]) -> Level {
    column_level(&heights.map(|(floor, ceil)| col(floor, ceil, 0)), &[])
}

/// Add a two-sided line whose opening is between sectors `front` and `back`.
fn opening(level: &mut Level, a: (i16, i16), b: (i16, i16), front: u16, back: u16) -> usize {
    let line = add_line(level, a, b, 0, 0);
    let (right, left) = (
        level.linedefs[line].right_sidedef,
        level.linedefs[line].left_sidedef,
    );
    level.sidedefs[usize::from(right)].sector = front;
    level.sidedefs[usize::from(left)].sector = back;
    line
}

/// A line west of the probe's centre, under its box.
fn west_line(level: &mut Level, front: u16, back: u16) -> usize {
    opening(level, (110, 256), (110, 0), front, back)
}

/// A line north of the probe's centre, under its box.
fn north_line(level: &mut Level, front: u16, back: u16) -> usize {
    opening(level, (0, 138), (240, 138), front, back)
}

/// Can `kind`, with its feet at `z`, move to [`PROBE`]?
fn can_move(level: &Level, kind: MobjKind, z: i32, extra_flags: u32) -> bool {
    let mut gs = game(level, "E1M1");
    let h = thing(&mut gs, level, kind, 60, 60, Bam::ZERO);
    let mo = gs.mobjslab.get_mut(h).expect("mover");
    mo.z = fx(z);
    mo.flags |= extra_flags;
    p_try_move(&gs.mobjslab, h, fx(PROBE.0), fx(PROBE.1), level)
}

#[test]
fn a_step_and_a_low_ceiling_on_different_lines_combine() {
    // One line raises the floor to 20, the other lowers the ceiling to 72.
    // Either alone leaves room for a 56-unit player; together they leave 52.
    let heights = [(0, 128), (20, 128), (0, 72)];
    let mut step = rooms(heights);
    west_line(&mut step, 0, 1);
    assert!(can_move(&step, MobjKind::Player, 0, 0), "step alone");

    let mut low = rooms(heights);
    north_line(&mut low, 0, 2);
    assert!(can_move(&low, MobjKind::Player, 0, 0), "ceiling alone");

    let mut both = step;
    north_line(&mut both, 0, 2);
    assert!(!can_move(&both, MobjKind::Player, 0, 0), "72 - 20 < 56");
}

#[test]
fn dropoffs_on_different_lines_combine() {
    // 48 down to 30 on one line, 30 down to 12 on the other: 18 units each,
    // 36 for a monster standing over both.
    let heights = [(30, 200), (48, 200), (12, 200)];
    let mut upper = rooms(heights);
    west_line(&mut upper, 0, 1);
    assert!(can_move(&upper, MobjKind::Imp, 48, 0), "upper step alone");

    let mut lower = rooms(heights);
    north_line(&mut lower, 0, 2);
    assert!(can_move(&lower, MobjKind::Imp, 30, 0), "lower step alone");

    let mut both = upper;
    north_line(&mut both, 0, 2);
    assert!(!can_move(&both, MobjKind::Imp, 48, 0), "48 - 12 > 24");
    // `MF_DROPOFF` and `MF_FLOAT` things ignore dropoffs.
    assert!(can_move(&both, MobjKind::Player, 48, 0));
    assert!(can_move(&both, MobjKind::Cacodemon, 48, 0));
}

#[test]
fn the_sector_under_the_centre_counts() {
    // The only line under the box is between sectors 1 and 2 (floor 10), but
    // the centre stands over sector 0 (floor 40).
    let mut level = rooms([(40, 200), (10, 200), (10, 200)]);
    west_line(&mut level, 1, 2);
    assert!(can_move(&level, MobjKind::Player, 40, 0));
    assert!(!can_move(&level, MobjKind::Player, 10, 0), "step of 30");
    assert!(
        !can_move(&level, MobjKind::Imp, 40, 0),
        "tmdropoffz 10 is 30 below tmfloorz 40"
    );
}

#[test]
fn the_step_is_measured_from_the_feet() {
    // Vanilla: `tmfloorz - thing->z > 24*FRACUNIT`, wherever the floor under
    // the thing is.
    let mut level = rooms([(16, 200), (32, 200), (0, 200)]);
    west_line(&mut level, 0, 1);
    assert!(can_move(&level, MobjKind::Player, 16, 0), "16 up");
    assert!(can_move(&level, MobjKind::Player, 8, 0), "24 up");
    assert!(!can_move(&level, MobjKind::Player, 7, 0), "25 up");
}

#[test]
fn mf_teleport_skips_the_head_and_step_checks_only() {
    let mut step = rooms([(0, 200), (64, 200), (0, 200)]);
    west_line(&mut step, 0, 1);
    assert!(!can_move(&step, MobjKind::Player, 0, 0));
    assert!(can_move(&step, MobjKind::Player, 0, flags::MF_TELEPORT));

    let mut tight = rooms([(0, 200), (0, 55), (0, 200)]);
    west_line(&mut tight, 0, 1);
    assert!(
        !can_move(&tight, MobjKind::Player, 0, flags::MF_TELEPORT),
        "the opening itself must still fit"
    );
}

#[test]
fn a_blocker_keeps_what_the_pass_found_before_it() {
    // Lines come in blockmap order: the opening, then an impassable line.
    let mut level = rooms([(0, 128), (20, 100), (0, 128)]);
    west_line(&mut level, 0, 1);
    let wall = north_line(&mut level, 0, 2);
    level.linedefs[wall].flags |= doom_map::lumps::FLAG_BLOCKING;
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 60, 60);
    let (x, y) = (fx(PROBE.0), fx(PROBE.1));
    assert!(!p_try_move(&gs.mobjslab, p, x, y, &level));
    assert_eq!(
        tm_heights(&gs.mobjslab, p, x, y, &level),
        Some((fx(20), fx(100)))
    );
}
