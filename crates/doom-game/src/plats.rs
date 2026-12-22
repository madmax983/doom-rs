//! Platforms (lifts): a port of vanilla `p_plats.c`.
//!
//! - [`ev_do_plat`] (`EV_DoPlat`) starts a platform on every free sector with
//!   the line's tag. `perpetualRaise` first restarts the tag's platforms that
//!   a stop line put in stasis (`P_ActivateInStasis`).
//! - [`ev_stop_plat`] (`EV_StopPlat`, lines 54 and 89) puts them in stasis.
//!   They keep their sector.
//! - [`t_plat_raise`] (`T_PlatRaise`) runs a platform for one tic.
//!
//! Vanilla's `activeplats[MAXPLATS]` cap of 30 is not modelled: in vanilla a
//! 31st platform stops the game with an error.

use crate::plane::{PlaneResult, Surface, t_move_plane};
use crate::state::{CrushBehavior, GameState, PlatMover, PlatStatus, PlatType};
use crate::surrounding::{
    highest_floor_surrounding, line_sectors, lowest_floor_surrounding, next_highest_floor,
};
use doom_map::Level;
use doom_types::sfx::SfxId;
use doom_types::{FIXED_ONE, Fixed16_16};

/// Vanilla `PLATSPEED`: one map unit per tic.
pub const PLATSPEED: Fixed16_16 = FIXED_ONE;
/// Vanilla `TICRATE * PLATWAIT`: tics a platform waits at each stop.
pub const PLATWAIT_TICS: i32 = 35 * 3;

/// The speed vanilla gives a new platform of this kind.
#[must_use]
pub const fn plat_speed(kind: PlatType) -> Fixed16_16 {
    match kind {
        PlatType::PerpetualRaise => PLATSPEED,
        PlatType::DownWaitUpStay => Fixed16_16::from_raw(PLATSPEED.raw() * 4),
        PlatType::BlazeDwus => Fixed16_16::from_raw(PLATSPEED.raw() * 8),
        PlatType::RaiseAndChange | PlatType::RaiseToNearestAndChange => {
            Fixed16_16::from_raw(PLATSPEED.raw() / 2)
        }
    }
}

/// Vanilla `EV_DoPlat` for line `linedef`. `amount` is the height
/// `RaiseAndChange` climbs, in map units. Returns whether a platform started.
///
/// The two raise-and-change kinds take the floor flat of the line's front
/// sector at once, and `RaiseToNearestAndChange` also clears the sector's
/// special ("no more damage"). `PerpetualRaise` draws one `P_Random` per
/// platform to choose its first direction.
pub fn ev_do_plat(
    gs: &mut GameState,
    level: &mut Level,
    linedef: usize,
    kind: PlatType,
    amount: i32,
) -> bool {
    let Some(line) = level.linedefs.get(linedef) else {
        return false;
    };
    let tag = line.tag;
    let (front, _) = line_sectors(level, line);
    if kind == PlatType::PerpetualRaise {
        activate_in_stasis(gs, tag);
    }
    let mut started = false;
    for sector in 0..level.sectors.len() {
        if level.sectors[sector].tag != tag || gs.movers.sector_has_mover(sector) {
            continue;
        }
        started = true;
        let floor = level.sectors[sector].floor_height;
        let thinker = gs.mobjslab.take_generation();
        let mut plat = PlatMover {
            thinker,
            sector_index: sector,
            plat_type: kind,
            speed: plat_speed(kind),
            low: floor,
            high: floor,
            wait: 0,
            count: 0,
            status: PlatStatus::Up,
            old_status: PlatStatus::Up,
            tag,
        };
        let sfx = match kind {
            PlatType::RaiseToNearestAndChange | PlatType::RaiseAndChange => {
                if let Some(front) = front {
                    level.sectors[sector].floor_flat = level.sectors[front].floor_flat;
                }
                if kind == PlatType::RaiseAndChange {
                    plat.high = floor + Fixed16_16::from_int(amount);
                } else {
                    plat.high = next_highest_floor(level, sector, floor);
                    level.sectors[sector].special = 0;
                }
                SfxId::STNMOV
            }
            PlatType::DownWaitUpStay | PlatType::BlazeDwus => {
                plat.low = lowest_floor_surrounding(level, sector);
                plat.wait = PLATWAIT_TICS;
                plat.status = PlatStatus::Down;
                SfxId::PSTART
            }
            PlatType::PerpetualRaise => {
                plat.low = lowest_floor_surrounding(level, sector);
                plat.high = highest_floor_surrounding(level, sector).max(floor);
                plat.wait = PLATWAIT_TICS;
                // `plat->status = P_Random()&1`: 0 is up, 1 is down.
                if gs.p_random() & 1 == 1 {
                    plat.status = PlatStatus::Down;
                }
                SfxId::PSTART
            }
        };
        crate::mover_sound::start_sector_sound(gs, level, sector, sfx);
        gs.movers.active_plats.push(plat);
    }
    started
}

/// Vanilla `P_ActivateInStasis`: restart every platform tagged `tag` that is
/// in stasis with the status it had when it was stopped.
pub fn activate_in_stasis(gs: &mut GameState, tag: u16) {
    for plat in &mut gs.movers.active_plats {
        if plat.tag == tag && plat.status == PlatStatus::InStasis {
            plat.status = plat.old_status;
        }
    }
}

/// Vanilla `EV_StopPlat` (lines 54, 89): put every running platform tagged
/// `tag` in stasis.
pub fn ev_stop_plat(gs: &mut GameState, tag: u16) {
    for plat in &mut gs.movers.active_plats {
        if plat.tag == tag && plat.status != PlatStatus::InStasis {
            plat.old_status = plat.status;
            plat.status = PlatStatus::InStasis;
        }
    }
}

/// Vanilla `T_PlatRaise`: run `plat` for one tic. Returns `false` when it is
/// done and must be removed.
pub fn t_plat_raise(gs: &mut GameState, level: &mut Level, plat: &mut PlatMover) -> bool {
    use crate::mover_sound::{plane_move_sound, start_sector_sound};

    let sector = plat.sector_index;
    if sector >= level.sectors.len() {
        return false;
    }
    let raise_and_change = matches!(
        plat.plat_type,
        PlatType::RaiseAndChange | PlatType::RaiseToNearestAndChange
    );
    match plat.status {
        PlatStatus::Up => {
            let res = move_plat(gs, level, plat, plat.high, true);
            if raise_and_change {
                plane_move_sound(gs, level, sector);
            }
            match res {
                PlaneResult::Crushed => {
                    // Something is in the way: go back down.
                    plat.count = plat.wait;
                    plat.status = PlatStatus::Down;
                    start_sector_sound(gs, level, sector, SfxId::PSTART);
                }
                PlaneResult::PastDest => {
                    plat.count = plat.wait;
                    plat.status = PlatStatus::Waiting;
                    start_sector_sound(gs, level, sector, SfxId::PSTOP);
                    return plat.plat_type == PlatType::PerpetualRaise;
                }
                PlaneResult::Ok => {}
            }
        }
        PlatStatus::Down => {
            if move_plat(gs, level, plat, plat.low, false) == PlaneResult::PastDest {
                plat.count = plat.wait;
                plat.status = PlatStatus::Waiting;
                start_sector_sound(gs, level, sector, SfxId::PSTOP);
            }
        }
        PlatStatus::Waiting => {
            plat.count = plat.count.wrapping_sub(1);
            if plat.count == 0 {
                plat.status = if level.sectors[sector].floor_height == plat.low {
                    PlatStatus::Up
                } else {
                    PlatStatus::Down
                };
                start_sector_sound(gs, level, sector, SfxId::PSTART);
            }
        }
        PlatStatus::InStasis => {}
    }
    true
}

/// One `T_MovePlane` step of the platform's floor.
fn move_plat(
    gs: &mut GameState,
    level: &mut Level,
    plat: &PlatMover,
    dest: Fixed16_16,
    up: bool,
) -> PlaneResult {
    t_move_plane(
        gs,
        level,
        plat.sector_index,
        plat.speed,
        dest,
        CrushBehavior::NoCrush,
        Surface::Floor,
        up,
    )
}

#[cfg(test)]
#[path = "plats_tests.rs"]
mod tests;
