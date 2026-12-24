//! Tests for the `P_PathTraverse` blockmap walk and the slide it steers.

use super::*;
use crate::test_levels::*;
use doom_types::Fixed16_16;

fn at(v: i32) -> i32 {
    v << 16
}

#[test]
fn a_walk_visits_the_cells_along_the_trace_in_order() {
    let level = four_rooms(); // 8 x 2 cells, origin (0, 0)
    let walk = path_walk(&level.blockmap, at(100), at(100), at(300), at(150));
    // Row 1 starts at y = 128, reached at x = 212.
    assert_eq!(walk.cells.as_slice(), &[(0, 0), (1, 0), (1, 1), (2, 1)]);
    assert_eq!((walk.dx, walk.dy), (at(200), at(50)));
}

#[test]
fn a_walk_goes_west_and_south_too() {
    let level = four_rooms();
    let walk = path_walk(&level.blockmap, at(300), at(150), at(100), at(100));
    assert_eq!(walk.cells.as_slice(), &[(2, 1), (1, 1), (1, 0), (0, 0)]);
}

#[test]
fn cells_off_the_blockmap_are_walked_but_not_listed() {
    let level = four_rooms();
    let walk = path_walk(&level.blockmap, at(100), at(100), at(-100), at(100));
    assert_eq!(walk.cells.as_slice(), &[(0, 0), (-1, 0)]);
    let inside: Vec<_> = walk.cells_in(&level.blockmap).collect();
    assert_eq!(inside, [(0, 0)]);
}

#[test]
fn a_start_on_a_cell_boundary_is_nudged_one_unit() {
    let level = four_rooms();
    let walk = path_walk(&level.blockmap, at(128), at(100), at(140), at(256));
    assert_eq!((walk.x, walk.y), (at(129), at(100)));
    assert_eq!((walk.dx, walk.dy), (at(11), at(156)));
    let off = path_walk(&level.blockmap, at(128) + 1, at(100), at(140), at(256));
    assert_eq!(off.x, at(128) + 1, "only an exact boundary is nudged");
}

/// The player flush against an impassable line at height `y`, pushing east
/// and north into it; its momentum after `P_SlideMove`.
fn slide_flush_against(y: i16) -> (Fixed16_16, Fixed16_16) {
    let mut level = four_rooms();
    let wall = add_line(&mut level, (0, y), (240, y), 0, 0);
    level.linedefs[wall].left_sidedef = doom_map::SIDEDEF_NONE;
    level.linedefs[wall].flags = doom_map::lumps::FLAG_BLOCKING;
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 60, i32::from(y) - 16);
    let mo = gs.mobjslab.get_mut(p).expect("player");
    (mo.momx, mo.momy) = (fx(4), fx(2));
    let mut world = crate::movement::RecordingWorld {
        slab: &mut gs.mobjslab,
        level: &level,
        log: Vec::new(),
    };
    crate::movement::p_slide_move_vanilla(&mut world, p);
    let mo = gs.mobjslab.get(p).expect("player");
    assert_eq!(
        (mo.x, mo.y),
        (fx(64), fx(i32::from(y) - 16)),
        "slid east along the wall"
    );
    (mo.momx, mo.momy)
}

#[test]
fn a_slide_flush_against_a_wall_loses_its_momentum_into_it() {
    assert_eq!(slide_flush_against(120), (fx(4), fx(0)));
}

#[test]
fn a_slide_flush_against_a_wall_on_a_cell_boundary_keeps_it() {
    // The corner traces start one unit beyond the wall, find nothing, and the
    // stairstep moves the player without touching its momentum.
    assert_eq!(slide_flush_against(128), (fx(4), fx(2)));
}
