//! Thing spawning from level data.
//!
//! Iterates the level's THINGS lump and creates `Mobj` actors in the
//! `GameState`'s slab arena, applying skill filtering, multiplayer
//! filtering, MOBJINFO defaults, and tracking kill/item totals.

use doom_map::Level;
use doom_types::{Bam, Fixed16_16};

use crate::mobj::{Mobj, MobjHandle, flags};
use crate::pickups::doomed_type_to_kind;
use crate::player::PlayerState;
use crate::state::GameState;
use doom_types::mobj_kind::MobjKind;

// ---------------------------------------------------------------------------
// Skill level
// ---------------------------------------------------------------------------

/// Skill level for thing filtering.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Skill {
    /// I'm Too Young To Die.
    Baby = 0,
    /// Hey, Not Too Rough.
    Easy = 1,
    /// Hurt Me Plenty.
    Medium = 2,
    /// Ultra-Violence.
    Hard = 3,
    /// Nightmare!
    Nightmare = 4,
}

impl Skill {
    /// Convert an integer to a `Skill`.
    ///
    /// Returns `None` for any out-of-range value.
    #[must_use]
    pub const fn from_num(n: u8) -> Option<Self> {
        Self::from_repr(n)
    }
}

// ---------------------------------------------------------------------------
// Thing flag bits (from the WAD THINGS lump)
// ---------------------------------------------------------------------------

/// Monster is deaf / ambush — won't react to sound, only sight.
const MTF_AMBUSH: u16 = 0x0008;
/// Thing only appears in multiplayer (deathmatch / coop).
const MTF_MULTIPLAYER: u16 = 0x0010;

// ---------------------------------------------------------------------------
// Angle conversion
// ---------------------------------------------------------------------------

/// Maximum simultaneous players (vanilla `MAXPLAYERS`).  Used for the
/// `mobj->lastlook = P_Random() % MAXPLAYERS` draw in `P_SpawnMobj`.
const MAXPLAYERS: u8 = 4;

/// BAM units per degree: 2^32 / 360.
const BAM_PER_DEGREE: u32 = (0x1_0000_0000u64 / 360) as u32;

/// Convert a degrees value (0-359) from a Thing to a BAM angle.
///
/// Retained for reference/tests; spawn now uses [`spawn_angle_to_bam`] for
/// vanilla-exact spawn angles.
#[inline]
#[cfg_attr(not(test), allow(dead_code))]
const fn degrees_to_bam(degrees: u16) -> Bam {
    Bam((degrees as u32).wrapping_mul(BAM_PER_DEGREE))
}

/// ANG45 in BAM units (45 degrees).
const ANG45_BAM: u32 = 0x2000_0000;

/// Convert a map thing's spawn angle to BAM exactly as vanilla
/// `P_SpawnMapThing` does: `mobj->angle = ANG45 * (mthing->angle / 45)`.
///
/// The integer divide-then-multiply makes cardinal/ordinal angles bit-exact
/// (e.g. 90° -> ANG45 * 2 = `0x4000_0000`), matching demo playback. This differs
/// from the general [`degrees_to_bam`] scaling used elsewhere.
#[inline]
const fn spawn_angle_to_bam(degrees: u16) -> Bam {
    Bam(ANG45_BAM.wrapping_mul((degrees as u32) / 45))
}

// ---------------------------------------------------------------------------
// MOBJINFO application
// ---------------------------------------------------------------------------

/// Apply default properties from the MOBJINFO table to a freshly-created Mobj.
///
/// Sets health, radius, height, speed, flags, and initial state/tics from
/// the table entry corresponding to `mo.kind`.
pub(crate) fn apply_mobjinfo_defaults(mo: &mut Mobj) {
    let idx = mo.kind as usize;
    if idx >= crate::tables::mobjinfo().len() {
        return;
    }
    let info = &crate::tables::mobjinfo()[idx];
    mo.health = info.spawn_health;
    mo.radius = info.radius;
    mo.height = info.height;
    mo.flags = info.flags;
    // Vanilla P_SpawnMobj: `mobj->reactiontime = info->reactiontime;`
    mo.reactiontime = crate::mobjinfo::reactiontime(mo.kind);

    // Set initial state and tics from the spawn state.
    mo.state = info.spawn_state;
    let state_idx = info.spawn_state.0 as usize;
    if state_idx < crate::tables::states().len() {
        mo.tics = crate::tables::states()[state_idx].tics;
    }
}

/// Sync a freshly spawned map thing to the floor and subsector it occupies.
fn sync_mobj_to_level(level: &Level, mo: &mut Mobj) {
    if let Some(subsector) = level.subsector_index_at(mo.x.to_int(), mo.y.to_int()) {
        mo.subsector = subsector as u32;
    }

    let sector_idx = level
        .sector_index_at(mo.x.to_int(), mo.y.to_int())
        .or_else(|| crate::sight::sector_from_subsector(level, mo.subsector as usize));
    if let Some(sector_idx) = sector_idx
        && let Some(sector) = level.sectors.get(sector_idx)
    {
        mo.floorz = sector.floor_height;
        mo.ceilingz = sector.ceil_height;
        mo.z = if mo.flags & flags::MF_SPAWNCEILING != 0 {
            sector.ceil_height - mo.height
        } else {
            sector.floor_height
        };
    }
}

/// Vanilla `P_SpawnMobj`'s `floorz`/`ceilingz` seed: the floor and ceiling of
/// the sector under the actor's centre (not its bounding box).
///
/// The actor keeps these until its first committed move, so a thing spawned
/// with its box overlapping a higher ledge still falls to the centre floor.
pub(crate) fn seed_floor_ceiling(level: &Level, mo: &mut Mobj) {
    // `R_PointInSubsector` on the full fixed-point position.
    if let Some(sector) = level
        .sector_index_at_fixed(mo.x.raw(), mo.y.raw())
        .and_then(|si| level.sectors.get(si))
    {
        mo.floorz = sector.floor_height;
        mo.ceilingz = sector.ceil_height;
    }
}

/// Port of `P_SpawnMobj` (`p_mobj.c:547`) for direct (non-map-thing) spawns
/// such as puffs, blood, and projectiles.
///
/// Draws exactly one `P_Random()` for `lastlook` (as vanilla `P_SpawnMobj`
/// does for every mobj), applies the type's `mobjinfo` defaults, and places
/// the mobj at the explicit `z`.  Unlike map-thing spawning it does **not**
/// randomize the initial animation tics (that is a `P_SpawnMapThing` step).
pub fn p_spawn_mobj(
    gs: &mut GameState,
    level: Option<&Level>,
    x: Fixed16_16,
    y: Fixed16_16,
    z: Fixed16_16,
    kind: MobjKind,
) -> MobjHandle {
    // P_SpawnMobj (p_mobj.c:547): mobj->lastlook = P_Random() % MAXPLAYERS.
    let _lastlook = u32::from(gs.p_random()) % u32::from(MAXPLAYERS);

    let mut mo = Mobj::new(kind, x, y, Bam::ZERO);
    apply_mobjinfo_defaults(&mut mo);
    mo.z = z;
    if let Some(level) = level {
        if let Some(ss) = level.subsector_index_at(x.to_int(), y.to_int()) {
            mo.subsector = ss as u32;
        }
        seed_floor_ceiling(level, &mut mo);
    }
    let handle = gs.mobjslab.alloc(mo);
    if level.is_none() {
        gs.pending_spawns.push((handle, false));
    }
    handle
}

/// [`p_spawn_mobj`] at vanilla `ONFLOORZ`: the new actor stands on the floor
/// of the sector under its centre.
///
/// Without a level the floor is not known yet: the actor is placed at
/// `fallback_z` and dropped onto its floor by [`resolve_pending_spawns`]
/// before it first thinks (`P_KillMobj`'s item drop, which runs inside
/// `P_DamageMobj`, spawns this way).
pub fn p_spawn_mobj_on_floor(
    gs: &mut GameState,
    level: Option<&Level>,
    x: Fixed16_16,
    y: Fixed16_16,
    fallback_z: Fixed16_16,
    kind: MobjKind,
) -> MobjHandle {
    let handle = p_spawn_mobj(gs, level, x, y, fallback_z, kind);
    if level.is_some() {
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.z = mo.floorz;
        }
    } else if let Some(entry) = gs.pending_spawns.last_mut() {
        entry.1 = true;
    }
    handle
}

/// Finish the `P_SpawnMobj` placement of every actor spawned without a level
/// since the last call: seed `floorz`/`ceilingz` from the sector under its
/// centre and, for an `ONFLOORZ` spawn, stand it on that floor.
pub fn resolve_pending_spawns(gs: &mut GameState, level: &Level) {
    if gs.pending_spawns.is_empty() {
        return;
    }
    for (handle, on_floor) in core::mem::take(&mut gs.pending_spawns) {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            continue;
        };
        seed_floor_ceiling(level, mo);
        if on_floor {
            mo.z = mo.floorz;
        }
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Dictates whether to spawn multiplayer-only things.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum GameMode {
    /// Standard single-player mode.
    SinglePlayer,
    /// Deathmatch multiplayer mode.
    Deathmatch,
}

/// Spawn all things from the level's THINGS lump into the game state.
///
/// Filters by skill level and multiplayer flag. Returns the player handle
/// if a player-1 start (`DoomEd` type 1) was found and spawned.
///
/// Player starts 2-4 (`DoomEd` types 2-4) are skipped in single-player
/// (`is_deathmatch == false`).
pub fn spawn_level_things(
    gs: &mut GameState,
    level: &Level,
    skill: Skill,
    game_mode: GameMode,
) -> Option<MobjHandle> {
    let mut player_handle: Option<MobjHandle> = None;

    // Vanilla `gameskill` is global playsim state read by the Nightmare
    // respawn check and `A_BrainSpit`'s easy-skill throttle.
    gs.skill = skill;

    // Size the sound-propagation state to this level's sector count.  Vanilla
    // clears soundtargets in P_SpawnMapThing/P_SetupLevel; without this the
    // `sound_targets` vector stays empty and `P_NoiseAlert` can never wake a
    // monster (weapon fire would silently fail to alert nearby monsters).
    crate::sound::init_sound_state(gs, level.sectors.len());

    // Size the blockmap thing-list heads for this level BEFORE spawning any
    // actor, so each map-thing `alloc` head-inserts into its cell in vanilla
    // spawn order (vanilla `P_LoadBlockMap` allocates `blocklinks`, then
    // `P_SpawnMapThing`/`P_SpawnMobj` link each thing as it is created).
    gs.mobjslab.setup_blockmap(
        level.blockmap.x_origin,
        level.blockmap.y_origin,
        level.blockmap.x_count,
        level.blockmap.y_count,
    );

    // Vanilla P_SpawnMapThing skill bit (p_mobj.c): sk_baby->1, sk_nightmare->4,
    // otherwise 1 << (gameskill-1).  A thing spawns only if `options & bit`.
    let skill_bit: u16 = match skill {
        Skill::Baby | Skill::Easy => 1,
        Skill::Medium => 2,
        Skill::Hard | Skill::Nightmare => 4,
    };

    // Iterate the THINGS lump in file order, mirroring vanilla P_SpawnMapThing
    // call order so the P_Random consumption matches vanilla draw-for-draw.
    for thing in &level.things {
        let ttype = thing.kind; // DoomEd number.

        // --- Deathmatch start (type 11): counted, never spawns (no RNG). ---
        if ttype == 11 {
            continue;
        }

        // --- "player -1 start" / invalid (vanilla: type <= 0). ---
        if ttype == 0 {
            continue;
        }

        // --- Player starts (types 1..=4), handled BEFORE skill/MP filters. ---
        if ttype <= 4 {
            // In single player only player 1 is in-game, so only a type-1 start
            // spawns a mobj (drawing one P_Random for lastlook).  Coop starts
            // (2..=4) reserve a respawn spot but spawn nothing here.
            if ttype == 1 && game_mode != GameMode::Deathmatch {
                let angle = spawn_angle_to_bam(thing.angle);
                let x = Fixed16_16::from_int(i32::from(thing.x));
                let y = Fixed16_16::from_int(i32::from(thing.y));
                // P_SpawnMobj (p_mobj.c:547): mobj->lastlook = P_Random() % MAXPLAYERS.
                let _lastlook = u32::from(gs.p_random()) % u32::from(MAXPLAYERS);
                let mut mo = Mobj::new(MobjKind::Player, x, y, angle);
                apply_mobjinfo_defaults(&mut mo);
                sync_mobj_to_level(level, &mut mo);
                let z = mo.z;
                let handle = gs.mobjslab.alloc(mo);
                gs.player = PlayerState::pistol_start(handle);
                crate::player_view::reset_view(gs, z);
                crate::weapons::setup_psprites(&mut gs.player);
                player_handle = Some(handle);
            }
            continue;
        }

        // --- Multiplayer-only filter (vanilla: !netgame && options & 16). ---
        if thing.flags & MTF_MULTIPLAYER != 0 && game_mode != GameMode::Deathmatch {
            continue;
        }

        // --- Skill-bit filter (vanilla: if !(options & bit) return). ---
        if thing.flags & skill_bit == 0 {
            continue;
        }

        // --- Find which type to spawn (vanilla scans mobjinfo[] for the
        // doomednum, and I_Errors if there is none; we skip the thing). ---
        let Some(kind) = crate::mobjinfo::kind_for_doomednum(ttype) else {
            continue;
        };
        let info = &crate::tables::mobjinfo()[kind as usize];

        // Vanilla: don't spawn keycards and players in deathmatch.
        if game_mode == GameMode::Deathmatch && info.flags & flags::MF_NOTDMATCH != 0 {
            continue;
        }

        let angle = spawn_angle_to_bam(thing.angle);
        let x = Fixed16_16::from_int(i32::from(thing.x));
        let y = Fixed16_16::from_int(i32::from(thing.y));

        // P_SpawnMobj (p_mobj.c:547): mobj->lastlook = P_Random() % MAXPLAYERS.
        let _lastlook = u32::from(gs.p_random()) % u32::from(MAXPLAYERS);

        // P_SpawnMobj sets the spawn state and its tics; every map thing is a
        // real, state-driven mobj, so items bob, torches flicker and corpses
        // and decorations are drawn and (when MF_SOLID) block movement.
        let mut mo = Mobj::new(kind, x, y, angle);
        apply_mobjinfo_defaults(&mut mo);
        sync_mobj_to_level(level, &mut mo);

        // P_SpawnMapThing (p_mobj.c:851): after P_SpawnMobj,
        //   if (mobj->tics > 0)
        //       mobj->tics = 1 + (P_Random() % mobj->tics);
        // Randomizes the initial animation phase. One draw when tics > 0.
        if mo.tics > 0 {
            mo.tics = (1 + (i32::from(gs.p_random()) % i32::from(mo.tics))) as i16;
        }

        // Apply ambush flag from thing flags (deaf monsters).
        if thing.flags & MTF_AMBUSH != 0 {
            mo.flags |= flags::MF_AMBUSH;
        }

        // Save original spawn point for Nightmare respawning.
        mo.spawn_x = x;
        mo.spawn_y = y;
        mo.spawn_angle = angle;
        mo.spawn_type = ttype;

        let handle = gs.mobjslab.alloc(mo);

        // --- Track totals for intermission screen ---
        if let Some(spawned) = gs.mobjslab.get(handle) {
            if spawned.flags & flags::MF_COUNTKILL != 0 {
                gs.stats.total_kills += 1;
            }
            if spawned.flags & flags::MF_COUNTITEM != 0 {
                gs.stats.total_items += 1;
            }
        }
    }

    player_handle
}

// ---------------------------------------------------------------------------
// GameState convenience method
// ---------------------------------------------------------------------------

impl GameState {
    /// Spawn all things from the level and return the player handle.
    ///
    /// This is a convenience wrapper around [`spawn_level_things`] with
    /// `game_mode = GameMode::SinglePlayer`.
    pub fn spawn_things(&mut self, level: &Level, skill: Skill) -> Option<MobjHandle> {
        spawn_level_things(self, level, skill, GameMode::SinglePlayer)
    }
}

// ---------------------------------------------------------------------------
// Nightmare respawn
// ---------------------------------------------------------------------------

/// Simulation tics per second (Doom runs at 35 Hz).
pub const TICRATE: u32 = 35;

/// Number of tics a dead monster waits before respawning on Nightmare.
///
/// 12 seconds * 35 tics/sec = 420 tics.
pub const NIGHTMARE_RESPAWN_TICS: i32 = 12 * TICRATE as i32;

/// Attempt to respawn a dead monster at its original spawn point.
///
/// On Nightmare difficulty, dead monsters (those with `MF_COUNTKILL` that
/// are in their death state) use `movecount` as a respawn timer.  Each tic,
/// `movecount` is incremented.  Once it reaches `NIGHTMARE_RESPAWN_TICS`
/// (420), the corpse is removed and a fresh monster is spawned at its
/// original map position with teleport fog effects.
///
/// Returns `true` if the monster respawned (corpse should be removed by
/// the caller), `false` if the timer is still counting or the mobj is
/// ineligible.
pub fn p_nightmare_respawn(gs: &mut GameState, level: Option<&Level>, handle: MobjHandle) -> bool {
    // Read all the data we need from the corpse before mutating.
    let (spawn_x, spawn_y, spawn_angle, spawn_type, corpse_x, corpse_y, movecount) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return false;
        };

        // Must be a dead monster with a valid spawn type.
        if mo.spawn_type == 0 {
            return false;
        }

        (
            mo.spawn_x,
            mo.spawn_y,
            mo.spawn_angle,
            mo.spawn_type,
            mo.x,
            mo.y,
            mo.movecount,
        )
    };

    // Increment the respawn counter.
    if movecount < NIGHTMARE_RESPAWN_TICS {
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.movecount += 1;
        }
        return false;
    }

    let Some(k) = doomed_type_to_kind(spawn_type) else {
        return false;
    };
    let kind = k;

    let spawn_radius = crate::tables::mobjinfo()[kind as usize].radius;
    let spawn_blocked = gs.mobjslab.iter_handles().any(|other| {
        if other == handle {
            return false;
        }
        let Some(mo) = gs.mobjslab.get(other) else {
            return false;
        };
        if mo.flags & flags::MF_SOLID == 0 || mo.health <= 0 {
            return false;
        }

        let combined_radius = spawn_radius + mo.radius;
        (spawn_x - mo.x).abs() < combined_radius && (spawn_y - mo.y).abs() < combined_radius
    });
    if spawn_blocked {
        return false;
    }
    if let Some(level) = level
        && !crate::movement::p_try_move(&gs.mobjslab, handle, spawn_x, spawn_y, level)
    {
        return false;
    }

    // --- Timer expired: respawn the monster ---

    // Spawn teleport fog at the corpse location.
    let mut fog_corpse = Mobj::new(MobjKind::SpawnFire, corpse_x, corpse_y, Bam::ZERO);
    fog_corpse.state = crate::mobj::StateNum(crate::states::ids::S_TFOG);
    if let Some(entry) = crate::tables::states().get(crate::states::ids::S_TFOG as usize) {
        fog_corpse.tics = entry.tics;
    }
    fog_corpse.flags = flags::MF_NOBLOCKMAP | flags::MF_NOGRAVITY;
    if let Some(level) = level {
        sync_mobj_to_level(level, &mut fog_corpse);
    }
    gs.mobjslab.alloc(fog_corpse);

    // Spawn teleport fog at the original spawn point.
    let mut fog_spawn = Mobj::new(MobjKind::SpawnFire, spawn_x, spawn_y, Bam::ZERO);
    fog_spawn.state = crate::mobj::StateNum(crate::states::ids::S_TFOG);
    if let Some(entry) = crate::tables::states().get(crate::states::ids::S_TFOG as usize) {
        fog_spawn.tics = entry.tics;
    }
    fog_spawn.flags = flags::MF_NOBLOCKMAP | flags::MF_NOGRAVITY;
    if let Some(level) = level {
        sync_mobj_to_level(level, &mut fog_spawn);
    }
    gs.mobjslab.alloc(fog_spawn);

    // Spawn a fresh monster at the original position.
    let mut fresh = Mobj::new(kind, spawn_x, spawn_y, spawn_angle);
    apply_mobjinfo_defaults(&mut fresh);
    if let Some(level) = level {
        sync_mobj_to_level(level, &mut fresh);
    }

    // Carry over the spawn-point data so it can respawn again.
    fresh.spawn_x = spawn_x;
    fresh.spawn_y = spawn_y;
    fresh.spawn_angle = spawn_angle;
    fresh.spawn_type = spawn_type;

    gs.mobjslab.alloc(fresh);

    // Remove the corpse.
    gs.mobjslab.free(handle);

    true
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::flags;
    use doom_map::lumps::NODE_SUBSECTOR_BIT;
    use doom_map::{Node, NodeBBox, Thing};

    /// Build a minimal valid Level with the given things list and floor height.
    fn make_test_level_with_things_and_floor(things: Vec<Thing>, floor_height: i16) -> Level {
        // 1x1 blockmap at origin with one empty block.
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes()); // x_count
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes()); // y_count
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes()); // offset
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes()); // sentinel
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes()); // terminator
        let blockmap = doom_map::Blockmap::parse_lump(&bm_data).expect("value must exist in test");

        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");

        Level {
            name: "TEST".to_string(),
            things,
            linedefs: vec![doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0,
                special: 0,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: doom_map::SIDEDEF_NONE,
            }],
            sidedefs: vec![doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"        ",
                lower_texture: *b"        ",
                middle_texture: *b"WALL1   ",
                sector: 0,
            }],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: 0 },
                doom_map::Vertex { x: 128, y: 0 },
            ],
            segs: vec![doom_map::Seg {
                from_vertex: 0,
                to_vertex: 1,
                angle: 0,
                linedef: 0,
                direction: 0,
                offset: 0,
            }],
            ssectors: vec![doom_map::Ssector {
                seg_count: 1,
                first_seg: 0,
            }],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floor_height)),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            }],
            reject,
            blockmap,
        }
    }

    /// Build a minimal valid Level with the given things list.
    fn make_test_level_with_things(things: Vec<Thing>) -> Level {
        make_test_level_with_things_and_floor(things, 0)
    }

    fn make_partition_test_level(things: Vec<Thing>, right_floor: i16, left_floor: i16) -> Level {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let blockmap = doom_map::Blockmap::parse_lump(&bm_data).expect("value must exist in test");
        let reject = doom_map::Reject::parse_lump(&[0u8; 1], 2).expect("value must exist in test");

        Level {
            name: "TEST".to_string(),
            things,
            linedefs: vec![
                doom_map::Linedef {
                    from_vertex: 0,
                    to_vertex: 1,
                    flags: doom_map::FLAG_TWO_SIDED,
                    special: 0,
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: 1,
                },
                doom_map::Linedef {
                    from_vertex: 2,
                    to_vertex: 3,
                    flags: doom_map::FLAG_TWO_SIDED,
                    special: 0,
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: 1,
                },
            ],
            sidedefs: vec![
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"        ",
                    lower_texture: *b"        ",
                    middle_texture: *b"WALL0   ",
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"        ",
                    lower_texture: *b"        ",
                    middle_texture: *b"WALL1   ",
                    sector: 1,
                },
            ],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: -128 },
                doom_map::Vertex { x: 0, y: 128 },
                doom_map::Vertex { x: 64, y: -128 },
                doom_map::Vertex { x: 64, y: 128 },
            ],
            segs: vec![
                doom_map::Seg {
                    from_vertex: 0,
                    to_vertex: 1,
                    angle: 0,
                    linedef: 0,
                    direction: 0,
                    offset: 0,
                },
                doom_map::Seg {
                    from_vertex: 3,
                    to_vertex: 2,
                    angle: 0,
                    linedef: 1,
                    direction: 1,
                    offset: 0,
                },
            ],
            ssectors: vec![
                doom_map::Ssector {
                    seg_count: 1,
                    first_seg: 0,
                },
                doom_map::Ssector {
                    seg_count: 1,
                    first_seg: 1,
                },
            ],
            nodes: vec![Node {
                x: 0,
                y: 0,
                dx: 0,
                dy: 1,
                right_bbox: NodeBBox {
                    ymax: 128,
                    ymin: -128,
                    xmin: 0,
                    xmax: 128,
                },
                left_bbox: NodeBBox {
                    ymax: 128,
                    ymin: -128,
                    xmin: -128,
                    xmax: 0,
                },
                right_child: NODE_SUBSECTOR_BIT,
                left_child: NODE_SUBSECTOR_BIT | 1,
            }],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(i32::from(right_floor)),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(i32::from(left_floor)),
                    ceil_height: doom_types::Fixed16_16::from_int(192),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap,
        }
    }

    // ===================================================================
    // Player spawning
    // ===================================================================

    #[test]
    fn spawn_level_things_creates_player() {
        let level = make_test_level_with_things(vec![Thing {
            x: 100,
            y: 200,
            angle: 90,
            kind: 1,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert!(handle.is_some());
        let mo = gs
            .mobjslab
            .get(handle.expect("value must exist in test"))
            .expect("value must exist in test");
        assert_eq!(mo.kind, MobjKind::Player);
        assert_eq!(mo.x, Fixed16_16::from_int(100));
        assert_eq!(mo.y, Fixed16_16::from_int(200));
    }

    #[test]
    fn spawn_player_sets_player_state() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 1,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert!(handle.is_some());
        assert_eq!(gs.player.handle, handle.expect("value must exist in test"));
        assert_eq!(gs.player.health(), 100);
    }

    #[test]
    fn spawn_player_applies_mobjinfo() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 1,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer)
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        // Player MOBJINFO: health=100, radius=16, height=56
        assert_eq!(mo.health, 100);
        assert_eq!(mo.radius, Fixed16_16::from_int(16));
        assert_eq!(mo.height, Fixed16_16::from_int(56));
    }

    #[test]
    fn spawn_player_snaps_to_sector_floor_height() {
        let level = make_test_level_with_things_and_floor(
            vec![Thing {
                x: 32,
                y: 0,
                angle: 0,
                kind: 1,
                flags: 7,
            }],
            24,
        );
        let mut gs = GameState::new("E1M1");

        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer)
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");

        assert_eq!(mo.z, Fixed16_16::from_int(24));
    }

    #[test]
    fn spawn_nonplayer_snaps_to_sector_floor_height() {
        let level = make_test_level_with_things_and_floor(
            vec![Thing {
                x: 64,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 7,
            }],
            -32,
        );
        let mut gs = GameState::new("E1M1");

        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let trooper = gs
            .mobjslab
            .iter_handles()
            .find_map(|h| gs.mobjslab.get(h).filter(|mo| mo.kind == MobjKind::Trooper))
            .expect("trooper should spawn");

        assert_eq!(trooper.z, Fixed16_16::from_int(-32));
    }

    #[test]
    fn spawned_animated_item_persists_and_is_not_removed() {
        // Regression: animated pickups (e.g. green armor, doomednum 2018) loop
        // their spawn states forever (S_ARM1 <-> S_ARM1A) and never disappear
        // until collected. A prior bug gave items a placeholder S_NULL spawn
        // state and then applied the randomized tics to it, so the state
        // machine counted down to S_NULL and deleted the item a few tics after
        // level start. On E1M5 (DEMO1) this deleted the green armor before the
        // player reached it, diverging from the vanilla demo (health 97 vs 98
        // at leveltime 110).
        let mut level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 2018, // Green armor: vanilla spawnstate S_ARM1 has 6 tics.
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);

        let find_armor = |gs: &GameState| {
            gs.mobjslab.iter_handles().find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::GreenArmor)
            })
        };

        let handle = find_armor(&gs).expect("green armor should spawn");
        let armor = gs.mobjslab.get(handle).expect("value must exist in test");
        // Vanilla P_SpawnMapThing randomizes the first S_ARM1 tics to 1..=6.
        assert_eq!(armor.state.0, crate::states::ids::S_ARM1);
        assert!((1..=6).contains(&armor.tics), "tics {}", armor.tics);
        assert_ne!(
            armor.flags & flags::MF_SPECIAL,
            0,
            "pickup must remain MF_SPECIAL so it can be collected"
        );

        // Tick well past the 1..=6 tic window the bug used to remove it in.
        let mut seen_flash = false;
        for _ in 0..20 {
            crate::tic::tick_all_mobjs(&mut gs, Some(&mut level));
            let h = find_armor(&gs).expect("animated item must persist");
            let st = gs.mobjslab.get(h).map(|m| m.state.0);
            assert!(
                st == Some(crate::states::ids::S_ARM1) || st == Some(crate::states::ids::S_ARM1A),
                "armor must loop S_ARM1/S_ARM1A, got {st:?}"
            );
            seen_flash |= st == Some(crate::states::ids::S_ARM1A);
        }
        assert!(seen_flash, "armor should animate (flash to S_ARM1A)");
    }

    #[test]
    fn spawn_nonplayer_on_partition_line_uses_doom_subsector_tiebreak_for_floor() {
        let level = make_partition_test_level(
            vec![Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 7,
            }],
            0,
            64,
        );
        let mut gs = GameState::new("E1M1");

        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let trooper = gs
            .mobjslab
            .iter_handles()
            .find_map(|h| gs.mobjslab.get(h).filter(|mo| mo.kind == MobjKind::Trooper))
            .expect("trooper should spawn");

        assert_eq!(
            trooper.z,
            Fixed16_16::from_int(64),
            "thing on a partition line should inherit the floor from Doom's chosen subsector"
        );
        assert_eq!(
            trooper.subsector, 1,
            "partition-line thing should resolve to the left subsector"
        );
    }

    #[test]
    fn sync_mobj_to_level_honors_spawnceiling() {
        let mut level = make_test_level_with_things(vec![]);
        level.sectors[0].ceil_height = doom_types::Fixed16_16::from_int(128);

        let mut mo = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(32),
            Fixed16_16::from_int(0),
            Bam::ZERO,
        );
        apply_mobjinfo_defaults(&mut mo);
        mo.flags |= flags::MF_SPAWNCEILING;

        sync_mobj_to_level(&level, &mut mo);

        assert_eq!(
            mo.z,
            Fixed16_16::from_int(72),
            "spawnceiling thing should hang from ceiling minus actor height"
        );
    }

    #[test]
    fn spawn_nonplayer_randomizes_tics_and_advances_rng() {
        // Vanilla P_SpawnMobj draws `lastlook = P_Random() % MAXPLAYERS` for
        // every spawned mobj, then P_SpawnMapThing does
        // `if (mobj->tics > 0) mobj->tics = 1 + (P_Random() % mobj->tics)`.
        // For a Trooper (spawnstate tics = 10) that is two draws total, and the
        // resulting tics must equal 1 + (draw % 10) in [1, 10].
        let level = make_test_level_with_things(vec![Thing {
            x: 64,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);

        let mut gs = GameState::new("E1M1");
        gs.rng.set_index(3);
        let index_before = gs.rng.index();

        // Predict the exact vanilla draws: lastlook then tics-randomization.
        let mut predictor = GameState::new("E1M1");
        predictor.rng.set_index(3);
        let _lastlook = u32::from(predictor.p_random()) % 4;
        let expected_tics = (1 + (i32::from(predictor.p_random()) % 10)) as i16;

        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let trooper = gs
            .mobjslab
            .iter_handles()
            .find_map(|h| gs.mobjslab.get(h).filter(|mo| mo.kind == MobjKind::Trooper))
            .expect("trooper should spawn");

        assert_eq!(
            trooper.tics, expected_tics,
            "spawn tics must be the vanilla-randomized 1 + (P_Random() % spawnstate_tics)"
        );
        assert!(
            (1..=10).contains(&trooper.tics),
            "randomized tics must be in [1, spawnstate_tics]"
        );
        assert_eq!(
            gs.rng.index(),
            (index_before + 2) & 255,
            "spawn must consume exactly two RNG bytes (lastlook + tic randomization)"
        );
    }

    // ===================================================================
    // Skill filtering
    // ===================================================================

    #[test]
    fn spawn_filters_by_skill_easy_only() {
        let level = make_test_level_with_things(vec![
            Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 1,
            }, // easy only (Trooper)
            Thing {
                x: 100,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 4,
            }, // hard only
        ]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Easy, GameMode::SinglePlayer);
        // Only the easy-skill trooper should exist.
        let count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn spawn_filters_by_skill_hard_only() {
        let level = make_test_level_with_things(vec![
            Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 1,
            }, // easy only
            Thing {
                x: 100,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 4,
            }, // hard only
        ]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Hard, GameMode::SinglePlayer);
        let count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .count();
        assert_eq!(count, 1);
    }

    #[test]
    fn spawn_all_skills_when_bits_are_7() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);
        for skill in [
            Skill::Baby,
            Skill::Easy,
            Skill::Medium,
            Skill::Hard,
            Skill::Nightmare,
        ] {
            let mut gs = GameState::new("TEST");
            spawn_level_things(&mut gs, &level, skill, GameMode::SinglePlayer);
            let count = gs
                .mobjslab
                .iter_handles()
                .filter(|&h| {
                    gs.mobjslab
                        .get(h)
                        .is_some_and(|m| m.kind == MobjKind::Trooper)
                })
                .count();
            assert_eq!(count, 1, "Skill {skill:?} should spawn thing with flags=7");
        }
    }

    #[test]
    fn spawn_skips_thing_with_no_skill_bit() {
        // Vanilla P_SpawnMapThing spawns a thing only when `options & bit` is
        // set for the active skill.  A thing with no skill bits (flags & 7 == 0)
        // fails that test at every skill and is NOT spawned.
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 0,
        }]);
        let mut gs = GameState::new("TEST");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .count();
        assert_eq!(
            count, 0,
            "Things with no skill bit for the active skill must not spawn (vanilla)"
        );
    }

    // ===================================================================
    // Multiplayer filter
    // ===================================================================

    #[test]
    fn spawn_filters_multiplayer_only() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7 | 16,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer); // singleplayer
        let count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .count();
        assert_eq!(count, 0, "Multiplayer-only thing should be filtered in SP");
    }

    #[test]
    fn spawn_multiplayer_in_deathmatch() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7 | 16,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::Deathmatch); // deathmatch
        let count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .count();
        assert_eq!(count, 1, "Multiplayer-only thing should spawn in DM");
    }

    // ===================================================================
    // Ambush flag
    // ===================================================================

    #[test]
    fn spawn_sets_ambush_flag() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7 | 8,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert!(
            mo.flags & flags::MF_AMBUSH != 0,
            "MF_AMBUSH should be set for deaf monsters"
        );
    }

    #[test]
    fn spawn_no_ambush_when_not_flagged() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert!(
            mo.flags & flags::MF_AMBUSH == 0,
            "MF_AMBUSH should NOT be set without thing flag bit 3"
        );
    }

    // ===================================================================
    // Kill/item counters
    // ===================================================================

    #[test]
    fn spawn_counts_kills_and_items() {
        let level = make_test_level_with_things(vec![
            Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 7,
            }, // Trooper (MF_COUNTKILL)
            Thing {
                x: 100,
                y: 0,
                angle: 0,
                kind: 2014,
                flags: 7,
            }, // HealthBonus (MF_COUNTITEM)
        ]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert_eq!(gs.stats.total_kills, 1, "Trooper should count as a kill");
        assert_eq!(
            gs.stats.total_items, 1,
            "HealthBonus should count as an item"
        );
    }

    #[test]
    fn spawn_counts_multiple_kills() {
        let level = make_test_level_with_things(vec![
            Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags: 7,
            }, // Trooper
            Thing {
                x: 100,
                y: 0,
                angle: 0,
                kind: 9,
                flags: 7,
            }, // Sergeant
            Thing {
                x: 200,
                y: 0,
                angle: 0,
                kind: 3001,
                flags: 7,
            }, // Imp
        ]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert_eq!(
            gs.stats.total_kills, 3,
            "All three monsters should be counted"
        );
    }

    // ===================================================================
    // MOBJINFO defaults
    // ===================================================================

    #[test]
    fn spawn_applies_mobjinfo_defaults() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        // Trooper MOBJINFO: health=20, radius=20, height=56, MF_SOLID|MF_SHOOTABLE|MF_COUNTKILL
        assert_eq!(mo.health, 20);
        assert_eq!(mo.radius, Fixed16_16::from_int(20));
        assert_eq!(mo.height, Fixed16_16::from_int(56));
        assert!(mo.flags & flags::MF_SOLID != 0);
        assert!(mo.flags & flags::MF_SHOOTABLE != 0);
        assert!(mo.flags & flags::MF_COUNTKILL != 0);
    }

    #[test]
    fn spawn_applies_barrel_defaults() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 2035,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Barrel)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.health, 20, "Barrel health should be 20");
        assert!(mo.flags & flags::MF_SOLID != 0, "Barrel should be solid");
        assert!(
            mo.flags & flags::MF_SHOOTABLE != 0,
            "Barrel should be shootable"
        );
    }

    // ===================================================================
    // Angle conversion
    // ===================================================================

    #[test]
    fn spawn_converts_angle_to_bam() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 180,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        // 180 degrees should be approximately ANG180 (0x8000_0000)
        let expected = Bam(0x8000_0000);
        let diff = mo.angle.0.wrapping_sub(expected.0);
        assert!(
            !(0x0100_0000..=0xFF00_0000).contains(&diff),
            "180 degrees should convert to approximately ANG180, got {:08X}",
            mo.angle.0
        );
    }

    #[test]
    fn spawn_converts_angle_0_degrees() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        assert_eq!(mo.angle.0, 0, "0 degrees should be BAM 0");
    }

    #[test]
    fn spawn_converts_angle_90_degrees() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 90,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        // 90 degrees = ANG90 = 0x4000_0000
        let expected = Bam(0x4000_0000);
        let diff = mo.angle.0.wrapping_sub(expected.0);
        assert!(
            !(0x0100_0000..=0xFF00_0000).contains(&diff),
            "90 degrees should convert to approximately ANG90, got {:08X}",
            mo.angle.0
        );
    }

    // ===================================================================
    // GameState convenience method
    // ===================================================================

    #[test]
    fn gs_spawn_things_convenience() {
        let level = make_test_level_with_things(vec![
            Thing {
                x: 50,
                y: 50,
                angle: 0,
                kind: 1,
                flags: 7,
            },
            Thing {
                x: 100,
                y: 100,
                angle: 45,
                kind: 3004,
                flags: 7,
            },
        ]);
        let mut gs = GameState::new("E1M1");
        let player = gs.spawn_things(&level, Skill::Medium);
        assert!(player.is_some(), "Player should be spawned");
        // Should have player + trooper = 2 actors
        assert_eq!(gs.mobjslab.len(), 2);
    }

    // ===================================================================
    // Unknown thing types
    // ===================================================================

    #[test]
    fn spawn_skips_unknown_thing_types() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 9999,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert!(handle.is_none(), "No player should be spawned");
        assert!(gs.mobjslab.is_empty(), "Unknown type should be skipped");
    }

    // ===================================================================
    // Empty level
    // ===================================================================

    #[test]
    fn spawn_empty_level() {
        let level = make_test_level_with_things(vec![]);
        let mut gs = GameState::new("E1M1");
        let handle = spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        assert!(handle.is_none());
        assert!(gs.mobjslab.is_empty());
        assert_eq!(gs.stats.total_kills, 0);
        assert_eq!(gs.stats.total_items, 0);
    }

    // ===================================================================
    // Spawn state from MOBJINFO
    // ===================================================================

    #[test]
    fn spawn_sets_spawn_state_from_mobjinfo() {
        let level = make_test_level_with_things(vec![Thing {
            x: 0,
            y: 0,
            angle: 0,
            kind: 3004,
            flags: 7,
        }]);
        let mut gs = GameState::new("E1M1");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);
        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");
        let expected_state = crate::tables::mobjinfo()[MobjKind::Trooper as usize].spawn_state;
        assert_eq!(mo.state, expected_state);
    }

    // ===================================================================
    // Skill filter behavior (vanilla `options & bit`)
    // ===================================================================

    #[test]
    fn spawn_skill_bit_filter_matches_vanilla() {
        // Vanilla bit: baby/easy -> 1, medium -> 2, hard/nightmare -> 4.
        // A thing spawns iff `options & bit`.
        let cases = [
            (1u16, Skill::Easy, true),
            (1u16, Skill::Medium, false),
            (1u16, Skill::Hard, false),
            (2u16, Skill::Easy, false),
            (2u16, Skill::Medium, true),
            (2u16, Skill::Hard, false),
            (4u16, Skill::Easy, false),
            (4u16, Skill::Medium, false),
            (4u16, Skill::Hard, true),
            (7u16, Skill::Easy, true),
            (7u16, Skill::Medium, true),
            (7u16, Skill::Hard, true),
            (0u16, Skill::Medium, false),
        ];
        for (flags, skill, should_spawn) in cases {
            let level = make_test_level_with_things(vec![Thing {
                x: 0,
                y: 0,
                angle: 0,
                kind: 3004,
                flags,
            }]);
            let mut gs = GameState::new("TEST");
            spawn_level_things(&mut gs, &level, skill, GameMode::SinglePlayer);
            let count = gs
                .mobjslab
                .iter_handles()
                .filter(|&h| {
                    gs.mobjslab
                        .get(h)
                        .is_some_and(|m| m.kind == MobjKind::Trooper)
                })
                .count();
            assert_eq!(
                count,
                usize::from(should_spawn),
                "flags={flags:#x} skill={skill:?} expected spawn={should_spawn}"
            );
        }
    }

    // ===================================================================
    // Degrees to BAM conversion
    // ===================================================================

    #[test]
    fn degrees_to_bam_conversion() {
        assert_eq!(degrees_to_bam(0).0, 0);
        // 90 degrees ~ 0x4000_0000
        let bam90 = degrees_to_bam(90);
        let diff90 = bam90.0.wrapping_sub(0x4000_0000);
        assert!(!(0x0100_0000..=0xFF00_0000).contains(&diff90));
        // 180 degrees ~ 0x8000_0000
        let bam180 = degrees_to_bam(180);
        let diff180 = bam180.0.wrapping_sub(0x8000_0000);
        assert!(!(0x0100_0000..=0xFF00_0000).contains(&diff180));
        // 270 degrees ~ 0xC000_0000
        let bam270 = degrees_to_bam(270);
        let diff270 = bam270.0.wrapping_sub(0xC000_0000);
        assert!(!(0x0100_0000..=0xFF00_0000).contains(&diff270));
    }

    // ===================================================================
    // Nightmare respawn
    // ===================================================================

    /// Create a dead Trooper corpse with spawn-point data set.
    fn make_dead_trooper_corpse(gs: &mut GameState) -> crate::mobj::MobjHandle {
        let spawn_x = Fixed16_16::from_int(200);
        let spawn_y = Fixed16_16::from_int(300);
        let spawn_angle = degrees_to_bam(90);

        let mut mo = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(500),
            Fixed16_16::from_int(600),
            Bam::ZERO,
        );
        crate::spawn::apply_mobjinfo_defaults(&mut mo);

        // Simulate death: zero health, set MF_COUNTKILL (already set by mobjinfo).
        mo.health = 0;
        mo.movecount = 0;

        // Set spawn point data.
        mo.spawn_x = spawn_x;
        mo.spawn_y = spawn_y;
        mo.spawn_angle = spawn_angle;
        mo.spawn_type = 3004; // DoomEd type for Trooper

        gs.mobjslab.alloc(mo)
    }

    #[test]
    fn nightmare_respawn_constants() {
        assert_eq!(TICRATE, 35);
        assert_eq!(NIGHTMARE_RESPAWN_TICS, 420);
    }

    #[test]
    fn nightmare_respawn_timer_increments() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);

        // First call: movecount goes from 0 to 1, returns false.
        assert!(!p_nightmare_respawn(&mut gs, None, handle));
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .movecount,
            1
        );

        // Second call: movecount goes to 2.
        assert!(!p_nightmare_respawn(&mut gs, None, handle));
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .movecount,
            2
        );
    }

    #[test]
    fn nightmare_respawn_triggers_at_420_tics() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);

        // Set movecount just below threshold.
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS - 1;

        // One more increment, still not at threshold.
        assert!(!p_nightmare_respawn(&mut gs, None, handle));
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .movecount,
            NIGHTMARE_RESPAWN_TICS
        );

        // Now at threshold — respawn should happen.
        assert!(p_nightmare_respawn(&mut gs, None, handle));

        // Original corpse handle should be freed.
        assert!(gs.mobjslab.get(handle).is_none());
    }

    #[test]
    fn nightmare_respawn_creates_fresh_monster_at_spawn_point() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);

        // Set movecount to threshold so respawn fires immediately.
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        let initial_count = gs.mobjslab.len();
        assert!(p_nightmare_respawn(&mut gs, None, handle));

        // Corpse removed, but fresh monster + 2 fog effects added.
        // Net: -1 corpse + 1 monster + 2 fog = +2
        assert_eq!(gs.mobjslab.len(), initial_count + 2);

        // Find the freshly-spawned Trooper (not SpawnFire).
        let fresh_handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("Fresh trooper should exist after respawn");

        let fresh = gs
            .mobjslab
            .get(fresh_handle)
            .expect("value must exist in test");

        // Verify spawn point position.
        assert_eq!(fresh.x, Fixed16_16::from_int(200));
        assert_eq!(fresh.y, Fixed16_16::from_int(300));

        // Verify full health restored.
        assert_eq!(fresh.health, 20); // Trooper spawn_health = 20

        // Verify spawn data carried over for re-respawning.
        assert_eq!(fresh.spawn_x, Fixed16_16::from_int(200));
        assert_eq!(fresh.spawn_y, Fixed16_16::from_int(300));
        assert_eq!(fresh.spawn_type, 3004);
    }

    #[test]
    fn nightmare_respawn_snaps_fresh_monster_and_fog_to_sector_floor() {
        let level = make_test_level_with_things_and_floor(vec![], 40);
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        assert!(p_nightmare_respawn(&mut gs, Some(&level), handle));

        let fresh = gs
            .mobjslab
            .iter_handles()
            .find_map(|h| gs.mobjslab.get(h).filter(|mo| mo.kind == MobjKind::Trooper))
            .expect("fresh trooper should exist after respawn");
        assert_eq!(fresh.z, Fixed16_16::from_int(40));

        let fog_zs: Vec<Fixed16_16> = gs
            .mobjslab
            .iter_handles()
            .filter_map(|h| {
                gs.mobjslab
                    .get(h)
                    .filter(|mo| mo.kind == MobjKind::SpawnFire)
                    .map(|mo| mo.z)
            })
            .collect();
        assert_eq!(fog_zs.len(), 2);
        assert!(fog_zs.iter().all(|&z| z == Fixed16_16::from_int(40)));
    }

    #[test]
    fn nightmare_respawn_spawns_teleport_fog() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        assert!(p_nightmare_respawn(&mut gs, None, handle));

        // Should have exactly 2 SpawnFire fog effects.
        let fog_count = gs
            .mobjslab
            .iter_handles()
            .filter(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::SpawnFire)
            })
            .count();
        assert_eq!(fog_count, 2, "Should spawn fog at corpse and spawn point");
    }

    #[test]
    fn nightmare_respawn_fails_when_spawn_spot_is_blocked_by_solid_actor() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        let mut blocker = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(200),
            Fixed16_16::from_int(300),
            Bam::ZERO,
        );
        apply_mobjinfo_defaults(&mut blocker);
        blocker.health = 20;
        blocker.flags |= flags::MF_SOLID;
        gs.mobjslab.alloc(blocker);

        let initial_count = gs.mobjslab.len();
        assert!(
            !p_nightmare_respawn(&mut gs, None, handle),
            "blocked spawn spot should prevent Nightmare respawn"
        );
        assert!(
            gs.mobjslab.get(handle).is_some(),
            "corpse should remain when respawn is blocked"
        );
        assert_eq!(
            gs.mobjslab.len(),
            initial_count,
            "blocked respawn must not spawn fog or a fresh monster"
        );
    }

    #[test]
    fn nightmare_respawn_no_action_without_spawn_type() {
        let mut gs = GameState::new("TEST");
        let mut mo = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 0;
        mo.flags = flags::MF_COUNTKILL;
        mo.spawn_type = 0; // No spawn type — cannot respawn.
        let handle = gs.mobjslab.alloc(mo);

        // Should return false because spawn_type == 0.
        assert!(!p_nightmare_respawn(&mut gs, None, handle));
    }

    #[test]
    fn nightmare_respawn_does_not_happen_below_threshold() {
        let mut gs = GameState::new("TEST");
        let handle = make_dead_trooper_corpse(&mut gs);

        // Run 419 tics — should not respawn.
        for _ in 0..419 {
            assert!(!p_nightmare_respawn(&mut gs, None, handle));
        }

        // Monster should still be alive in the slab (corpse).
        assert!(gs.mobjslab.get(handle).is_some());
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .movecount,
            419
        );

        // 420th call pushes to threshold.
        assert!(!p_nightmare_respawn(&mut gs, None, handle));
        assert_eq!(
            gs.mobjslab
                .get(handle)
                .expect("value must exist in test")
                .movecount,
            NIGHTMARE_RESPAWN_TICS
        );

        // 421st call (at threshold) triggers respawn.
        assert!(p_nightmare_respawn(&mut gs, None, handle));
        assert!(gs.mobjslab.get(handle).is_none());
    }

    #[test]
    fn tick_all_mobjs_nightmare_triggers_respawn() {
        let mut gs = GameState::new("TEST");
        gs.skill = Skill::Nightmare;

        // Spawn a player so tick_all_mobjs can skip it.
        let player_mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let player_handle = gs.mobjslab.alloc(player_mo);
        gs.player = crate::player::PlayerState::pistol_start(player_handle);

        // Spawn a dead trooper with spawn data.
        let handle = make_dead_trooper_corpse(&mut gs);
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        // Run tick_all_mobjs — should trigger respawn on Nightmare.
        crate::tic::tick_all_mobjs(&mut gs, None);

        // Corpse should be gone.
        assert!(gs.mobjslab.get(handle).is_none());

        // Fresh trooper should exist.
        let has_trooper = gs.mobjslab.iter_handles().any(|h| {
            gs.mobjslab
                .get(h)
                .is_some_and(|m| m.kind == MobjKind::Trooper && m.health > 0)
        });
        assert!(
            has_trooper,
            "Fresh trooper should exist after Nightmare respawn"
        );
    }

    #[test]
    fn tick_all_mobjs_no_respawn_on_lower_skill() {
        let mut gs = GameState::new("TEST");
        gs.skill = Skill::Hard; // Not Nightmare

        let player_mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let player_handle = gs.mobjslab.alloc(player_mo);
        gs.player = crate::player::PlayerState::pistol_start(player_handle);

        let handle = make_dead_trooper_corpse(&mut gs);
        gs.mobjslab
            .get_mut(handle)
            .expect("value must exist in test")
            .movecount = NIGHTMARE_RESPAWN_TICS;

        // Run tick_all_mobjs on Hard — should NOT trigger respawn.
        crate::tic::tick_all_mobjs(&mut gs, None);

        // Corpse should still be there (not respawned).
        assert!(gs.mobjslab.get(handle).is_some());
    }

    #[test]
    fn spawn_level_things_saves_spawn_point() {
        let level = make_test_level_with_things(vec![Thing {
            x: 150,
            y: 250,
            angle: 45,
            kind: 3004, // Trooper
            flags: 7,
        }]);
        let mut gs = GameState::new("TEST");
        spawn_level_things(&mut gs, &level, Skill::Medium, GameMode::SinglePlayer);

        let handle = gs
            .mobjslab
            .iter_handles()
            .find(|&h| {
                gs.mobjslab
                    .get(h)
                    .is_some_and(|m| m.kind == MobjKind::Trooper)
            })
            .expect("value must exist in test");
        let mo = gs.mobjslab.get(handle).expect("value must exist in test");

        assert_eq!(mo.spawn_x, Fixed16_16::from_int(150));
        assert_eq!(mo.spawn_y, Fixed16_16::from_int(250));
        assert_eq!(mo.spawn_type, 3004);
    }
}
