//! Tests for [`super`]: movers run at their place in the thinker list.

use super::*;
use crate::mobj::MobjHandle;
use crate::state::{DoorKind, FloorType};
use crate::test_levels::{col, fx, game, joined_columns, thing};
use doom_types::Bam;
use doom_types::mobj_kind::MobjKind;

const TAG: u16 = 7;
const MOVER: usize = 1;

fn level() -> Level {
    joined_columns(&[col(-64, 256, 0), col(0, 256, TAG), col(-64, 256, 9)])
}

/// A barrel one unit above the mover, about to land on it.
fn landing_barrel(gs: &mut GameState, level: &Level) -> MobjHandle {
    let h = thing(gs, level, MobjKind::Barrel, 384, 128, Bam::ZERO);
    let mo = gs.mobjslab.get_mut(h).expect("barrel");
    mo.z = fx(1);
    mo.momz = fx(-1);
    h
}

fn lower(gs: &mut GameState, level: &Level) {
    assert!(crate::floors::ev_do_floor(
        gs,
        level,
        TAG,
        FloorType::TurboLower
    ));
}

/// The gap this milestone closes. A barrel that thinks first lands on the
/// floor and rides it down 4 units; a barrel that thinks second finds the
/// floor gone.
#[test]
fn a_mover_and_an_actor_run_in_creation_order() {
    for freeze in [false, true] {
        for barrel_first in [true, false] {
            let mut level = level();
            level.sectors[0].floor_height = fx(-64);
            let mut gs = game(&level, "E1M1");
            if freeze {
                gs.freeze_thinker_setup_boundary();
            }
            let barrel = if barrel_first {
                let barrel = landing_barrel(&mut gs, &level);
                lower(&mut gs, &level);
                barrel
            } else {
                lower(&mut gs, &level);
                landing_barrel(&mut gs, &level)
            };
            crate::tic::tick_world(&mut gs, Some(&mut level));
            assert_eq!(level.sectors[MOVER].floor_height, fx(-4));
            let z = gs.mobjslab.get(barrel).expect("barrel").z;
            let want = if barrel_first { fx(-4) } else { fx(0) };
            assert_eq!(z, want, "barrel first: {barrel_first}, frozen: {freeze}");
        }
    }
}

#[test]
fn a_mover_that_an_actor_starts_moves_on_the_same_tic() {
    let mut level = level();
    level.linedefs[0].special = 88; // WR lift
    level.linedefs[0].tag = TAG;
    let mut gs = game(&level, "E1M3");
    let trooper = thing(&mut gs, &level, MobjKind::Trooper, 128, 128, Bam::ZERO);
    gs.pending_monster_crossings.push((0, trooper));
    crate::tic::tick_world(&mut gs, Some(&mut level));
    assert_eq!(gs.movers.active_plats.len(), 1);
    assert_eq!(level.sectors[MOVER].floor_height, fx(-4));
}

#[test]
fn movers_and_actors_number_from_one_counter() {
    let level = level();
    let mut gs = game(&level, "E1M1");
    let first = landing_barrel(&mut gs, &level);
    lower(&mut gs, &level);
    crate::doors::ev_do_door(&mut gs, &level, 9, DoorKind::Close);
    let last = landing_barrel(&mut gs, &level);
    let floor = gs.movers.active_floors[0].thinker;
    let door = gs.movers.active_doors[0].thinker;
    assert!(first.generation < floor && floor < door && door < last.generation);
    // Lists come one after the other; the loop sorts them.
    let all: Vec<u32> = mover_thinkers(&gs.movers).collect();
    assert_eq!(all, vec![door, floor]);
}

#[test]
fn running_an_unknown_thinker_does_nothing() {
    let mut level = level();
    let mut gs = game(&level, "E1M1");
    lower(&mut gs, &level);
    let thinker = gs.movers.active_floors[0].thinker;
    run_mover(&mut gs, &mut level, thinker + 1);
    assert_eq!(level.sectors[MOVER].floor_height, fx(0));
    run_mover(&mut gs, &mut level, thinker);
    assert_eq!(level.sectors[MOVER].floor_height, fx(-4));
}

/// `sector->specialdata`: one mover of any kind keeps every other kind out.
#[test]
fn any_mover_owns_its_sector() {
    use crate::state::{CeilingType, PlatType};
    let start = |kind: usize, gs: &mut GameState, level: &mut Level| match kind {
        0 => crate::doors::ev_do_door(gs, level, TAG, DoorKind::Close),
        1 => crate::floors::ev_do_floor(gs, level, TAG, FloorType::RaiseFloor24),
        2 => crate::plats::ev_do_plat(gs, level, 0, PlatType::BlazeDwus, 0),
        3 => crate::ceiling::ev_do_ceiling(gs, level, TAG, CeilingType::LowerToFloor),
        4 => crate::floors::ev_build_stairs(gs, level, TAG, crate::floors::StairType::Build8),
        _ => crate::floors::ev_do_donut(gs, level, TAG),
    };
    for first in 0..6 {
        for second in 0..6 {
            let mut level = level();
            level.linedefs[0].tag = TAG;
            let mut gs = game(&level, "E1M1");
            assert!(start(first, &mut gs, &mut level), "{first}");
            let before = mover_thinkers(&gs.movers).count();
            assert!(!start(second, &mut gs, &mut level), "{first} then {second}");
            assert_eq!(mover_thinkers(&gs.movers).count(), before);
        }
    }
}
