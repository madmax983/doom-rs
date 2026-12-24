//! Moving floors, stairs and the donut: a port of vanilla `p_floor.c` and
//! `EV_DoDonut` (`p_spec.c`).
//!
//! - [`ev_do_floor`] (`EV_DoFloor`) starts a floor on every free sector with a
//!   tag. [`ev_do_floor_line`] is the same for a line, which
//!   `raiseFloor24AndChange` needs: it copies the flat and special of the
//!   line's front sector when it starts.
//! - `lowerAndChange` and the donut's ring pick their new flat and special
//!   when they start, but the sector only takes them when the floor arrives
//!   ([`t_move_floor`], on `pastdest`).
//! - [`ev_build_stairs`] (`EV_BuildStairs`) and [`ev_do_donut`] (`EV_DoDonut`).

use crate::plane::{PlaneResult, Surface, t_move_plane};
use crate::prelude::*;
use crate::state::{CrushBehavior, FloorMover, FloorType, GameState, MoveDirection};
use crate::surrounding::{
    find_sector_from_tag, highest_floor_surrounding, line_sectors, lowest_ceiling_surrounding,
    lowest_floor_surrounding, next_highest_floor, next_sector, sector_lines,
};
use doom_map::{FLAG_TWO_SIDED, Level, SIDEDEF_NONE};
use doom_types::sfx::SfxId;
use doom_types::{FIXED_ONE, Fixed16_16};

/// Vanilla `FLOORSPEED`: one map unit per tic.
pub const FLOORSPEED: Fixed16_16 = FIXED_ONE;
/// Vanilla `FLOORSPEED * 4`: turbo floors and turbo stairs.
pub const FLOORSPEED_TURBO: Fixed16_16 = Fixed16_16::from_int(4);
/// Vanilla `FLOORSPEED / 2`: both floors of a donut.
pub const FLOORSPEED_DONUT: Fixed16_16 = Fixed16_16::from_raw(FLOORSPEED.raw() / 2);
/// Vanilla `FLOORSPEED / 4`: 8-unit stairs.
pub const FLOORSPEED_STAIRS: Fixed16_16 = Fixed16_16::from_raw(FLOORSPEED.raw() / 4);

/// Vanilla `stair_e`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StairType {
    /// `build8` (lines 7, 8): 8-unit steps at a quarter unit per tic.
    Build8,
    /// `turbo16` (lines 100, 127): 16-unit steps at 4 units per tic.
    Turbo16,
}

/// The shortest lower texture around `sector`, for `raiseToTexture`.
///
/// This level has no texture sizes, so it is an approximation: the sidedef's
/// `y_offset` when it has one, else 128. No lower texture gives 0.
#[must_use]
pub fn shortest_lower_texture(level: &Level, sector: usize) -> i16 {
    level
        .linedefs
        .iter()
        .filter_map(|line| {
            let side = [line.right_sidedef, line.left_sidedef]
                .into_iter()
                .filter(|&side| side != SIDEDEF_NONE)
                .filter_map(|side| level.sidedefs.get(usize::from(side)))
                .find(|side| usize::from(side.sector) == sector)?;
            side.lower_texture.iter().any(|&b| b != 0).then(|| {
                if side.y_offset == 0 {
                    128
                } else {
                    side.y_offset.saturating_abs()
                }
            })
        })
        .min()
        .unwrap_or(0)
}

/// A floor of `kind` on `sector` that keeps the sector's flat and special.
fn new_floor(
    gs: &mut GameState,
    level: &Level,
    sector_index: usize,
    floor_type: FloorType,
    direction: MoveDirection,
    speed: Fixed16_16,
    dest_height: Fixed16_16,
) -> FloorMover {
    let sec = &level.sectors[sector_index];
    FloorMover {
        thinker: gs.mobjslab.take_generation(),
        sector_index,
        floor_type,
        crush: CrushBehavior::NoCrush,
        direction,
        new_special: sec.special,
        texture: sec.floor_flat,
        dest_height,
        speed,
    }
}

/// Vanilla `EV_DoFloor` for one free sector.
fn start_floor(gs: &mut GameState, level: &Level, sector: usize, kind: FloorType) {
    use MoveDirection::{Down, Up};
    let sec = &level.sectors[sector];
    let floor = sec.floor_height;
    let (direction, speed, dest) = match kind {
        FloorType::LowerFloor => (Down, FLOORSPEED, highest_floor_surrounding(level, sector)),
        FloorType::LowerFloorToLowest | FloorType::LowerAndChange => {
            (Down, FLOORSPEED, lowest_floor_surrounding(level, sector))
        }
        FloorType::TurboLower => {
            let mut dest = highest_floor_surrounding(level, sector);
            if dest != floor {
                dest += Fixed16_16::from_int(8);
            }
            (Down, FLOORSPEED_TURBO, dest)
        }
        FloorType::RaiseFloor | FloorType::RaiseFloorCrush => {
            let mut dest = lowest_ceiling_surrounding(level, sector).min(sec.ceil_height);
            if kind == FloorType::RaiseFloorCrush {
                dest -= Fixed16_16::from_int(8);
            }
            (Up, FLOORSPEED, dest)
        }
        FloorType::RaiseFloorTurbo => {
            let dest = next_highest_floor(level, sector, floor);
            (Up, FLOORSPEED_TURBO, dest)
        }
        FloorType::RaiseFloorToNearest => {
            (Up, FLOORSPEED, next_highest_floor(level, sector, floor))
        }
        FloorType::RaiseFloor24 | FloorType::RaiseFloor24AndChange => {
            (Up, FLOORSPEED, floor + Fixed16_16::from_int(24))
        }
        FloorType::RaiseFloor512 => (Up, FLOORSPEED, floor + Fixed16_16::from_int(512)),
        FloorType::RaiseToTexture => {
            let height = i32::from(shortest_lower_texture(level, sector));
            (Up, FLOORSPEED, floor + Fixed16_16::from_int(height))
        }
        // Only `ev_do_donut` starts these.
        FloorType::DonutRaise => return,
    };
    let mut mover = new_floor(gs, level, sector, kind, direction, speed, dest);
    match kind {
        FloorType::RaiseFloorCrush => mover.crush = CrushBehavior::Crush,
        FloorType::LowerAndChange => {
            if let Some(model) = change_model(level, sector, dest) {
                mover.texture = level.sectors[model].floor_flat;
                mover.new_special = level.sectors[model].special;
            }
        }
        _ => {}
    }
    gs.movers.active_floors.push(mover);
}

/// The neighbour whose flat and special a `lowerAndChange` floor takes: the
/// first one, in line order, whose floor is at `dest`.
///
/// Vanilla reuses `sec` for the neighbour it looks at, so from the second line
/// on the loop stops at *that* sector's line count. When the count is larger
/// than the sector's own, vanilla reads on into the next sector's lines (all
/// sectors share one line buffer), and so does this.
///
/// `None` when no neighbour is at `dest`. Vanilla then leaves the new special
/// uninitialised; the mover keeps the sector's own.
fn change_model(level: &Level, sector: usize, dest: Fixed16_16) -> Option<usize> {
    let mut lines = (sector..level.sectors.len()).flat_map(|s| sector_lines(level, s));
    let mut line_count = sector_lines(level, sector).count();
    let mut i = 0;
    while i < line_count {
        let line = lines.next()?;
        i += 1;
        if line.flags & FLAG_TWO_SIDED == 0 {
            continue;
        }
        let (Some(front), Some(back)) = line_sectors(level, line) else {
            continue;
        };
        let other = if front == sector { back } else { front };
        if level.sectors[other].floor_height == dest {
            return Some(other);
        }
        line_count = sector_lines(level, other).count();
    }
    None
}

/// Start `kind` on every free sector tagged `tag`; returns those sectors.
fn start_floors(gs: &mut GameState, level: &Level, tag: u16, kind: FloorType) -> Vec<usize> {
    let mut started = Vec::new();
    for sector in 0..level.sectors.len() {
        if level.sectors[sector].tag == tag && !gs.movers.sector_has_mover(sector) {
            start_floor(gs, level, sector, kind);
            started.push(sector);
        }
    }
    started
}

/// Vanilla `EV_DoFloor` with only a tag, as the boss deaths use it. Returns
/// whether a floor started.
///
/// `RaiseFloor24AndChange` needs a line to copy from: use
/// [`ev_do_floor_line`] for it.
pub fn ev_do_floor(gs: &mut GameState, level: &Level, tag: u16, kind: FloorType) -> bool {
    !start_floors(gs, level, tag, kind).is_empty()
}

/// Vanilla `EV_DoFloor` for line `linedef`. Returns whether a floor started
/// (vanilla `rtn`), which decides whether a switch changes its texture.
pub fn ev_do_floor_line(
    gs: &mut GameState,
    level: &mut Level,
    linedef: usize,
    kind: FloorType,
) -> bool {
    let Some(line) = level.linedefs.get(linedef) else {
        return false;
    };
    let (front, _) = line_sectors(level, line);
    let started = start_floors(gs, level, line.tag, kind);
    if kind == FloorType::RaiseFloor24AndChange
        && let Some(front) = front
    {
        let (flat, special) = (
            level.sectors[front].floor_flat,
            level.sectors[front].special,
        );
        for &sector in &started {
            level.sectors[sector].floor_flat = flat;
            level.sectors[sector].special = special;
        }
    }
    !started.is_empty()
}

/// Vanilla `EV_BuildStairs`: raise every free sector tagged `tag` one step,
/// then keep climbing. Returns whether a staircase started.
///
/// From each step the next one is the back sector of the first two-sided line
/// that has the step in front and the same floor flat behind. A step that is
/// already moving is passed over but still counts towards the height. Vanilla
/// goes on looking for tagged sectors from the last step built, not from the
/// first.
pub fn ev_build_stairs(gs: &mut GameState, level: &Level, tag: u16, kind: StairType) -> bool {
    let (speed, step) = match kind {
        StairType::Build8 => (FLOORSPEED_STAIRS, Fixed16_16::from_int(8)),
        StairType::Turbo16 => (FLOORSPEED_TURBO, Fixed16_16::from_int(16)),
    };
    let mut started = false;
    let mut last = None;
    while let Some(first) = find_sector_from_tag(level, tag, last) {
        last = Some(first);
        if gs.movers.sector_has_mover(first) {
            continue;
        }
        started = true;
        let flat = level.sectors[first].floor_flat;
        let mut height = level.sectors[first].floor_height + step;
        add_step(gs, level, first, speed, height);

        let mut sector = first;
        'climb: loop {
            for line in sector_lines(level, sector) {
                if line.flags & FLAG_TWO_SIDED == 0 {
                    continue;
                }
                let (Some(front), Some(back)) = line_sectors(level, line) else {
                    continue;
                };
                if front != sector || level.sectors[back].floor_flat != flat {
                    continue;
                }
                height += step;
                if gs.movers.sector_has_mover(back) {
                    continue;
                }
                add_step(gs, level, back, speed, height);
                sector = back;
                last = Some(back);
                continue 'climb;
            }
            break;
        }
    }
    started
}

/// One step of a staircase. Vanilla never sets its `crush` field.
fn add_step(
    gs: &mut GameState,
    level: &Level,
    sector: usize,
    speed: Fixed16_16,
    height: Fixed16_16,
) {
    let mut step = new_floor(
        gs,
        level,
        sector,
        FloorType::LowerFloor,
        MoveDirection::Up,
        speed,
        height,
    );
    step.crush = CrushBehavior::CrushAndRevert;
    gs.movers.active_floors.push(step);
}

/// Vanilla `EV_DoDonut` for every sector tagged `tag` (the pillar, `s1`).
/// Returns whether a donut started.
///
/// The ring (`s2`) is across the pillar's first line. The model (`s3`) is
/// behind the first of the ring's lines that does not back onto the pillar.
/// The ring rises to the model's floor height and takes its flat and no
/// special when it arrives; the pillar lowers to the same height.
///
/// A ring line without a back sector makes vanilla read address 0. As in
/// Chocolate Doom the height is then 0; the flat, which there is flat number
/// 22, stays the ring's own.
pub fn ev_do_donut(gs: &mut GameState, level: &Level, tag: u16) -> bool {
    let mut started = false;
    for pillar in 0..level.sectors.len() {
        if level.sectors[pillar].tag != tag || gs.movers.sector_has_mover(pillar) {
            continue;
        }
        started = true;
        let Some(ring) = sector_lines(level, pillar)
            .next()
            .and_then(|line| next_sector(level, line, pillar))
        else {
            break;
        };
        let Some(model) = sector_lines(level, ring)
            .map(|line| line_sectors(level, line).1)
            .find(|&back| back != Some(pillar))
        else {
            continue;
        };
        let (dest, flat) = model.map_or((Fixed16_16::ZERO, level.sectors[ring].floor_flat), |m| {
            (level.sectors[m].floor_height, level.sectors[m].floor_flat)
        });
        let mut rise = new_floor(
            gs,
            level,
            ring,
            FloorType::DonutRaise,
            MoveDirection::Up,
            FLOORSPEED_DONUT,
            dest,
        );
        rise.texture = flat;
        rise.new_special = 0;
        gs.movers.active_floors.push(rise);
        let hole = new_floor(
            gs,
            level,
            pillar,
            FloorType::LowerFloor,
            MoveDirection::Down,
            FLOORSPEED_DONUT,
            dest,
        );
        gs.movers.active_floors.push(hole);
    }
    started
}

/// Vanilla `T_MoveFloor`: move `floor` one step. Returns `false` when it has
/// arrived and must be removed.
pub fn t_move_floor(gs: &mut GameState, level: &mut Level, floor: &mut FloorMover) -> bool {
    let sector = floor.sector_index;
    if sector >= level.sectors.len() {
        return false;
    }
    let up = floor.direction == MoveDirection::Up;
    let res = t_move_plane(
        gs,
        level,
        sector,
        floor.speed,
        floor.dest_height,
        floor.crush,
        Surface::Floor,
        up,
    );
    crate::mover_sound::plane_move_sound(gs, level, sector);
    if res != PlaneResult::PastDest {
        return true;
    }
    if matches!(
        (up, floor.floor_type),
        (true, FloorType::DonutRaise) | (false, FloorType::LowerAndChange)
    ) {
        level.sectors[sector].special = floor.new_special;
        level.sectors[sector].floor_flat = floor.texture;
    }
    crate::mover_sound::start_sector_sound(gs, level, sector, SfxId::PSTOP);
    false
}

#[cfg(test)]
#[path = "floors_tests.rs"]
mod tests;
