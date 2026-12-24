//! The blockmap walk of vanilla `P_PathTraverse` (`p_maputl.c`), shared by
//! every trace: hitscans, autoaim and the corner traces of `P_SlideMove`.

use crate::geom::{fixed_div, fixed_mul};
use doom_map::Blockmap;

/// `FRACUNIT`.
const FRACUNIT: i32 = 1 << 16;
/// `MAPBLOCKSHIFT`: from raw fixed-point to a 128-unit blockmap cell.
const MAPBLOCKSHIFT: u32 = 16 + 7;
/// `MAPBLOCKSIZE - 1`.
const MAPBLOCKMASK: i32 = (1 << MAPBLOCKSHIFT) - 1;
/// `MAPBTOFRAC`: from raw fixed-point to fixed-point cells.
const MAPBTOFRAC: u32 = MAPBLOCKSHIFT - 16;

/// A trace and the blockmap cells it visits.
pub struct PathWalk {
    /// Start of the trace, after vanilla's nudge.
    pub x: i32,
    /// Start of the trace, after vanilla's nudge.
    pub y: i32,
    /// From the nudged start to the requested end.
    pub dx: i32,
    /// From the nudged start to the requested end.
    pub dy: i32,
    /// `(column, row)` of each visited cell in order, including cells
    /// outside the blockmap.
    pub cells: smallvec::SmallVec<[(i32, i32); 8]>,
}

impl PathWalk {
    /// The visited cells that exist in `bm`, in order.
    pub fn cells_in(&self, bm: &Blockmap) -> impl Iterator<Item = (usize, usize)> + '_ {
        let (cols, rows) = (usize::from(bm.x_count), usize::from(bm.y_count));
        self.cells.iter().filter_map(move |&(cx, cy)| {
            let (col, row) = (usize::try_from(cx).ok()?, usize::try_from(cy).ok()?);
            (col < cols && row < rows).then_some((col, row))
        })
    }
}

/// The blockmap cell holding the raw fixed-point position `(x, y)`.
pub fn block_cell(bm: &Blockmap, x: i32, y: i32) -> (i32, i32) {
    (
        x.wrapping_sub(i32::from(bm.x_origin) << 16) >> MAPBLOCKSHIFT,
        y.wrapping_sub(i32::from(bm.y_origin) << 16) >> MAPBLOCKSHIFT,
    )
}

/// Walk the blockmap from `(x1, y1)` to `(x2, y2)` (raw fixed-point) as
/// `P_PathTraverse` does, at most 64 cells.
///
/// A start exactly on a cell boundary first moves one unit east or north
/// ("don't side exactly on a line"). The nudge is visible in play: a player
/// flush against a wall on such a boundary traces from beyond the wall, never
/// hits it, and `P_SlideMove` falls back to its stairstep, which keeps the
/// momentum into the wall.
pub fn path_walk(bm: &Blockmap, mut x1: i32, mut y1: i32, x2: i32, y2: i32) -> PathWalk {
    let (orgx, orgy) = (i32::from(bm.x_origin) << 16, i32::from(bm.y_origin) << 16);
    if x1.wrapping_sub(orgx) & MAPBLOCKMASK == 0 {
        x1 = x1.wrapping_add(FRACUNIT);
    }
    if y1.wrapping_sub(orgy) & MAPBLOCKMASK == 0 {
        y1 = y1.wrapping_add(FRACUNIT);
    }
    let (dx, dy) = (x2.wrapping_sub(x1), y2.wrapping_sub(y1));
    let (mut mapx, mut mapy) = block_cell(bm, x1, y1);
    let (endx, endy) = block_cell(bm, x2, y2);

    // One axis: the cell step, the part of a cell left before the first
    // boundary, and how far the other axis moves per cell.
    let axis = |from: i32, to: i32, start: i32, along: i32, across: i32| {
        let part = (start >> MAPBTOFRAC) & (FRACUNIT - 1);
        match to.cmp(&from) {
            core::cmp::Ordering::Greater => (1, FRACUNIT - part, fixed_div(across, along.abs())),
            core::cmp::Ordering::Less => (-1, part, fixed_div(across, along.abs())),
            core::cmp::Ordering::Equal => (0, FRACUNIT, 256 * FRACUNIT),
        }
    };
    let (startx, starty) = (x1.wrapping_sub(orgx), y1.wrapping_sub(orgy));
    let (mapxstep, partx, ystep) = axis(mapx, endx, startx, dx, dy);
    let (mapystep, party, xstep) = axis(mapy, endy, starty, dy, dx);
    let mut yintercept = (starty >> MAPBTOFRAC).wrapping_add(fixed_mul(partx, ystep));
    let mut xintercept = (startx >> MAPBTOFRAC).wrapping_add(fixed_mul(party, xstep));

    let mut cells = smallvec::SmallVec::new();
    for _ in 0..64 {
        cells.push((mapx, mapy));
        if mapx == endx && mapy == endy {
            break;
        }
        if yintercept >> 16 == mapy {
            yintercept = yintercept.wrapping_add(ystep);
            mapx += mapxstep;
        } else if xintercept >> 16 == mapx {
            xintercept = xintercept.wrapping_add(xstep);
            mapy += mapystep;
        }
    }
    PathWalk {
        x: x1,
        y: y1,
        dx,
        dy,
        cells,
    }
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
