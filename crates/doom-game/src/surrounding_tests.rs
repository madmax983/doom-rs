//! Tests for [`super`]: vanilla `getNextSector` and the `P_Find*Surrounding`
//! searches.

use super::*;
use crate::test_levels::{Col, col, flip, fx, joined_columns};

/// Sector 1 between a low room and a high one.
fn three() -> Level {
    joined_columns(&[col(-16, 100, 0), col(8, 128, 7), col(40, 160, 7)])
}

#[test]
fn a_two_sided_line_leads_to_the_sector_across() {
    let mut level = three();
    let line = level.linedefs[0].clone();
    assert_eq!(line_sectors(&level, &line), (Some(0), Some(1)));
    assert_eq!(next_sector(&level, &line, 0), Some(1));
    assert_eq!(next_sector(&level, &line, 1), Some(0));

    // Without ML_TWOSIDED the back sidedef does not count.
    level.linedefs[0].flags = 0;
    assert_eq!(next_sector(&level, &level.linedefs[0], 0), None);
    assert_eq!(lowest_floor_surrounding(&level, 1), fx(8));
}

#[test]
fn missing_and_bad_sidedefs_have_no_sector() {
    let mut level = three();
    level.linedefs[0].left_sidedef = SIDEDEF_NONE;
    level.linedefs[1].right_sidedef = 9999;
    assert_eq!(line_sectors(&level, &level.linedefs[0]), (Some(0), None));
    assert_eq!(line_sectors(&level, &level.linedefs[1]), (None, Some(2)));
    level.sidedefs[0].sector = 77;
    assert_eq!(side_sector(&level, 0), None);
}

#[test]
fn sector_lines_are_in_line_order_from_either_side() {
    let mut level = three();
    flip(&mut level, 1);
    let lines: Vec<u16> = sector_lines(&level, 1).map(|l| l.from_vertex).collect();
    let want: Vec<u16> = [0, 1, 3]
        .iter()
        .map(|&i: &usize| level.linedefs[i].from_vertex)
        .collect();
    assert_eq!(lines, want, "two joins, then its own wall");
}

#[test]
fn tags_are_found_in_sector_order() {
    let level = three();
    assert_eq!(find_sector_from_tag(&level, 7, None), Some(1));
    assert_eq!(find_sector_from_tag(&level, 7, Some(1)), Some(2));
    assert_eq!(find_sector_from_tag(&level, 7, Some(2)), None);
    assert_eq!(find_sector_from_tag(&level, 9, None), None);
}

#[test]
fn height_searches_match_vanilla() {
    let level = three();
    assert_eq!(lowest_floor_surrounding(&level, 1), fx(-16));
    assert_eq!(
        lowest_floor_surrounding(&level, 0),
        fx(-16),
        "its own floor"
    );
    assert_eq!(highest_floor_surrounding(&level, 1), fx(40));
    assert_eq!(next_highest_floor(&level, 1, fx(8)), fx(40));
    assert_eq!(next_highest_floor(&level, 1, fx(40)), fx(40), "none higher");
    assert_eq!(lowest_ceiling_surrounding(&level, 1), fx(100));
    assert_eq!(highest_ceiling_surrounding(&level, 1), fx(160));
}

#[test]
fn searches_without_neighbours_use_the_vanilla_start_values() {
    let mut level = three();
    for line in &mut level.linedefs {
        line.flags = 0;
    }
    assert_eq!(highest_floor_surrounding(&level, 1), fx(-500));
    assert_eq!(
        lowest_ceiling_surrounding(&level, 1),
        Fixed16_16::from_raw(i32::MAX)
    );
    assert_eq!(highest_ceiling_surrounding(&level, 1), Fixed16_16::ZERO);
}

#[test]
fn highest_ceiling_never_goes_below_zero() {
    let level = joined_columns(&[col(-64, -16, 0), col(-64, -32, 0)]);
    assert_eq!(highest_ceiling_surrounding(&level, 1), Fixed16_16::ZERO);
}

/// The overflow of vanilla's `heightlist[20]`: the 22nd higher neighbour
/// overwrites the height that later ones are compared with.
#[test]
fn the_22nd_higher_floor_becomes_the_height_to_beat() {
    let floors = |last: &[i16]| {
        let mut cols: Vec<Col> = vec![col(0, 512, 0)];
        cols.extend((0..21).map(|_| col(100, 512, 0)));
        cols.extend(last.iter().map(|&f| col(f, 512, 0)));
        let mut level = joined_columns(&cols);
        // Make every join a door out of sector 0.
        for line in 0..cols.len() - 1 {
            let side = usize::from(level.linedefs[line].right_sidedef);
            level.sidedefs[side].sector = 0;
        }
        level
    };
    let without = floors(&[50]);
    assert_eq!(next_highest_floor(&without, 0, fx(0)), fx(50));
    let hidden = floors(&[50, 40]);
    assert_eq!(
        next_highest_floor(&hidden, 0, fx(0)),
        fx(50),
        "40 is above 0 but not above the overwritten 50"
    );
}
