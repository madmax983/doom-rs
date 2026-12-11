//! Vanilla end-of-episode finale and the Doom II cast call.
//!
//! A port of Chocolate Doom's `f_finale.c`. The finale has three stages:
//!
//! 1. **Text**: the story text types out over a tiled flat, one character
//!    every [`TEXTSPEED`] tics. Doom 1 moves on by itself after
//!    `strlen(text) * TEXTSPEED + TEXTWAIT` tics. Doom II waits for a button
//!    once more than 50 tics have passed, then loads the next map (or, after
//!    MAP30, starts the cast call).
//! 2. **Art screen** (Doom 1 only): a full-screen picture that stays up until
//!    the player leaves through the menu. Episode 3 scrolls the bunny pictures
//!    instead and then stamps "THE END" one letter at a time.
//! 3. **Cast call** (Doom II, after MAP30): each monster walks, attacks and
//!    dies on cue, in `castorder` order, looping forever.
//!
//! The state machine is pure: it reports sounds and music changes through
//! [`FinaleAudio`] and leaves drawing to the renderer, which reads the public
//! accessors.

use crate::prelude::*;

pub mod text;

use doom_types::mobj_kind::MobjKind;

use crate::states::{STATES, ids};

/// Tics per revealed character (`TEXTSPEED`).
pub const TEXTSPEED: u32 = 3;

/// Tics the full Doom 1 text stays up before the art screen (`TEXTWAIT`).
pub const TEXTWAIT: u32 = 250;

/// Doom II only accepts a button after this many finale tics.
pub const COMMERCIAL_SKIP_DELAY: u32 = 50;

/// Which game's finale texts to use (vanilla `logical_gamemission`).
///
/// Chex Quest uses the Doom texts and HACX the Doom II texts, as in Chocolate
/// Doom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FinaleMission {
    /// Doom 1: shareware, registered and The Ultimate Doom.
    #[default]
    Doom,
    /// Doom II.
    Doom2,
    /// Final Doom: TNT Evilution.
    Tnt,
    /// Final Doom: The Plutonia Experiment.
    Plutonia,
}

impl FinaleMission {
    /// `true` for the Doom II family (vanilla `gamemode == commercial`).
    #[must_use]
    pub const fn is_commercial(self) -> bool {
        !matches!(self, Self::Doom)
    }
}

/// One row of vanilla's `textscreens[]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextScreen {
    /// Game the row belongs to.
    pub mission: FinaleMission,
    /// Episode (always 1 for the Doom II family).
    pub episode: u8,
    /// Map whose exit shows this text.
    pub level: u8,
    /// Flat tiled behind the text.
    pub background: &'static str,
    /// The story text.
    pub text: &'static str,
}

const fn screen(
    mission: FinaleMission,
    episode: u8,
    level: u8,
    background: &'static str,
    text: &'static str,
) -> TextScreen {
    TextScreen {
        mission,
        episode,
        level,
        background,
        text,
    }
}

/// Vanilla `textscreens[]`, in vanilla order.
pub const TEXT_SCREENS: [TextScreen; 22] = {
    use FinaleMission::{Doom, Doom2, Plutonia, Tnt};
    use text::{
        C1TEXT, C2TEXT, C3TEXT, C4TEXT, C5TEXT, C6TEXT, E1TEXT, E2TEXT, E3TEXT, E4TEXT, P1TEXT,
        P2TEXT, P3TEXT, P4TEXT, P5TEXT, P6TEXT, T1TEXT, T2TEXT, T3TEXT, T4TEXT, T5TEXT, T6TEXT,
    };
    [
        screen(Doom, 1, 8, "FLOOR4_8", E1TEXT),
        screen(Doom, 2, 8, "SFLR6_1", E2TEXT),
        screen(Doom, 3, 8, "MFLR8_4", E3TEXT),
        screen(Doom, 4, 8, "MFLR8_3", E4TEXT),
        screen(Doom2, 1, 6, "SLIME16", C1TEXT),
        screen(Doom2, 1, 11, "RROCK14", C2TEXT),
        screen(Doom2, 1, 20, "RROCK07", C3TEXT),
        screen(Doom2, 1, 30, "RROCK17", C4TEXT),
        screen(Doom2, 1, 15, "RROCK13", C5TEXT),
        screen(Doom2, 1, 31, "RROCK19", C6TEXT),
        screen(Tnt, 1, 6, "SLIME16", T1TEXT),
        screen(Tnt, 1, 11, "RROCK14", T2TEXT),
        screen(Tnt, 1, 20, "RROCK07", T3TEXT),
        screen(Tnt, 1, 30, "RROCK17", T4TEXT),
        screen(Tnt, 1, 15, "RROCK13", T5TEXT),
        screen(Tnt, 1, 31, "RROCK19", T6TEXT),
        screen(Plutonia, 1, 6, "SLIME16", P1TEXT),
        screen(Plutonia, 1, 11, "RROCK14", P2TEXT),
        screen(Plutonia, 1, 20, "RROCK07", P3TEXT),
        screen(Plutonia, 1, 30, "RROCK17", P4TEXT),
        screen(Plutonia, 1, 15, "RROCK13", P5TEXT),
        screen(Plutonia, 1, 31, "RROCK19", P6TEXT),
    ]
};

/// The text screen `F_StartFinale` picks for this game, episode and map.
///
/// The episode only matters for Doom 1. Returns `None` when no row matches,
/// which vanilla never reaches because only those maps start a finale.
#[must_use]
pub fn text_screen(mission: FinaleMission, episode: u8, map: u8) -> Option<&'static TextScreen> {
    TEXT_SCREENS.iter().rev().find(|s| {
        s.mission == mission
            && (mission != FinaleMission::Doom || s.episode == episode)
            && s.level == map
    })
}

/// Whether finishing `map` shows a Doom II text screen (`G_WorldDone`).
///
/// MAP06, MAP11, MAP20 and MAP30 always do. MAP15 and MAP31 only do when
/// left by the secret exit.
#[must_use]
pub const fn commercial_finale_after(map: u8, secret_exit: bool) -> bool {
    match map {
        6 | 11 | 20 | 30 => true,
        15 | 31 => secret_exit,
        _ => false,
    }
}

/// Finale stage (`finalestage_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinaleStage {
    /// Story text over a tiled flat.
    Text,
    /// Doom 1 end picture or the episode 3 bunny scroll.
    ArtScreen,
    /// Doom II cast call.
    Cast,
}

/// The picture shown in the Doom 1 art-screen stage (`F_ArtScreenDrawer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtScreen {
    /// A single full-screen patch, drawn at (0, 0).
    Patch(&'static str),
    /// Episode 3: the scrolling `PFUB2`/`PFUB1` bunny and the "THE END" stamp.
    Bunny,
    /// No picture (an episode outside 1-4); vanilla draws nothing.
    Nothing,
}

/// The art screen for `episode`. `ultimate` selects The Ultimate Doom's
/// `CREDIT` page over `HELP2` after episode 1 (`gameversion >= exe_ultimate`).
#[must_use]
pub const fn art_screen(episode: u8, ultimate: bool) -> ArtScreen {
    match episode {
        1 if ultimate => ArtScreen::Patch("CREDIT"),
        1 => ArtScreen::Patch("HELP2"),
        2 => ArtScreen::Patch("VICTORY2"),
        3 => ArtScreen::Bunny,
        4 => ArtScreen::Patch("ENDPIC"),
        _ => ArtScreen::Nothing,
    }
}

/// Finale tic at which the bunny scroll stamps `END0`.
pub const BUNNY_END_START: u32 = 1130;

/// Finale tic at which the "THE END" letters start appearing.
pub const BUNNY_END_LETTERS: u32 = 1180;

/// Tics between two "THE END" letters.
pub const BUNNY_END_STEP: u32 = 5;

/// How far the bunny panorama has scrolled at finale tic `count`
/// (`F_BunnyScroll`'s `scrolled`), clamped to `0..=320`.
///
/// Screen column `x` shows `PFUB2` column `x + scrolled` while that is below
/// 320, and `PFUB1` column `x + scrolled - 320` after that.
#[must_use]
pub fn bunny_scrolled(count: u32) -> i32 {
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    (320 - (count.saturating_sub(230)) / 2).clamp(0, 320)
}

/// The `ENDn` patch number drawn over the bunny at finale tic `count`, if any.
#[must_use]
pub fn bunny_end_stage(count: u32) -> Option<u32> {
    if count < BUNNY_END_START {
        None
    } else if count < BUNNY_END_LETTERS {
        Some(0)
    } else {
        Some(((count - BUNNY_END_LETTERS) / BUNNY_END_STEP).min(6))
    }
}

/// One cast-call entry (`castinfo_t` plus the `mobjinfo` fields it reads).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastMember {
    /// Name printed under the sprite (`CC_*`), before `DEH_String`.
    pub name: &'static str,
    /// Thing type.
    pub kind: MobjKind,
    /// `seestate`: the walk loop.
    pub see_state: u16,
    /// `meleestate` (`S_NULL` when the monster has none).
    pub melee_state: u16,
    /// `missilestate` (`S_NULL` when the monster has none).
    pub missile_state: u16,
    /// `deathstate`.
    pub death_state: u16,
    /// `seesound` lump, played when the monster walks on.
    pub see_sound: Option<&'static str>,
    /// `deathsound` lump, played when the player kills it.
    pub death_sound: Option<&'static str>,
}

#[allow(
    clippy::too_many_arguments,
    reason = "mirrors one castorder row plus its mobjinfo fields"
)]
const fn member(
    name: &'static str,
    kind: MobjKind,
    see_state: u16,
    melee_state: u16,
    missile_state: u16,
    death_state: u16,
    see_sound: Option<&'static str>,
    death_sound: Option<&'static str>,
) -> CastMember {
    CastMember {
        name,
        kind,
        see_state,
        melee_state,
        missile_state,
        death_state,
        see_sound,
        death_sound,
    }
}

/// Vanilla `castorder[]` with each type's `info.c` states and sounds.
pub const CAST_ORDER: [CastMember; 17] = [
    member(
        crate::strings::CC_ZOMBIE,
        MobjKind::Trooper,
        ids::S_POSS_RUN1,
        ids::S_NULL,
        ids::S_POSS_ATK1,
        ids::S_POSS_DIE1,
        Some("DSPOSIT1"),
        Some("DSPODTH1"),
    ),
    member(
        crate::strings::CC_SHOTGUN,
        MobjKind::Sergeant,
        ids::S_SPOS_RUN1,
        ids::S_NULL,
        ids::S_SPOS_ATK1,
        ids::S_SPOS_DIE1,
        Some("DSPOSIT2"),
        Some("DSPODTH2"),
    ),
    member(
        crate::strings::CC_HEAVY,
        MobjKind::Chaingunner,
        ids::S_CPOS_RUN1,
        ids::S_NULL,
        ids::S_CPOS_ATK1,
        ids::S_CPOS_DIE1,
        Some("DSPOSIT2"),
        Some("DSPODTH2"),
    ),
    member(
        crate::strings::CC_IMP,
        MobjKind::Imp,
        ids::S_TROO_RUN1,
        ids::S_TROO_ATK1,
        ids::S_TROO_ATK1,
        ids::S_TROO_DIE1,
        Some("DSBGSIT1"),
        Some("DSBGDTH1"),
    ),
    member(
        crate::strings::CC_DEMON,
        MobjKind::Demon,
        ids::S_SARG_RUN1,
        ids::S_SARG_ATK1,
        ids::S_NULL,
        ids::S_SARG_DIE1,
        Some("DSSGTSIT"),
        Some("DSSGTDTH"),
    ),
    member(
        crate::strings::CC_LOST,
        MobjKind::LostSoul,
        ids::S_SKULL_RUN1,
        ids::S_NULL,
        ids::S_SKULL_ATK1,
        ids::S_SKULL_DIE1,
        None,
        Some("DSFIRXPL"),
    ),
    member(
        crate::strings::CC_CACO,
        MobjKind::Cacodemon,
        ids::S_HEAD_RUN1,
        ids::S_NULL,
        ids::S_HEAD_ATK1,
        ids::S_HEAD_DIE1,
        Some("DSCACSIT"),
        Some("DSCACDTH"),
    ),
    member(
        crate::strings::CC_HELL,
        MobjKind::HellKnight,
        ids::S_BOS2_RUN1,
        ids::S_BOS2_ATK1,
        ids::S_BOS2_ATK1,
        ids::S_BOS2_DIE1,
        Some("DSKNTSIT"),
        Some("DSKNTDTH"),
    ),
    member(
        crate::strings::CC_BARON,
        MobjKind::BaronOfHell,
        ids::S_BOSS_RUN1,
        ids::S_BOSS_ATK1,
        ids::S_BOSS_ATK1,
        ids::S_BOSS_DIE1,
        Some("DSBRSSIT"),
        Some("DSBRSDTH"),
    ),
    member(
        crate::strings::CC_ARACH,
        MobjKind::Arachnotron,
        ids::S_BSPI_SIGHT,
        ids::S_NULL,
        ids::S_BSPI_ATK1,
        ids::S_BSPI_DIE1,
        Some("DSBSPSIT"),
        Some("DSBSPDTH"),
    ),
    member(
        crate::strings::CC_PAIN,
        MobjKind::PainElemental,
        ids::S_PAIN_RUN1,
        ids::S_NULL,
        ids::S_PAIN_ATK1,
        ids::S_PAIN_DIE1,
        Some("DSPESIT"),
        Some("DSPEDTH"),
    ),
    member(
        crate::strings::CC_REVEN,
        MobjKind::Revenant,
        ids::S_SKEL_RUN1,
        ids::S_SKEL_FIST1,
        ids::S_SKEL_MISS1,
        ids::S_SKEL_DIE1,
        Some("DSSKESIT"),
        Some("DSSKEDTH"),
    ),
    member(
        crate::strings::CC_MANCU,
        MobjKind::Mancubus,
        ids::S_FATT_RUN1,
        ids::S_NULL,
        ids::S_FATT_ATK1,
        ids::S_FATT_DIE1,
        Some("DSMANSIT"),
        Some("DSMANDTH"),
    ),
    member(
        crate::strings::CC_ARCH,
        MobjKind::ArchVile,
        ids::S_VILE_RUN1,
        ids::S_NULL,
        ids::S_VILE_ATK1,
        ids::S_VILE_DIE1,
        Some("DSVILSIT"),
        Some("DSVILDTH"),
    ),
    member(
        crate::strings::CC_SPIDER,
        MobjKind::SpiderMastermind,
        ids::S_SPID_RUN1,
        ids::S_NULL,
        ids::S_SPID_ATK1,
        ids::S_SPID_DIE1,
        Some("DSSPISIT"),
        Some("DSSPIDTH"),
    ),
    member(
        crate::strings::CC_CYBER,
        MobjKind::Cyberdemon,
        ids::S_CYBER_RUN1,
        ids::S_NULL,
        ids::S_CYBER_ATK1,
        ids::S_CYBER_DIE1,
        Some("DSCYBSIT"),
        Some("DSCYBDTH"),
    ),
    member(
        crate::strings::CC_HERO,
        MobjKind::Player,
        ids::S_PLAY_RUN1,
        ids::S_NULL,
        ids::S_PLAY_ATK1,
        ids::S_PLAY_DIE1,
        None,
        Some("DSPLDETH"),
    ),
];

/// The attack sound `F_CastTicker` plays on entering `state` ("sound hacks").
#[must_use]
pub const fn cast_attack_sound(state: u16) -> Option<&'static str> {
    match state {
        ids::S_PLAY_ATK1 => Some("DSDSHTGN"),
        ids::S_POSS_ATK2 => Some("DSPISTOL"),
        ids::S_SPOS_ATK2
        | ids::S_CPOS_ATK2
        | ids::S_CPOS_ATK3
        | ids::S_CPOS_ATK4
        | ids::S_SPID_ATK2
        | ids::S_SPID_ATK3 => Some("DSSHOTGN"),
        ids::S_VILE_ATK2 => Some("DSVILATK"),
        ids::S_SKEL_FIST2 => Some("DSSKESWG"),
        ids::S_SKEL_FIST4 => Some("DSSKEPCH"),
        ids::S_SKEL_MISS2 => Some("DSSKEATK"),
        ids::S_FATT_ATK8
        | ids::S_FATT_ATK5
        | ids::S_FATT_ATK2
        | ids::S_BOSS_ATK2
        | ids::S_BOS2_ATK2
        | ids::S_HEAD_ATK2 => Some("DSFIRSHT"),
        ids::S_TROO_ATK3 => Some("DSCLAW"),
        ids::S_SARG_ATK2 => Some("DSSGTATK"),
        ids::S_SKULL_ATK2 | ids::S_PAIN_ATK3 => Some("DSSKLATK"),
        ids::S_BSPI_ATK2 => Some("DSPLASMA"),
        ids::S_CYBER_ATK2 | ids::S_CYBER_ATK4 | ids::S_CYBER_ATK6 => Some("DSRLAUNC"),
        _ => None,
    }
}

/// Music lump `F_StartFinale` plays for Doom 1 (`mus_victor`).
pub const MUSIC_VICTORY: &str = "D_VICTOR";
/// Music lump `F_StartFinale` plays for the Doom II family (`mus_read_m`).
pub const MUSIC_READ_M: &str = "D_READ_M";
/// Music lump for the episode 3 bunny scroll (`mus_bunny`).
pub const MUSIC_BUNNY: &str = "D_BUNNY";
/// Music lump for the cast call (`mus_evil`).
pub const MUSIC_EVIL: &str = "D_EVIL";

/// A sound or music change the finale asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinaleAudio {
    /// Play this sound lump with no origin (`S_StartSound(NULL, sfx)`).
    Sfx(&'static str),
    /// Switch to this music lump, looping (`S_ChangeMusic` / `S_StartMusic`).
    Music(&'static str),
}

/// Cast-call state (`castnum`, `caststate`, `casttics` and friends).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastState {
    /// Index into [`CAST_ORDER`].
    pub num: usize,
    /// Current state (index into `STATES`).
    pub state: u16,
    /// Tics left in `state`.
    pub tics: i32,
    /// The player has killed this cast member.
    pub death: bool,
    /// States advanced since the walk or attack began.
    pub frames: u32,
    /// The next attack uses the melee state.
    pub on_melee: bool,
    /// An attack is playing.
    pub attacking: bool,
}

impl CastState {
    /// The cast state `F_StartCast` sets up: the zombieman walking.
    #[must_use]
    pub fn start() -> Self {
        let state = CAST_ORDER[0].see_state;
        Self {
            num: 0,
            state,
            tics: i32::from(state_tics(state)),
            death: false,
            frames: 0,
            on_melee: false,
            attacking: false,
        }
    }

    /// The cast member on stage.
    #[must_use]
    pub const fn member(&self) -> &'static CastMember {
        &CAST_ORDER[self.num % CAST_ORDER.len()]
    }
}

fn state_tics(state: u16) -> i16 {
    crate::tables::states()
        .get(usize::from(state))
        .map_or(-1, |s| s.tics)
}

fn state_next(state: u16) -> u16 {
    STATES
        .get(usize::from(state))
        .map_or(ids::S_NULL, |s| s.next_state.0)
}

/// The running finale (`F_StartFinale` onwards).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finale {
    mission: FinaleMission,
    episode: u8,
    map: u8,
    stage: FinaleStage,
    count: u32,
    text: &'static str,
    flat: &'static str,
    cast: CastState,
    bunny_last_stage: u32,
    music: &'static str,
    audio: Vec<FinaleAudio>,
}

impl Finale {
    /// `F_StartFinale` for `mission` after finishing `episode`/`map`.
    ///
    /// Queues the finale music. When no text screen matches, the text is empty
    /// and the background flat name is empty.
    #[must_use]
    pub fn start(mission: FinaleMission, episode: u8, map: u8) -> Self {
        let music = if mission.is_commercial() {
            MUSIC_READ_M
        } else {
            MUSIC_VICTORY
        };
        // Vanilla `F_StartFinale` runs both through `DEH_String`.
        let (text, flat) = text_screen(mission, episode, map).map_or(("", ""), |s| {
            (
                crate::tables::deh_string(s.text),
                crate::tables::deh_string(s.background),
            )
        });
        Self {
            mission,
            episode,
            map,
            stage: FinaleStage::Text,
            count: 0,
            text,
            flat,
            cast: CastState::start(),
            bunny_last_stage: 0,
            music,
            audio: vec![FinaleAudio::Music(music)],
        }
    }

    /// The game whose finale this is.
    #[must_use]
    pub const fn mission(&self) -> FinaleMission {
        self.mission
    }

    /// Episode that was finished (1 for the Doom II family).
    #[must_use]
    pub const fn episode(&self) -> u8 {
        self.episode
    }

    /// Map that was finished.
    #[must_use]
    pub const fn map(&self) -> u8 {
        self.map
    }

    /// Current stage.
    #[must_use]
    pub const fn stage(&self) -> FinaleStage {
        self.stage
    }

    /// Tics since the current stage began (`finalecount`).
    #[must_use]
    pub const fn count(&self) -> u32 {
        self.count
    }

    /// The story text.
    #[must_use]
    pub const fn text(&self) -> &'static str {
        self.text
    }

    /// The flat tiled behind the text.
    #[must_use]
    pub const fn flat(&self) -> &'static str {
        self.flat
    }

    /// Cast-call state; only meaningful in [`FinaleStage::Cast`].
    #[must_use]
    pub const fn cast(&self) -> &CastState {
        &self.cast
    }

    /// The music currently asked for.
    #[must_use]
    pub const fn music(&self) -> &'static str {
        self.music
    }

    /// How many characters of the text `F_TextWrite` walks this tic:
    /// `(finalecount - 10) / TEXTSPEED`, never negative.
    #[must_use]
    pub const fn text_chars(&self) -> u32 {
        self.count.saturating_sub(10) / TEXTSPEED
    }

    /// Tic at which the Doom 1 text gives way to the art screen.
    #[must_use]
    pub const fn text_duration(&self) -> u32 {
        // Vanilla text lengths are well under u32::MAX / TEXTSPEED.
        #[allow(
            clippy::cast_possible_truncation,
            reason = "finale texts are a few hundred bytes"
        )]
        let len = self.text.len() as u32;
        len * TEXTSPEED + TEXTWAIT
    }

    /// Take the sounds and music changes queued since the last call.
    pub fn take_audio(&mut self) -> Vec<FinaleAudio> {
        core::mem::take(&mut self.audio)
    }

    fn change_music(&mut self, music: &'static str) {
        // S_ChangeMusic does nothing when that music is already playing.
        if self.music != music {
            self.music = music;
            self.audio.push(FinaleAudio::Music(music));
        }
    }

    /// `F_StartCast`: put the zombieman on stage and start `mus_evil`.
    pub fn start_cast(&mut self) {
        self.cast = CastState::start();
        self.stage = FinaleStage::Cast;
        self.change_music(MUSIC_EVIL);
    }

    /// `F_Ticker`: advance one tic.
    ///
    /// `buttons` is whether any player has a button down this tic
    /// (`players[i].cmd.buttons`). Returns `true` when the game should load
    /// the next map (`gameaction = ga_worlddone`).
    pub fn ticker(&mut self, buttons: bool) -> bool {
        let mut world_done = false;
        if self.mission.is_commercial() && self.count > COMMERCIAL_SKIP_DELAY && buttons {
            if self.map == 30 {
                // Holding a button restarts the cast every tic, as in vanilla.
                self.start_cast();
            } else {
                world_done = true;
            }
        }

        self.count += 1;
        match self.stage {
            FinaleStage::Cast => self.cast_ticker(),
            _ if self.mission.is_commercial() => {}
            FinaleStage::Text => {
                if self.count > self.text_duration() {
                    self.count = 0;
                    self.stage = FinaleStage::ArtScreen;
                    if self.episode == 3 {
                        self.change_music(MUSIC_BUNNY);
                    }
                }
            }
            FinaleStage::ArtScreen => self.bunny_ticker(),
        }
        world_done
    }

    /// The pistol shot `F_BunnyScroll` plays as each "THE END" letter lands.
    fn bunny_ticker(&mut self) {
        if self.episode != 3 {
            return;
        }
        match bunny_end_stage(self.count) {
            Some(_) if self.count < BUNNY_END_LETTERS => self.bunny_last_stage = 0,
            Some(stage) if stage > self.bunny_last_stage => {
                self.audio.push(FinaleAudio::Sfx("DSPISTOL"));
                self.bunny_last_stage = stage;
            }
            _ => {}
        }
    }

    /// `F_CastTicker`.
    fn cast_ticker(&mut self) {
        self.cast.tics -= 1;
        if self.cast.tics > 0 {
            return;
        }

        let mut stop_attack = false;
        let current = self.cast.state;
        if state_tics(current) == -1 || state_next(current) == ids::S_NULL {
            // Switch from the death state to the next monster.
            self.cast.num = (self.cast.num + 1) % CAST_ORDER.len();
            self.cast.death = false;
            let member = self.cast.member();
            if let Some(sfx) = member.see_sound {
                self.audio.push(FinaleAudio::Sfx(sfx));
            }
            self.cast.state = member.see_state;
            self.cast.frames = 0;
        } else if current == ids::S_PLAY_ATK1 {
            // "Oh, gross hack!": the hero's shot ends the attack at once.
            stop_attack = true;
        } else {
            let next = state_next(current);
            self.cast.state = next;
            self.cast.frames += 1;
            if let Some(sfx) = cast_attack_sound(next) {
                self.audio.push(FinaleAudio::Sfx(sfx));
            }
        }

        let member = self.cast.member();
        if !stop_attack {
            if self.cast.frames == 12 {
                // Go into the attack frame, alternating melee and missile.
                self.cast.attacking = true;
                self.cast.state = attack_state(member, self.cast.on_melee);
                self.cast.on_melee = !self.cast.on_melee;
                if self.cast.state == ids::S_NULL {
                    self.cast.state = attack_state(member, self.cast.on_melee);
                }
            }
            if self.cast.attacking
                && (self.cast.frames == 24 || self.cast.state == member.see_state)
            {
                stop_attack = true;
            }
        }
        if stop_attack {
            self.cast.attacking = false;
            self.cast.frames = 0;
            self.cast.state = member.see_state;
        }

        self.cast.tics = i32::from(state_tics(self.cast.state));
        if self.cast.tics == -1 {
            self.cast.tics = 15;
        }
    }

    /// `F_Responder` for a key press. Returns `true` when the finale used the
    /// key, which only the cast call does: the monster on stage dies.
    pub fn key_down(&mut self) -> bool {
        if self.stage != FinaleStage::Cast {
            return false;
        }
        if self.cast.death {
            // Already in the dying frames.
            return true;
        }
        let member = self.cast.member();
        self.cast.death = true;
        self.cast.state = member.death_state;
        self.cast.tics = i32::from(state_tics(member.death_state));
        self.cast.frames = 0;
        self.cast.attacking = false;
        if let Some(sfx) = member.death_sound {
            self.audio.push(FinaleAudio::Sfx(sfx));
        }
        true
    }
}

const fn attack_state(member: &CastMember, melee: bool) -> u16 {
    if melee {
        member.melee_state
    } else {
        member.missile_state
    }
}

#[cfg(test)]
mod tests;
