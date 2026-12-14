//! Moving sector planes: vanilla `T_MovePlane` and `P_ChangeSector`.
//!
//! Every floor or ceiling mover moves its plane one step per tic through
//! [`t_move_plane`], which ports `T_MovePlane` (`p_floor.c`). After each
//! height change it runs [`p_change_sector`] (`p_map.c`), which re-clips every
//! thing in the sector's blockbox:
//!
//! - a thing standing on its floor rides the plane (`P_ThingHeightClip`);
//! - a floating thing is pushed down below a lowering ceiling;
//! - a thing that no longer fits is crunched (corpses turn to gibs, dropped
//!   items are removed) or, if it is shootable, makes the move "not fit".
//!
//! When a move does not fit, `T_MovePlane` puts the plane back and reports
//! [`PlaneResult::Crushed`], unless the mover crushes: then the plane stays
//! and the blocker takes 10 damage every 4 tics. Doors and lifts use that
//! result to go back the other way.
//!
//! `T_MovePlane` reports arrival ([`PlaneResult::PastDest`]) only on the tic
//! where a full step would move strictly past the destination. A step that
//! lands exactly on the destination returns [`PlaneResult::Ok`], so the mover
//! arrives one tic later. Movers must change phase on `PastDest`, never on
//! `height == dest`. The Verus lemmas `lemma_exact_landing_arrives_next_tic`
//! and `lemma_steps_to_pastdest` in `proofs.rs` pin this timing.

use crate::mobj::{MobjHandle, flags};
use crate::prelude::*;
use crate::state::GameState;
use doom_map::{Level, SIDEDEF_NONE};
use doom_types::Fixed16_16;
use doom_types::mobj_kind::MobjKind;

/// Vanilla `MAXRADIUS`: 32 map units, the widening of a sector's blockbox.
const MAXRADIUS: i32 = 32 << 16;
/// Vanilla `MAPBLOCKSHIFT`: `FRACBITS + 7` (128-unit blockmap cells).
const MAPBLOCKSHIFT: u32 = 16 + 7;
/// Damage `PIT_ChangeSector` deals to a crushed thing.
const CRUSH_DAMAGE: i32 = 10;

/// Vanilla `result_e`: the outcome of one [`t_move_plane`] step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaneResult {
    /// The plane moved a full step and has not arrived.
    Ok,
    /// Something shootable did not fit. The plane went back, unless the
    /// mover crushes and was moving into the blocker.
    Crushed,
    /// A full step would pass the destination: the plane is at `dest`
    /// (or back where it was, if the last step did not fit).
    PastDest,
}

/// Which plane of a sector a mover moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The floor (`floorOrCeiling == 0`).
    Floor,
    /// The ceiling (`floorOrCeiling == 1`).
    Ceiling,
}

/// A thing in the moving sector's blockbox and its cached `floorz`.
///
/// Vanilla keeps `floorz` on the mobj and `P_ThingHeightClip` tests
/// `onfloor` against it before recomputing it. This port has no per-mobj
/// `floorz`, so [`t_move_plane`] samples it before the plane moves and keeps
/// it here across the (up to two) `P_ChangeSector` passes of one step.
struct ClipEntry {
    handle: MobjHandle,
    floorz: Fixed16_16,
}

/// Vanilla `sector->blockbox` (`P_GroupLines`): the blockmap cells
/// `(left, right, bottom, top)` that can hold a thing touching `sector`.
///
/// It is the bounding box of the vertices of every line on either side of the
/// sector, widened by `MAXRADIUS` and clamped to the blockmap. `None` when
/// the sector has no lines or the blockmap is unsized.
fn sector_blockbox(gs: &GameState, level: &Level, sector: usize) -> Option<[i32; 4]> {
    let slab = &gs.mobjslab;
    let (width, height) = (slab.bmap_width(), slab.bmap_height());
    if width == 0 || height == 0 {
        return None;
    }
    let (mut left, mut right) = (i32::MAX, i32::MIN);
    let (mut bottom, mut top) = (i32::MAX, i32::MIN);
    let mut any = false;
    for line in &level.linedefs {
        let side_sector = |side: u16| {
            (side != SIDEDEF_NONE)
                .then(|| level.sidedefs.get(usize::from(side)))
                .flatten()
                .map(|sd| usize::from(sd.sector))
        };
        if side_sector(line.right_sidedef) != Some(sector)
            && side_sector(line.left_sidedef) != Some(sector)
        {
            continue;
        }
        for v in [line.from_vertex, line.to_vertex] {
            let Some(v) = level.vertexes.get(usize::from(v)) else {
                continue;
            };
            let (x, y) = (i32::from(v.x) << 16, i32::from(v.y) << 16);
            left = left.min(x);
            right = right.max(x);
            bottom = bottom.min(y);
            top = top.max(y);
            any = true;
        }
    }
    if !any {
        return None;
    }
    let (orgx, orgy) = (slab.bmap_orgx(), slab.bmap_orgy());
    let cell = |v: i32| v >> MAPBLOCKSHIFT;
    Some([
        cell(left.wrapping_sub(orgx).wrapping_sub(MAXRADIUS)).max(0),
        cell(right.wrapping_sub(orgx).wrapping_add(MAXRADIUS)).min(width - 1),
        cell(bottom.wrapping_sub(orgy).wrapping_sub(MAXRADIUS)).max(0),
        cell(top.wrapping_sub(orgy).wrapping_add(MAXRADIUS)).min(height - 1),
    ])
}

/// The things `P_ChangeSector` visits for `sector`, in vanilla order, with
/// their `floorz` sampled at the current (pre-move) plane heights.
///
/// Vanilla walks the blockbox column by column (`x` outer, `y` inner) and
/// each cell's thing list head first. `MF_NOBLOCKMAP` things are not linked,
/// so they are never re-clipped.
fn capture(gs: &GameState, level: &Level, sector: usize) -> Vec<ClipEntry> {
    let Some([left, right, bottom, top]) = sector_blockbox(gs, level, sector) else {
        return Vec::new();
    };
    let slab = &gs.mobjslab;
    let mut entries = Vec::new();
    for x in left..=right {
        for y in bottom..=top {
            let mut handle = slab.block_things_head(x, y);
            while let Some(mo) = slab.get(handle) {
                if let Some((floorz, _, _)) =
                    crate::movement::bbox_open_heights(slab, handle, mo.x, mo.y, level, sector)
                {
                    entries.push(ClipEntry { handle, floorz });
                }
                handle = mo.bnext;
            }
        }
    }
    entries
}

/// Vanilla `P_ChangeSector`: re-clip every captured thing against the moved
/// sector. Returns `nofit`: whether a shootable thing no longer fits.
///
/// With `crunch` set, every fourth tic (`!(leveltime & 3)`) each thing that
/// does not fit takes 10 damage and sprays an `MT_BLOOD` in a random
/// direction (two `P_SubRandom` draws, after the blood's own `P_SpawnMobj`
/// draw).
fn p_change_sector(
    gs: &mut GameState,
    level: &Level,
    sector: usize,
    entries: &mut [ClipEntry],
    crunch: bool,
) -> bool {
    let mut nofit = false;
    for entry in entries.iter_mut() {
        if !pit_change_sector(gs, level, sector, entry) {
            continue;
        }
        nofit = true;
        // Vanilla `!(leveltime & 3)`.
        if crunch && gs.stats.level_time.is_multiple_of(4) {
            crush_damage(gs, level, entry.handle);
        }
    }
    nofit
}

/// Vanilla `PIT_ChangeSector` without the damage step: returns `true` when
/// `entry` is a live shootable thing that does not fit.
fn pit_change_sector(
    gs: &mut GameState,
    level: &Level,
    sector: usize,
    entry: &mut ClipEntry,
) -> bool {
    let handle = entry.handle;
    // A dropped item crunched earlier in this step is gone.
    let Some(mo) = gs.mobjslab.get(handle) else {
        return false;
    };
    let (x, y, z, height) = (mo.x, mo.y, mo.z, mo.height);
    let (health, mo_flags) = (mo.health, mo.flags);

    // P_ThingHeightClip.
    let onfloor = z == entry.floorz;
    let Some((floorz, ceilingz, _)) =
        crate::movement::bbox_open_heights(&gs.mobjslab, handle, x, y, level, sector)
    else {
        return false;
    };
    entry.floorz = floorz;
    let new_z = if onfloor {
        // Walking monsters rise and fall with the floor.
        floorz
    } else if z + height > ceilingz {
        // Don't adjust a floating monster unless forced to.
        ceilingz - height
    } else {
        z
    };
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.z = new_z;
    }
    if ceilingz - floorz >= height {
        return false;
    }

    // Crunch bodies to giblets.
    if health <= 0 {
        crate::tic::p_set_mobj_state(
            gs,
            handle,
            crate::mobj::StateNum(crate::states::ids::S_GIBS),
            Some(level),
        );
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.flags &= !flags::MF_SOLID;
            mo.height = Fixed16_16::ZERO;
            mo.radius = Fixed16_16::ZERO;
        }
        return false;
    }

    // Crunch dropped items.
    if mo_flags & flags::MF_DROPPED != 0 {
        gs.mobjslab.free(handle);
        return false;
    }

    // Anything else that is not shootable is assumed to be bloody gibs.
    mo_flags & flags::MF_SHOOTABLE != 0
}

/// `PIT_ChangeSector`'s `crushchange` step: 10 damage, then a blood spray.
fn crush_damage(gs: &mut GameState, level: &Level, handle: MobjHandle) {
    crate::combat::damage_mobj_source(gs, handle, MobjHandle::NULL, MobjHandle::NULL, CRUSH_DAMAGE);
    // Vanilla reads the position after the damage (death shrinks `height`).
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let (x, y) = (mo.x, mo.y);
    let z = mo.z + Fixed16_16::from_raw(mo.height.raw() / 2);
    let blood = crate::spawn::p_spawn_mobj(gs, Some(level), x, y, z, MobjKind::Blood);
    let momx = gs.p_subrandom() << 12;
    let momy = gs.p_subrandom() << 12;
    if let Some(mo) = gs.mobjslab.get_mut(blood) {
        mo.momx = Fixed16_16::from_raw(momx);
        mo.momy = Fixed16_16::from_raw(momy);
    }
}

fn plane_height(level: &Level, sector: usize, surface: Surface) -> Fixed16_16 {
    let s = &level.sectors[sector];
    match surface {
        Surface::Floor => s.floor_height,
        Surface::Ceiling => s.ceil_height,
    }
}

fn set_plane_height(level: &mut Level, sector: usize, surface: Surface, height: Fixed16_16) {
    let s = &mut level.sectors[sector];
    match surface {
        Surface::Floor => s.floor_height = height,
        Surface::Ceiling => s.ceil_height = height,
    }
}

/// Vanilla `T_MovePlane`: move one plane of `sector` one step of `speed`
/// toward `dest` (`up` selects the direction), re-clipping the things in it.
///
/// - A step that would pass `dest` puts the plane on `dest` and returns
///   [`PlaneResult::PastDest`]. If the things there do not fit, the plane
///   goes back but the result is still `PastDest` (the vanilla
///   `//return crushed;` quirk).
/// - A step that does not fit puts the plane back and returns
///   [`PlaneResult::Crushed`]. A crushing mover (`crush`) moving into the
///   blocker (floor up, ceiling down) keeps the new height instead. A rising
///   ceiling never fails (vanilla's check is `#if 0`).
///
/// An out-of-range `sector` returns `PastDest` so the caller drops its mover.
pub fn t_move_plane(
    gs: &mut GameState,
    level: &mut Level,
    sector: usize,
    speed: Fixed16_16,
    dest: Fixed16_16,
    crush: bool,
    surface: Surface,
    up: bool,
) -> PlaneResult {
    if sector >= level.sectors.len() {
        return PlaneResult::PastDest;
    }
    let mut entries = capture(gs, level, sector);
    let lastpos = plane_height(level, sector, surface);

    let past = if up {
        lastpos + speed > dest
    } else {
        lastpos - speed < dest
    };
    if past {
        set_plane_height(level, sector, surface, dest);
        if p_change_sector(gs, level, sector, &mut entries, crush) {
            set_plane_height(level, sector, surface, lastpos);
            p_change_sector(gs, level, sector, &mut entries, crush);
        }
        return PlaneResult::PastDest;
    }

    let next = if up { lastpos + speed } else { lastpos - speed };
    set_plane_height(level, sector, surface, next);
    let nofit = p_change_sector(gs, level, sector, &mut entries, crush);
    // Moving away from the things (floor down, ceiling up) never crushes
    // them, so `crush` keeps the plane only when moving into them.
    let into_things = matches!(
        (surface, up),
        (Surface::Floor, true) | (Surface::Ceiling, false)
    );
    match (surface, up) {
        (Surface::Ceiling, true) => PlaneResult::Ok,
        _ if !nofit => PlaneResult::Ok,
        _ if crush && into_things => PlaneResult::Crushed,
        _ => {
            set_plane_height(level, sector, surface, lastpos);
            p_change_sector(gs, level, sector, &mut entries, crush);
            PlaneResult::Crushed
        }
    }
}

#[cfg(test)]
#[path = "plane_tests.rs"]
pub(crate) mod tests;
