//! Save/Load game system — binary serialization of `GameState`.
//!
//! Uses a simple little-endian binary format with no external dependencies
//! (no serde). The format is versioned via `SaveHeader::version` so future
//! changes can be detected and handled.
//!
//! # Roundtrip invariant
//! `load_game(&save_game(gs, ...)).expect("Value must exist").state` must produce a `GameState`
//! equivalent to the original.

mod world;

pub use world::WorldArchive;

use crate::prelude::*;
use alloc::collections::BTreeMap;
use doom_map::Level;
use doom_types::limits::{NUM_AMMO, NUM_WEAPONS};
use doom_types::{Bam, Fixed16_16};

use crate::mobj::{Mobj, MobjHandle, MobjSlab, StateNum};
use crate::player::{PlayerState, PspriteState};
use crate::savegame_vanilla;
use crate::spawn::Skill;
use crate::state::{
    CeilingMover, CeilingType, ConveyorBelt, CrushBehavior, DoorDirection, DoorKind, DoorMover,
    ExitRequest, FloorMover, FloorType, GameState, LightSpecial, MoveDirection, PlatMover,
    PlatStatus, PlatType, ScrollingWall,
};
use doom_types::limits::{NUM_POWERS, NUM_PSPRITES};
use doom_types::mobj_kind::MobjKind;
use doom_types::weapons::WeaponType;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Magic bytes identifying a doom-rs save file.
pub const SAVE_MAGIC: [u8; 4] = *b"DRS1";

/// Maximum number of save slots (0..5).
pub const MAX_SAVE_SLOTS: usize = 6;

/// Current save format version.
///
/// Bumped to 4 for the fixed-point plane-mover conversion: mover height/speed
/// fields are now serialized as raw `i32` fixed-point bits (was `i16` map units).
/// Bumped to 5 when the state table was renumbered to vanilla `info.c` order:
/// saves store raw state numbers, so a version-4 save would restore every
/// mobj and psprite into the wrong state.
/// Bumped to 6 when `MobjKind` and the `MF_*` flag bits became vanilla
/// `mobjtype_t` and `mobjflag_t` numbers: saves store both raw.
/// Bumped to 7 when the player gained the vanilla `backpack` flag.
/// Bumped to 8 when the automap's mapped lines (`ML_MAPPED`, which vanilla
/// saves in each line's flags) were added after the conveyor belts.
/// Bumped to 9 when ceiling movers became vanilla `ceiling_t` (crush flag
/// and stasis instead of crush damage, normal speed and the silent and
/// one-shot flags).
/// Bumped to 10 when every mobj gained the vanilla cached `floorz` and
/// `ceilingz` that `P_ZMovement` falls and clips to.
/// Bumped to 11 when doors, floors and platforms became vanilla `vldoor_t`,
/// `floormove_t` and `plat_t`, and the thinker order of actors and movers
/// was kept across a load.
const SAVE_VERSION: u32 = 11;

/// Supported binary savegame formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFormat {
    /// The project-native `DRS1` save format.
    DoomRs,
    /// A vanilla Doom `.dsg` save header/payload boundary.
    VanillaDsg,
}

// ---------------------------------------------------------------------------
// SaveHeader
// ---------------------------------------------------------------------------

/// Header for a save file — identifies format, level, and slot description.
#[derive(Debug, Clone)]
pub struct SaveHeader {
    /// Magic bytes (`SAVE_MAGIC`).
    pub magic: [u8; 4],
    /// Format version (currently 2).
    pub version: u32,
    /// Level name, null-padded to 8 bytes (e.g. `b"E1M1\0\0\0\0"`).
    pub level_name: [u8; 8],
    /// Skill level (0=Baby .. 4=Nightmare).
    pub skill: u8,
    /// Tics elapsed in the current level at save time.
    pub level_time: u32,
    /// Player-facing slot description, null-padded to 24 bytes.
    pub description: [u8; 24],
}

// ---------------------------------------------------------------------------
// SaveGame
// ---------------------------------------------------------------------------

/// The result of a successful `load_game` call.
#[derive(Debug, Clone)]
pub struct SaveGame {
    /// The header read from the save data.
    pub header: SaveHeader,
    /// The restored game state.
    pub state: GameState,
    /// The level's changed parts, if the save carries them
    /// ([`WorldArchive::to_bytes`] appended to the save).
    pub world: Option<WorldArchive>,
}

// ---------------------------------------------------------------------------
// SaveError
// ---------------------------------------------------------------------------

/// Errors that can occur during `load_game`.
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The saved world does not fit the level it is being restored into.
    #[error("saved world does not match the level")]
    WorldMismatch,
    /// Input data is too short to contain even a header.
    #[error("save data too short for header")]
    TooShort,
    /// Save data does not match any recognized header.
    #[error("unrecognized save file header")]
    BadMagic,
    /// Format version is not supported.
    #[error("unsupported save format version")]
    BadVersion,
    /// Data ended before all fields could be read.
    #[error("save data truncated")]
    Truncated,
    /// Vanilla DSG payload support is not implemented yet.
    #[error("vanilla DSG payload support is not implemented yet")]
    UnsupportedVanillaDsg,
}

// ---------------------------------------------------------------------------
// WriteCursor — helper for serialization
// ---------------------------------------------------------------------------

/// A write cursor wrapping a `Vec<u8>` with typed little-endian writers.
#[derive(Debug)]
pub struct WriteCursor {
    buf: Vec<u8>,
}

impl WriteCursor {
    /// Create a new cursor with the given initial capacity.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity.min(10 * 1024 * 1024)), // Cap at 10MB to avoid OOM
        }
    }

    /// Write a single byte.
    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    /// Write a signed 16-bit integer (little-endian).
    pub fn write_i16(&mut self, v: i16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Write an unsigned 16-bit integer (little-endian).
    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Write a signed 32-bit integer (little-endian).
    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Write an unsigned 32-bit integer (little-endian).
    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    /// Write a boolean as a single byte (0 or 1).
    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    /// Write a raw byte slice.
    pub fn write_bytes(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Consume the cursor and return the underlying buffer.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

// ---------------------------------------------------------------------------
// ReadCursor — helper for deserialization
// ---------------------------------------------------------------------------

/// A read cursor wrapping `&[u8]` with typed little-endian readers.
#[derive(Debug)]
pub struct ReadCursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ReadCursor<'a> {
    /// Create a new cursor at position 0.
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Read a single byte.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub const fn read_u8(&mut self) -> Result<u8, SaveError> {
        if self.pos >= self.data.len() {
            return Err(SaveError::Truncated);
        }
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }

    /// Read a signed 16-bit integer (little-endian).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_i16(&mut self) -> Result<i16, SaveError> {
        if self
            .pos
            .checked_add(2)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(SaveError::Truncated);
        }
        let v = i16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    /// Read an unsigned 16-bit integer (little-endian).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_u16(&mut self) -> Result<u16, SaveError> {
        if self
            .pos
            .checked_add(2)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(SaveError::Truncated);
        }
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    /// Read a signed 32-bit integer (little-endian).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_i32(&mut self) -> Result<i32, SaveError> {
        if self
            .pos
            .checked_add(4)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(SaveError::Truncated);
        }
        let v = i32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Read an unsigned 32-bit integer (little-endian).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_u32(&mut self) -> Result<u32, SaveError> {
        if self
            .pos
            .checked_add(4)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(SaveError::Truncated);
        }
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    /// Read a boolean from a single byte (0 = false, nonzero = true).
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_bool(&mut self) -> Result<bool, SaveError> {
        Ok(self.read_u8()? != 0)
    }

    /// Read exactly `n` bytes into a fixed-size array.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Truncated`] if fewer bytes remain than the value needs.
    pub fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], SaveError> {
        if self
            .pos
            .checked_add(N)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(SaveError::Truncated);
        }
        let mut arr = [0u8; N];
        arr.copy_from_slice(&self.data[self.pos..self.pos + N]);
        self.pos += N;
        Ok(arr)
    }
}

// ---------------------------------------------------------------------------
// Serialization helpers
// ---------------------------------------------------------------------------

fn write_fixed(w: &mut WriteCursor, v: Fixed16_16) {
    w.write_i32(v.0);
}

fn read_fixed(r: &mut ReadCursor<'_>) -> Result<Fixed16_16, SaveError> {
    Ok(Fixed16_16(r.read_i32()?))
}

fn write_bam(w: &mut WriteCursor, v: Bam) {
    w.write_u32(v.0);
}

fn read_bam(r: &mut ReadCursor<'_>) -> Result<Bam, SaveError> {
    Ok(Bam(r.read_u32()?))
}

fn write_mobj_handle(w: &mut WriteCursor, h: MobjHandle) {
    w.write_u32(h.index);
    w.write_u32(h.generation);
}

fn read_mobj_handle(r: &mut ReadCursor<'_>) -> Result<MobjHandle, SaveError> {
    let index = r.read_u32()?;
    let generation = r.read_u32()?;
    Ok(MobjHandle { index, generation })
}

fn write_state_num(w: &mut WriteCursor, s: StateNum) {
    w.write_u16(s.0);
}

fn read_state_num(r: &mut ReadCursor<'_>) -> Result<StateNum, SaveError> {
    Ok(StateNum(r.read_u16()?))
}

fn write_psprite_state(w: &mut WriteCursor, ps: &PspriteState) {
    write_state_num(w, ps.state);
    w.write_i32(ps.tics);
    w.write_i32(ps.sx);
    w.write_i32(ps.sy);
}

fn read_psprite_state(r: &mut ReadCursor<'_>) -> Result<PspriteState, SaveError> {
    Ok(PspriteState {
        state: read_state_num(r)?,
        tics: r.read_i32()?,
        sx: r.read_i32()?,
        sy: r.read_i32()?,
    })
}

fn write_mobj_kind(w: &mut WriteCursor, k: MobjKind) {
    w.write_u16(k as u16);
}

fn read_mobj_kind(r: &mut ReadCursor<'_>) -> Result<MobjKind, SaveError> {
    let disc = r.read_u16()?;
    MobjKind::from_repr(disc).ok_or(SaveError::Truncated)
}

fn write_weapon_type(w: &mut WriteCursor, wt: WeaponType) {
    w.write_u8(wt as u8);
}

fn read_weapon_type(r: &mut ReadCursor<'_>) -> Result<WeaponType, SaveError> {
    let v = r.read_u8()?;
    WeaponType::from_num(v as usize).ok_or(SaveError::Truncated)
}

fn write_move_direction(w: &mut WriteCursor, d: MoveDirection) {
    w.write_u8(d as u8);
}

fn read_move_direction(r: &mut ReadCursor<'_>) -> Result<MoveDirection, SaveError> {
    MoveDirection::from_repr(r.read_u8()?).ok_or(SaveError::Truncated)
}

// ---------------------------------------------------------------------------
// Mobj serialization
// ---------------------------------------------------------------------------

fn write_mobj(w: &mut WriteCursor, mo: &Mobj) {
    write_mobj_kind(w, mo.kind);
    write_fixed(w, mo.x);
    write_fixed(w, mo.y);
    write_fixed(w, mo.z);
    write_bam(w, mo.angle);
    w.write_u32(mo.flags);
    write_fixed(w, mo.radius);
    write_fixed(w, mo.height);
    w.write_i32(mo.health);
    write_fixed(w, mo.momx);
    write_fixed(w, mo.momy);
    write_fixed(w, mo.momz);
    write_state_num(w, mo.state);
    w.write_i16(mo.tics);
    write_mobj_handle(w, mo.target);
    w.write_u8(mo.movedir);
    w.write_i32(mo.movecount);
    w.write_i32(mo.reactiontime);
    w.write_i32(mo.threshold);
    w.write_u32(mo.subsector);
    write_fixed(w, mo.floorz);
    write_fixed(w, mo.ceilingz);
}

fn read_mobj(r: &mut ReadCursor<'_>) -> Result<Mobj, SaveError> {
    let kind = read_mobj_kind(r)?;
    let x = read_fixed(r)?;
    let y = read_fixed(r)?;
    let z = read_fixed(r)?;
    let angle = read_bam(r)?;
    let flags = r.read_u32()?;
    let radius = read_fixed(r)?;
    let height = read_fixed(r)?;
    let health = r.read_i32()?;
    let momx = read_fixed(r)?;
    let momy = read_fixed(r)?;
    let momz = read_fixed(r)?;
    let state = read_state_num(r)?;
    let tics = r.read_i16()?;
    let target = read_mobj_handle(r)?;
    let movedir = r.read_u8()?;
    let movecount = r.read_i32()?;
    let reactiontime = r.read_i32()?;
    let threshold = r.read_i32()?;
    let subsector = r.read_u32()?;
    let floorz = read_fixed(r)?;
    let ceilingz = read_fixed(r)?;

    Ok(Mobj {
        kind,
        x,
        y,
        z,
        angle,
        flags,
        radius,
        height,
        health,
        momx,
        momy,
        momz,
        state,
        tics,
        target,
        tracer: MobjHandle::NULL,
        movedir,
        movecount,
        reactiontime,
        threshold,
        subsector,
        floorz,
        ceilingz,
        // Blockmap links are rebuilt by `set_thing_position` on relink (via the
        // slab `alloc`), never serialized.
        bnext: MobjHandle::NULL,
        bprev: MobjHandle::NULL,
        // Restamped by `set_thing_position` on relink, in load order (as
        // vanilla `P_UnArchiveThinkers` relinks).
        sector_link: 0,
        spawn_x: Fixed16_16::ZERO,
        spawn_y: Fixed16_16::ZERO,
        spawn_angle: Bam::ZERO,
        spawn_type: 0,
    })
}

// ---------------------------------------------------------------------------
// PlayerState serialization
// ---------------------------------------------------------------------------

fn write_player_state(w: &mut WriteCursor, p: &PlayerState) {
    write_mobj_handle(w, p.handle);
    w.write_i32(p.health());
    w.write_i32(p.armor());
    w.write_u8(p.armor_type);
    for (i, _) in p.max_ammo.iter().enumerate() {
        w.write_u32(p.ammo(i));
    }
    for max_ammo in p.max_ammo.iter().copied() {
        w.write_u32(max_ammo);
    }
    w.write_bool(p.backpack);
    for i in 0..NUM_WEAPONS {
        w.write_bool(p.weapons[i]);
    }
    write_weapon_type(w, p.weapon);
    // pending_weapon: Option<WeaponType>
    match p.pending_weapon {
        Some(wt) => {
            w.write_u8(1);
            write_weapon_type(w, wt);
        }
        None => {
            w.write_u8(0);
        }
    }
    w.write_u8(p.refire);
    w.write_u8(p.extra_light);
    for psprite in &p.psprites {
        write_psprite_state(w, psprite);
    }
    w.write_bool(p.attack_down);
    w.write_u8(p.attack_cooldown);
    w.write_bool(p.use_down);
    for i in 0..NUM_POWERS {
        w.write_u32(p.powers[i]);
    }
    w.write_u8(p.keys);
    w.write_u32(p.bonus_count);
    w.write_u32(p.damage_count);
    w.write_u32(p.kill_count);
    w.write_u32(p.item_count);
    w.write_u32(p.secret_count);
}

fn read_player_state(r: &mut ReadCursor<'_>) -> Result<PlayerState, SaveError> {
    let handle = read_mobj_handle(r)?;
    let health = r.read_i32()?;
    let armor = r.read_i32()?;
    let armor_type = r.read_u8()?;

    let mut ammo = [0u32; NUM_AMMO];
    for slot in &mut ammo {
        *slot = r.read_u32()?;
    }

    let mut max_ammo = [0u32; NUM_AMMO];
    for slot in &mut max_ammo {
        *slot = r.read_u32()?;
    }

    let backpack = r.read_bool()?;
    let mut weapons = [false; NUM_WEAPONS];
    for slot in &mut weapons {
        *slot = r.read_bool()?;
    }

    let weapon = read_weapon_type(r)?;

    let pending_weapon = match r.read_u8()? {
        0 => None,
        _ => Some(read_weapon_type(r)?),
    };

    let refire = r.read_u8()?;
    let extra_light = r.read_u8()?;
    let mut psprites = [PspriteState::default(); NUM_PSPRITES];
    for psprite in &mut psprites {
        *psprite = read_psprite_state(r)?;
    }

    let attack_down = r.read_bool()?;
    let attack_cooldown = r.read_u8()?;
    let use_down = r.read_bool()?;

    let mut powers = [0u32; NUM_POWERS];
    for slot in &mut powers {
        *slot = r.read_u32()?;
    }

    let keys = r.read_u8()?;
    let bonus_count = r.read_u32()?;
    let damage_count = r.read_u32()?;
    let kill_count = r.read_u32()?;
    let item_count = r.read_u32()?;
    let secret_count = r.read_u32()?;

    // Build PlayerState using pistol_start then overwrite fields.
    // We need to set private fields (health, armor, ammo) through the public API.
    let mut ps = PlayerState::pistol_start(handle);

    // Set health: apply_damage from 100 to reach target, or heal_overheal.
    // Simpler: use set_health_capped with a very high cap to allow any value.
    // Actually health can be negative (dead player), so we need direct access.
    // Use apply_damage to get from MAX_HEALTH to the target value.
    if health > ps.health() {
        ps.set_health_capped(health, i32::MAX);
    } else {
        ps.apply_damage(ps.health().saturating_sub(health));
    }

    // Set armor via give_armor. But give_armor only upgrades, so we need a
    // workaround. Since PlayerState starts with armor=0, give_armor(points, type)
    // will set it if points > 0. For 0 armor, the default is already 0.
    if armor > 0 {
        ps.give_armor(armor, armor_type);
    }
    ps.armor_type = armor_type;

    // Restore ammo and its maxima exactly, with no clamp or weapon switch.
    ps.max_ammo = max_ammo;
    ps.backpack = backpack;
    for (i, amount) in ammo.iter().copied().enumerate() {
        ps.set_ammo(i, amount);
    }

    ps.weapons = weapons;
    ps.weapon = weapon;
    ps.pending_weapon = pending_weapon;
    ps.refire = refire;
    ps.extra_light = extra_light;
    ps.psprites = psprites;
    ps.attack_down = attack_down;
    ps.attack_cooldown = attack_cooldown;
    ps.use_down = use_down;
    ps.powers = powers;
    ps.keys = keys;
    ps.bonus_count = bonus_count;
    ps.damage_count = damage_count;
    ps.kill_count = kill_count;
    ps.item_count = item_count;
    ps.secret_count = secret_count;

    Ok(ps)
}

// ---------------------------------------------------------------------------
// Sector mover serialization
// ---------------------------------------------------------------------------

/// Reads a `repr(u8)` enum value written with `as u8`.
fn read_enum<T>(
    r: &mut ReadCursor<'_>,
    from_repr: impl FnOnce(u8) -> Option<T>,
) -> Result<T, SaveError> {
    from_repr(r.read_u8()?).ok_or(SaveError::Truncated)
}

/// Reads the length of a list whose entries take `entry_bytes` each, and
/// rejects one that the rest of the file cannot hold.
fn read_count(r: &mut ReadCursor<'_>, entry_bytes: usize) -> Result<usize, SaveError> {
    let count = r.read_u32()? as usize;
    if count > r.data.len().saturating_sub(r.pos) / entry_bytes {
        return Err(SaveError::Truncated);
    }
    Ok(count)
}

fn write_door_mover(w: &mut WriteCursor, d: &DoorMover) {
    w.write_u32(d.thinker);
    w.write_u32(d.sector_index as u32);
    w.write_u8(d.kind as u8);
    w.write_i32(d.top_height.raw());
    w.write_i32(d.speed.raw());
    w.write_u8(d.direction as u8);
    w.write_i32(d.top_wait);
    w.write_i32(d.top_countdown);
}

/// Bytes [`write_door_mover`] writes per door.
const DOOR_MOVER_BYTES: usize = 4 + 4 + 1 + 4 + 4 + 1 + 4 + 4;

fn read_door_mover(r: &mut ReadCursor<'_>) -> Result<DoorMover, SaveError> {
    Ok(DoorMover {
        thinker: r.read_u32()?,
        sector_index: r.read_u32()? as usize,
        kind: read_enum(r, DoorKind::from_repr)?,
        top_height: Fixed16_16::from_raw(r.read_i32()?),
        speed: Fixed16_16::from_raw(r.read_i32()?),
        direction: read_enum(r, DoorDirection::from_repr)?,
        top_wait: r.read_i32()?,
        top_countdown: r.read_i32()?,
    })
}

fn write_light_special(w: &mut WriteCursor, l: &LightSpecial) {
    w.write_u32(l.sector as u32);
    w.write_i32(l.timer);
    w.write_i32(l.period);
    w.write_i16(l.bright);
    w.write_i16(l.dark);
    w.write_bool(l.is_bright);
}

fn read_light_special(r: &mut ReadCursor<'_>) -> Result<LightSpecial, SaveError> {
    Ok(LightSpecial {
        sector: r.read_u32()? as usize,
        timer: r.read_i32()?,
        period: r.read_i32()?,
        bright: r.read_i16()?,
        dark: r.read_i16()?,
        is_bright: r.read_bool()?,
    })
}

fn write_ceiling_type(w: &mut WriteCursor, ct: CeilingType) {
    w.write_u8(ct as u8);
}

fn read_ceiling_type(r: &mut ReadCursor<'_>) -> Result<CeilingType, SaveError> {
    CeilingType::from_repr(r.read_u8()?).ok_or(SaveError::Truncated)
}

fn write_ceiling_mover(w: &mut WriteCursor, c: &CeilingMover) {
    w.write_u32(c.thinker);
    w.write_u32(c.sector_index as u32);
    write_ceiling_type(w, c.ceiling_type);
    w.write_i32(c.top_height.raw());
    w.write_i32(c.bottom_height.raw());
    w.write_i32(c.speed.raw());
    w.write_bool(c.crush);
    write_move_direction(w, c.direction);
    w.write_bool(c.in_stasis);
    w.write_u16(c.tag);
}

/// Bytes [`write_ceiling_mover`] writes per ceiling.
const CEILING_MOVER_BYTES: usize = 4 + 4 + 1 + 4 + 4 + 4 + 1 + 1 + 1 + 2;

fn read_ceiling_mover(r: &mut ReadCursor<'_>) -> Result<CeilingMover, SaveError> {
    Ok(CeilingMover {
        thinker: r.read_u32()?,
        sector_index: r.read_u32()? as usize,
        ceiling_type: read_ceiling_type(r)?,
        top_height: Fixed16_16::from_raw(r.read_i32()?),
        bottom_height: Fixed16_16::from_raw(r.read_i32()?),
        speed: Fixed16_16::from_raw(r.read_i32()?),
        crush: r.read_bool()?,
        direction: read_move_direction(r)?,
        in_stasis: r.read_bool()?,
        tag: r.read_u16()?,
    })
}

fn write_floor_mover(w: &mut WriteCursor, fm: &FloorMover) {
    w.write_u32(fm.thinker);
    w.write_u32(fm.sector_index as u32);
    w.write_u8(fm.floor_type as u8);
    w.write_u8(fm.crush as u8);
    write_move_direction(w, fm.direction);
    w.write_u16(fm.new_special);
    w.write_bytes(&fm.texture);
    w.write_i32(fm.dest_height.raw());
    w.write_i32(fm.speed.raw());
}

/// Bytes [`write_floor_mover`] writes per floor.
const FLOOR_MOVER_BYTES: usize = 4 + 4 + 1 + 1 + 1 + 2 + 8 + 4 + 4;

fn read_floor_mover(r: &mut ReadCursor<'_>) -> Result<FloorMover, SaveError> {
    Ok(FloorMover {
        thinker: r.read_u32()?,
        sector_index: r.read_u32()? as usize,
        floor_type: read_enum(r, FloorType::from_repr)?,
        crush: read_enum(r, CrushBehavior::from_repr)?,
        direction: read_move_direction(r)?,
        new_special: r.read_u16()?,
        texture: r.read_bytes::<8>()?,
        dest_height: Fixed16_16::from_raw(r.read_i32()?),
        speed: Fixed16_16::from_raw(r.read_i32()?),
    })
}

fn write_plat_mover(w: &mut WriteCursor, p: &PlatMover) {
    w.write_u32(p.thinker);
    w.write_u32(p.sector_index as u32);
    w.write_u8(p.plat_type as u8);
    w.write_i32(p.speed.raw());
    w.write_i32(p.low.raw());
    w.write_i32(p.high.raw());
    w.write_i32(p.wait);
    w.write_i32(p.count);
    w.write_u8(p.status as u8);
    w.write_u8(p.old_status as u8);
    w.write_u16(p.tag);
}

/// Bytes [`write_plat_mover`] writes per platform.
const PLAT_MOVER_BYTES: usize = 4 + 4 + 1 + 4 + 4 + 4 + 4 + 4 + 1 + 1 + 2;

fn read_plat_mover(r: &mut ReadCursor<'_>) -> Result<PlatMover, SaveError> {
    Ok(PlatMover {
        thinker: r.read_u32()?,
        sector_index: r.read_u32()? as usize,
        plat_type: read_enum(r, PlatType::from_repr)?,
        speed: Fixed16_16::from_raw(r.read_i32()?),
        low: Fixed16_16::from_raw(r.read_i32()?),
        high: Fixed16_16::from_raw(r.read_i32()?),
        wait: r.read_i32()?,
        count: r.read_i32()?,
        status: read_enum(r, PlatStatus::from_repr)?,
        old_status: read_enum(r, PlatStatus::from_repr)?,
        tag: r.read_u16()?,
    })
}

// ---------------------------------------------------------------------------
// ScrollingWall serialization
// ---------------------------------------------------------------------------

fn write_scrolling_wall(w: &mut WriteCursor, sw: &ScrollingWall) {
    w.write_u32(sw.linedef_index as u32);
    w.write_i16(sw.speed_x);
    w.write_i16(sw.speed_y);
    w.write_i32(sw.accumulated_x);
    w.write_i32(sw.accumulated_y);
}

fn read_scrolling_wall(r: &mut ReadCursor<'_>) -> Result<ScrollingWall, SaveError> {
    Ok(ScrollingWall {
        linedef_index: r.read_u32()? as usize,
        speed_x: r.read_i16()?,
        speed_y: r.read_i16()?,
        accumulated_x: r.read_i32()?,
        accumulated_y: r.read_i32()?,
    })
}

// ---------------------------------------------------------------------------
// Automap mapped lines
// ---------------------------------------------------------------------------

/// The line count, then the `ML_MAPPED` flags packed eight to a byte (line
/// `i` is bit `i % 8` of byte `i / 8`).
fn write_mapped_lines(w: &mut WriteCursor, mapped: &[bool]) {
    w.write_u32(mapped.len() as u32);
    for chunk in mapped.chunks(8) {
        let byte = chunk
            .iter()
            .enumerate()
            .fold(0u8, |b, (i, &m)| b | (u8::from(m) << i));
        w.write_u8(byte);
    }
}

fn read_mapped_lines(r: &mut ReadCursor<'_>) -> Result<Vec<bool>, SaveError> {
    let count = r.read_u32()? as usize;
    if count.div_ceil(8) > r.data.len().saturating_sub(r.pos) {
        return Err(SaveError::Truncated);
    }
    let mut mapped = Vec::with_capacity(count);
    for _ in 0..count.div_ceil(8) {
        let byte = r.read_u8()?;
        for bit in 0..8 {
            if mapped.len() < count {
                mapped.push(byte & (1 << bit) != 0);
            }
        }
    }
    Ok(mapped)
}

// ---------------------------------------------------------------------------
// ConveyorBelt serialization
// ---------------------------------------------------------------------------

fn write_conveyor_belt(w: &mut WriteCursor, cb: &ConveyorBelt) {
    w.write_u32(cb.sector_index as u32);
    w.write_i32(cb.push_x);
    w.write_i32(cb.push_y);
    w.write_i16(cb.direction);
    w.write_i16(cb.speed);
}

fn read_conveyor_belt(r: &mut ReadCursor<'_>) -> Result<ConveyorBelt, SaveError> {
    Ok(ConveyorBelt {
        sector_index: r.read_u32()? as usize,
        push_x: r.read_i32()?,
        push_y: r.read_i32()?,
        direction: r.read_i16()?,
        speed: r.read_i16()?,
    })
}

// ---------------------------------------------------------------------------
// Top-level save/load
// ---------------------------------------------------------------------------

/// Detect which savegame format a blob uses.
///
/// # Errors
///
/// Returns [`SaveError::TooShort`] for a blob shorter than a vanilla header, and [`SaveError::BadMagic`] for any other unrecognised blob.
pub fn detect_save_format(data: &[u8]) -> Result<SaveFormat, SaveError> {
    if data.len() >= SAVE_MAGIC.len() && data[..SAVE_MAGIC.len()] == SAVE_MAGIC {
        return Ok(SaveFormat::DoomRs);
    }
    if savegame_vanilla::looks_like_vanilla_dsg(data) {
        return Ok(SaveFormat::VanillaDsg);
    }
    if data.len() < savegame_vanilla::VANILLA_HEADER_LEN {
        return Err(SaveError::TooShort);
    }
    Err(SaveError::BadMagic)
}

/// Serialize a `GameState` to a binary save blob.
///
/// The resulting `Vec<u8>` can be written to disk or transmitted over the
/// network.  Use `load_game` to deserialize it back.
#[must_use]
pub fn save_game(gs: &GameState, level_name: &[u8; 8], skill: u8, description: &str) -> Vec<u8> {
    save_game_doomrs(gs, *level_name, skill, description)
}

/// Serialize a `GameState` using an explicit binary format.
///
/// # Errors
///
/// Returns [`SaveError::UnsupportedVanillaDsg`] for [`SaveFormat::VanillaDsg`], which cannot be written yet.
pub fn save_game_with_format(
    gs: &GameState,
    level_name: &[u8; 8],
    skill: u8,
    description: &str,
    format: SaveFormat,
) -> Result<Vec<u8>, SaveError> {
    match format {
        SaveFormat::DoomRs => Ok(save_game_doomrs(gs, *level_name, skill, description)),
        SaveFormat::VanillaDsg => savegame_vanilla::save_game(gs, *level_name, skill, description),
    }
}

fn save_game_doomrs(gs: &GameState, level_name: [u8; 8], skill: u8, description: &str) -> Vec<u8> {
    let mut w = WriteCursor::new(4096);

    // --- Header ---
    w.write_bytes(&SAVE_MAGIC);
    w.write_u32(SAVE_VERSION);
    w.write_bytes(&level_name);
    w.write_u8(skill);
    w.write_u32(gs.stats.level_time);
    let mut desc_buf = [0u8; 24];
    let mut copy_len = 0;
    for ch in description.chars() {
        if copy_len + ch.len_utf8() > 24 {
            break;
        }
        copy_len += ch.len_utf8();
    }
    let desc_bytes = description.as_bytes();
    desc_buf[..copy_len].copy_from_slice(&desc_bytes[..copy_len]);
    w.write_bytes(&desc_buf);

    // --- PlayerState ---
    write_player_state(&mut w, &gs.player);

    // --- RNG ---
    w.write_u32(gs.rng.index());

    // --- Counters ---
    w.write_u32(gs.tic_num);
    w.write_u32(gs.stats.level_time);
    w.write_u32(gs.stats.kill_count);
    w.write_u32(gs.stats.item_count);
    w.write_u32(gs.stats.secret_count);
    w.write_u32(gs.stats.total_kills);
    w.write_u32(gs.stats.total_items);
    w.write_u32(gs.stats.total_secrets);

    // --- Level name (string form) ---
    let name_bytes = gs.level_name.as_bytes();
    w.write_u32(name_bytes.len() as u32);
    w.write_bytes(name_bytes);

    // --- Exit request ---
    match gs.exit_request {
        None => w.write_u8(0),
        Some(req) => w.write_u8(req as u8 + 1),
    }

    // --- Door movers ---
    w.write_u32(gs.movers.active_doors.len() as u32);
    for door in &gs.movers.active_doors {
        write_door_mover(&mut w, door);
    }

    // --- Light specials ---
    w.write_u32(gs.movers.active_lights.len() as u32);
    for light in &gs.movers.active_lights {
        write_light_special(&mut w, light);
    }

    // --- Ceiling movers ---
    w.write_u32(gs.movers.active_ceilings.len() as u32);
    for ceil in &gs.movers.active_ceilings {
        write_ceiling_mover(&mut w, ceil);
    }

    // --- Floor movers ---
    w.write_u32(gs.movers.active_floors.len() as u32);
    for floor in &gs.movers.active_floors {
        write_floor_mover(&mut w, floor);
    }

    // --- Platforms ---
    w.write_u32(gs.movers.active_plats.len() as u32);
    for plat in &gs.movers.active_plats {
        write_plat_mover(&mut w, plat);
    }

    // --- Scrolling walls ---
    w.write_u32(gs.movers.scrolling_walls.len() as u32);
    for sw in &gs.movers.scrolling_walls {
        write_scrolling_wall(&mut w, sw);
    }

    // --- Conveyor belts ---
    w.write_u32(gs.movers.conveyors.len() as u32);
    for cb in &gs.movers.conveyors {
        write_conveyor_belt(&mut w, cb);
    }

    // --- Automap mapped lines (one bit per linedef) ---
    write_mapped_lines(&mut w, &gs.mapped_lines);

    // --- Thinker order ---
    w.write_u32(gs.thinker_setup_boundary);
    w.write_u32(gs.mobjslab.next_generation());

    // --- Mobjs ---
    w.write_u32(gs.mobjslab.len() as u32);
    for h in thinker_order(&gs.mobjslab) {
        // The handle itself lets the loader recognise the player.
        write_mobj_handle(&mut w, h);
        let mo = gs
            .mobjslab
            .get(h)
            .expect("handle from iter_handles must be valid");
        write_mobj(&mut w, mo);
    }

    // --- Player mobj handle ---
    write_mobj_handle(&mut w, gs.player.handle);

    w.into_bytes()
}

/// Deserialize a save blob back into a `SaveGame`.
///
/// # Errors
///
/// Returns [`SaveError`] if the data is malformed, truncated, or in an unknown format.
pub fn load_game(data: &[u8]) -> Result<SaveGame, SaveError> {
    match detect_save_format(data)? {
        SaveFormat::DoomRs => load_game_doomrs(data),
        SaveFormat::VanillaDsg => savegame_vanilla::load_game(data),
    }
}

fn load_game_doomrs(data: &[u8]) -> Result<SaveGame, SaveError> {
    // Minimum header size: 4 (magic) + 4 (version) + 8 (level_name) + 1 (skill) + 4 (level_time) + 24 (desc) = 45
    const HEADER_SIZE: usize = 4 + 4 + 8 + 1 + 4 + 24;
    if data.len() < HEADER_SIZE {
        return Err(SaveError::TooShort);
    }

    let mut r = ReadCursor::new(data);

    // --- Header ---
    let magic: [u8; 4] = r.read_bytes()?;
    if magic != SAVE_MAGIC {
        return Err(SaveError::BadMagic);
    }
    let version = r.read_u32()?;
    if version != SAVE_VERSION {
        return Err(SaveError::BadVersion);
    }
    let level_name_hdr: [u8; 8] = r.read_bytes()?;
    let skill = r.read_u8()?;
    let header_level_time = r.read_u32()?;
    let description: [u8; 24] = r.read_bytes()?;

    // 👹 Havoc: Guard against corrupted descriptions
    if core::str::from_utf8(&description).is_err() {
        return Err(SaveError::Truncated);
    }

    let header = SaveHeader {
        magic,
        version,
        level_name: level_name_hdr,
        skill,
        level_time: header_level_time,
        description,
    };

    // --- PlayerState ---
    let player = read_player_state(&mut r)?;

    // --- RNG ---
    let rng_index = r.read_u32()?;
    let mut rng = crate::random::DoomRng::new();
    rng.set_index(rng_index);

    // --- Counters ---
    let tic_num = r.read_u32()?;
    let level_time = r.read_u32()?;
    let kill_count = r.read_u32()?;
    let item_count = r.read_u32()?;
    let secret_count = r.read_u32()?;
    let total_kills = r.read_u32()?;
    let total_items = r.read_u32()?;
    let total_secrets = r.read_u32()?;

    // --- Level name (string) ---
    let name_len = r.read_u32()? as usize;
    if r.pos
        .checked_add(name_len)
        .is_none_or(|end| end > r.data.len())
    {
        return Err(SaveError::Truncated);
    }
    let level_name_str = {
        let bytes = &r.data[r.pos..r.pos + name_len];
        r.pos += name_len;
        if core::str::from_utf8(bytes).is_err() {
            return Err(SaveError::Truncated);
        }
        String::from_utf8_lossy(bytes).into_owned()
    };

    // --- Exit request ---
    let exit_request = match r.read_u8()? {
        0 => None,
        disc => Some(ExitRequest::from_repr(disc - 1).ok_or(SaveError::Truncated)?),
    };

    // --- Door movers ---
    let door_count = read_count(&mut r, DOOR_MOVER_BYTES)?;
    let mut active_doors = Vec::with_capacity(door_count);
    for _ in 0..door_count {
        active_doors.push(read_door_mover(&mut r)?);
    }

    // --- Light specials ---
    let light_count = r.read_u32()? as usize;
    let max_lights = (r.data.len().saturating_sub(r.pos)) / 16;
    if light_count > max_lights {
        return Err(SaveError::Truncated);
    }
    let mut active_lights = Vec::with_capacity(light_count);
    for _ in 0..light_count {
        active_lights.push(read_light_special(&mut r)?);
    }

    // --- Ceiling movers ---
    let ceiling_count = read_count(&mut r, CEILING_MOVER_BYTES)?;
    let mut active_ceilings = Vec::with_capacity(ceiling_count);
    for _ in 0..ceiling_count {
        active_ceilings.push(read_ceiling_mover(&mut r)?);
    }

    // --- Floor movers ---
    let floor_count = read_count(&mut r, FLOOR_MOVER_BYTES)?;
    let mut active_floors = Vec::with_capacity(floor_count);
    for _ in 0..floor_count {
        active_floors.push(read_floor_mover(&mut r)?);
    }

    // --- Platforms ---
    let plat_count = read_count(&mut r, PLAT_MOVER_BYTES)?;
    let mut active_plats = Vec::with_capacity(plat_count);
    for _ in 0..plat_count {
        active_plats.push(read_plat_mover(&mut r)?);
    }

    // --- Scrolling walls ---
    let scroller_count = r.read_u32()? as usize;
    let max_scrollers = (r.data.len().saturating_sub(r.pos)) / 12;
    if scroller_count > max_scrollers {
        return Err(SaveError::Truncated);
    }
    let mut scrolling_walls = Vec::with_capacity(scroller_count);
    for _ in 0..scroller_count {
        scrolling_walls.push(read_scrolling_wall(&mut r)?);
    }

    // --- Conveyor belts ---
    let conveyor_count = r.read_u32()? as usize;
    let max_conveyors = (r.data.len().saturating_sub(r.pos)) / 12;
    if conveyor_count > max_conveyors {
        return Err(SaveError::Truncated);
    }
    let mut conveyors = Vec::with_capacity(conveyor_count);
    for _ in 0..conveyor_count {
        conveyors.push(read_conveyor_belt(&mut r)?);
    }

    // --- Automap mapped lines ---
    let mapped_lines = read_mapped_lines(&mut r)?;

    // --- Thinker order ---
    let thinker_setup_boundary = r.read_u32()?;
    let next_generation = r.read_u32()?;

    // --- Mobjs ---
    let mobj_count = r.read_u32()? as usize;

    // Validate we actually have enough bytes for this many mobjs, avoiding pre-allocation panic
    // A mobj serialization uses roughly ~50 bytes plus the handle.
    let max_mobjs = (r.data.len().saturating_sub(r.pos)) / 36;
    if mobj_count > max_mobjs {
        return Err(SaveError::Truncated);
    }

    // Also protect against absurdly large mobj_count that passes the byte check (e.g. from malicious small saves)
    // Doom's static limits typically never exceed tens of thousands of mobjs even in extreme maps
    if mobj_count > 65536 {
        return Err(SaveError::Truncated);
    }

    let mut mobjslab = MobjSlab::new();
    // The slots close up on load, but every actor keeps its generation, and
    // with it its place in the thinker list between the movers.
    let mut loaded_handles = BTreeMap::new();

    for _ in 0..mobj_count {
        let saved_handle = read_mobj_handle(&mut r)?;
        let mo = read_mobj(&mut r)?;
        if saved_handle.generation == 0 || saved_handle.generation >= next_generation {
            return Err(SaveError::Truncated);
        }
        let handle = mobjslab.alloc_saved(mo, saved_handle.generation);
        if loaded_handles
            .insert(saved_handle.generation, handle)
            .is_some()
        {
            return Err(SaveError::Truncated);
        }
    }
    mobjslab.reserve_generations(next_generation);

    // Point each target at its slot in the new slab.
    let remap = |saved: MobjHandle| {
        loaded_handles
            .get(&saved.generation)
            .copied()
            .unwrap_or(MobjHandle::NULL)
    };
    for &handle in loaded_handles.values() {
        if let Some(mo) = mobjslab.get_mut(handle) {
            mo.target = remap(mo.target);
        }
    }

    // --- Player mobj handle ---
    let player_handle = remap(read_mobj_handle(&mut r)?);

    // Havoc 👺: Defend against corrupted player_handle!
    if mobjslab.get(player_handle).is_none() {
        return Err(SaveError::Truncated);
    }

    // Build the GameState.
    let mut state = GameState::new(&level_name_str);
    state.tic_num = tic_num;
    state.rng = rng;
    state.mobjslab = mobjslab;
    state.thinker_setup_boundary = thinker_setup_boundary;
    state.player = player;
    state.player.handle = player_handle;
    // The eye height is not saved: start it standing (or sunk, if dead) at
    // the loaded position, as `P_SpawnPlayer` would.
    let player_z = state
        .mobjslab
        .get(player_handle)
        .map_or(Fixed16_16::ZERO, |mo| mo.z);
    crate::player_view::reset_view(&mut state, player_z);
    state.stats.kill_count = kill_count;
    state.stats.item_count = item_count;
    state.stats.secret_count = secret_count;
    state.stats.total_kills = total_kills;
    state.stats.total_items = total_items;
    state.stats.total_secrets = total_secrets;
    state.movers.active_doors = active_doors;
    state.movers.active_lights = active_lights;
    state.movers.active_ceilings = active_ceilings;
    state.movers.active_floors = active_floors;
    state.movers.active_plats = active_plats;
    state.movers.scrolling_walls = scrolling_walls;
    state.movers.conveyors = conveyors;
    state.mapped_lines = mapped_lines;
    state.exit_request = exit_request;
    state.stats.level_time = level_time;
    state.skill = Skill::from_num(skill).unwrap_or(Skill::Medium);

    let world = WorldArchive::read(&mut r)?;

    Ok(SaveGame {
        header,
        state,
        world,
    })
}

/// Live actors in thinker (creation) order, the order vanilla saves them in.
fn thinker_order(slab: &MobjSlab) -> Vec<MobjHandle> {
    let mut handles: Vec<_> = slab.iter_handles().collect();
    handles.sort_unstable_by_key(|h| h.generation);
    handles
}

/// Finish a load once its level is at hand: restore the saved world into
/// `level`, then link every actor into the level's blockmap and sector lists
/// and size the noise-alert state, as `P_SetupLevel` and
/// `P_UnArchiveThinkers` leave them.
///
/// # Errors
///
/// Returns [`SaveError::WorldMismatch`] if the save is from another level.
pub fn attach_level(save: &SaveGame, level: &mut Level) -> Result<GameState, SaveError> {
    let mut gs = save.state.clone();
    if let Some(world) = &save.world {
        world.restore(&mut gs, level)?;
    }
    crate::sound::init_sound_state(&mut gs, level.sectors.len());
    let bm = &level.blockmap;
    gs.mobjslab
        .setup_blockmap(bm.x_origin, bm.y_origin, bm.x_count, bm.y_count);
    for handle in thinker_order(&gs.mobjslab) {
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            // `P_UnArchiveThinkers`: every actor forgets its target.
            mo.target = MobjHandle::NULL;
        }
        gs.mobjslab.set_thing_position(handle);
    }
    Ok(gs)
}

/// The slot description in a save's header, without reading the rest.
/// `None` if `data` is not a doom-rs save.
#[must_use]
pub fn read_description(data: &[u8]) -> Option<String> {
    /// Magic, version, level name, skill and level time come first.
    const OFFSET: usize = 4 + 4 + 8 + 1 + 4;
    if !data.starts_with(&SAVE_MAGIC) {
        return None;
    }
    let raw = data.get(OFFSET..OFFSET + 24)?;
    let len = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    core::str::from_utf8(&raw[..len])
        .ok()
        .map(ToString::to_string)
}

/// Generate the filename for a save slot (e.g. `"doomsav0.dsg"`).
#[must_use]
pub fn save_slot_filename(slot: usize) -> String {
    format!("doomsav{slot}.dsg")
}

impl core::fmt::Display for SaveFormat {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::DoomRs => write!(f, "DoomRs"),
            Self::VanillaDsg => write!(f, "VanillaDsg"),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::{Mobj, flags};
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

    /// Helper: create a default `GameState` with a player mobj.
    fn test_game_state() -> GameState {
        let mut gs = GameState::new("E1M1");
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(100),
            Fixed16_16::from_int(200),
            Bam(0x4000_0000),
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    fn test_level_name() -> [u8; 8] {
        let mut name = [0u8; 8];
        name[..4].copy_from_slice(b"E1M1");
        name
    }

    fn vanilla_header_bytes() -> Vec<u8> {
        let mut data = Vec::new();
        let mut description = [0u8; 24];
        description[..12].copy_from_slice(b"Vanilla test");
        data.extend_from_slice(&description);

        let mut version = [0u8; 16];
        version[..11].copy_from_slice(b"version 109");
        data.extend_from_slice(&version);

        data.push(2);
        data.push(1);
        data.push(1);
        data.extend_from_slice(&[1, 0, 0, 0]);
        data.extend_from_slice(&[0x23, 0x01, 0x00]);
        data
    }

    #[test]
    fn detect_save_format_distinguishes_doomrs_and_vanilla_headers() {
        let gs = test_game_state();
        let doomrs = save_game(&gs, &test_level_name(), 2, "format test");
        assert_eq!(
            detect_save_format(&doomrs).expect("Value must exist"),
            SaveFormat::DoomRs
        );

        let vanilla = vanilla_header_bytes();
        assert_eq!(
            detect_save_format(&vanilla).expect("Value must exist"),
            SaveFormat::VanillaDsg
        );
    }

    #[test]
    fn explicit_vanilla_save_does_not_route_through_doomrs_serializer() {
        let gs = test_game_state();
        let result =
            save_game_with_format(&gs, &test_level_name(), 2, "strict", SaveFormat::VanillaDsg);

        assert_eq!(
            result.expect_err("Must be an error"),
            SaveError::UnsupportedVanillaDsg
        );
    }

    #[test]
    fn explicit_vanilla_load_fails_with_unsupported_error() {
        let vanilla = vanilla_header_bytes();

        let err = load_game(&vanilla).expect_err("vanilla boundary should reject payload load");
        assert_eq!(err, SaveError::UnsupportedVanillaDsg);
    }

    #[test]
    fn mobj_kind_roundtrip() {
        // Enumerate over all valid discriminants and ensure they parse properly.
        // And also make sure we test out of bounds.
        let count = u16::try_from(crate::tables::mobjinfo().len()).expect("small table");
        for disc in 0..count {
            let kind = MobjKind::from_repr(disc)
                .expect("every crate::tables::mobjinfo() index maps to a MobjKind");
            let mut w = WriteCursor::new(2);
            write_mobj_kind(&mut w, kind);
            let mut r = ReadCursor::new(&w.buf);
            let parsed = read_mobj_kind(&mut r).expect("must parse back");
            assert_eq!(parsed, kind);
        }

        // One past the table is out of bounds.
        assert!(MobjKind::from_repr(count).is_none());
        assert!(MobjKind::from_repr(999).is_none());
        assert!(MobjKind::from_repr(0xFFFF).is_none());
    }

    #[test]
    fn bad_version_load_game_returns_error() {
        let gs = test_game_state();
        let mut data = save_game(&gs, &test_level_name(), 2, "test save");
        // Tamper with the version byte to simulate an unsupported version
        data[4] = 0xFF;

        let result = load_game(&data);
        assert_eq!(result.expect_err("Must be an error"), SaveError::BadVersion);
    }

    #[test]
    fn bad_version_load_game_doomrs_returns_error() {
        let gs = test_game_state();
        let mut data = save_game_doomrs(&gs, test_level_name(), 2, "test save");
        data[4] = 0xFF;
        let result = load_game_doomrs(&data);
        assert_eq!(result.expect_err("Must be an error"), SaveError::BadVersion);
    }

    #[test]
    fn mapped_lines_round_trip() {
        let mut gs = test_game_state();
        gs.map_lines([0, 7, 8, 12], 13);
        let data = save_game(&gs, &test_level_name(), 2, "map");
        let loaded = load_game(&data).expect("load");
        assert_eq!(loaded.state.mapped_lines, gs.mapped_lines);
        assert_eq!(loaded.state.mapped_lines.len(), 13);

        // No mapped lines at all is an empty list.
        let empty = save_game(&test_game_state(), &test_level_name(), 2, "none");
        let loaded = load_game(&empty).expect("load");
        assert_eq!(loaded.state.mapped_lines, [] as [bool; 0]);
    }

    #[test]
    fn mapped_lines_longer_than_the_data_is_truncated() {
        let mut w = WriteCursor::new(8);
        w.write_u32(1000);
        w.write_u8(0xFF);
        let bytes = w.into_bytes();
        let mut r = ReadCursor::new(&bytes);
        assert_eq!(read_mapped_lines(&mut r), Err(SaveError::Truncated));
    }

    #[test]
    fn load_game_doomrs_too_short() {
        let result = load_game_doomrs(b"TOO_SHORT");
        assert_eq!(result.expect_err("Must be an error"), SaveError::TooShort);
    }

    #[test]
    fn load_game_doomrs_bad_magic() {
        let mut data = vec![0; 50];
        data[0..4].copy_from_slice(b"MOOD");
        let result = load_game_doomrs(&data);
        assert_eq!(result.expect_err("Must be an error"), SaveError::BadMagic);
    }

    #[test]
    fn too_short_load_game_returns_error() {
        let result = load_game(b"DOOM");
        assert_eq!(result.expect_err("Must be an error"), SaveError::TooShort);
    }

    #[test]
    fn bad_magic_load_game_returns_error() {
        let gs = test_game_state();
        let mut data = save_game(&gs, &test_level_name(), 2, "test save");
        data[0..4].copy_from_slice(b"MOOD");
        let result = load_game(&data);
        assert_eq!(result.expect_err("Must be an error"), SaveError::BadMagic);
    }

    #[test]
    fn save_format_display() {
        assert_eq!(format!("{}", SaveFormat::DoomRs), "DoomRs");
        assert_eq!(format!("{}", SaveFormat::VanillaDsg), "VanillaDsg");
    }

    // --- Test 1: save_game produces bytes starting with SAVE_MAGIC ---
    #[test]
    fn save_starts_with_magic() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "test save");
        assert_eq!(&data[..4], &SAVE_MAGIC);
    }

    // --- Test 2: save_game header has correct version ---
    #[test]
    fn save_header_version() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "test save");
        let version = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        assert_eq!(version, SAVE_VERSION);
    }

    // --- Test 3: save_game header stores level_name ---
    #[test]
    fn save_header_level_name() {
        let gs = test_game_state();
        let ln = test_level_name();
        let data = save_game(&gs, &ln, 2, "test save");
        assert_eq!(&data[8..16], &ln);
    }

    // --- Test 4: load_game with empty bytes returns TooShort ---
    #[test]
    fn load_empty_returns_too_short() {
        assert_eq!(
            load_game(&[]).expect_err("Must be an error"),
            SaveError::TooShort
        );
    }

    // --- Test 6: load_game with bad version returns BadVersion ---
    #[test]
    fn load_bad_version() {
        let mut data = vec![0u8; 64];
        data[..4].copy_from_slice(&SAVE_MAGIC);
        data[4..8].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(
            load_game(&data).expect_err("Must be an error"),
            SaveError::BadVersion
        );
    }

    // --- Test 7: Roundtrip preserves player health ---
    #[test]
    fn roundtrip_player_health() {
        let mut gs = test_game_state();
        gs.player.apply_damage(30); // health = 70
        let data = save_game(&gs, &test_level_name(), 2, "health test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.health(), 70);
    }

    // --- Test 8: Roundtrip preserves player armor ---
    #[test]
    fn roundtrip_player_armor() {
        let mut gs = test_game_state();
        gs.player.give_armor(150, 2);
        let data = save_game(&gs, &test_level_name(), 2, "armor test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.armor(), 150);
        assert_eq!(loaded.state.player.armor_type, 2);
    }

    // --- Test 9: Roundtrip preserves player ammo ---
    #[test]
    fn roundtrip_player_ammo() {
        let mut gs = test_game_state();
        gs.player.give_ammo(0, 100); // bullets = 150 (50 start + 100)
        gs.player.give_ammo(1, 25); // shells = 25
        let data = save_game(&gs, &test_level_name(), 2, "ammo test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.ammo(0), 150);
        assert_eq!(loaded.state.player.ammo(1), 25);
    }

    // --- Test 10: Roundtrip preserves player keys ---
    #[test]
    fn roundtrip_player_keys() {
        let mut gs = test_game_state();
        gs.player.give_key(0x01); // blue card
        gs.player.give_key(0x10); // yellow skull
        let data = save_game(&gs, &test_level_name(), 2, "keys test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.keys, 0x11);
    }

    // --- Test 11: Roundtrip preserves player weapons ---
    #[test]
    fn roundtrip_player_weapons() {
        let mut gs = test_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.weapons[WeaponType::Chaingun as usize] = true;
        let data = save_game(&gs, &test_level_name(), 2, "weapons test");
        let loaded = load_game(&data).expect("load must succeed");
        assert!(loaded.state.player.weapons[WeaponType::Fist as usize]);
        assert!(loaded.state.player.weapons[WeaponType::Pistol as usize]);
        assert!(loaded.state.player.weapons[WeaponType::Shotgun as usize]);
        assert!(loaded.state.player.weapons[WeaponType::Chaingun as usize]);
        assert!(!loaded.state.player.weapons[WeaponType::RocketLauncher as usize]);
    }

    // --- Test 12: Roundtrip preserves level_time ---
    #[test]
    fn roundtrip_level_time() {
        let mut gs = test_game_state();
        gs.stats.level_time = 3500;
        let data = save_game(&gs, &test_level_name(), 2, "time test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.stats.level_time, 3500);
    }

    // --- Test 13: Roundtrip preserves rng state ---
    #[test]
    fn roundtrip_rng_state() {
        let mut gs = test_game_state();
        for _ in 0..42 {
            gs.rng.next_byte();
        }
        let saved_index = gs.rng.index();
        let data = save_game(&gs, &test_level_name(), 2, "rng test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.rng.index(), saved_index);
    }

    // --- Test 14: Roundtrip preserves total_kills/items/secrets ---
    #[test]
    fn roundtrip_totals() {
        let mut gs = test_game_state();
        gs.stats.total_kills = 50;
        gs.stats.total_items = 30;
        gs.stats.total_secrets = 5;
        gs.stats.kill_count = 10;
        gs.stats.item_count = 7;
        gs.stats.secret_count = 2;
        let data = save_game(&gs, &test_level_name(), 2, "totals test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.stats.total_kills, 50);
        assert_eq!(loaded.state.stats.total_items, 30);
        assert_eq!(loaded.state.stats.total_secrets, 5);
        assert_eq!(loaded.state.stats.kill_count, 10);
        assert_eq!(loaded.state.stats.item_count, 7);
        assert_eq!(loaded.state.stats.secret_count, 2);
    }

    // --- Test 15: Roundtrip preserves exit_request (None) ---
    #[test]
    fn roundtrip_exit_request_none() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "exit test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.exit_request, None);
    }

    // --- Test 15b: Roundtrip preserves exit_request (Normal) ---
    #[test]
    fn roundtrip_exit_request_normal() {
        let mut gs = test_game_state();
        gs.exit_request = Some(ExitRequest::Normal);
        let data = save_game(&gs, &test_level_name(), 2, "exit normal");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.exit_request, Some(ExitRequest::Normal));
    }

    // --- Test 15c: Roundtrip preserves exit_request (Secret) ---
    #[test]
    fn roundtrip_exit_request_secret() {
        let mut gs = test_game_state();
        gs.exit_request = Some(ExitRequest::Secret);
        let data = save_game(&gs, &test_level_name(), 2, "exit secret");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.exit_request, Some(ExitRequest::Secret));
    }

    // --- Test 16: Roundtrip with door movers ---
    #[test]
    fn roundtrip_door_movers() {
        let mut gs = test_game_state();
        for (i, (kind, direction)) in [
            (DoorKind::Normal, DoorDirection::Waiting),
            (DoorKind::RaiseIn5Mins, DoorDirection::InitialWait),
            (DoorKind::BlazeClose, DoorDirection::Down),
        ]
        .into_iter()
        .enumerate()
        {
            gs.movers.active_doors.push(DoorMover {
                thinker: gs.mobjslab.take_generation(),
                sector_index: 5 + i,
                kind,
                top_height: Fixed16_16::from_int(124),
                speed: Fixed16_16::from_int(2),
                direction,
                top_wait: 150,
                top_countdown: 60 - i as i32,
            });
        }
        let data = save_game(&gs, &test_level_name(), 2, "doors test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.movers.active_doors, gs.movers.active_doors);
    }

    // --- Test 17: Roundtrip with floor and platform movers ---
    #[test]
    fn roundtrip_floor_and_platform_movers() {
        let mut gs = test_game_state();
        gs.movers.active_floors.push(FloorMover {
            thinker: gs.mobjslab.take_generation(),
            sector_index: 3,
            floor_type: FloorType::LowerAndChange,
            crush: CrushBehavior::CrushAndRevert,
            direction: MoveDirection::Down,
            new_special: 9,
            texture: *b"NUKAGE1\0",
            dest_height: Fixed16_16::from_int(-64),
            speed: Fixed16_16::from_raw(0x4000),
        });
        gs.movers.active_plats.push(PlatMover {
            thinker: gs.mobjslab.take_generation(),
            sector_index: 4,
            plat_type: PlatType::PerpetualRaise,
            speed: Fixed16_16::from_int(1),
            low: Fixed16_16::from_int(-8),
            high: Fixed16_16::from_int(72),
            wait: -1,
            count: 33,
            status: PlatStatus::InStasis,
            old_status: PlatStatus::Down,
            tag: 12,
        });
        let data = save_game(&gs, &test_level_name(), 2, "floors test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.movers.active_floors, gs.movers.active_floors);
        assert_eq!(loaded.state.movers.active_plats, gs.movers.active_plats);
    }

    /// The fixed sizes that bound a list's length before it is read.
    #[test]
    fn mover_sizes_match_what_is_written() {
        let mut gs = test_game_state();
        let base = save_game(&gs, &test_level_name(), 2, "size").len();
        let thinker = gs.mobjslab.take_generation();
        let size_with = |push: &dyn Fn(&mut GameState)| {
            let mut with = gs.clone();
            push(&mut with);
            save_game(&with, &test_level_name(), 2, "size").len() - base
        };
        assert_eq!(
            size_with(&|gs| gs.movers.active_doors.push(DoorMover {
                thinker,
                sector_index: 0,
                kind: DoorKind::Open,
                top_height: Fixed16_16::ZERO,
                speed: Fixed16_16::ZERO,
                direction: DoorDirection::Up,
                top_wait: 0,
                top_countdown: 0,
            })),
            DOOR_MOVER_BYTES
        );
        assert_eq!(
            size_with(&|gs| gs.movers.active_ceilings.push(CeilingMover {
                thinker,
                sector_index: 0,
                ceiling_type: CeilingType::LowerToFloor,
                top_height: Fixed16_16::ZERO,
                bottom_height: Fixed16_16::ZERO,
                speed: Fixed16_16::ZERO,
                crush: false,
                direction: MoveDirection::Down,
                in_stasis: false,
                tag: 0,
            })),
            CEILING_MOVER_BYTES
        );
        assert_eq!(
            size_with(&|gs| gs.movers.active_floors.push(FloorMover {
                thinker,
                sector_index: 0,
                floor_type: FloorType::RaiseFloor,
                crush: CrushBehavior::NoCrush,
                direction: MoveDirection::Up,
                new_special: 0,
                texture: [0; 8],
                dest_height: Fixed16_16::ZERO,
                speed: Fixed16_16::ZERO,
            })),
            FLOOR_MOVER_BYTES
        );
        assert_eq!(
            size_with(&|gs| gs.movers.active_plats.push(PlatMover {
                thinker,
                sector_index: 0,
                plat_type: PlatType::BlazeDwus,
                speed: Fixed16_16::ZERO,
                low: Fixed16_16::ZERO,
                high: Fixed16_16::ZERO,
                wait: 0,
                count: 0,
                status: PlatStatus::Up,
                old_status: PlatStatus::Up,
                tag: 0,
            })),
            PLAT_MOVER_BYTES
        );
    }

    /// A load keeps the thinker list: actors and movers stay in creation
    /// order, handles still point at the right actor, and new thinkers go
    /// last.
    #[test]
    fn a_load_keeps_the_thinker_order() {
        let mut gs = test_game_state();
        let imp = |x| {
            Mobj::new(
                MobjKind::Imp,
                Fixed16_16::from_int(x),
                Fixed16_16::ZERO,
                Bam(0),
            )
        };
        let gone = gs.mobjslab.alloc(imp(1));
        let first = gs.mobjslab.alloc(imp(2));
        gs.freeze_thinker_setup_boundary();
        let door = gs.mobjslab.take_generation();
        gs.mobjslab.free(gone);
        // Reuses the free slot, so slot order is not creation order.
        let last = gs.mobjslab.alloc(imp(3));
        assert!(last.index < first.index);
        gs.mobjslab.get_mut(last).expect("imp").target = first;

        let data = save_game(&gs, &test_level_name(), 2, "order");
        let state = load_game(&data).expect("load must succeed").state;
        let mut order: Vec<(u32, i32)> = state
            .mobjslab
            .iter_handles()
            .map(|h| {
                (
                    h.generation,
                    state.mobjslab.get(h).expect("live").x.to_int(),
                )
            })
            .filter(|&(generation, _)| generation != state.player.handle.generation)
            .collect();
        order.sort_unstable();
        assert_eq!(order, vec![(first.generation, 2), (last.generation, 3)]);
        assert!(first.generation < door && door < last.generation);
        assert_eq!(state.thinker_setup_boundary, gs.thinker_setup_boundary);
        assert_eq!(
            state.mobjslab.next_generation(),
            gs.mobjslab.next_generation()
        );
        let target = state
            .mobjslab
            .iter_handles()
            .find(|h| h.generation == last.generation)
            .and_then(|h| state.mobjslab.get(h))
            .and_then(|mo| state.mobjslab.get(mo.target))
            .map(|mo| mo.x.to_int());
        assert_eq!(target, Some(2));
    }

    /// The player keeps its handle when an earlier slot is free.
    #[test]
    fn the_player_is_found_behind_a_free_slot() {
        let mut gs = GameState::new("E1M1");
        let first = gs.mobjslab.alloc(Mobj::new(
            MobjKind::Imp,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam(0),
        ));
        let me = gs.mobjslab.alloc(Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(77),
            Fixed16_16::ZERO,
            Bam(0),
        ));
        gs.player = PlayerState::pistol_start(me);
        gs.mobjslab.free(first);
        let data = save_game(&gs, &test_level_name(), 2, "slot");
        let state = load_game(&data).expect("load must succeed").state;
        let mo = state.mobjslab.get(state.player.handle).expect("player");
        assert_eq!(
            (mo.kind, mo.x),
            (MobjKind::Player, Fixed16_16::from_int(77))
        );
    }

    // --- Test 18: save_slot_filename format ---
    #[test]
    fn slot_filename_format() {
        assert_eq!(save_slot_filename(0), "doomsav0.dsg");
        assert_eq!(save_slot_filename(5), "doomsav5.dsg");
    }

    // --- Test 19: SaveError derives PartialEq ---
    #[test]
    fn save_error_partial_eq() {
        assert_eq!(SaveError::TooShort, SaveError::TooShort);
        assert_ne!(SaveError::TooShort, SaveError::BadMagic);
        assert_ne!(SaveError::BadVersion, SaveError::Truncated);
    }

    // --- Test 20: WriteCursor/ReadCursor roundtrip for each primitive ---
    #[test]
    fn cursor_roundtrip_primitives() {
        let mut w = WriteCursor::new(64);
        w.write_u8(0xAB);
        w.write_i16(-1234);
        w.write_u16(0xBEEF);
        w.write_i32(-100_000);
        w.write_u32(0xDEAD_BEEF);
        w.write_bool(true);
        w.write_bool(false);

        let data = w.into_bytes();
        let mut r = ReadCursor::new(&data);

        assert_eq!(r.read_u8().expect("Value must exist"), 0xAB);
        assert_eq!(r.read_i16().expect("Value must exist"), -1234);
        assert_eq!(r.read_u16().expect("Value must exist"), 0xBEEF);
        assert_eq!(r.read_i32().expect("Value must exist"), -100_000);
        assert_eq!(r.read_u32().expect("Value must exist"), 0xDEAD_BEEF);
        assert!(r.read_bool().expect("Value must exist"));
        assert!(!r.read_bool().expect("Value must exist"));
    }

    #[test]
    fn cursor_read_truncated() {
        let empty: [u8; 0] = [];
        let mut r = ReadCursor::new(&empty);
        assert_eq!(
            r.read_u8().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r.read_i16().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r.read_u16().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r.read_i32().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r.read_u32().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r.read_bool().expect_err("Must be an error"),
            SaveError::Truncated
        );

        let one_byte: [u8; 1] = [0xAB];
        let mut r2 = ReadCursor::new(&one_byte);
        assert_eq!(
            r2.read_i16().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r2.read_u16().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r2.read_i32().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r2.read_u32().expect_err("Must be an error"),
            SaveError::Truncated
        );

        let three_bytes: [u8; 3] = [0xAB, 0xCD, 0xEF];
        let mut r3 = ReadCursor::new(&three_bytes);
        assert_eq!(
            r3.read_i32().expect_err("Must be an error"),
            SaveError::Truncated
        );
        assert_eq!(
            r3.read_u32().expect_err("Must be an error"),
            SaveError::Truncated
        );
    }

    // --- Test 21: Roundtrip preserves mobj data ---
    #[test]
    fn roundtrip_mobj_data() {
        let mut gs = test_game_state();
        // Add a monster.
        let mut imp = Mobj::new(
            MobjKind::Imp,
            Fixed16_16::from_int(500),
            Fixed16_16::from_int(-300),
            Bam(0x8000_0000),
        );
        imp.health = 60;
        imp.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        imp.momx = Fixed16_16::from_int(2);
        imp.state = StateNum(42);
        imp.tics = 10;
        gs.mobjslab.alloc(imp);

        let data = save_game(&gs, &test_level_name(), 2, "mobj test");
        let loaded = load_game(&data).expect("load must succeed");

        // Should have 2 mobjs (player + imp).
        assert_eq!(loaded.state.mobjslab.len(), 2);

        // Check that the imp's data survived.
        let mut handles = Vec::with_capacity(loaded.state.mobjslab.len());
        handles.extend(loaded.state.mobjslab.iter_handles());
        // Find the imp (index 1 since player was allocated first).
        let imp_handle = handles.iter().find(|h| {
            loaded
                .state
                .mobjslab
                .get(**h)
                .is_some_and(|m| m.kind == MobjKind::Imp)
        });
        assert!(imp_handle.is_some(), "imp must be present after load");
        let imp_loaded = loaded
            .state
            .mobjslab
            .get(*imp_handle.expect("Value must exist"))
            .expect("Value must exist");
        assert_eq!(imp_loaded.health, 60);
        assert_eq!(imp_loaded.x, Fixed16_16::from_int(500));
        assert_eq!(imp_loaded.y, Fixed16_16::from_int(-300));
        assert_eq!(imp_loaded.angle, Bam(0x8000_0000));
        assert_eq!(imp_loaded.state, StateNum(42));
        assert_eq!(imp_loaded.tics, 10);
    }

    // --- Test 22: Roundtrip preserves ceiling movers ---
    #[test]
    fn roundtrip_ceiling_movers() {
        let mut gs = test_game_state();
        let ceiling = CeilingMover {
            thinker: gs.mobjslab.take_generation(),
            sector_index: 7,
            ceiling_type: CeilingType::SilentCrush,
            top_height: doom_types::Fixed16_16::from_int(128),
            bottom_height: doom_types::Fixed16_16::from_int(8),
            speed: doom_types::Fixed16_16::from_raw(0x2000),
            crush: true,
            direction: MoveDirection::Down,
            in_stasis: true,
            tag: 42,
        };
        gs.movers.active_ceilings.push(ceiling.clone());
        let data = save_game(&gs, &test_level_name(), 2, "ceiling test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.movers.active_ceilings, vec![ceiling]);
        assert_eq!(loaded.state.movers.active_ceilings[0].tag, 42);
    }

    // --- Test 23: Roundtrip preserves light specials ---
    #[test]
    fn roundtrip_light_specials() {
        let mut gs = test_game_state();
        gs.movers.active_lights.push(LightSpecial {
            sector: 2,
            timer: 15,
            period: 30,
            bright: 255,
            dark: 128,
            is_bright: true,
        });
        let data = save_game(&gs, &test_level_name(), 2, "light test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.movers.active_lights.len(), 1);
        assert_eq!(loaded.state.movers.active_lights[0].sector, 2);
        assert_eq!(loaded.state.movers.active_lights[0].bright, 255);
        assert!(loaded.state.movers.active_lights[0].is_bright);
    }

    // --- Test 24: Roundtrip preserves tic_num ---
    #[test]
    fn roundtrip_tic_num() {
        let mut gs = test_game_state();
        gs.tic_num = 12345;
        let data = save_game(&gs, &test_level_name(), 2, "tic test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.tic_num, 12345);
    }

    // --- Test 25: Roundtrip preserves player mobj handle validity ---
    #[test]
    fn roundtrip_player_mobj_handle() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "handle test");
        let loaded = load_game(&data).expect("load must succeed");
        // The player handle must point to a valid mobj.
        let player_mo = loaded.state.mobjslab.get(loaded.state.player.handle);
        assert!(player_mo.is_some(), "player handle must resolve after load");
        assert_eq!(player_mo.expect("Value must exist").kind, MobjKind::Player);
    }

    // --- Test 26: Roundtrip with multiple mobjs ---
    #[test]
    fn roundtrip_multiple_mobjs() {
        let mut gs = test_game_state();
        // Add several monsters.
        for i in 0..5 {
            let mut trooper = Mobj::new(
                MobjKind::Trooper,
                Fixed16_16::from_int(i * 100),
                Fixed16_16::from_int(i * 50),
                Bam::ZERO,
            );
            trooper.health = 20;
            gs.mobjslab.alloc(trooper);
        }
        gs.stats.total_kills = 5;
        let data = save_game(&gs, &test_level_name(), 2, "multi mobj");
        let loaded = load_game(&data).expect("load must succeed");
        // 1 player + 5 troopers.
        assert_eq!(loaded.state.mobjslab.len(), 6);
        assert_eq!(loaded.state.stats.total_kills, 5);
    }

    // --- Test 27: Header description is stored correctly ---

    // --- Havoc Test: Description is invalid UTF-8 panics if unwrapped ---
    #[test]
    fn havoc_test_invalid_utf8_description() {
        let gs = test_game_state();
        let valid_data = save_game(&gs, &test_level_name(), 3, "My Cool Save");
        let mut data = valid_data;

        let desc_start = 21; // offset of description
        data[desc_start] = 0x80; // Invalid UTF-8 byte

        // The save file may be truncated due to the invalid description if loaded
        if let Ok(loaded) = load_game(&data) {
            let desc = &loaded.header.description;
            let desc_str = core::str::from_utf8(desc)
                .unwrap_or("")
                .trim_end_matches('\0');
            assert_eq!(desc_str, "");
        }
    }

    #[test]
    fn save_header_description() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 3, "My Cool Save");
        let loaded = load_game(&data).expect("load must succeed");
        // Description should start with "My Cool Save" then be null-padded.
        let desc = &loaded.header.description;
        let desc_str = core::str::from_utf8(desc)
            .unwrap_or("")
            .trim_end_matches('\0');
        assert_eq!(desc_str, "My Cool Save");
        assert_eq!(loaded.header.skill, 3);
    }

    // --- Test 28: load_game with truncated data after header returns Truncated ---
    #[test]
    fn load_truncated_after_header() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "truncate test");
        // Truncate to just the header.
        let truncated = &data[..45];
        assert_eq!(
            load_game(truncated).expect_err("Must be an error"),
            SaveError::Truncated
        );
    }

    // --- Test 29: ReadCursor out of bounds returns Truncated ---
    #[test]
    fn read_cursor_out_of_bounds() {
        let data = [0u8; 3];
        let mut r = ReadCursor::new(&data);
        assert!(r.read_u8().is_ok());
        assert!(r.read_u8().is_ok());
        assert!(r.read_u8().is_ok());
        assert_eq!(r.read_u8(), Err(SaveError::Truncated));
    }

    // --- Test 30: ReadCursor read_i32 out of bounds ---
    #[test]
    fn read_cursor_i32_out_of_bounds() {
        let data = [0u8; 2];
        let mut r = ReadCursor::new(&data);
        assert_eq!(r.read_i32(), Err(SaveError::Truncated));
    }

    #[test]
    fn read_cursor_bytes_out_of_bounds() {
        let data = [0u8; 3];
        let mut r = ReadCursor::new(&data);
        assert_eq!(r.read_bytes::<4>(), Err(SaveError::Truncated));
    }

    #[test]
    fn read_cursor_bytes_exact_bounds() {
        let data = [1u8, 2u8, 3u8, 4u8];
        let mut r = ReadCursor::new(&data);
        assert_eq!(r.read_bytes::<4>(), Ok([1, 2, 3, 4]));
    }

    // --- Test 31: Roundtrip preserves player pending_weapon ---
    #[test]
    fn roundtrip_pending_weapon() {
        let mut gs = test_game_state();
        gs.player.pending_weapon = Some(WeaponType::Shotgun);
        let data = save_game(&gs, &test_level_name(), 2, "pending test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(
            loaded.state.player.pending_weapon,
            Some(WeaponType::Shotgun)
        );
    }

    // --- Test 32: Roundtrip preserves player pending_weapon None ---
    #[test]
    fn roundtrip_pending_weapon_none() {
        let gs = test_game_state();
        let data = save_game(&gs, &test_level_name(), 2, "no pending");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.pending_weapon, None);
    }

    #[test]
    fn roundtrip_attack_cooldown() {
        let mut gs = test_game_state();
        gs.player.attack_cooldown = 9;
        let data = save_game(&gs, &test_level_name(), 2, "cooldown test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.attack_cooldown, 9);
    }

    #[test]
    fn roundtrip_player_refire() {
        let mut gs = test_game_state();
        gs.player.refire = 7;
        let data = save_game(&gs, &test_level_name(), 2, "refire test");
        let loaded = load_game(&data).expect("load must succeed");
        assert_eq!(loaded.state.player.refire, 7);
    }

    #[test]
    fn roundtrip_psprites() {
        let mut gs = test_game_state();
        gs.player.psprites[0] = PspriteState {
            state: StateNum(crate::states::ids::S_SGUN3),
            tics: 5,
            sx: 12,
            sy: 34,
        };
        gs.player.psprites[1] = PspriteState {
            state: StateNum(crate::states::ids::S_SGUNFLASH1),
            tics: 2,
            sx: -3,
            sy: 99,
        };

        let data = save_game(&gs, &test_level_name(), 2, "psprite test");
        let loaded = load_game(&data).expect("load must succeed");

        assert_eq!(loaded.state.player.psprites, gs.player.psprites);
    }

    #[test]
    fn roundtrip_player_extra_light() {
        let mut gs = test_game_state();
        gs.player.extra_light = 2;

        let data = save_game(&gs, &test_level_name(), 2, "extra light test");
        let loaded = load_game(&data).expect("load must succeed");

        assert_eq!(
            loaded.state.player.extra_light, 2,
            "player extra_light must survive save/load so weapon flash lighting stays deterministic"
        );
    }

    // --- Test 33: Havoc malicious string size ---
    #[test]
    fn load_game_malicious_string_length() {
        let gs = test_game_state();
        let mut data = save_game(&gs, &test_level_name(), 2, "havoc");

        // Skip the fixed header (magic + version + 8-byte header level name) so
        // the scan targets the length-prefixed body level-name string rather
        // than the header. The header's "E1M1" is preceded by
        // the version field, not a length prefix, but skipping it keeps the scan
        // on the body string whatever SAVE_VERSION is.
        let header_skip = SAVE_MAGIC.len() + 4 + 8;
        for i in header_skip..(data.len() - 4) {
            // Find the string length
            if data[i] == 4 && data[i + 1] == 0 && data[i + 2] == 0 && data[i + 3] == 0 {
                // Confirm it's followed by E1M1
                if &data[i + 4..i + 8] == b"E1M1" {
                    // Set length to u32::MAX
                    data[i] = 0xFF;
                    data[i + 1] = 0xFF;
                    data[i + 2] = 0xFF;
                    data[i + 3] = 0xFF;
                    break;
                }
            }
        }

        let res = load_game(&data);
        assert_eq!(res.expect_err("Must be an error"), SaveError::Truncated);
    }
}
