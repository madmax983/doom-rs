//! The automap's level-name title (`HU_Start`'s `w_title`).
//!
//! Vanilla builds the title from `mapnames[]` (Doom 1),
//! `mapnames_commercial[]` (Doom II, Plutonia, TNT) and runs it through
//! `DEH_String`, so a `DeHackEd` patch can rename a level. `HU_Drawer`
//! shows it at the bottom left while the automap is up.

use crate::finale::FinaleMission;
use crate::phase::MapId;
use crate::strings;
use crate::tables::deh_string;

const MAPNAMES: [&str; 36] = [
    strings::HUSTR_E1M1,
    strings::HUSTR_E1M2,
    strings::HUSTR_E1M3,
    strings::HUSTR_E1M4,
    strings::HUSTR_E1M5,
    strings::HUSTR_E1M6,
    strings::HUSTR_E1M7,
    strings::HUSTR_E1M8,
    strings::HUSTR_E1M9,
    strings::HUSTR_E2M1,
    strings::HUSTR_E2M2,
    strings::HUSTR_E2M3,
    strings::HUSTR_E2M4,
    strings::HUSTR_E2M5,
    strings::HUSTR_E2M6,
    strings::HUSTR_E2M7,
    strings::HUSTR_E2M8,
    strings::HUSTR_E2M9,
    strings::HUSTR_E3M1,
    strings::HUSTR_E3M2,
    strings::HUSTR_E3M3,
    strings::HUSTR_E3M4,
    strings::HUSTR_E3M5,
    strings::HUSTR_E3M6,
    strings::HUSTR_E3M7,
    strings::HUSTR_E3M8,
    strings::HUSTR_E3M9,
    strings::HUSTR_E4M1,
    strings::HUSTR_E4M2,
    strings::HUSTR_E4M3,
    strings::HUSTR_E4M4,
    strings::HUSTR_E4M5,
    strings::HUSTR_E4M6,
    strings::HUSTR_E4M7,
    strings::HUSTR_E4M8,
    strings::HUSTR_E4M9,
];
const MAPNAMES_DOOM2: [&str; 32] = [
    strings::HUSTR_1,
    strings::HUSTR_2,
    strings::HUSTR_3,
    strings::HUSTR_4,
    strings::HUSTR_5,
    strings::HUSTR_6,
    strings::HUSTR_7,
    strings::HUSTR_8,
    strings::HUSTR_9,
    strings::HUSTR_10,
    strings::HUSTR_11,
    strings::HUSTR_12,
    strings::HUSTR_13,
    strings::HUSTR_14,
    strings::HUSTR_15,
    strings::HUSTR_16,
    strings::HUSTR_17,
    strings::HUSTR_18,
    strings::HUSTR_19,
    strings::HUSTR_20,
    strings::HUSTR_21,
    strings::HUSTR_22,
    strings::HUSTR_23,
    strings::HUSTR_24,
    strings::HUSTR_25,
    strings::HUSTR_26,
    strings::HUSTR_27,
    strings::HUSTR_28,
    strings::HUSTR_29,
    strings::HUSTR_30,
    strings::HUSTR_31,
    strings::HUSTR_32,
];
const MAPNAMES_PLUTONIA: [&str; 32] = [
    strings::PHUSTR_1,
    strings::PHUSTR_2,
    strings::PHUSTR_3,
    strings::PHUSTR_4,
    strings::PHUSTR_5,
    strings::PHUSTR_6,
    strings::PHUSTR_7,
    strings::PHUSTR_8,
    strings::PHUSTR_9,
    strings::PHUSTR_10,
    strings::PHUSTR_11,
    strings::PHUSTR_12,
    strings::PHUSTR_13,
    strings::PHUSTR_14,
    strings::PHUSTR_15,
    strings::PHUSTR_16,
    strings::PHUSTR_17,
    strings::PHUSTR_18,
    strings::PHUSTR_19,
    strings::PHUSTR_20,
    strings::PHUSTR_21,
    strings::PHUSTR_22,
    strings::PHUSTR_23,
    strings::PHUSTR_24,
    strings::PHUSTR_25,
    strings::PHUSTR_26,
    strings::PHUSTR_27,
    strings::PHUSTR_28,
    strings::PHUSTR_29,
    strings::PHUSTR_30,
    strings::PHUSTR_31,
    strings::PHUSTR_32,
];
const MAPNAMES_TNT: [&str; 32] = [
    strings::THUSTR_1,
    strings::THUSTR_2,
    strings::THUSTR_3,
    strings::THUSTR_4,
    strings::THUSTR_5,
    strings::THUSTR_6,
    strings::THUSTR_7,
    strings::THUSTR_8,
    strings::THUSTR_9,
    strings::THUSTR_10,
    strings::THUSTR_11,
    strings::THUSTR_12,
    strings::THUSTR_13,
    strings::THUSTR_14,
    strings::THUSTR_15,
    strings::THUSTR_16,
    strings::THUSTR_17,
    strings::THUSTR_18,
    strings::THUSTR_19,
    strings::THUSTR_20,
    strings::THUSTR_21,
    strings::THUSTR_22,
    strings::THUSTR_23,
    strings::THUSTR_24,
    strings::THUSTR_25,
    strings::THUSTR_26,
    strings::THUSTR_27,
    strings::THUSTR_28,
    strings::THUSTR_29,
    strings::THUSTR_30,
    strings::THUSTR_31,
    strings::THUSTR_32,
];

/// `HU_TITLE`/`HU_TITLE2`/`HU_TITLEP`/`HU_TITLET`: the automap title for
/// `map`, after `DeHackEd` string replacement.
///
/// `mission` is the IWAD's game; Doom 1 maps always use the Doom names.
/// Doom 1 episodes past 4 read vanilla's `"NEWLEVEL"` padding, and Doom II
/// maps past 32 get an empty title (v1.9's "pre-Final Doom" rule), as does
/// anything else out of range.
///
/// # Examples
/// ```
/// use doom_game::MapId;
/// use doom_game::automap::level_title;
/// use doom_game::finale::FinaleMission;
///
/// assert_eq!(level_title(FinaleMission::Doom, MapId::new(1, 1)), "E1M1: Hangar");
/// assert_eq!(level_title(FinaleMission::Doom2, MapId::doom2(1)), "level 1: entryway");
/// ```
#[must_use]
pub fn level_title(mission: FinaleMission, map: MapId) -> &'static str {
    let title = if map.is_doom2() {
        let names = match mission {
            FinaleMission::Doom | FinaleMission::Doom2 => &MAPNAMES_DOOM2,
            FinaleMission::Plutonia => &MAPNAMES_PLUTONIA,
            FinaleMission::Tnt => &MAPNAMES_TNT,
        };
        usize::from(map.map)
            .checked_sub(1)
            .and_then(|i| names.get(i))
            .copied()
    } else {
        let index = usize::from(map.episode)
            .checked_sub(1)
            .zip(usize::from(map.map).checked_sub(1))
            .filter(|&(_, m)| m < 9)
            .map(|(e, m)| e * 9 + m);
        match index {
            Some(i) if i < MAPNAMES.len() => MAPNAMES.get(i).copied(),
            Some(i) if i < MAPNAMES.len() + 9 => Some("NEWLEVEL"),
            _ => None,
        }
    };
    title.map_or("", deh_string)
}
