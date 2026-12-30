//! What a save needs beyond the [`GameState`] section: the part of the level
//! that play changes (`P_ArchiveWorld`: sector heights, flats, light,
//! specials and tags; line flags, specials and tags; sidedef offsets and
//! textures), the sector light thinkers (`P_ArchiveSpecials`), each actor's
//! `spawnpoint`, the player's cheats and `didsecret`.
//!
//! [`save_game`](super::save_game) cannot reach the level, so this is an
//! optional section after the game state. A save without one still loads.

use doom_map::Level;
use doom_types::{Bam, Fixed16_16};

use super::{ReadCursor, SaveError, WriteCursor, thinker_order};
use crate::prelude::*;
use crate::state::{GameState, LightThinkerKind, SectorLightEffect};

/// Marks the start of the section.
const WORLD_MAGIC: [u8; 4] = *b"WRLD";
const SECTOR_BYTES: usize = 30;
const LINE_BYTES: usize = 6;
const SIDE_BYTES: usize = 28;
const LIGHT_BYTES: usize = 33;
const SPAWN_BYTES: usize = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
struct SectorState {
    floor_height: Fixed16_16,
    ceil_height: Fixed16_16,
    floor_flat: [u8; 8],
    ceil_flat: [u8; 8],
    light_level: i16,
    special: u16,
    tag: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LineState {
    flags: u16,
    special: u16,
    tag: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SideState {
    x_offset: i16,
    y_offset: i16,
    upper_texture: [u8; 8],
    lower_texture: [u8; 8],
    middle_texture: [u8; 8],
}

/// `mobj->spawnpoint`: where Nightmare respawns the actor.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SpawnPoint {
    x: Fixed16_16,
    y: Fixed16_16,
    angle: Bam,
    kind: u16,
}

/// The saved level and the thinker data that goes with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorldArchive {
    sectors: Vec<SectorState>,
    lines: Vec<LineState>,
    sides: Vec<SideState>,
    lights: Vec<SectorLightEffect>,
    /// One per actor, in saved order.
    spawns: Vec<SpawnPoint>,
    god_mode: bool,
    noclip: bool,
    did_secret: bool,
}

impl WorldArchive {
    /// Copy the saved parts out of `level` and the game running in it.
    #[must_use]
    pub fn capture(gs: &GameState, level: &Level) -> Self {
        Self {
            sectors: level
                .sectors
                .iter()
                .map(|s| SectorState {
                    floor_height: s.floor_height,
                    ceil_height: s.ceil_height,
                    floor_flat: s.floor_flat,
                    ceil_flat: s.ceil_flat,
                    light_level: s.light_level,
                    special: s.special,
                    tag: s.tag,
                })
                .collect(),
            lines: level
                .linedefs
                .iter()
                .map(|l| LineState {
                    flags: l.flags,
                    special: l.special,
                    tag: l.tag,
                })
                .collect(),
            sides: level
                .sidedefs
                .iter()
                .map(|s| SideState {
                    x_offset: s.x_offset,
                    y_offset: s.y_offset,
                    upper_texture: s.upper_texture,
                    lower_texture: s.lower_texture,
                    middle_texture: s.middle_texture,
                })
                .collect(),
            lights: gs.movers.sector_lights.clone(),
            spawns: thinker_order(&gs.mobjslab)
                .into_iter()
                .filter_map(|h| gs.mobjslab.get(h))
                .map(|mo| SpawnPoint {
                    x: mo.spawn_x,
                    y: mo.spawn_y,
                    angle: mo.spawn_angle,
                    kind: mo.spawn_type,
                })
                .collect(),
            god_mode: gs.player.god_mode,
            noclip: gs.player.noclip,
            did_secret: gs.player.did_secret,
        }
    }

    /// Put the saved parts back into the loaded `gs` and a fresh `level`.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::WorldMismatch`], leaving both alone, when the
    /// level or the actors are not the ones saved (the counts differ).
    pub fn restore(&self, gs: &mut GameState, level: &mut Level) -> Result<(), SaveError> {
        if (self.sectors.len(), self.lines.len(), self.sides.len())
            != (
                level.sectors.len(),
                level.linedefs.len(),
                level.sidedefs.len(),
            )
            || self.spawns.len() != gs.mobjslab.len()
            || self
                .lights
                .iter()
                .any(|l| l.sector_index >= level.sectors.len())
        {
            return Err(SaveError::WorldMismatch);
        }
        for (s, saved) in level.sectors.iter_mut().zip(&self.sectors) {
            s.floor_height = saved.floor_height;
            s.ceil_height = saved.ceil_height;
            s.floor_flat = saved.floor_flat;
            s.ceil_flat = saved.ceil_flat;
            s.light_level = saved.light_level;
            s.special = saved.special;
            s.tag = saved.tag;
        }
        for (l, saved) in level.linedefs.iter_mut().zip(&self.lines) {
            l.flags = saved.flags;
            l.special = saved.special;
            l.tag = saved.tag;
        }
        for (s, saved) in level.sidedefs.iter_mut().zip(&self.sides) {
            s.x_offset = saved.x_offset;
            s.y_offset = saved.y_offset;
            s.upper_texture = saved.upper_texture;
            s.lower_texture = saved.lower_texture;
            s.middle_texture = saved.middle_texture;
        }
        gs.movers.sector_lights.clone_from(&self.lights);
        for (handle, spawn) in thinker_order(&gs.mobjslab).into_iter().zip(&self.spawns) {
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.spawn_x = spawn.x;
                mo.spawn_y = spawn.y;
                mo.spawn_angle = spawn.angle;
                mo.spawn_type = spawn.kind;
            }
        }
        gs.player.god_mode = self.god_mode;
        gs.player.noclip = self.noclip;
        gs.player.did_secret = self.did_secret;
        Ok(())
    }

    /// The section's bytes, to append to a save.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = WriteCursor::new(
            32 + self.sectors.len() * SECTOR_BYTES
                + self.lines.len() * LINE_BYTES
                + self.sides.len() * SIDE_BYTES
                + self.lights.len() * LIGHT_BYTES
                + self.spawns.len() * SPAWN_BYTES,
        );
        w.write_bytes(&WORLD_MAGIC);
        w.write_u32(self.sectors.len() as u32);
        for s in &self.sectors {
            w.write_i32(s.floor_height.raw());
            w.write_i32(s.ceil_height.raw());
            w.write_bytes(&s.floor_flat);
            w.write_bytes(&s.ceil_flat);
            w.write_i16(s.light_level);
            w.write_u16(s.special);
            w.write_u16(s.tag);
        }
        w.write_u32(self.lines.len() as u32);
        for l in &self.lines {
            w.write_u16(l.flags);
            w.write_u16(l.special);
            w.write_u16(l.tag);
        }
        w.write_u32(self.sides.len() as u32);
        for s in &self.sides {
            w.write_i16(s.x_offset);
            w.write_i16(s.y_offset);
            w.write_bytes(&s.upper_texture);
            w.write_bytes(&s.lower_texture);
            w.write_bytes(&s.middle_texture);
        }
        w.write_u32(self.lights.len() as u32);
        for l in &self.lights {
            w.write_u32(l.sector_index as u32);
            w.write_u8(match l.kind {
                LightThinkerKind::LightFlash => 0,
                LightThinkerKind::Strobe => 1,
                LightThinkerKind::FireFlicker => 2,
                LightThinkerKind::Glow => 3,
            });
            w.write_i32(l.count);
            w.write_i16(l.max_light);
            w.write_i16(l.min_light);
            w.write_i32(l.max_time);
            w.write_i32(l.min_time);
            w.write_i32(l.dark_time);
            w.write_i32(l.bright_time);
            w.write_i32(l.glow_dir);
        }
        w.write_u32(self.spawns.len() as u32);
        for s in &self.spawns {
            w.write_i32(s.x.raw());
            w.write_i32(s.y.raw());
            w.write_u32(s.angle.0);
            w.write_u16(s.kind);
        }
        w.write_u8(u8::from(self.god_mode) | u8::from(self.did_secret) << 1);
        w.write_bool(self.noclip);
        w.into_bytes()
    }

    /// Read the section at the cursor, `None` if the save ends or holds
    /// something else there.
    pub(super) fn read(r: &mut ReadCursor<'_>) -> Result<Option<Self>, SaveError> {
        if !r.data[r.pos..].starts_with(&WORLD_MAGIC) {
            return Ok(None);
        }
        r.pos += WORLD_MAGIC.len();
        let sectors = read_list(r, SECTOR_BYTES, |r| {
            Ok(SectorState {
                floor_height: Fixed16_16(r.read_i32()?),
                ceil_height: Fixed16_16(r.read_i32()?),
                floor_flat: r.read_bytes()?,
                ceil_flat: r.read_bytes()?,
                light_level: r.read_i16()?,
                special: r.read_u16()?,
                tag: r.read_u16()?,
            })
        })?;
        let lines = read_list(r, LINE_BYTES, |r| {
            Ok(LineState {
                flags: r.read_u16()?,
                special: r.read_u16()?,
                tag: r.read_u16()?,
            })
        })?;
        let sides = read_list(r, SIDE_BYTES, |r| {
            Ok(SideState {
                x_offset: r.read_i16()?,
                y_offset: r.read_i16()?,
                upper_texture: r.read_bytes()?,
                lower_texture: r.read_bytes()?,
                middle_texture: r.read_bytes()?,
            })
        })?;
        let lights = read_list(r, LIGHT_BYTES, |r| {
            Ok(SectorLightEffect {
                sector_index: r.read_u32()? as usize,
                kind: match r.read_u8()? {
                    0 => LightThinkerKind::LightFlash,
                    1 => LightThinkerKind::Strobe,
                    2 => LightThinkerKind::FireFlicker,
                    3 => LightThinkerKind::Glow,
                    _ => return Err(SaveError::Truncated),
                },
                count: r.read_i32()?,
                max_light: r.read_i16()?,
                min_light: r.read_i16()?,
                max_time: r.read_i32()?,
                min_time: r.read_i32()?,
                dark_time: r.read_i32()?,
                bright_time: r.read_i32()?,
                glow_dir: r.read_i32()?,
            })
        })?;
        let spawns = read_list(r, SPAWN_BYTES, |r| {
            Ok(SpawnPoint {
                x: Fixed16_16(r.read_i32()?),
                y: Fixed16_16(r.read_i32()?),
                angle: Bam(r.read_u32()?),
                kind: r.read_u16()?,
            })
        })?;
        // Older saves hold 0 or 1 here, so they read as "no secret level yet".
        let player_flags = r.read_u8()?;
        Ok(Some(Self {
            sectors,
            lines,
            sides,
            lights,
            spawns,
            god_mode: player_flags & 1 != 0,
            noclip: r.read_bool()?,
            did_secret: player_flags & 2 != 0,
        }))
    }
}

/// Read a counted list, refusing a count the remaining bytes cannot hold.
fn read_list<T>(
    r: &mut ReadCursor<'_>,
    item_bytes: usize,
    mut item: impl FnMut(&mut ReadCursor<'_>) -> Result<T, SaveError>,
) -> Result<Vec<T>, SaveError> {
    let count = r.read_u32()? as usize;
    if count > r.data.len().saturating_sub(r.pos) / item_bytes {
        return Err(SaveError::Truncated);
    }
    (0..count).map(|_| item(r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::savegame::{attach_level, load_game, save_game};
    use crate::{Mobj, PlayerState};
    use doom_map::{Blockmap, Linedef, Reject, Sector, Sidedef};
    use doom_types::Bam;
    use doom_types::mobj_kind::MobjKind;

    fn level() -> Level {
        let mut blockmap = vec![0u8; 14];
        blockmap[4..6].copy_from_slice(&1u16.to_le_bytes());
        blockmap[6..8].copy_from_slice(&1u16.to_le_bytes());
        blockmap[8..10].copy_from_slice(&5u16.to_le_bytes());
        blockmap[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        Level {
            name: "E1M1".into(),
            things: vec![],
            linedefs: vec![Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 1,
                special: 11,
                tag: 7,
                right_sidedef: 0,
                left_sidedef: 0xFFFF,
            }],
            sidedefs: vec![Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"-\0\0\0\0\0\0\0",
                lower_texture: *b"-\0\0\0\0\0\0\0",
                middle_texture: *b"SW1BRN1\0",
                sector: 0,
            }],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![Sector {
                floor_height: Fixed16_16::ZERO,
                ceil_height: Fixed16_16::from_int(128),
                floor_flat: *b"FLOOR4_8",
                ceil_flat: *b"CEIL3_5\0",
                light_level: 160,
                special: 9,
                tag: 7,
            }],
            reject: Reject::parse_lump(&[0u8; 1], 1).expect("reject"),
            blockmap: Blockmap::parse_lump(&blockmap).expect("blockmap"),
        }
    }

    /// `level()` after a switch, a lowered ceiling and a found secret.
    fn played_level() -> Level {
        let mut l = level();
        l.linedefs[0].special = 0;
        l.linedefs[0].flags = 0x101;
        l.sidedefs[0].middle_texture = *b"SW2BRN1\0";
        l.sidedefs[0].x_offset = -3;
        l.sectors[0].ceil_height = Fixed16_16(0x0012_8000);
        l.sectors[0].floor_flat = *b"NUKAGE1\0";
        l.sectors[0].light_level = 35;
        l.sectors[0].special = 0;
        l
    }

    fn game() -> GameState {
        let mut gs = GameState::new("E1M1");
        let mut mo = Mobj::new(MobjKind::Player, Fixed16_16::ZERO, Fixed16_16::ZERO, Bam(0));
        mo.spawn_x = Fixed16_16::from_int(-96);
        mo.spawn_type = 1;
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs.player.god_mode = true;
        for kind in [
            LightThinkerKind::LightFlash,
            LightThinkerKind::Strobe,
            LightThinkerKind::FireFlicker,
            LightThinkerKind::Glow,
        ] {
            gs.movers.sector_lights.push(SectorLightEffect {
                sector_index: 0,
                kind,
                count: 5,
                max_light: 160,
                min_light: 35,
                max_time: 64,
                min_time: 7,
                dark_time: 15,
                bright_time: 5,
                glow_dir: -1,
            });
        }
        gs
    }

    fn save_blob() -> Vec<u8> {
        save_game(&game(), b"E1M1\0\0\0\0", 2, "t")
    }

    #[test]
    fn a_save_puts_the_played_level_back() {
        let played = WorldArchive::capture(&game(), &played_level());
        let mut blob = save_blob();
        blob.extend(played.to_bytes());
        let saved = load_game(&blob).expect("load");
        let world = saved.world.expect("world");
        assert_eq!(world, played);

        let mut gs = saved.state;
        let mut fresh = level();
        world.restore(&mut gs, &mut fresh).expect("same level");
        assert_eq!(WorldArchive::capture(&gs, &fresh), played);
        assert_eq!(fresh.sidedefs[0].middle_texture, *b"SW2BRN1\0");
        assert_eq!(fresh.sectors[0].ceil_height, Fixed16_16(0x0012_8000));
        assert_eq!(gs.movers.sector_lights.len(), 4);
        assert!(gs.player.god_mode);
    }

    #[test]
    fn attach_level_finds_the_player_past_freed_slots_and_links_actors() {
        let mut gs = GameState::new("E1M1");
        let at = |x: i32| {
            Mobj::new(
                MobjKind::Player,
                Fixed16_16::from_int(x),
                Fixed16_16::from_int(8),
                Bam(0),
            )
        };
        let gone = gs.mobjslab.alloc(at(1));
        let monster = gs.mobjslab.alloc(at(2));
        let player = gs.mobjslab.alloc(at(3));
        gs.mobjslab.free(gone);
        // Reuses the freed slot but is the youngest thinker.
        let missile = gs.mobjslab.alloc(at(4));
        gs.mobjslab.get_mut(monster).expect("monster").target = missile;
        gs.player = PlayerState::pistol_start(player);
        gs.skill = crate::Skill::Hard;
        gs.thinker_setup_boundary = missile.generation;
        // A door that started last runs last after the load too.
        gs.movers.active_doors.push(crate::state::DoorMover {
            thinker: gs.mobjslab.take_generation(),
            sector_index: 0,
            kind: crate::state::DoorKind::Normal,
            top_height: Fixed16_16::from_int(68),
            speed: Fixed16_16::from_int(2),
            direction: crate::state::DoorDirection::Up,
            top_wait: 150,
            top_countdown: 0,
        });

        let blob = save_game(&gs, b"E1M1\0\0\0\0", 3, "t");
        let save = load_game(&blob).expect("load");
        let loaded = attach_level(&save, &mut level()).expect("attach");

        let order: Vec<_> = thinker_order(&loaded.mobjslab)
            .into_iter()
            .filter_map(|h| loaded.mobjslab.get(h))
            .map(|mo| mo.x.raw() >> 16)
            .collect();
        assert_eq!(order, [2, 3, 4], "thinker order survives");
        let me = loaded.mobjslab.get(loaded.player.handle).expect("player");
        assert_eq!(me.x, Fixed16_16::from_int(3));
        assert_ne!(me.bnext, me.bprev, "linked into the blockmap");
        assert!(
            loaded
                .mobjslab
                .iter_handles()
                .filter_map(|h| loaded.mobjslab.get(h))
                .all(|mo| mo.target == crate::mobj::MobjHandle::NULL)
        );
        assert_eq!(loaded.sound.sound_targets.len(), 1);
        assert_eq!(
            loaded.movers.active_doors[0].thinker,
            missile.generation + 1
        );
        assert_eq!(loaded.thinker_setup_boundary, missile.generation);
        assert_eq!(
            loaded.mobjslab.next_generation(),
            gs.mobjslab.next_generation()
        );
        assert_eq!(loaded.skill, crate::Skill::Hard);
    }

    #[test]
    fn a_save_without_the_section_loads() {
        assert_eq!(load_game(&save_blob()).expect("load").world, None);
    }

    #[test]
    fn another_level_is_refused_untouched() {
        let mut gs = game();
        let world = WorldArchive::capture(&gs, &played_level());
        let mut other = level();
        let extra = other.sectors[0].clone();
        other.sectors.push(extra);
        assert_eq!(
            world.restore(&mut gs, &mut other),
            Err(SaveError::WorldMismatch)
        );
        assert_eq!(other.linedefs[0].special, 11);
    }

    #[test]
    fn a_cut_or_corrupt_section_is_an_error_not_a_panic() {
        let blob = save_blob();
        let section = WorldArchive::capture(&game(), &level()).to_bytes();
        for len in WORLD_MAGIC.len()..section.len() {
            let mut cut = blob.clone();
            cut.extend(&section[..len]);
            assert!(load_game(&cut).is_err(), "cut at {len}");
        }
        let mut huge = blob;
        huge.extend(WORLD_MAGIC);
        huge.extend([0xFF; 4]);
        assert!(load_game(&huge).is_err());
    }
}
