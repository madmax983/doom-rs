//! Runtime info tables: the live `states[]`, `mobjinfo[]`, `weaponinfo[]`,
//! `maxammo[]`, `clipammo[]`, the `DeHackEd` misc values and the text
//! replacements.
//!
//! Vanilla Doom keeps these tables in writable globals, and
//! `DeHackEd` patches them in place at startup before any level loads. doom-rs
//! does the same with a write-once table: the app builds an [`InfoTables`]
//! (vanilla defaults, optionally patched by [`crate::dehacked`]), installs it
//! with [`install`] before the first tic, and from then on every reader goes
//! through [`states`], [`mobjinfo`], [`weaponinfo`], [`max_ammo`],
//! [`clip_ammo`], [`misc`] and [`deh_string`]. Without an install they return
//! the vanilla tables unchanged.

use crate::prelude::*;
use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
// `OnceBox` rather than `std::sync::OnceLock` so this builds without std: a
// lock-free set-once cell (a racing second `set` fails, as `install` wants).
use once_cell::race::OnceBox;

use crate::cheats::{CHEAT_COUNT, CheatId};
use crate::mobj::{MobjStateEntry, StateNum};
use crate::mobjinfo::{MOBJINFO, MobjInfo};
use crate::states::{STATES, ids};

/// Number of vanilla weapons (`NUMWEAPONS`).
pub const NUM_WEAPONS: usize = 9;
/// Number of vanilla ammo types (`NUMAMMO`).
pub const NUM_AMMO: usize = 4;
/// Vanilla `am_noammo`: the weapon uses no ammo (fist, chainsaw).
pub const AM_NOAMMO: i32 = 5;

/// One weapon's vanilla `weaponinfo_t` entry (`d_items.c`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponInfo {
    /// Ammo type (`am_clip` 0, `am_shell` 1, `am_cell` 2, `am_misl` 3), or
    /// [`AM_NOAMMO`]. `DeHackEd` can set other values; vanilla then reads past
    /// `ammo[]` into `maxammo[]`, which the fire code emulates.
    pub ammo: i32,
    /// Raise state (`DeHackEd` "Deselect frame").
    pub upstate: StateNum,
    /// Lower state (`DeHackEd` "Select frame").
    pub downstate: StateNum,
    /// Ready state (`DeHackEd` "Bobbing frame").
    pub readystate: StateNum,
    /// Attack state (`DeHackEd` "Shooting frame").
    pub atkstate: StateNum,
    /// Muzzle flash state (`DeHackEd` "Firing frame").
    pub flashstate: StateNum,
}

const fn wi(ammo: i32, up: u16, down: u16, ready: u16, atk: u16, flash: u16) -> WeaponInfo {
    WeaponInfo {
        ammo,
        upstate: StateNum(up),
        downstate: StateNum(down),
        readystate: StateNum(ready),
        atkstate: StateNum(atk),
        flashstate: StateNum(flash),
    }
}

/// Vanilla `weaponinfo[]`, indexed by `WeaponType as usize`.
pub const WEAPONINFO: [WeaponInfo; NUM_WEAPONS] = [
    wi(
        AM_NOAMMO,
        ids::S_PUNCHUP,
        ids::S_PUNCHDOWN,
        ids::S_PUNCH,
        ids::S_PUNCH1,
        ids::S_NULL,
    ),
    wi(
        0,
        ids::S_PISTOLUP,
        ids::S_PISTOLDOWN,
        ids::S_PISTOL,
        ids::S_PISTOL1,
        ids::S_PISTOLFLASH,
    ),
    wi(
        1,
        ids::S_SGUNUP,
        ids::S_SGUNDOWN,
        ids::S_SGUN,
        ids::S_SGUN1,
        ids::S_SGUNFLASH1,
    ),
    wi(
        0,
        ids::S_CHAINUP,
        ids::S_CHAINDOWN,
        ids::S_CHAIN,
        ids::S_CHAIN1,
        ids::S_CHAINFLASH1,
    ),
    wi(
        3,
        ids::S_MISSILEUP,
        ids::S_MISSILEDOWN,
        ids::S_MISSILE,
        ids::S_MISSILE1,
        ids::S_MISSILEFLASH1,
    ),
    wi(
        2,
        ids::S_PLASMAUP,
        ids::S_PLASMADOWN,
        ids::S_PLASMA,
        ids::S_PLASMA1,
        ids::S_PLASMAFLASH1,
    ),
    wi(
        2,
        ids::S_BFGUP,
        ids::S_BFGDOWN,
        ids::S_BFG,
        ids::S_BFG1,
        ids::S_BFGFLASH1,
    ),
    wi(
        AM_NOAMMO,
        ids::S_SAWUP,
        ids::S_SAWDOWN,
        ids::S_SAW,
        ids::S_SAW1,
        ids::S_NULL,
    ),
    wi(
        1,
        ids::S_DSGUNUP,
        ids::S_DSGUNDOWN,
        ids::S_DSGUN,
        ids::S_DSGUN1,
        ids::S_DSGUNFLASH1,
    ),
];

/// Vanilla `maxammo[]` (`p_inter.c`): bullets, shells, cells, rockets.
pub const MAXAMMO: [i32; NUM_AMMO] = [200, 50, 300, 50];
/// Vanilla `clipammo[]` (`p_inter.c`): ammo in one clip of each type.
pub const CLIPAMMO: [i32; NUM_AMMO] = [10, 4, 20, 1];

/// The values a `DeHackEd` `Misc` section changes (`deh_misc.c`), with the
/// vanilla defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MiscInfo {
    /// Health at a pistol start (`deh_initial_health`, 100).
    pub initial_health: i32,
    /// Bullets at a pistol start (`deh_initial_bullets`, 50).
    pub initial_bullets: i32,
    /// Health bonus cap (`deh_max_health`, 200).
    pub max_health: i32,
    /// Armor bonus cap (`deh_max_armor`, 200).
    pub max_armor: i32,
    /// Green armor class (`deh_green_armor_class`, 1): points = class * 100.
    pub green_armor_class: i32,
    /// Blue armor class (`deh_blue_armor_class`, 2).
    pub blue_armor_class: i32,
    /// Soulsphere health cap (`deh_max_soulsphere`, 200).
    pub max_soulsphere: i32,
    /// Health a soulsphere adds (`deh_soulsphere_health`, 100).
    pub soulsphere_health: i32,
    /// Health a megasphere sets (`deh_megasphere_health`, 200).
    pub megasphere_health: i32,
    /// Health IDDQD sets (`deh_god_mode_health`, 100).
    pub god_mode_health: i32,
    /// Armor IDFA gives (`deh_idfa_armor`, 200).
    pub idfa_armor: i32,
    /// Armor class IDFA gives (`deh_idfa_armor_class`, 2).
    pub idfa_armor_class: i32,
    /// Armor IDKFA gives (`deh_idkfa_armor`, 200).
    pub idkfa_armor: i32,
    /// Armor class IDKFA gives (`deh_idkfa_armor_class`, 2).
    pub idkfa_armor_class: i32,
    /// Cells per BFG shot (`deh_bfg_cells_per_shot`, 40).
    pub bfg_cells_per_shot: i32,
    /// Monsters of one species hurt each other (`deh_species_infighting`,
    /// off): `Monsters Infight = 202` turns it on, `221` off.
    pub species_infighting: bool,
}

/// The vanilla `Misc` values.
pub const MISC: MiscInfo = MiscInfo {
    initial_health: 100,
    initial_bullets: 50,
    max_health: 200,
    max_armor: 200,
    green_armor_class: 1,
    blue_armor_class: 2,
    max_soulsphere: 200,
    soulsphere_health: 100,
    megasphere_health: 200,
    god_mode_health: 100,
    idfa_armor: 200,
    idfa_armor_class: 2,
    idkfa_armor: 200,
    idkfa_armor_class: 2,
    bfg_cells_per_shot: 40,
    species_infighting: false,
};

/// A full copy of the info tables that a `DeHackEd` patch can edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InfoTables {
    /// `states[]`, index for index with vanilla (967 entries).
    pub states: Vec<MobjStateEntry>,
    /// `mobjinfo[]`, index for index with vanilla (137 entries).
    pub mobjinfo: Vec<MobjInfo>,
    /// `weaponinfo[]`, indexed by `WeaponType as usize`.
    pub weapons: [WeaponInfo; NUM_WEAPONS],
    /// `maxammo[]`.
    pub max_ammo: [i32; NUM_AMMO],
    /// `clipammo[]`.
    pub clip_ammo: [i32; NUM_AMMO],
    /// The `Misc` values.
    pub misc: MiscInfo,
    /// Text replacements from `Text` and `[STRINGS]`, keyed by the original
    /// string. Chocolate Doom's `DEH_String` table.
    pub strings: BTreeMap<String, String>,
    /// Cheat sequences, indexed by [`CheatId::index`].
    pub cheats: [Vec<u8>; CHEAT_COUNT],
}

impl InfoTables {
    /// The unpatched vanilla tables.
    #[must_use]
    pub fn vanilla() -> Self {
        Self {
            states: STATES.to_vec(),
            mobjinfo: MOBJINFO.to_vec(),
            weapons: WEAPONINFO,
            max_ammo: MAXAMMO,
            clip_ammo: CLIPAMMO,
            misc: MISC,
            strings: BTreeMap::new(),
            cheats: CheatId::ALL.map(|id| id.vanilla_sequence().as_bytes().to_vec()),
        }
    }

    /// Check that the tables can be installed: both have their vanilla length,
    /// and every state, sprite and action reference stays in range, so readers
    /// can index without bounds surprises.
    ///
    /// # Errors
    ///
    /// Returns the first [`TablesError`] found.
    pub fn validate(&self) -> Result<(), TablesError> {
        if self.states.len() != STATES.len() {
            return Err(TablesError::Length {
                table: "states",
                expected: STATES.len(),
                found: self.states.len(),
            });
        }
        if self.mobjinfo.len() != MOBJINFO.len() {
            return Err(TablesError::Length {
                table: "mobjinfo",
                expected: MOBJINFO.len(),
                found: self.mobjinfo.len(),
            });
        }
        let in_range = |n: u16| usize::from(n) < self.states.len();
        for (i, st) in self.states.iter().enumerate() {
            if !in_range(st.next_state.0) {
                return Err(TablesError::StateRef {
                    what: "state next",
                    index: i,
                    value: usize::from(st.next_state.0),
                });
            }
            let sprite_ok = st.sprite == crate::states::sprite_names::SPR_NONE
                || usize::from(st.sprite) < crate::states::sprite_names::SPRITE_NAMES.len();
            if !sprite_ok {
                return Err(TablesError::StateRef {
                    what: "state sprite",
                    index: i,
                    value: usize::from(st.sprite),
                });
            }
            if crate::actions::Action::from_repr(st.action).is_none() {
                return Err(TablesError::StateRef {
                    what: "state action",
                    index: i,
                    value: usize::from(st.action),
                });
            }
        }
        for (i, mi) in self.mobjinfo.iter().enumerate() {
            for st in [
                mi.spawn_state,
                mi.see_state,
                mi.pain_state,
                mi.melee_state,
                mi.missile_state,
                mi.death_state,
                mi.xdeath_state,
                mi.raise_state,
            ] {
                if !in_range(st.0) {
                    return Err(TablesError::StateRef {
                        what: "mobjinfo state",
                        index: i,
                        value: usize::from(st.0),
                    });
                }
            }
        }
        for (i, w) in self.weapons.iter().enumerate() {
            for st in [
                w.upstate,
                w.downstate,
                w.readystate,
                w.atkstate,
                w.flashstate,
            ] {
                if !in_range(st.0) {
                    return Err(TablesError::StateRef {
                        what: "weapon state",
                        index: i,
                        value: usize::from(st.0),
                    });
                }
            }
            // Vanilla indexes `ammo[]` (0..4) or, past it, `maxammo[]` (4..8);
            // `am_noammo` (5) is checked before either.
            if !(0..8).contains(&w.ammo) {
                return Err(TablesError::StateRef {
                    what: "weapon ammo type",
                    index: i,
                    value: usize::try_from(w.ammo).unwrap_or(usize::MAX),
                });
            }
        }
        Ok(())
    }
}

/// Why a set of tables could not be installed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TablesError {
    /// [`install`] was already called (tables are write-once, like vanilla's
    /// patch-at-startup).
    #[error("info tables are already installed")]
    AlreadyInstalled,
    /// A table does not have its vanilla length.
    #[error("{table} has {found} entries, expected {expected}")]
    Length {
        /// Which table.
        table: &'static str,
        /// The vanilla length.
        expected: usize,
        /// The length found.
        found: usize,
    },
    /// A reference inside a table points out of range.
    #[error("{what} out of range at entry {index}: {value}")]
    StateRef {
        /// Which kind of reference.
        what: &'static str,
        /// The entry that holds it.
        index: usize,
        /// The bad value.
        value: usize,
    },
}

static INSTALLED: OnceBox<InfoTables> = OnceBox::new();

/// Install the live info tables. Call once at startup, before the first tic.
///
/// # Errors
///
/// [`TablesError::AlreadyInstalled`] on a second call, or the error from
/// [`InfoTables::validate`].
pub fn install(tables: InfoTables) -> Result<(), TablesError> {
    tables.validate()?;
    INSTALLED
        .set(Box::new(tables))
        .map_err(|_| TablesError::AlreadyInstalled)
}

/// The live `states[]`: the installed tables, or vanilla [`STATES`].
#[must_use]
#[inline]
pub fn states() -> &'static [MobjStateEntry] {
    INSTALLED.get().map_or(STATES, |t| t.states.as_slice())
}

/// The live `weaponinfo[]`: the installed tables, or vanilla [`WEAPONINFO`].
#[must_use]
#[inline]
pub fn weaponinfo() -> &'static [WeaponInfo; NUM_WEAPONS] {
    INSTALLED.get().map_or(&WEAPONINFO, |t| &t.weapons)
}

/// The live `maxammo[]`: the installed tables, or vanilla [`MAXAMMO`].
#[must_use]
#[inline]
pub fn max_ammo() -> &'static [i32; NUM_AMMO] {
    INSTALLED.get().map_or(&MAXAMMO, |t| &t.max_ammo)
}

/// The live `clipammo[]`: the installed tables, or vanilla [`CLIPAMMO`].
#[must_use]
#[inline]
pub fn clip_ammo() -> &'static [i32; NUM_AMMO] {
    INSTALLED.get().map_or(&CLIPAMMO, |t| &t.clip_ammo)
}

/// The live `Misc` values: the installed tables, or vanilla [`MISC`].
#[must_use]
#[inline]
pub fn misc() -> &'static MiscInfo {
    INSTALLED.get().map_or(&MISC, |t| &t.misc)
}

/// Chocolate Doom's `DEH_String`: the replacement a `DeHackEd` patch gave
/// for `original`, or `original` itself.
#[must_use]
pub fn deh_string(original: &str) -> &str {
    INSTALLED
        .get()
        .and_then(|t| t.strings.get(original))
        .map_or(original, String::as_str)
}

/// The live sequence of cheat `id`: the installed tables, or vanilla.
#[must_use]
pub fn cheat_sequence(id: CheatId) -> &'static [u8] {
    INSTALLED.get().map_or_else(
        || id.vanilla_sequence().as_bytes(),
        |t| t.cheats[id.index()].as_slice(),
    )
}

/// The live lump name for a sound (`prefix` `"DS"`) or music (`prefix`
/// `"D_"`) lump, after any `DeHackEd` `Text` rename.
///
/// Vanilla keeps the bare lowercase name (`"pistol"`, `"e1m1"`) and builds
/// the lump name as `"ds%s"` or `"d_%s"` from `DEH_String(name)`, so a patch
/// renames the part after the prefix. A `lump` without `prefix` comes back
/// unchanged.
#[must_use]
pub fn deh_lump_name<'a>(prefix: &str, lump: &'a str) -> Cow<'a, str> {
    let Some(strings) = INSTALLED.get().map(|t| &t.strings) else {
        return Cow::Borrowed(lump);
    };
    let split = (lump.get(..prefix.len()), lump.get(prefix.len()..));
    let (Some(head), Some(bare)) = split else {
        return Cow::Borrowed(lump);
    };
    if strings.is_empty() || !head.eq_ignore_ascii_case(prefix) {
        return Cow::Borrowed(lump);
    }
    strings
        .get(bare.to_ascii_lowercase().as_str())
        .map_or(Cow::Borrowed(lump), |live| {
            Cow::Owned(format!("{prefix}{}", live.to_ascii_uppercase()))
        })
}

/// The live name of sprite number `sprite`, such as `"TROO"`, after any
/// `DeHackEd` `Text` rename (vanilla `R_InitSprites` runs each `sprnames[]`
/// entry through `DEH_String`). `None` for `SPR_NONE` or an index past
/// `sprnames[]`. Vanilla matches sprite lumps on four characters only, so a
/// longer replacement is cut to its first four.
#[must_use]
pub fn sprite_name(sprite: u16) -> Option<&'static str> {
    crate::states::sprite_names::SPRITE_NAMES
        .get(usize::from(sprite))
        .map(|name| {
            let live = deh_string(name);
            live.get(..4).unwrap_or(live)
        })
}

/// The live `mobjinfo[]`: the installed tables, or vanilla [`MOBJINFO`].
#[must_use]
#[inline]
pub fn mobjinfo() -> &'static [MobjInfo] {
    INSTALLED
        .get()
        .map_or(MOBJINFO.as_slice(), |t| t.mobjinfo.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::StateNum;

    #[test]
    fn vanilla_tables_validate_and_match_the_statics() {
        let t = InfoTables::vanilla();
        assert_eq!(t.validate(), Ok(()));
        assert_eq!(t.states.len(), STATES.len());
        assert_eq!(t.mobjinfo, MOBJINFO.to_vec());
    }

    #[test]
    fn accessors_default_to_vanilla() {
        // Unit tests never install, so the accessors serve the statics.
        assert_eq!(states().len(), STATES.len());
        assert_eq!(mobjinfo(), &MOBJINFO[..]);
        assert_eq!(weaponinfo(), &WEAPONINFO);
        assert_eq!(max_ammo(), &MAXAMMO);
        assert_eq!(clip_ammo(), &CLIPAMMO);
        assert_eq!(misc(), &MISC);
    }

    #[test]
    fn validate_rejects_bad_lengths_and_references() {
        let mut t = InfoTables::vanilla();
        t.states.pop();
        assert!(matches!(
            t.validate(),
            Err(TablesError::Length {
                table: "states",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.mobjinfo.push(MOBJINFO[0]);
        assert!(matches!(
            t.validate(),
            Err(TablesError::Length {
                table: "mobjinfo",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.states[5].next_state = StateNum(5000);
        assert_eq!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state next",
                index: 5,
                value: 5000
            })
        );

        let mut t = InfoTables::vanilla();
        t.states[5].sprite = 500;
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state sprite",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.states[5].action = 255;
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "state action",
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.weapons[2].flashstate = StateNum(4000);
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "weapon state",
                index: 2,
                ..
            })
        ));

        let mut t = InfoTables::vanilla();
        t.weapons[1].ammo = 8;
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "weapon ammo type",
                ..
            })
        ));
        // 4..8 overflow into maxammo[] as in vanilla, so they are allowed.
        t.weapons[1].ammo = 7;
        assert_eq!(t.validate(), Ok(()));

        let mut t = InfoTables::vanilla();
        t.mobjinfo[3].death_state = StateNum(4000);
        assert!(matches!(
            t.validate(),
            Err(TablesError::StateRef {
                what: "mobjinfo state",
                index: 3,
                ..
            })
        ));
    }
}
