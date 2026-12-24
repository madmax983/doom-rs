//! Height searches over the sectors next to a sector: vanilla `getNextSector`
//! and the `P_Find*Surrounding` helpers of `p_spec.c`.
//!
//! Only lines flagged `ML_TWOSIDED` join two sectors, as in vanilla. A line
//! with the same sector on both sides makes that sector its own neighbour.

use crate::prelude::*;
use doom_map::{FLAG_TWO_SIDED, Level, Linedef, SIDEDEF_NONE, Sector};
use doom_types::Fixed16_16;

/// Vanilla `MAX_ADJOINING_SECTORS` of `P_FindNextHighestFloor`.
const MAX_ADJOINING_SECTORS: usize = 20;

/// The sector a sidedef number belongs to (vanilla `sides[n].sector`), or
/// `None` for "no sidedef" and out-of-range numbers.
fn side_sector(level: &Level, side: u16) -> Option<usize> {
    if side == SIDEDEF_NONE {
        return None;
    }
    let sector = usize::from(level.sidedefs.get(usize::from(side))?.sector);
    (sector < level.sectors.len()).then_some(sector)
}

/// Vanilla `line->frontsector` and `line->backsector`.
#[must_use]
pub fn line_sectors(level: &Level, line: &Linedef) -> (Option<usize>, Option<usize>) {
    (
        side_sector(level, line.right_sidedef),
        side_sector(level, line.left_sidedef),
    )
}

/// Vanilla `sector->lines[]` (`P_GroupLines`): the lines with `sector` on
/// either side, in linedef order.
pub fn sector_lines(level: &Level, sector: usize) -> impl Iterator<Item = &Linedef> + '_ {
    level.linedefs.iter().filter(move |line| {
        let (front, back) = line_sectors(level, line);
        front == Some(sector) || back == Some(sector)
    })
}

/// Vanilla `getNextSector`: the sector across `line` from `sector`, or `None`
/// when the line is not two-sided.
#[must_use]
pub fn next_sector(level: &Level, line: &Linedef, sector: usize) -> Option<usize> {
    if line.flags & FLAG_TWO_SIDED == 0 {
        return None;
    }
    let (front, back) = line_sectors(level, line);
    if front == Some(sector) { back } else { front }
}

/// Every neighbour of `sector`, once per joining line, in line order.
fn neighbours(level: &Level, sector: usize) -> impl Iterator<Item = &Sector> + '_ {
    sector_lines(level, sector)
        .filter_map(move |line| next_sector(level, line, sector))
        .map(|next| &level.sectors[next])
}

/// Vanilla `P_FindSectorFromLineTag`: the first sector after `start` (from
/// the beginning for `None`) tagged `tag`.
#[must_use]
pub fn find_sector_from_tag(level: &Level, tag: u16, start: Option<usize>) -> Option<usize> {
    let from = start.map_or(0, |s| s + 1);
    (from..level.sectors.len()).find(|&i| level.sectors[i].tag == tag)
}

/// Vanilla `P_FindLowestFloorSurrounding`: the lowest of `sector`'s own floor
/// and its neighbours' floors.
#[must_use]
pub fn lowest_floor_surrounding(level: &Level, sector: usize) -> Fixed16_16 {
    neighbours(level, sector)
        .map(|s| s.floor_height)
        .fold(level.sectors[sector].floor_height, Fixed16_16::min)
}

/// Vanilla `P_FindHighestFloorSurrounding`: the highest neighbouring floor,
/// but never below -500.
#[must_use]
pub fn highest_floor_surrounding(level: &Level, sector: usize) -> Fixed16_16 {
    neighbours(level, sector)
        .map(|s| s.floor_height)
        .fold(Fixed16_16::from_int(-500), Fixed16_16::max)
}

/// Vanilla `P_FindNextHighestFloor`: the lowest neighbouring floor above
/// `current`, or `current` when there is none.
///
/// Vanilla collects the higher floors in a 20-entry array. The 22nd one
/// overwrites `height`, the value later floors are compared with (Chocolate
/// Doom emulates this; a 23rd crashes vanilla, and is just collected here).
#[must_use]
pub fn next_highest_floor(level: &Level, sector: usize, current: Fixed16_16) -> Fixed16_16 {
    let mut height = current;
    let mut higher: Vec<Fixed16_16> = Vec::new();
    for s in neighbours(level, sector) {
        if s.floor_height > height {
            if higher.len() == MAX_ADJOINING_SECTORS + 1 {
                height = s.floor_height;
            }
            higher.push(s.floor_height);
        }
    }
    higher.into_iter().min().unwrap_or(current)
}

/// Vanilla `P_FindLowestCeilingSurrounding`: the lowest neighbouring ceiling,
/// or the largest height there is (`INT_MAX`) without neighbours.
#[must_use]
pub fn lowest_ceiling_surrounding(level: &Level, sector: usize) -> Fixed16_16 {
    neighbours(level, sector)
        .map(|s| s.ceil_height)
        .fold(Fixed16_16::from_raw(i32::MAX), Fixed16_16::min)
}

/// Vanilla `P_FindHighestCeilingSurrounding`: the highest neighbouring
/// ceiling, but never below 0.
#[must_use]
pub fn highest_ceiling_surrounding(level: &Level, sector: usize) -> Fixed16_16 {
    neighbours(level, sector)
        .map(|s| s.ceil_height)
        .fold(Fixed16_16::ZERO, Fixed16_16::max)
}

#[cfg(test)]
#[path = "surrounding_tests.rs"]
mod tests;
