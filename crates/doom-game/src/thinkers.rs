//! Sector movers in vanilla's thinker list.
//!
//! Vanilla keeps actors, doors, floors, ceilings and platforms in one list
//! (`P_AddThinker` appends) and `P_RunThinkers` walks it in creation order.
//! Every mover takes its number from the same counter as the actors'
//! generations ([`crate::mobj::MobjSlab::take_generation`]), so sorting both
//! by that number gives the vanilla list.

use crate::prelude::*;
use crate::state::{CeilingMover, DoorMover, FloorMover, GameState, PlatMover, SectorMovers};
use doom_map::Level;

/// A mover kept in one of the [`SectorMovers`] lists.
trait MoverThinker: Clone {
    /// Its place in the thinker list.
    fn thinker(&self) -> u32;
    /// The list that holds it.
    fn list(movers: &mut SectorMovers) -> &mut Vec<Self>;
    /// Its vanilla `T_*` function; `false` removes it.
    fn run(&mut self, gs: &mut GameState, level: &mut Level) -> bool;
}

macro_rules! mover_thinker {
    ($mover:ty, $list:ident, $run:path) => {
        impl MoverThinker for $mover {
            fn thinker(&self) -> u32 {
                self.thinker
            }
            fn list(movers: &mut SectorMovers) -> &mut Vec<Self> {
                &mut movers.$list
            }
            fn run(&mut self, gs: &mut GameState, level: &mut Level) -> bool {
                $run(gs, level, self)
            }
        }
    };
}

mover_thinker!(DoorMover, active_doors, crate::doors::t_vertical_door);
mover_thinker!(
    CeilingMover,
    active_ceilings,
    crate::ceiling::t_move_ceiling
);
mover_thinker!(FloorMover, active_floors, crate::floors::t_move_floor);
mover_thinker!(PlatMover, active_plats, crate::plats::t_plat_raise);

/// The thinker numbers of every mover, one list after the other.
pub fn mover_thinkers(movers: &SectorMovers) -> impl Iterator<Item = u32> + '_ {
    let doors = movers.active_doors.iter().map(|m| m.thinker);
    let ceilings = movers.active_ceilings.iter().map(|m| m.thinker);
    let floors = movers.active_floors.iter().map(|m| m.thinker);
    let plats = movers.active_plats.iter().map(|m| m.thinker);
    doors.chain(ceilings).chain(floors).chain(plats)
}

/// Run the `M` with number `thinker` for one tic, if there is one.
///
/// It stays in its list while it runs, so its sector still has a mover.
fn run_one<M: MoverThinker>(gs: &mut GameState, level: &mut Level, thinker: u32) -> bool {
    let find = |gs: &mut GameState| {
        M::list(&mut gs.movers)
            .iter()
            .position(|m| m.thinker() == thinker)
    };
    let Some(at) = find(gs) else {
        return false;
    };
    let mut mover = M::list(&mut gs.movers)[at].clone();
    let alive = mover.run(gs, level);
    if let Some(at) = find(gs) {
        let list = M::list(&mut gs.movers);
        if alive {
            list[at] = mover;
        } else {
            list.remove(at);
        }
    }
    true
}

/// Run the mover with number `thinker` for one tic. Does nothing when it was
/// removed earlier in the tic.
pub fn run_mover(gs: &mut GameState, level: &mut Level, thinker: u32) {
    let _ = run_one::<DoorMover>(gs, level, thinker)
        || run_one::<CeilingMover>(gs, level, thinker)
        || run_one::<FloorMover>(gs, level, thinker)
        || run_one::<PlatMover>(gs, level, thinker);
}

/// Run every mover for one tic in thinker order, without the actors between
/// them. [`crate::tic::tick_world`] is the real loop; this is for tests and
/// tools that only want the sectors to move.
pub fn tick_movers(gs: &mut GameState, level: &mut Level) {
    let mut order: Vec<u32> = mover_thinkers(&gs.movers).collect();
    order.sort_unstable();
    for thinker in order {
        run_mover(gs, level, thinker);
    }
}

#[cfg(test)]
#[path = "thinkers_tests.rs"]
mod tests;
