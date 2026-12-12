//! Vanilla music numbering (`sounds.c` `S_music[]`) and the rules that pick a
//! tune: level music (`S_Start`), the title and intermission tunes, and the
//! `idmus` cheat.
//!
//! Names are the bare lowercase names vanilla keeps (`"e1m1"`, `"runnin"`);
//! the lump is `"d_%s"` of `DEH_String(name)`, see [`lump_name`].

use crate::prelude::*;

/// `S_music[]` in vanilla order. Index 0 is `mus_None`.
pub const MUSIC_NAMES: [&str; NUM_MUSIC] = [
    "", "e1m1", "e1m2", "e1m3", "e1m4", "e1m5", "e1m6", "e1m7", "e1m8", "e1m9", "e2m1", "e2m2",
    "e2m3", "e2m4", "e2m5", "e2m6", "e2m7", "e2m8", "e2m9", "e3m1", "e3m2", "e3m3", "e3m4", "e3m5",
    "e3m6", "e3m7", "e3m8", "e3m9", "inter", "intro", "bunny", "victor", "introa", "runnin",
    "stalks", "countd", "betwee", "doom", "the_da", "shawn", "ddtblu", "in_cit", "dead", "stlks2",
    "theda2", "doom2", "ddtbl2", "runni2", "dead2", "stlks3", "romero", "shawn2", "messag",
    "count2", "ddtbl3", "ampie", "theda3", "adrian", "messg2", "romer2", "tense", "shawn3",
    "openin", "evil", "ultima", "read_m", "dm2ttl", "dm2int",
];

/// `NUMMUSIC`.
pub const NUM_MUSIC: usize = 68;

/// `mus_e1m1`.
pub const MUS_E1M1: usize = 1;
/// `mus_e1m2`.
pub const MUS_E1M2: usize = 2;
/// `mus_e1m3`.
pub const MUS_E1M3: usize = 3;
/// `mus_e1m4`.
pub const MUS_E1M4: usize = 4;
/// `mus_e1m5`.
pub const MUS_E1M5: usize = 5;
/// `mus_e1m6`.
pub const MUS_E1M6: usize = 6;
/// `mus_e1m7`.
pub const MUS_E1M7: usize = 7;
/// `mus_e1m8`.
pub const MUS_E1M8: usize = 8;
/// `mus_e1m9`.
pub const MUS_E1M9: usize = 9;
/// `mus_e2m1`.
pub const MUS_E2M1: usize = 10;
/// `mus_e2m2`.
pub const MUS_E2M2: usize = 11;
/// `mus_e2m3`.
pub const MUS_E2M3: usize = 12;
/// `mus_e2m4`.
pub const MUS_E2M4: usize = 13;
/// `mus_e2m5`.
pub const MUS_E2M5: usize = 14;
/// `mus_e2m6`.
pub const MUS_E2M6: usize = 15;
/// `mus_e2m7`.
pub const MUS_E2M7: usize = 16;
/// `mus_e2m8`.
pub const MUS_E2M8: usize = 17;
/// `mus_e2m9`.
pub const MUS_E2M9: usize = 18;
/// `mus_e3m1`.
pub const MUS_E3M1: usize = 19;
/// `mus_e3m2`.
pub const MUS_E3M2: usize = 20;
/// `mus_e3m3`.
pub const MUS_E3M3: usize = 21;
/// `mus_e3m4`.
pub const MUS_E3M4: usize = 22;
/// `mus_e3m5`.
pub const MUS_E3M5: usize = 23;
/// `mus_e3m6`.
pub const MUS_E3M6: usize = 24;
/// `mus_e3m7`.
pub const MUS_E3M7: usize = 25;
/// `mus_e3m8`.
pub const MUS_E3M8: usize = 26;
/// `mus_e3m9`.
pub const MUS_E3M9: usize = 27;
/// `mus_inter`.
pub const MUS_INTER: usize = 28;
/// `mus_intro`.
pub const MUS_INTRO: usize = 29;
/// `mus_bunny`.
pub const MUS_BUNNY: usize = 30;
/// `mus_victor`.
pub const MUS_VICTOR: usize = 31;
/// `mus_introa`.
pub const MUS_INTROA: usize = 32;
/// `mus_runnin`.
pub const MUS_RUNNIN: usize = 33;
/// `mus_stalks`.
pub const MUS_STALKS: usize = 34;
/// `mus_countd`.
pub const MUS_COUNTD: usize = 35;
/// `mus_betwee`.
pub const MUS_BETWEE: usize = 36;
/// `mus_doom`.
pub const MUS_DOOM: usize = 37;
/// `mus_the_da`.
pub const MUS_THE_DA: usize = 38;
/// `mus_shawn`.
pub const MUS_SHAWN: usize = 39;
/// `mus_ddtblu`.
pub const MUS_DDTBLU: usize = 40;
/// `mus_in_cit`.
pub const MUS_IN_CIT: usize = 41;
/// `mus_dead`.
pub const MUS_DEAD: usize = 42;
/// `mus_stlks2`.
pub const MUS_STLKS2: usize = 43;
/// `mus_theda2`.
pub const MUS_THEDA2: usize = 44;
/// `mus_doom2`.
pub const MUS_DOOM2: usize = 45;
/// `mus_ddtbl2`.
pub const MUS_DDTBL2: usize = 46;
/// `mus_runni2`.
pub const MUS_RUNNI2: usize = 47;
/// `mus_dead2`.
pub const MUS_DEAD2: usize = 48;
/// `mus_stlks3`.
pub const MUS_STLKS3: usize = 49;
/// `mus_romero`.
pub const MUS_ROMERO: usize = 50;
/// `mus_shawn2`.
pub const MUS_SHAWN2: usize = 51;
/// `mus_messag`.
pub const MUS_MESSAG: usize = 52;
/// `mus_count2`.
pub const MUS_COUNT2: usize = 53;
/// `mus_ddtbl3`.
pub const MUS_DDTBL3: usize = 54;
/// `mus_ampie`.
pub const MUS_AMPIE: usize = 55;
/// `mus_theda3`.
pub const MUS_THEDA3: usize = 56;
/// `mus_adrian`.
pub const MUS_ADRIAN: usize = 57;
/// `mus_messg2`.
pub const MUS_MESSG2: usize = 58;
/// `mus_romer2`.
pub const MUS_ROMER2: usize = 59;
/// `mus_tense`.
pub const MUS_TENSE: usize = 60;
/// `mus_shawn3`.
pub const MUS_SHAWN3: usize = 61;
/// `mus_openin`.
pub const MUS_OPENIN: usize = 62;
/// `mus_evil`.
pub const MUS_EVIL: usize = 63;
/// `mus_ultima`.
pub const MUS_ULTIMA: usize = 64;
/// `mus_read_m`.
pub const MUS_READ_M: usize = 65;
/// `mus_dm2ttl`.
pub const MUS_DM2TTL: usize = 66;
/// `mus_dm2int`.
pub const MUS_DM2INT: usize = 67;

/// Episode 4's tunes (`spmus[]` in `S_Start`): The Ultimate Doom ships no
/// `D_E4M*` lumps, so its maps reuse earlier songs.
const SPMUS: [usize; 9] = [
    MUS_E3M4, MUS_E3M2, MUS_E3M3, MUS_E1M5, MUS_E2M7, MUS_E2M4, MUS_E2M6, MUS_E2M5, MUS_E1M9,
];

/// The lump that plays tune `name`: `"D_"` and the name in capitals, after
/// any `DeHackEd` rename (vanilla `"d_%s"` over `DEH_String(name)`).
#[must_use]
pub fn lump_name(name: &str) -> String {
    let vanilla = format!("D_{}", name.to_ascii_uppercase());
    crate::tables::deh_lump_name("D_", &vanilla).into_owned()
}

/// The vanilla (unpatched) lump name of tune `name`, such as `"D_E1M1"`.
#[must_use]
pub fn vanilla_lump_name(name: &str) -> String {
    format!("D_{}", name.to_ascii_uppercase())
}

/// The tune number `S_Start` plays for a level, or `None` for a map vanilla
/// has no tune for.
///
/// Doom II plays `mus_runnin + map - 1`. Doom 1 plays
/// `mus_e1m1 + (episode - 1) * 9 + map - 1` for episodes 1-3 and the
/// [`SPMUS`] table for episode 4.
#[must_use]
pub const fn level_music(commercial: bool, episode: u8, map: u8) -> Option<usize> {
    if map == 0 {
        return None;
    }
    let map = map as usize;
    let num = if commercial {
        MUS_RUNNIN + map - 1
    } else {
        match episode {
            1..=3 if map <= 9 => MUS_E1M1 + (episode as usize - 1) * 9 + map - 1,
            4 if map <= 9 => SPMUS[map - 1],
            _ => return None,
        }
    };
    if num < NUM_MUSIC { Some(num) } else { None }
}

/// The title tune (`D_DoAdvanceDemo`): `mus_dm2ttl` for Doom II, else
/// `mus_intro`.
#[must_use]
pub const fn title_music(commercial: bool) -> usize {
    if commercial { MUS_DM2TTL } else { MUS_INTRO }
}

/// The intermission tune (`WI_Start`): `mus_dm2int` for Doom II, else
/// `mus_inter`.
#[must_use]
pub const fn intermission_music(commercial: bool) -> usize {
    if commercial { MUS_DM2INT } else { MUS_INTER }
}

/// What the `idmus` cheat does with its two digit characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdmusResult {
    /// Play this tune (`S_ChangeMusic(musnum, 1)`).
    Play(usize),
    /// Vanilla's range check refused it: show `STSTR_NOMUS`.
    NoSuchTune,
    /// The digits name no tune at all. Vanilla would index outside
    /// `S_music[]` (and Chocolate stops with "Bad music number"); here
    /// nothing changes.
    Invalid,
}

/// Vanilla `idmus` (`st_stuff.c`). `numbered_like_doom2` is
/// `gamemode == commercial || gameversion < exe_ultimate`: Doom II, and
/// Doom 1 before The Ultimate Doom, which (a v1.9 bug) number tunes from
/// `mus_runnin`.
#[must_use]
pub const fn idmus(numbered_like_doom2: bool, digits: [u8; 2]) -> IdmusResult {
    let d0 = digits[0] as i32 - b'0' as i32;
    let d1 = digits[1] as i32 - b'0' as i32;
    let num = if numbered_like_doom2 {
        let n = d0 * 10 + d1;
        if n > 35 {
            return IdmusResult::NoSuchTune;
        }
        MUS_RUNNIN as i32 + n - 1
    } else {
        let n = (d0 - 1) * 9 + (d1 - 1);
        if n > 31 {
            return IdmusResult::NoSuchTune;
        }
        MUS_E1M1 as i32 + n
    };
    if num > 0 && num < NUM_MUSIC as i32 {
        IdmusResult::Play(num as usize)
    } else {
        IdmusResult::Invalid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_sounds_c() {
        assert_eq!(MUSIC_NAMES[0], "");
        assert_eq!(MUSIC_NAMES[MUS_E1M1], "e1m1");
        assert_eq!(MUSIC_NAMES[MUS_E3M9], "e3m9");
        assert_eq!(MUSIC_NAMES[MUS_INTER], "inter");
        assert_eq!(MUSIC_NAMES[MUS_RUNNIN], "runnin");
        assert_eq!(MUSIC_NAMES[MUS_DM2INT], "dm2int");
        assert_eq!(NUM_MUSIC, 68);
    }

    #[test]
    fn level_music_follows_s_start() {
        let name = |c, e, m| level_music(c, e, m).map(|n| MUSIC_NAMES[n]);
        assert_eq!(name(false, 1, 1), Some("e1m1"));
        assert_eq!(name(false, 3, 9), Some("e3m9"));
        assert_eq!(name(false, 4, 1), Some("e3m4"));
        assert_eq!(name(false, 4, 9), Some("e1m9"));
        assert_eq!(name(false, 5, 1), None);
        assert_eq!(name(false, 1, 0), None);
        assert_eq!(name(true, 1, 1), Some("runnin"));
        assert_eq!(name(true, 1, 30), Some("openin"));
        assert_eq!(name(true, 1, 32), Some("ultima"));
        assert_eq!(name(true, 1, 35), Some("dm2int"));
        assert_eq!(name(true, 1, 36), None);
    }

    #[test]
    fn title_and_intermission_tunes() {
        assert_eq!(MUSIC_NAMES[title_music(false)], "intro");
        assert_eq!(MUSIC_NAMES[title_music(true)], "dm2ttl");
        assert_eq!(MUSIC_NAMES[intermission_music(false)], "inter");
        assert_eq!(MUSIC_NAMES[intermission_music(true)], "dm2int");
    }

    #[test]
    fn idmus_keeps_vanilla_numbering_and_bugs() {
        let play = |n: usize| IdmusResult::Play(n);
        // Doom II numbering.
        assert_eq!(idmus(true, *b"01"), play(MUS_RUNNIN));
        assert_eq!(idmus(true, *b"35"), play(MUS_DM2INT));
        assert_eq!(idmus(true, *b"36"), IdmusResult::NoSuchTune);
        // "00" lands one before mus_runnin.
        assert_eq!(idmus(true, *b"00"), play(MUS_INTROA));
        // Ultimate numbering: E4M5 is the last one allowed, and it is not
        // an episode 4 tune at all (there are none).
        assert_eq!(idmus(false, *b"11"), play(MUS_E1M1));
        assert_eq!(idmus(false, *b"39"), play(MUS_E3M9));
        assert_eq!(idmus(false, *b"41"), play(MUS_INTER));
        assert_eq!(idmus(false, *b"45"), play(MUS_INTROA));
        assert_eq!(idmus(false, *b"46"), IdmusResult::NoSuchTune);
        // Below the table.
        assert_eq!(idmus(false, *b"10"), IdmusResult::Invalid);
        assert_eq!(idmus(true, *b"/0"), play(22));
        assert_eq!(idmus(true, *b"!!"), IdmusResult::Invalid);
    }

    #[test]
    fn lump_names() {
        assert_eq!(lump_name("e1m1"), "D_E1M1");
        assert_eq!(vanilla_lump_name("runnin"), "D_RUNNIN");
    }
}
