//! Vanilla teleporters: `EV_Teleport` (`p_telept.c`) and `P_TeleportMove` /
//! `PIT_StompThing` (`p_map.c`).
//!
//! A teleport line (39 W1, 97 WR, 125 W1 monsters, 126 WR monsters) names a
//! sector tag. Vanilla walks the sectors in index order and, for the first
//! sector carrying that tag that holds an `MT_TELEPORTMAN`, sends the thing
//! to the first such destination in thinker (creation) order. The thing is
//! not moved, and nothing else happens, when:
//!
//! - it is a missile (`MF_MISSILE`);
//! - it crossed the line from the back (`side == 1`), so a player can walk
//!   out of a teleporter pad;
//! - no tagged sector holds a destination;
//! - `P_TeleportMove` refuses: a monster arriving on a shootable thing only
//!   telefrags on `MAP30`, everywhere else the arrival is cancelled.
//!
//! On arrival the thing stands on the destination sector's floor, keeps no
//! momentum, faces the destination's angle, and a player is frozen for 18
//! tics (`reactiontime`). Two teleport fogs spawn, each drawing one
//! `P_Random` through `P_SpawnMobj`: one where the thing was, one 20 units in
//! front of the destination.
//!
//! The selection rule is [`select_teleport_dest`], modelled in Verus in
//! `proofs.rs`.

use crate::prelude::*;
use doom_map::Level;
use doom_types::Fixed16_16;
use doom_types::mobj_kind::MobjKind;
use doom_types::trig::{ANGLETOFINESHIFT, finecosine, finesine};

use crate::mobj::{MobjHandle, flags};
use crate::sound_prop::SoundRequest;
use crate::state::GameState;

/// `FRACUNIT` as a raw 16.16 value.
const FRACUNIT: i32 = 1 << 16;
/// `MAXRADIUS` (32 map units), used to widen blockmap searches.
const MAXRADIUS: i32 = 32 * FRACUNIT;
/// `MAPBLOCKSHIFT = FRACBITS + 7` (128-unit blockmap cells).
const MAPBLOCKSHIFT: i32 = 16 + 7;

/// Tics a teleported player cannot move or turn (`thing->reactiontime = 18`).
pub const TELEPORT_REACTIONTIME: i32 = 18;

/// Distance in map units from the destination to its fog
/// (`m->x + 20*finecosine[an]`).
pub const TELEFOG_DISTANCE: i32 = 20;

/// Pick the teleport destination exactly as vanilla `EV_Teleport` does.
///
/// `sector_tags[i]` is sector `i`'s tag. `dest_sectors[j]` is the sector
/// holding the `j`-th `MT_TELEPORTMAN` in thinker order (`None` when it is
/// outside every sector). Returns `j` for the first destination, in thinker
/// order, of the lowest-numbered sector tagged `tag` that holds one.
///
/// This is not "the first destination in a tagged sector": a destination
/// that comes first in thinker order loses to one in a lower-numbered
/// tagged sector.
#[must_use]
pub fn select_teleport_dest(
    sector_tags: &[u16],
    dest_sectors: &[Option<usize>],
    tag: u16,
) -> Option<usize> {
    sector_tags
        .iter()
        .enumerate()
        .filter(|&(_, &t)| t == tag)
        .find_map(|(i, _)| dest_sectors.iter().position(|&s| s == Some(i)))
}

/// `true` for the four vanilla teleport line specials.
#[must_use]
pub const fn is_teleport_special(special: u16) -> bool {
    matches!(special, 39 | 97 | 125 | 126)
}

/// `true` for the teleport specials that fire once (`line->special = 0` after
/// a successful teleport).
#[must_use]
pub const fn is_once_teleport_special(special: u16) -> bool {
    matches!(special, 39 | 125)
}

/// `P_CrossSpecialLine`'s teleport cases: 39/97 teleport anything, 125/126
/// only non-players. `side` is the side the thing came from. Returns whether
/// the thing teleported; the caller clears a W1 line only then.
pub fn cross_teleport_line(
    gs: &mut GameState,
    level: &Level,
    special: u16,
    tag: u16,
    side: u8,
    thing: MobjHandle,
) -> bool {
    match special {
        39 | 97 => ev_teleport(gs, level, tag, side, thing),
        125 | 126 if thing != gs.player.handle => ev_teleport(gs, level, tag, side, thing),
        _ => false,
    }
}

/// Port of `EV_Teleport` (`p_telept.c`).
///
/// `tag` is the line's tag and `side` the side `thing` crossed it from
/// (`0` front, `1` back). Returns `true` when `thing` was moved.
pub fn ev_teleport(
    gs: &mut GameState,
    level: &Level,
    tag: u16,
    side: u8,
    thing: MobjHandle,
) -> bool {
    let Some(mo) = gs.mobjslab.get(thing) else {
        return false;
    };
    // Don't teleport missiles.
    if mo.flags & flags::MF_MISSILE != 0 {
        return false;
    }
    // Don't teleport if hit back of line, so you can get out of teleporter.
    if side == 1 {
        return false;
    }
    let (oldx, oldy, oldz) = (mo.x, mo.y, mo.z);

    // Every `MT_TELEPORTMAN` in thinker order, with the sector it stands in
    // (`m->subsector->sector`).
    let dests: Vec<MobjHandle> = crate::tic::actors_by_generation(&gs.mobjslab)
        .into_iter()
        .filter(|&h| {
            gs.mobjslab
                .get(h)
                .is_some_and(|m| m.kind == MobjKind::TeleportDest)
        })
        .collect();
    let dest_sectors: Vec<Option<usize>> = dests
        .iter()
        .map(|&h| {
            gs.mobjslab
                .get(h)
                .and_then(|m| level.sector_index_at_fixed(m.x.raw(), m.y.raw()))
        })
        .collect();
    let sector_tags: Vec<u16> = level.sectors.iter().map(|s| s.tag).collect();
    let Some(j) = select_teleport_dest(&sector_tags, &dest_sectors, tag) else {
        return false;
    };
    let Some((dx, dy, dangle)) = gs.mobjslab.get(dests[j]).map(|m| (m.x, m.y, m.angle)) else {
        return false;
    };

    if !p_teleport_move(gs, level, thing, dx, dy) {
        return false;
    }

    // `thing->z = thing->floorz` (every executable but the first Final Doom).
    let is_player = thing == gs.player.handle;
    let Some(z) = gs.mobjslab.get_mut(thing).map(|mo| {
        mo.z = mo.floorz;
        mo.z
    }) else {
        return false;
    };
    if is_player {
        gs.player.viewz = z + gs.player.viewheight;
    }

    // Spawn teleport fog at source and destination.
    spawn_fog(gs, level, oldx, oldy, oldz);
    let an = (dangle.0 >> ANGLETOFINESHIFT) as usize;
    let fogx = dx + Fixed16_16::from_raw(TELEFOG_DISTANCE.wrapping_mul(finecosine(an)));
    let fogy = dy + Fixed16_16::from_raw(TELEFOG_DISTANCE.wrapping_mul(finesine(an)));
    spawn_fog(gs, level, fogx, fogy, z);

    if let Some(mo) = gs.mobjslab.get_mut(thing) {
        // Don't move for a bit.
        if is_player {
            mo.reactiontime = TELEPORT_REACTIONTIME;
        }
        mo.angle = dangle;
        mo.momx = Fixed16_16::ZERO;
        mo.momy = Fixed16_16::ZERO;
        mo.momz = Fixed16_16::ZERO;
    }
    true
}

/// `P_SpawnMobj(x, y, z, MT_TFOG)` followed by `S_StartSound(fog, sfx_telept)`.
fn spawn_fog(gs: &mut GameState, level: &Level, x: Fixed16_16, y: Fixed16_16, z: Fixed16_16) {
    let fog = crate::spawn::p_spawn_mobj(gs, Some(level), x, y, z, MobjKind::TeleportFog);
    if let Some(f) = gs.mobjslab.get(fog) {
        let (fx, fy) = (f.x, f.y);
        crate::sound_prop::queue_sound(gs, SoundRequest::Teleport(fx, fy));
    }
}

/// Port of `P_TeleportMove` (`p_map.c`): telefrag whatever stands at
/// `(x, y)`, then put `thing` there with the floor and ceiling of the sector
/// under the new centre.
///
/// Returns `false`, leaving `thing` where it was, when a non-player meets a
/// shootable thing off `MAP30`.
pub fn p_teleport_move(
    gs: &mut GameState,
    level: &Level,
    thing: MobjHandle,
    x: Fixed16_16,
    y: Fixed16_16,
) -> bool {
    // `tmfloorz = tmdropoffz = newsubsec->sector->floorheight` and
    // `tmceilingz = ...->ceilingheight`: the centre sector only, no line pass.
    let heights = level
        .sector_index_at_fixed(x.raw(), y.raw())
        .and_then(|si| level.sectors.get(si))
        .map(|s| (s.floor_height, s.ceil_height));

    if !stomp_things(gs, thing, x, y) {
        return false;
    }

    // The move is ok, so link the thing into its new position.
    gs.mobjslab.unset_thing_position(thing);
    let subsector = level.subsector_index_at_fixed(x.raw(), y.raw());
    if let Some(mo) = gs.mobjslab.get_mut(thing) {
        if let Some((floorz, ceilingz)) = heights {
            mo.floorz = floorz;
            mo.ceilingz = ceilingz;
        }
        mo.x = x;
        mo.y = y;
        if let Some(ss) = subsector {
            mo.subsector = ss as u32;
        }
    }
    gs.mobjslab.set_thing_position(thing);
    true
}

/// The stomping half of `P_TeleportMove(thing, x, y)`: run `PIT_StompThing`
/// over every thing in the blockmap cells around `(x, y)`, in vanilla order.
///
/// Every shootable thing whose box overlaps `thing`'s box at `(x, y)` takes
/// 10000 damage. A non-player only telefrags on `MAP30`; elsewhere the first
/// such thing stops the walk and this returns `false`.
pub fn stomp_things(gs: &mut GameState, thing: MobjHandle, x: Fixed16_16, y: Fixed16_16) -> bool {
    let Some(t) = gs.mobjslab.get(thing) else {
        return false;
    };
    let (tmx, tmy, radius) = (x.raw(), y.raw(), t.radius.raw());
    let is_player = thing == gs.player.handle;
    let boss_map = crate::phase::MapId::from_name(&gs.level_name).is_some_and(|m| m.map == 30);
    let (orgx, orgy) = (gs.mobjslab.bmap_orgx(), gs.mobjslab.bmap_orgy());
    let xl = (tmx - radius - orgx - MAXRADIUS) >> MAPBLOCKSHIFT;
    let xh = (tmx + radius - orgx + MAXRADIUS) >> MAPBLOCKSHIFT;
    let yl = (tmy - radius - orgy - MAXRADIUS) >> MAPBLOCKSHIFT;
    let yh = (tmy + radius - orgy + MAXRADIUS) >> MAPBLOCKSHIFT;
    for bx in xl..=xh {
        for by in yl..=yh {
            let mut h = gs.mobjslab.block_things_head(bx, by);
            while h != MobjHandle::NULL {
                let Some(m) = gs.mobjslab.get(h) else {
                    break;
                };
                let next = m.bnext;
                let blockdist = m.radius.raw() + radius;
                let touching = m.flags & flags::MF_SHOOTABLE != 0
                    && (m.x.raw() - tmx).abs() < blockdist
                    && (m.y.raw() - tmy).abs() < blockdist
                    && h != thing;
                if touching {
                    // Monsters don't stomp things except on the boss level.
                    if !is_player && !boss_map {
                        return false;
                    }
                    crate::combat::damage_mobj(gs, h, thing, 10000);
                }
                h = next;
            }
        }
    }
    true
}

#[cfg(test)]
#[path = "teleport_tests.rs"]
mod tests;
