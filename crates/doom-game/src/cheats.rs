//! Vanilla cheat codes: `m_cheat.c` matching, the `st_stuff.c`
//! `ST_Responder` effects and the automap's `iddt`.
//!
//! Every cheat keeps its own match state, as vanilla's `cheatseq_t` does,
//! and every typed key is offered to the cheats in `ST_Responder`'s order.
//! The sequences come from the live tables ([`crate::tables::cheat_sequence`])
//! so a `DeHackEd` `Cheat` section can change them. Effects set
//! `player.message` to the `STSTR_*` text; warps, music changes and the
//! automap cheat are returned as a [`CheatEvent`] for the app to carry out.

use alloc::borrow::Cow;

use crate::music::{self, IdmusResult};
use crate::player::powers;
use crate::spawn::Skill;
use crate::state::GameState;
use crate::strings;
use crate::tables::{self, deh_string};

/// `MAX_CHEAT_LEN`: room for a sequence and its parameters.
pub const MAX_CHEAT_LEN: usize = 25;

/// The vanilla cheats, in Chocolate Doom's `deh_cheat.c` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheatId {
    /// `idmus` + 2 digits: change music.
    Music,
    /// `idchoppers`: chainsaw and a tic of invulnerability.
    Choppers,
    /// `iddqd`: god mode.
    God,
    /// `idkfa`: weapons, ammo, armor and keys.
    AmmoAndKeys,
    /// `idfa`: weapons, ammo and armor.
    Ammo,
    /// `idspispopd`: no clipping (Doom 1).
    NoClip,
    /// `idclip`: no clipping (Doom II).
    CommercialNoClip,
    /// `idbeholdv`.
    BeholdInvulnerability,
    /// `idbeholds`.
    BeholdStrength,
    /// `idbeholdi`.
    BeholdInvisibility,
    /// `idbeholdr`.
    BeholdIronFeet,
    /// `idbeholda`.
    BeholdAllMap,
    /// `idbeholdl`.
    BeholdInfrared,
    /// `idbehold`: the power-up menu message.
    BeholdMenu,
    /// `idclev` + 2 digits: warp.
    LevelWarp,
    /// `idmypos`: show the player position.
    MyPos,
    /// `iddt`: the automap cheat (only while the automap is up).
    Automap,
}

/// Number of vanilla cheats.
pub const CHEAT_COUNT: usize = 17;

impl CheatId {
    /// Every cheat, in [`CheatId::index`] order.
    pub const ALL: [Self; CHEAT_COUNT] = [
        Self::Music,
        Self::Choppers,
        Self::God,
        Self::AmmoAndKeys,
        Self::Ammo,
        Self::NoClip,
        Self::CommercialNoClip,
        Self::BeholdInvulnerability,
        Self::BeholdStrength,
        Self::BeholdInvisibility,
        Self::BeholdIronFeet,
        Self::BeholdAllMap,
        Self::BeholdInfrared,
        Self::BeholdMenu,
        Self::LevelWarp,
        Self::MyPos,
        Self::Automap,
    ];

    /// Position in [`CheatId::ALL`] and in the live cheat table.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The `DeHackEd` `Cheat` key (matched without regard to case).
    #[must_use]
    pub const fn deh_name(self) -> &'static str {
        match self {
            Self::Music => "Change music",
            Self::Choppers => "Chainsaw",
            Self::God => "God mode",
            Self::AmmoAndKeys => "Ammo & Keys",
            Self::Ammo => "Ammo",
            Self::NoClip => "No Clipping 1",
            Self::CommercialNoClip => "No Clipping 2",
            Self::BeholdInvulnerability => "Invincibility",
            Self::BeholdStrength => "Berserk",
            Self::BeholdInvisibility => "Invisibility",
            Self::BeholdIronFeet => "Radiation Suit",
            Self::BeholdAllMap => "Auto-map",
            Self::BeholdInfrared => "Lite-Amp Goggles",
            Self::BeholdMenu => "BEHOLD menu",
            Self::LevelWarp => "Level Warp",
            Self::MyPos => "Player Position",
            Self::Automap => "Map cheat",
        }
    }

    /// The vanilla sequence (`CHEAT("...", n)`).
    #[must_use]
    pub const fn vanilla_sequence(self) -> &'static str {
        match self {
            Self::Music => "idmus",
            Self::Choppers => "idchoppers",
            Self::God => "iddqd",
            Self::AmmoAndKeys => "idkfa",
            Self::Ammo => "idfa",
            Self::NoClip => "idspispopd",
            Self::CommercialNoClip => "idclip",
            Self::BeholdInvulnerability => "idbeholdv",
            Self::BeholdStrength => "idbeholds",
            Self::BeholdInvisibility => "idbeholdi",
            Self::BeholdIronFeet => "idbeholdr",
            Self::BeholdAllMap => "idbeholda",
            Self::BeholdInfrared => "idbeholdl",
            Self::BeholdMenu => "idbehold",
            Self::LevelWarp => "idclev",
            Self::MyPos => "idmypos",
            Self::Automap => "iddt",
        }
    }

    /// Characters typed after the sequence (`parameter_chars`).
    #[must_use]
    pub const fn parameter_chars(self) -> usize {
        match self {
            Self::Music | Self::LevelWarp => 2,
            _ => 0,
        }
    }

    /// The cheat a `DeHackEd` `Cheat` key names, without regard to case.
    #[must_use]
    pub fn from_deh_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.deh_name().eq_ignore_ascii_case(name))
    }

    /// The power a `idbehold?` cheat toggles.
    const fn behold_power(self) -> Option<usize> {
        match self {
            Self::BeholdInvulnerability => Some(powers::PW_INVULNERABILITY),
            Self::BeholdStrength => Some(powers::PW_STRENGTH),
            Self::BeholdInvisibility => Some(powers::PW_INVISIBILITY),
            Self::BeholdIronFeet => Some(powers::PW_IRONFEET),
            Self::BeholdAllMap => Some(powers::PW_ALLMAP),
            Self::BeholdInfrared => Some(powers::PW_INFRARED),
            _ => None,
        }
    }
}

/// One cheat's match progress (the mutable half of `cheatseq_t`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Progress {
    chars_read: usize,
    param_chars_read: usize,
    params: [u8; 2],
}

/// Match state for every cheat. Keep one per player for the whole game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CheatState {
    progress: [Progress; CHEAT_COUNT],
}

/// Something a cheat asks the app to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheatEvent {
    /// `idmus`: switch to tune `music` (an index into
    /// [`music::MUSIC_NAMES`]).
    ChangeMusic(usize),
    /// `idclev`: `G_DeferedInitNew` on this episode and map, same skill.
    /// The episode is 1 for Doom II.
    Warp {
        /// Episode (1 for Doom II).
        episode: u8,
        /// Map.
        map: u8,
    },
    /// `iddt` with the automap up: step the automap cheat (`cheating = (cheating + 1) % 3`).
    AutomapCheat,
}

impl CheatState {
    /// A fresh state with nothing typed.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Vanilla `cht_CheckCheat`: feed `key` to cheat `id`, returning `true`
    /// when its sequence and parameters are complete.
    ///
    /// A wrong key resets the cheat without retrying that key as a first
    /// character, so vanilla's `iiddqd` does not match. A parameter cheat
    /// whose sequence a patch shortened never matches, as in vanilla.
    pub fn check(&mut self, id: CheatId, key: u8) -> bool {
        let seq = tables::cheat_sequence(id);
        let params = id.parameter_chars();
        let p = &mut self.progress[id.index()];
        if params > 0 && seq.len() < id.vanilla_sequence().len() {
            return false;
        }
        if p.chars_read < seq.len() {
            if seq.get(p.chars_read) == Some(&key) {
                p.chars_read += 1;
            } else {
                p.chars_read = 0;
            }
            p.param_chars_read = 0;
        } else if p.param_chars_read < params {
            if let Some(slot) = p.params.get_mut(p.param_chars_read) {
                *slot = key;
            }
            p.param_chars_read += 1;
        }
        if p.chars_read >= seq.len() && p.param_chars_read >= params {
            p.chars_read = 0;
            p.param_chars_read = 0;
            return true;
        }
        false
    }

    /// `cht_GetParam`: the parameter characters of the last match.
    #[must_use]
    pub const fn params(&self, id: CheatId) -> [u8; 2] {
        self.progress[id.index()].params
    }

    /// The cheat half of vanilla `ST_Responder` for one key press, in single
    /// player. Applies the effect, sets `player.message`, and returns what
    /// the app must do, if anything.
    ///
    /// Only `idclev` works on Nightmare, as in vanilla.
    pub fn st_responder(&mut self, gs: &mut GameState, key: u8) -> Option<CheatEvent> {
        let mut event = None;
        if gs.skill != Skill::Nightmare {
            event = self.skill_cheats(gs, key);
        }
        if self.check(CheatId::LevelWarp, key) {
            event = level_warp(gs, self.params(CheatId::LevelWarp)).or(event);
        }
        event
    }

    /// The automap half (`AM_Responder`): `iddt` is only read while the
    /// automap is up.
    pub fn am_responder(&mut self, key: u8) -> Option<CheatEvent> {
        self.check(CheatId::Automap, key)
            .then_some(CheatEvent::AutomapCheat)
    }

    /// Every cheat except `idclev`, in `ST_Responder`'s order. The
    /// `else if` chains mean a key that completes one cheat is not offered
    /// to the cheats after it in the same chain.
    fn skill_cheats(&mut self, gs: &mut GameState, key: u8) -> Option<CheatEvent> {
        let mut event = None;
        let doom1 = !gs.edition.is_commercial();
        if self.check(CheatId::God, key) {
            gs.player.god_mode = !gs.player.god_mode;
            if gs.player.god_mode {
                restore_god_mode_health(gs);
                set_message(gs, strings::STSTR_DQDON);
            } else {
                set_message(gs, strings::STSTR_DQDOFF);
            }
        } else if self.check(CheatId::Ammo, key) {
            give_idfa(gs);
            set_message(gs, strings::STSTR_FAADDED);
        } else if self.check(CheatId::AmmoAndKeys, key) {
            give_idkfa(gs);
            set_message(gs, strings::STSTR_KFAADDED);
        } else if self.check(CheatId::Music, key) {
            set_message(gs, strings::STSTR_MUS);
            let like_doom2 =
                gs.edition.is_commercial() || !matches!(gs.edition, crate::state::Edition::Retail);
            match music::idmus(like_doom2, self.params(CheatId::Music)) {
                IdmusResult::Play(tune) => event = Some(CheatEvent::ChangeMusic(tune)),
                IdmusResult::NoSuchTune => set_message(gs, strings::STSTR_NOMUS),
                IdmusResult::Invalid => {}
            }
        } else if (doom1 && self.check(CheatId::NoClip, key))
            || (!doom1 && self.check(CheatId::CommercialNoClip, key))
        {
            gs.player.noclip = !gs.player.noclip;
            set_message(
                gs,
                if gs.player.noclip {
                    strings::STSTR_NCON
                } else {
                    strings::STSTR_NCOFF
                },
            );
        }

        for id in [
            CheatId::BeholdInvulnerability,
            CheatId::BeholdStrength,
            CheatId::BeholdInvisibility,
            CheatId::BeholdIronFeet,
            CheatId::BeholdAllMap,
            CheatId::BeholdInfrared,
        ] {
            if self.check(id, key)
                && let Some(power) = id.behold_power()
            {
                behold(gs, power);
                set_message(gs, strings::STSTR_BEHOLDX);
            }
        }

        if self.check(CheatId::BeholdMenu, key) {
            set_message(gs, strings::STSTR_BEHOLD);
        } else if self.check(CheatId::Choppers, key) {
            gs.player.weapons[doom_types::weapons::WeaponType::Chainsaw as usize] = true;
            gs.player.powers[powers::PW_INVULNERABILITY] = 1;
            set_message(gs, strings::STSTR_CHOPPERS);
        } else if self.check(CheatId::MyPos, key) {
            if let Some(mo) = gs.mobjslab.get(gs.player.handle) {
                // Vanilla prints the raw 32-bit values in hex.
                #[allow(clippy::cast_sign_loss, reason = "C's %x of an int")]
                let text = format!(
                    "ang=0x{:x};x,y=(0x{:x},0x{:x})",
                    mo.angle.0,
                    mo.x.raw() as u32,
                    mo.y.raw() as u32
                );
                gs.player.message = Some(Cow::Owned(text));
            }
        }
        event
    }
}

/// `idclev`: validate the digits the way vanilla does, then warp.
fn level_warp(gs: &mut GameState, digits: [u8; 2]) -> Option<CheatEvent> {
    let d0 = i32::from(digits[0]) - i32::from(b'0');
    let d1 = i32::from(digits[1]) - i32::from(b'0');
    let (episode, map) = if gs.edition.is_commercial() {
        let map = d0 * 10 + d1;
        if !(1..=40).contains(&map) {
            return None;
        }
        (1, map)
    } else {
        let max_episode = if matches!(gs.edition, crate::state::Edition::Retail) {
            4
        } else {
            3
        };
        if !(1..=max_episode).contains(&d0) || !(1..=9).contains(&d1) {
            return None;
        }
        (d0, d1)
    };
    set_message(gs, strings::STSTR_CLEV);
    Some(CheatEvent::Warp {
        episode: u8::try_from(episode).ok()?,
        map: u8::try_from(map).ok()?,
    })
}

/// `plyr->message = DEH_String(text)`.
fn set_message(gs: &mut GameState, text: &'static str) {
    gs.player.message = Some(Cow::Borrowed(deh_string(text)));
}

/// The health half of vanilla IDDQD (`st_stuff.c`): the player mobj and the
/// player both get `God mode health` from the live Misc table.
pub fn restore_god_mode_health(gs: &mut GameState) {
    let health = tables::misc().god_mode_health;
    gs.player.set_health_capped(health, health);
    if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
        mo.health = health;
    }
}

/// Vanilla IDFA: `IDFA Armor` points of `IDFA Armor Class` from the live
/// Misc table, every weapon, and every ammo count filled to the player's
/// current maximum (so a backpack's doubling is kept).
pub fn give_idfa(gs: &mut GameState) {
    let misc = tables::misc();
    gs.player.set_armor(
        misc.idfa_armor,
        u8::try_from(misc.idfa_armor_class).unwrap_or(u8::MAX),
    );
    give_all_weapons_and_ammo(gs);
}

/// Vanilla IDKFA: `IDKFA Armor` points of `IDKFA Armor Class` from the live
/// Misc table, every weapon, full ammo and all six keys.
pub fn give_idkfa(gs: &mut GameState) {
    let misc = tables::misc();
    gs.player.set_armor(
        misc.idkfa_armor,
        u8::try_from(misc.idkfa_armor_class).unwrap_or(u8::MAX),
    );
    give_all_weapons_and_ammo(gs);
    gs.player.keys = 0x3F;
}

/// Give the player every weapon and fill each ammo count to its maximum.
fn give_all_weapons_and_ammo(gs: &mut GameState) {
    gs.player.weapons.fill(true);
    for i in 0..gs.player.max_ammo.len() {
        let max = gs.player.max_ammo[i];
        gs.player.set_ammo(i, max);
    }
}

/// Vanilla IDBEHOLD (`st_stuff.c`): an inactive power is given exactly as
/// its pickup would (`P_GivePower`); an active one is set to 1 so it runs
/// out next tic, except berserk, which is switched straight off.
fn behold(gs: &mut GameState, power: usize) {
    if gs.player.powers[power] == 0 {
        crate::pickups::give_power(gs, power);
    } else if power == powers::PW_STRENGTH {
        gs.player.powers[power] = 0;
    } else {
        gs.player.powers[power] = 1;
    }
}

#[cfg(test)]
#[path = "cheats_tests.rs"]
mod tests;
