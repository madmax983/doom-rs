//! Vertical doors: a port of vanilla `p_doors.c`.
//!
//! - [`ev_do_door`] (`EV_DoDoor`) starts a door on every free sector with a
//!   tag: walk-over lines, switches and boss deaths.
//! - [`ev_vertical_door`] (`EV_VerticalDoor`) is a door used by hand. On a
//!   raise door (lines 1, 26-28, 117) that already moves it turns the door
//!   round: a closing door goes back up, and any other door starts closing at
//!   once, unless a monster used it.
//! - [`spawn_door_specials`] starts the doors of sector specials 10 (closes
//!   30 seconds into the level) and 14 (opens after 5 minutes).
//! - [`t_vertical_door`] (`T_VerticalDoor`) moves a door one tic.

use crate::mobj::MobjHandle;
use crate::plane::{PlaneResult, Surface, t_move_plane};
use crate::state::{CrushBehavior, DoorDirection, DoorKind, DoorMover, GameState};
use crate::surrounding::{find_sector_from_tag, line_sectors, lowest_ceiling_surrounding};
use doom_map::Level;
use doom_types::Fixed16_16;
use doom_types::sfx::SfxId;

/// Vanilla `VDOORSPEED`: two map units per tic.
pub const VDOORSPEED: Fixed16_16 = Fixed16_16::from_int(2);
/// Vanilla `VDOORSPEED * 4`: the speed of the blazing doors.
pub const VDOORSPEED_BLAZE: Fixed16_16 = Fixed16_16::from_int(8);
/// Vanilla `VDOORWAIT`: tics a raise door waits at the top.
pub const VDOORWAIT: i32 = 150;
/// Vanilla `TICRATE * 30`: how long a close-30-then-open door stays shut, and
/// how long a sector special 10 door stays open at the start of the level.
pub const DOOR_30_SECONDS: i32 = 35 * 30;
/// Vanilla `5 * 60 * TICRATE`: when a sector special 14 door opens.
pub const DOOR_5_MINUTES: i32 = 5 * 60 * 35;

/// The speed vanilla gives a new door of this kind.
#[must_use]
pub const fn door_speed(kind: DoorKind) -> Fixed16_16 {
    match kind {
        DoorKind::BlazeRaise | DoorKind::BlazeOpen | DoorKind::BlazeClose => VDOORSPEED_BLAZE,
        _ => VDOORSPEED,
    }
}

/// Where a door opens to: 4 units below the lowest neighbouring ceiling.
fn open_height(level: &Level, sector: usize) -> Fixed16_16 {
    lowest_ceiling_surrounding(level, sector) - Fixed16_16::from_int(4)
}

/// Link a new door thinker at the end of the thinker list.
fn add_door(
    gs: &mut GameState,
    sector_index: usize,
    kind: DoorKind,
    top_height: Fixed16_16,
    direction: DoorDirection,
    top_countdown: i32,
) {
    let thinker = gs.mobjslab.take_generation();
    gs.movers.active_doors.push(DoorMover {
        thinker,
        sector_index,
        kind,
        top_height,
        speed: door_speed(kind),
        direction,
        top_wait: VDOORWAIT,
        top_countdown,
    });
}

/// Vanilla `EV_DoDoor`: start a `kind` door on every sector tagged `tag` that
/// has no mover. Returns whether one started (vanilla `rtn`).
pub fn ev_do_door(gs: &mut GameState, level: &Level, tag: u16, kind: DoorKind) -> bool {
    let mut started = false;
    let mut next = find_sector_from_tag(level, tag, None);
    while let Some(sector) = next {
        next = find_sector_from_tag(level, tag, Some(sector));
        if gs.movers.sector_has_mover(sector) {
            continue;
        }
        started = true;
        let ceiling = level.sectors[sector].ceil_height;
        let (top, direction, sfx) = match kind {
            DoorKind::BlazeClose => (
                open_height(level, sector),
                DoorDirection::Down,
                SfxId::BDCLS,
            ),
            DoorKind::Close => (
                open_height(level, sector),
                DoorDirection::Down,
                SfxId::DORCLS,
            ),
            DoorKind::Close30ThenOpen => (ceiling, DoorDirection::Down, SfxId::DORCLS),
            DoorKind::BlazeRaise | DoorKind::BlazeOpen => {
                (open_height(level, sector), DoorDirection::Up, SfxId::BDOPN)
            }
            DoorKind::Normal | DoorKind::Open | DoorKind::RaiseIn5Mins => {
                (open_height(level, sector), DoorDirection::Up, SfxId::DOROPN)
            }
        };
        add_door(gs, sector, kind, top, direction, 0);
        // An opening door that is already open starts without a sound.
        if direction == DoorDirection::Down || top != ceiling {
            crate::mover_sound::start_sector_sound(gs, level, sector, sfx);
        }
    }
    started
}

/// Whether using a line again turns its moving door round (`EV_VerticalDoor`:
/// "ONLY FOR RAISE DOORS, NOT OPENs").
const fn is_raise_door_line(special: u16) -> bool {
    matches!(special, 1 | 26 | 27 | 28 | 117)
}

/// What a manual door line opens, or `None` for any other line.
#[must_use]
pub const fn manual_door_kind(special: u16) -> Option<DoorKind> {
    Some(match special {
        1 | 26 | 27 | 28 => DoorKind::Normal,
        31..=34 => DoorKind::Open,
        117 => DoorKind::BlazeRaise,
        118 => DoorKind::BlazeOpen,
        _ => return None,
    })
}

/// Vanilla `EV_VerticalDoor` for line `linedef`, used by `thing`, once any key
/// check has passed. Returns whether the line did anything.
///
/// Vanilla clears the special of the open-and-stay lines (31-34, 118) here;
/// the caller does it, because a monster's move only borrows the level.
pub fn ev_vertical_door(
    gs: &mut GameState,
    level: &Level,
    linedef: usize,
    thing: MobjHandle,
) -> bool {
    let Some(line) = level.linedefs.get(linedef) else {
        return false;
    };
    let Some(kind) = manual_door_kind(line.special) else {
        return false;
    };
    // Vanilla stops with an error on a one-sided manual door.
    let (_, Some(sector)) = line_sectors(level, line) else {
        return false;
    };
    if is_raise_door_line(line.special) && gs.movers.sector_has_mover(sector) {
        let is_player = thing != MobjHandle::NULL && thing == gs.player.handle;
        return turn_mover_round(gs, sector, is_player);
    }

    let sfx = if door_speed(kind) == VDOORSPEED_BLAZE {
        SfxId::BDOPN
    } else {
        SfxId::DOROPN
    };
    crate::mover_sound::start_sector_sound(gs, level, sector, sfx);
    let top = open_height(level, sector);
    add_door(gs, sector, kind, top, DoorDirection::Up, 0);
    true
}

/// The `sec->specialdata` half of `EV_VerticalDoor`: turn the mover that owns
/// `sector` round. Returns whether anything changed.
///
/// Vanilla assumes the mover is a door. When it is a platform, the write to
/// `door->direction` lands on `plat->wait`, which Chocolate Doom keeps because
/// demos depend on it. Floors and ceilings are left alone.
fn turn_mover_round(gs: &mut GameState, sector: usize, is_player: bool) -> bool {
    if let Some(door) = gs
        .movers
        .active_doors
        .iter_mut()
        .rev()
        .find(|d| d.sector_index == sector)
    {
        if door.direction == DoorDirection::Down {
            door.direction = DoorDirection::Up; // go back up
        } else if is_player {
            door.direction = DoorDirection::Down; // start going down immediately
        } else {
            return false; // bad guys never close doors
        }
        return true;
    }
    if let Some(plat) = gs
        .movers
        .active_plats
        .iter_mut()
        .rev()
        .find(|p| p.sector_index == sector)
    {
        if plat.wait == -1 {
            plat.wait = 1;
        } else if is_player {
            plat.wait = -1;
        } else {
            return false;
        }
        return true;
    }
    false
}

/// The door cases of vanilla `P_SpawnSpecials`: sector special 10
/// (`P_SpawnDoorCloseIn30`) and 14 (`P_SpawnDoorRaiseIn5Mins`). Both clear the
/// sector's special.
///
/// Call once after loading a level, before
/// [`GameState::freeze_thinker_setup_boundary`].
pub fn spawn_door_specials(gs: &mut GameState, level: &mut Level) {
    for sector in 0..level.sectors.len() {
        match level.sectors[sector].special {
            10 => {
                // Vanilla leaves `topheight` unset here. It is only read when
                // something blocks the closing door: go back to where it was.
                let top = level.sectors[sector].ceil_height;
                add_door(
                    gs,
                    sector,
                    DoorKind::Normal,
                    top,
                    DoorDirection::Waiting,
                    DOOR_30_SECONDS,
                );
            }
            14 => {
                let top = open_height(level, sector);
                add_door(
                    gs,
                    sector,
                    DoorKind::RaiseIn5Mins,
                    top,
                    DoorDirection::InitialWait,
                    DOOR_5_MINUTES,
                );
            }
            _ => continue,
        }
        level.sectors[sector].special = 0;
    }
}

/// Vanilla `T_VerticalDoor`: run `door` for one tic. Returns `false` when it
/// is done and must be removed.
///
/// A countdown that runs out only changes direction; the door moves on the
/// next tic. A closing door that hits a live thing goes back up, except the
/// close-only kinds, which keep pressing down on it.
pub fn t_vertical_door(gs: &mut GameState, level: &mut Level, door: &mut DoorMover) -> bool {
    use crate::mover_sound::start_sector_sound;

    let sector = door.sector_index;
    if sector >= level.sectors.len() {
        return false;
    }
    match door.direction {
        DoorDirection::Waiting => {
            door.top_countdown = door.top_countdown.wrapping_sub(1);
            if door.top_countdown == 0 {
                let (direction, sfx) = match door.kind {
                    DoorKind::BlazeRaise => (DoorDirection::Down, SfxId::BDCLS),
                    DoorKind::Normal => (DoorDirection::Down, SfxId::DORCLS),
                    DoorKind::Close30ThenOpen => (DoorDirection::Up, SfxId::DOROPN),
                    _ => return true,
                };
                door.direction = direction;
                start_sector_sound(gs, level, sector, sfx);
            }
        }
        DoorDirection::InitialWait => {
            door.top_countdown = door.top_countdown.wrapping_sub(1);
            if door.top_countdown == 0 && door.kind == DoorKind::RaiseIn5Mins {
                door.direction = DoorDirection::Up;
                door.kind = DoorKind::Normal;
                start_sector_sound(gs, level, sector, SfxId::DOROPN);
            }
        }
        DoorDirection::Down => {
            let floor = level.sectors[sector].floor_height;
            match move_door(gs, level, door, floor, false) {
                PlaneResult::PastDest => match door.kind {
                    DoorKind::BlazeRaise | DoorKind::BlazeClose => {
                        // Vanilla plays the slam a second time as it shuts.
                        start_sector_sound(gs, level, sector, SfxId::BDCLS);
                        return false;
                    }
                    DoorKind::Normal | DoorKind::Close => return false,
                    DoorKind::Close30ThenOpen => {
                        door.direction = DoorDirection::Waiting;
                        door.top_countdown = DOOR_30_SECONDS;
                    }
                    DoorKind::Open | DoorKind::BlazeOpen | DoorKind::RaiseIn5Mins => {}
                },
                PlaneResult::Crushed => {
                    if !matches!(door.kind, DoorKind::Close | DoorKind::BlazeClose) {
                        door.direction = DoorDirection::Up;
                        start_sector_sound(gs, level, sector, SfxId::DOROPN);
                    }
                }
                PlaneResult::Ok => {}
            }
        }
        DoorDirection::Up => {
            if move_door(gs, level, door, door.top_height, true) == PlaneResult::PastDest {
                match door.kind {
                    DoorKind::BlazeRaise | DoorKind::Normal => {
                        door.direction = DoorDirection::Waiting;
                        door.top_countdown = door.top_wait;
                    }
                    DoorKind::Close30ThenOpen | DoorKind::BlazeOpen | DoorKind::Open => {
                        return false;
                    }
                    DoorKind::Close | DoorKind::BlazeClose | DoorKind::RaiseIn5Mins => {}
                }
            }
        }
    }
    true
}

/// One `T_MovePlane` step of the door's ceiling.
fn move_door(
    gs: &mut GameState,
    level: &mut Level,
    door: &DoorMover,
    dest: Fixed16_16,
    up: bool,
) -> PlaneResult {
    t_move_plane(
        gs,
        level,
        door.sector_index,
        door.speed,
        dest,
        CrushBehavior::NoCrush,
        Surface::Ceiling,
        up,
    )
}

#[cfg(test)]
#[path = "doors_tests.rs"]
mod tests;
