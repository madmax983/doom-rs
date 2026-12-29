//! Menu system and title screen logic.
//!
//! `GameMenu` drives the classic Doom menu: Main, Episode selection, Skill
//! selection, Load/Save game, Options, and Read This!.  `TitleScreen` manages the
//! title-screen demo cycle (TITLEPIC -> Demo -> CREDIT -> Demo -> ...).

use crate::prelude::*;

pub mod message;
pub mod saves;
pub mod sound;

pub use saves::{MenuHotkey, QuickSlot, SAVE_SLOTS, SaveNameKey};
use sound::{CLOSE_SOUND, MOVE_SOUND, OPEN_SOUND, REFUSED_SOUND, SELECT_SOUND, SLIDER_SOUND};

pub use message::{MenuKey, MenuMessage, MessageRoutine, SHAREWARE_EPISODE_MESSAGE};

#[cfg(test)]
mod message_tests;
#[cfg(test)]
mod navigation_tests;
#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod saves_tests;
#[cfg(test)]
mod sound_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Specifies the version of the game engine (Doom 1 vs Doom 2)
///
/// # Examples
/// ```
/// use doom_game::menu::GameVersion;
///
/// let version1 = GameVersion::Doom1;
/// let version2 = GameVersion::Doom2;
/// ```
pub enum GameVersion {
    /// The original Doom 1 (Ultimate Doom) engine behavior.
    Doom1,
    /// The Doom 2 engine behavior (adds Super Shotgun, megaspheres, etc).
    Doom2,
}

// ---------------------------------------------------------------------------
// MenuPage
// ---------------------------------------------------------------------------

/// Which page of the menu is currently displayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuPage {
    /// Main menu: New Game, Options, Load Game, Save Game, Read This!
    /// (not in Doom II), Quit.
    Main,
    /// Episode selection (Doom 1 only): Knee-Deep, Shores of Hell, Inferno.
    Episode,
    /// Skill selection: I'm Too Young to Die .. Nightmare!
    Skill,
    /// Load game: 6 save slots.
    Load,
    /// Save game: 6 save slots.
    Save,
    /// Options (vanilla `OptionsDef`): End Game, Messages, Graphic
    /// Detail, Screen Size, Mouse Sensitivity, Sound Volume.
    Options,
    /// Sound volume (vanilla `SoundDef`): SFX and music sliders.
    Sound,
    /// First help screen (vanilla `ReadDef1`): `HELP2`, or `HELP` in
    /// Doom II.
    ReadThis1,
    /// Second help screen (vanilla `ReadDef2`): `HELP1`. The Ultimate Doom
    /// has only this one.
    ReadThis2,
}

// ---------------------------------------------------------------------------
// MenuAction
// ---------------------------------------------------------------------------

/// What happens when a menu item is activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// Navigate to another menu page.
    GoTo(MenuPage),
    /// Start a new game with the selected episode (1-3).
    SelectEpisode(u8),
    /// Start a new game with the selected skill level (0-4).
    SelectSkill(u8),
    /// Load from the given save slot (0-5).
    LoadSlot(u8),
    /// Save to the given save slot (0-5), after typing a name.
    SaveSlot(u8),
    /// Open the first help screen (`M_ReadThis`).
    ReadThis,
    /// Leave the last help screen for the main menu (`M_FinishReadThis`).
    FinishReadThis,
    /// Quit the game (asks first).
    Quit,
    /// End the game in progress and return to the title screen (asks first).
    EndGame,
    /// Messages on/off toggle (`M_ChangeMessages`).
    ToggleMessages,
    /// Graphic detail high/low toggle (`M_ChangeDetail`).
    ToggleDetail,
    /// Screen size slider (`screenblocks` 3–11, `M_SizeDisplay`).
    ScreenSize,
    /// Mouse sensitivity slider (0–9, `M_ChangeSensitivity`).
    MouseSensitivity,
    /// SFX volume slider (0–15), adjusted with left/right.
    SfxVolume,
    /// Music volume slider (0–15), adjusted with left/right.
    MusicVolume,
    /// No-op / placeholder.
    Noop,
}

// ---------------------------------------------------------------------------
// MenuItem
// ---------------------------------------------------------------------------

/// A single entry on a menu page.
#[derive(Debug, Clone)]
pub struct MenuItem {
    /// Display text for this item.
    pub label: &'static str,
    /// What happens when selected.
    pub action: MenuAction,
    /// Whether this item is selectable (greyed out if false).
    pub enabled: bool,
    /// The letter or digit that jumps to this item (`alphaKey`).
    pub shortcut: Option<char>,
}

// ---------------------------------------------------------------------------
// MenuResult
// ---------------------------------------------------------------------------

/// The outcome of activating a menu item that the caller must handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuResult {
    /// Start a new game with the given episode and skill.
    StartGame {
        /// Episode number (1-4; always 1 for Doom II).
        episode: u8,
        /// Skill level index (0-4).
        skill: u8,
    },
    /// Load from save slot.
    LoadGame(u8),
    /// Save to save slot, under [`GameMenu::save_name`].
    SaveGame(u8),
    /// The player confirmed quitting: play `sound`, wait
    /// [`message::QUIT_DELAY_TICS`], then exit.
    Quit {
        /// Quit sound lump (`quitsounds[(gametic >> 2) & 7]`).
        sound: &'static str,
    },
    /// The player confirmed End Game: return to the title screen.
    EndGame,
    /// A message box opened; the caller routes keys to
    /// [`GameMenu::message_key`] until it closes.
    MessageShown,
    /// Navigated to a new page. On [`MenuPage::Load`] and
    /// [`MenuPage::Save`] the caller refreshes the slot names
    /// ([`GameMenu::set_save_names`]).
    PageChange,
    /// SFX volume slider moved; payload is the new value (0–15).
    SfxVolumeChanged(u8),
    /// Music volume slider moved; payload is the new value (0–15).
    MusicVolumeChanged(u8),
    /// Messages toggled; payload is the new `showMessages` (the caller
    /// shows "Messages ON"/"Messages OFF" even when turning them off).
    MessagesToggled(bool),
    /// Graphic detail toggled; payload is `true` for low detail.
    DetailToggled(bool),
    /// Screen size slider moved; payload is the new `screenblocks` (3–11).
    ScreenSizeChanged(u8),
    /// Mouse sensitivity slider moved; payload is the new value (0–9).
    MouseSensitivityChanged(u8),
    /// F11 changed the gamma correction; payload is the new `usegamma` (0–4).
    GammaChanged(u8),
}

/// What a key did to an open message box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKeyOutcome {
    /// No message box is open, or the box ignored the key.
    Ignored,
    /// The box closed and the menu closed with it. Carries what the answer
    /// asks for.
    Dismissed(Option<MenuResult>),
}

// ---------------------------------------------------------------------------
// Static menu item tables
// ---------------------------------------------------------------------------

/// Main menu items for Doom 1 (New Game goes to Episode select).
static MAIN_ITEMS_DOOM1: &[MenuItem] = &[
    MenuItem {
        label: "New Game",
        action: MenuAction::GoTo(MenuPage::Episode),
        enabled: true,
        shortcut: Some('n'),
    },
    MenuItem {
        label: "Options",
        action: MenuAction::GoTo(MenuPage::Options),
        enabled: true,
        shortcut: Some('o'),
    },
    MenuItem {
        label: "Load Game",
        action: MenuAction::GoTo(MenuPage::Load),
        enabled: true,
        shortcut: Some('l'),
    },
    MenuItem {
        label: "Save Game",
        action: MenuAction::GoTo(MenuPage::Save),
        enabled: true,
        shortcut: Some('s'),
    },
    MenuItem {
        label: "Read This!",
        action: MenuAction::ReadThis,
        enabled: true,
        shortcut: Some('r'),
    },
    MenuItem {
        label: "Quit Game",
        action: MenuAction::Quit,
        enabled: true,
        shortcut: Some('q'),
    },
];

/// Main menu items for Doom 2 (New Game goes directly to Skill select, and
/// there is no Read This!).
static MAIN_ITEMS_DOOM2: &[MenuItem] = &[
    MenuItem {
        label: "New Game",
        action: MenuAction::GoTo(MenuPage::Skill),
        enabled: true,
        shortcut: Some('n'),
    },
    MenuItem {
        label: "Options",
        action: MenuAction::GoTo(MenuPage::Options),
        enabled: true,
        shortcut: Some('o'),
    },
    MenuItem {
        label: "Load Game",
        action: MenuAction::GoTo(MenuPage::Load),
        enabled: true,
        shortcut: Some('l'),
    },
    MenuItem {
        label: "Save Game",
        action: MenuAction::GoTo(MenuPage::Save),
        enabled: true,
        shortcut: Some('s'),
    },
    MenuItem {
        label: "Quit Game",
        action: MenuAction::Quit,
        enabled: true,
        shortcut: Some('q'),
    },
];

static EPISODE_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "Knee-Deep in the Dead",
        action: MenuAction::SelectEpisode(1),
        enabled: true,
        shortcut: Some('k'),
    },
    MenuItem {
        label: "The Shores of Hell",
        action: MenuAction::SelectEpisode(2),
        enabled: true,
        shortcut: Some('t'),
    },
    MenuItem {
        label: "Inferno",
        action: MenuAction::SelectEpisode(3),
        enabled: true,
        shortcut: Some('i'),
    },
    MenuItem {
        label: "Thy Flesh Consumed",
        action: MenuAction::SelectEpisode(4),
        enabled: true,
        shortcut: Some('t'),
    },
];

/// Episodes listed on the episode page: three, or four for The Ultimate
/// Doom (vanilla `EpiDef.numitems`).
const DEFAULT_EPISODES_LISTED: u8 = 3;

static SKILL_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "I'm too young to die",
        action: MenuAction::SelectSkill(0),
        enabled: true,
        shortcut: Some('i'),
    },
    MenuItem {
        label: "Hey, not too rough",
        action: MenuAction::SelectSkill(1),
        enabled: true,
        shortcut: Some('h'),
    },
    MenuItem {
        label: "Hurt me plenty",
        action: MenuAction::SelectSkill(2),
        enabled: true,
        shortcut: Some('h'),
    },
    MenuItem {
        label: "Ultra-Violence",
        action: MenuAction::SelectSkill(3),
        enabled: true,
        shortcut: Some('u'),
    },
    MenuItem {
        label: "Nightmare!",
        action: MenuAction::SelectSkill(4),
        enabled: true,
        shortcut: Some('n'),
    },
];

static LOAD_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "slot 1",
        action: MenuAction::LoadSlot(0),
        enabled: true,
        shortcut: Some('1'),
    },
    MenuItem {
        label: "slot 2",
        action: MenuAction::LoadSlot(1),
        enabled: true,
        shortcut: Some('2'),
    },
    MenuItem {
        label: "slot 3",
        action: MenuAction::LoadSlot(2),
        enabled: true,
        shortcut: Some('3'),
    },
    MenuItem {
        label: "slot 4",
        action: MenuAction::LoadSlot(3),
        enabled: true,
        shortcut: Some('4'),
    },
    MenuItem {
        label: "slot 5",
        action: MenuAction::LoadSlot(4),
        enabled: true,
        shortcut: Some('5'),
    },
    MenuItem {
        label: "slot 6",
        action: MenuAction::LoadSlot(5),
        enabled: true,
        shortcut: Some('6'),
    },
];

static SAVE_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "slot 1",
        action: MenuAction::SaveSlot(0),
        enabled: true,
        shortcut: Some('1'),
    },
    MenuItem {
        label: "slot 2",
        action: MenuAction::SaveSlot(1),
        enabled: true,
        shortcut: Some('2'),
    },
    MenuItem {
        label: "slot 3",
        action: MenuAction::SaveSlot(2),
        enabled: true,
        shortcut: Some('3'),
    },
    MenuItem {
        label: "slot 4",
        action: MenuAction::SaveSlot(3),
        enabled: true,
        shortcut: Some('4'),
    },
    MenuItem {
        label: "slot 5",
        action: MenuAction::SaveSlot(4),
        enabled: true,
        shortcut: Some('5'),
    },
    MenuItem {
        label: "slot 6",
        action: MenuAction::SaveSlot(5),
        enabled: true,
        shortcut: Some('6'),
    },
];

/// An empty row (vanilla `status == -1`): skipped by the cursor.
const EMPTY_ROW: MenuItem = MenuItem {
    label: "",
    action: MenuAction::Noop,
    enabled: false,
    shortcut: None,
};

static OPTIONS_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "End Game",
        action: MenuAction::EndGame,
        enabled: true,
        shortcut: Some('e'),
    },
    MenuItem {
        label: "Messages",
        action: MenuAction::ToggleMessages,
        enabled: true,
        shortcut: Some('m'),
    },
    MenuItem {
        label: "Graphic Detail",
        action: MenuAction::ToggleDetail,
        enabled: true,
        shortcut: Some('g'),
    },
    MenuItem {
        label: "Screen Size",
        action: MenuAction::ScreenSize,
        enabled: true,
        shortcut: Some('s'),
    },
    EMPTY_ROW,
    MenuItem {
        label: "Mouse Sensitivity",
        action: MenuAction::MouseSensitivity,
        enabled: true,
        shortcut: Some('m'),
    },
    EMPTY_ROW,
    MenuItem {
        label: "Sound Volume",
        action: MenuAction::GoTo(MenuPage::Sound),
        enabled: true,
        shortcut: Some('s'),
    },
];

static SOUND_ITEMS: &[MenuItem] = &[
    MenuItem {
        label: "Sfx Volume",
        action: MenuAction::SfxVolume,
        enabled: true,
        shortcut: Some('s'),
    },
    EMPTY_ROW,
    MenuItem {
        label: "Music Volume",
        action: MenuAction::MusicVolume,
        enabled: true,
        shortcut: Some('m'),
    },
    EMPTY_ROW,
];

/// `ReadMenu1` where a second help screen follows.
static READ_THIS_NEXT_ITEMS: &[MenuItem] = &[MenuItem {
    label: "",
    action: MenuAction::GoTo(MenuPage::ReadThis2),
    enabled: true,
    shortcut: None,
}];

/// The last help screen: Doom II's `ReadMenu1`, everyone's `ReadMenu2`.
static READ_THIS_LAST_ITEMS: &[MenuItem] = &[MenuItem {
    label: "",
    action: MenuAction::FinishReadThis,
    enabled: true,
    shortcut: None,
}];

// ---------------------------------------------------------------------------
// OptionSettings
// ---------------------------------------------------------------------------

/// Smallest `screenblocks` (vanilla `M_SizeDisplay` lower bound).
pub const MIN_SCREENBLOCKS: u8 = 3;
/// Largest `screenblocks`: 11 is full screen with no status bar.
pub const MAX_SCREENBLOCKS: u8 = 11;
/// Largest mouse sensitivity (`M_ChangeSensitivity`).
pub const MAX_MOUSE_SENSITIVITY: u8 = 9;

/// Highest gamma correction level (`usegamma`).
pub const MAX_GAMMA: u8 = 4;

/// The settings on vanilla's Options page, as `default.cfg` stores them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionSettings {
    /// `show_messages`: HUD messages on.
    pub show_messages: bool,
    /// `detaillevel`: low detail on.
    pub low_detail: bool,
    /// `screenblocks` (3–11).
    pub screenblocks: u8,
    /// `mouse_sensitivity` (0–9).
    pub mouse_sensitivity: u8,
    /// `usegamma` (0–4): the gamma correction F11 cycles through.
    pub gamma: u8,
}

impl Default for OptionSettings {
    /// Vanilla defaults: messages on, high detail, `screenblocks` 9,
    /// mouse sensitivity 5.
    fn default() -> Self {
        Self {
            show_messages: true,
            low_detail: false,
            screenblocks: 9,
            mouse_sensitivity: 5,
            gamma: 0,
        }
    }
}

impl OptionSettings {
    /// The same settings with the sliders clamped to vanilla ranges.
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            screenblocks: self.screenblocks.clamp(MIN_SCREENBLOCKS, MAX_SCREENBLOCKS),
            mouse_sensitivity: self.mouse_sensitivity.min(MAX_MOUSE_SENSITIVITY),
            gamma: self.gamma.min(MAX_GAMMA),
            ..self
        }
    }

    /// `screenSize` as the Options thermometer shows it (0–8).
    #[must_use]
    pub const fn screen_size(self) -> u8 {
        self.screenblocks.saturating_sub(MIN_SCREENBLOCKS)
    }
}

/// Move `value` one `delta` step, clamped to `min..=max`.
fn step(value: u8, delta: i32, min: u8, max: u8) -> u8 {
    let moved = (i32::from(value) + delta.signum()).clamp(i32::from(min), i32::from(max));
    u8::try_from(moved).unwrap_or(value)
}

// ---------------------------------------------------------------------------
// GameMenu
// ---------------------------------------------------------------------------

/// Number of [`MenuPage`] variants.
const PAGE_COUNT: usize = MenuPage::ReadThis2 as usize + 1;

/// `lastOn` at startup: the skill page starts on Hurt me plenty
/// (`hurtme`), every other page on its first row.
const INITIAL_LAST_ON: [usize; PAGE_COUNT] = {
    let mut last_on = [0; PAGE_COUNT];
    last_on[MenuPage::Skill as usize] = 2;
    last_on
};

/// Skull cursor toggle period in tics.
const SKULL_TOGGLE_TICS: u32 = 8;

/// The Doom menu state machine.
///
/// Tracks which page is shown, cursor position, episode selection, and
/// skull-cursor animation.  Completely deterministic (no I/O).
pub struct GameMenu {
    /// Whether the menu is currently active/visible.
    active: bool,
    /// Current menu page.
    page: MenuPage,
    /// Cursor position (index into current page's items).
    cursor: usize,
    /// Where the cursor was last on each page (`lastOn`), by page.
    last_on: [usize; PAGE_COUNT],
    /// Selected episode (for Skill page to reference).  1-3 for Doom 1, 1 for Doom 2.
    selected_episode: u8,
    /// Whether this is a Doom 2 game (skips episode selection).
    is_doom2: bool,
    /// Episodes listed on the episode page (3, or 4 for The Ultimate Doom).
    episodes_listed: u8,
    /// Episodes the IWAD can start (1 for shareware).
    episodes_playable: u8,
    /// Skull cursor animation tic (toggles between two frames).
    skull_tic: u32,
    /// SFX volume (0–15, vanilla scale).  Mirrors the `sfx_volume` config key.
    sfx_volume: u8,
    /// Music volume (0–15, vanilla scale).  Mirrors the `music_volume` config key.
    music_volume: u8,
    /// The Options-page settings (messages, detail, screen size, mouse).
    options: OptionSettings,
    /// The message box on screen, if any (`messageToPrint`).
    message: Option<MenuMessage>,
    /// A game the player started is running (vanilla `usergame`).
    usergame: bool,
    /// The game is in a level, not an intermission or finale
    /// (`gamestate == GS_LEVEL`).
    in_level: bool,
    /// Connected to a server (`netgame`).
    netgame: bool,
    /// Names of the saves on disk (`savegamestrings`), `None` if empty.
    save_names: [Option<String>; SAVE_SLOTS],
    /// The save name being typed, if any (`saveStringEnter`).
    save_entry: Option<saves::SaveEntry>,
    /// `quickSaveSlot`.
    quick_slot: QuickSlot,
    /// Sounds queued since the last [`Self::take_sounds`].
    sounds: Vec<&'static str>,
}

impl GameMenu {
    /// Create a new menu.  Starts inactive (not visible).
    #[must_use]
    pub fn new(game_version: GameVersion) -> Self {
        Self {
            active: false,
            page: MenuPage::Main,
            cursor: 0,
            last_on: INITIAL_LAST_ON,
            selected_episode: 1,
            is_doom2: game_version == GameVersion::Doom2,
            episodes_listed: DEFAULT_EPISODES_LISTED,
            episodes_playable: DEFAULT_EPISODES_LISTED,
            skull_tic: 0,
            sfx_volume: 8,
            music_volume: 8,
            options: OptionSettings::default(),
            message: None,
            usergame: false,
            in_level: false,
            netgame: false,
            save_names: [const { None }; SAVE_SLOTS],
            save_entry: None,
            quick_slot: QuickSlot::Unset,
            sounds: Vec::new(),
        }
    }

    fn push_sound(&mut self, sound: &'static str) {
        self.sounds.push(sound);
    }

    /// The lump names of the sounds played since the last call, oldest
    /// first. See [`sound`] for why only the last one is heard.
    pub fn take_sounds(&mut self) -> Vec<&'static str> {
        core::mem::take(&mut self.sounds)
    }

    /// Tell the menu whether a player-started game is running
    /// (`usergame`) and whether it is in a level (`GS_LEVEL`). Save Game
    /// and End Game depend on these.
    pub const fn set_game_status(&mut self, usergame: bool, in_level: bool) {
        self.usergame = usergame;
        self.in_level = in_level;
    }

    /// Tell the menu whether this is a network game (`netgame`), which
    /// refuses New Game, Load Game, quickload and End Game.
    pub const fn set_netgame(&mut self, netgame: bool) {
        self.netgame = netgame;
    }

    /// The text of the message box on screen, if any.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|m| m.text.as_str())
    }

    /// Whether the message box on screen only accepts `y`/`n`/space/Escape.
    #[must_use]
    pub fn message_needs_input(&self) -> bool {
        self.message.as_ref().is_some_and(MenuMessage::needs_input)
    }

    /// `M_StartMessage`: put up a message box (this also opens the menu).
    pub fn start_message(&mut self, text: impl Into<String>, routine: Option<MessageRoutine>) {
        self.message = Some(MenuMessage {
            text: text.into(),
            routine,
        });
        self.active = true;
    }

    /// The message-box half of `M_Responder`: a question box ignores keys
    /// other than `y`, `n`, space and Escape; any other box closes on any
    /// key. Closing the box closes the menu; `y` runs the box's routine.
    pub fn message_key(&mut self, key: MenuKey) -> MessageKeyOutcome {
        let Some(message) = self.message.as_ref() else {
            return MessageKeyOutcome::Ignored;
        };
        if message.needs_input() && !key.answers_question() {
            return MessageKeyOutcome::Ignored;
        }
        let routine = message.routine;
        self.message = None;
        self.active = false;
        // Confirming quit exits before `M_Responder` gets to this sound.
        if (routine, key) != (Some(MessageRoutine::Quit), MenuKey::Yes) {
            self.push_sound(CLOSE_SOUND);
        }
        let result = match (routine, key) {
            (Some(MessageRoutine::Quit), MenuKey::Yes) => Some(MenuResult::Quit {
                sound: message::quit_sound(self.is_doom2, self.skull_tic),
            }),
            (Some(MessageRoutine::Nightmare { episode }), MenuKey::Yes) => {
                Some(MenuResult::StartGame { episode, skill: 4 })
            }
            (Some(MessageRoutine::EndGame), MenuKey::Yes) => Some(MenuResult::EndGame),
            (Some(MessageRoutine::QuickSave { slot }), MenuKey::Yes) => Some(self.do_save(slot)),
            (Some(MessageRoutine::QuickLoad { slot }), MenuKey::Yes) => {
                Some(MenuResult::LoadGame(slot))
            }
            _ => None,
        };
        MessageKeyOutcome::Dismissed(result)
    }

    /// Set how many episodes the IWAD has (vanilla `gamemode`): shareware
    /// lists three but can only start the first, registered has three and
    /// The Ultimate Doom four. Values are clamped to 1..=4.
    pub fn set_episodes(&mut self, available: u8) {
        let available = available.clamp(1, 4);
        self.episodes_listed = available.max(DEFAULT_EPISODES_LISTED);
        self.episodes_playable = available;
        let last_row = usize::from(self.episodes_listed) - 1;
        let remembered = &mut self.last_on[MenuPage::Episode as usize];
        *remembered = (*remembered).min(last_row);
        if self.page == MenuPage::Episode {
            self.cursor = self.cursor.min(last_row);
        }
    }

    /// Whether this menu is the Doom II one (no episode page).
    #[must_use]
    pub const fn is_doom2(&self) -> bool {
        self.is_doom2
    }

    /// Current SFX volume (0–15).
    #[must_use]
    pub const fn sfx_volume(&self) -> u8 {
        self.sfx_volume
    }

    /// Current music volume (0–15).
    #[must_use]
    pub const fn music_volume(&self) -> u8 {
        self.music_volume
    }

    /// Set both volumes (clamped to 0–15), e.g. from the config file at
    /// startup.  Does not emit a [`MenuResult`]; the caller applies the
    /// values to the audio system itself.
    pub fn set_volumes(&mut self, sfx_volume: u8, music_volume: u8) {
        self.sfx_volume = sfx_volume.min(15);
        self.music_volume = music_volume.min(15);
    }

    /// The Options-page settings.
    #[must_use]
    pub const fn options(&self) -> OptionSettings {
        self.options
    }

    /// Set the Options-page settings (clamped to vanilla ranges), e.g.
    /// from the config file at startup.
    pub fn set_options(&mut self, options: OptionSettings) {
        self.options = options.clamped();
    }

    /// `M_SizeDisplay`: grow (`delta > 0`) or shrink the view by one
    /// `screenblocks` step, as the `=` / `-` keys do during play. Returns
    /// [`MenuResult::ScreenSizeChanged`] when the size actually changed.
    pub fn size_display(&mut self, delta: i32) -> Option<MenuResult> {
        let old = self.options.screenblocks;
        let new = step(old, delta.signum(), MIN_SCREENBLOCKS, MAX_SCREENBLOCKS);
        (new != old).then(|| {
            self.options.screenblocks = new;
            MenuResult::ScreenSizeChanged(new)
        })
    }

    /// Adjust the highlighted slider by `delta` (left = -1, right = +1),
    /// with the slider sound even when it is already at its end.
    ///
    /// Returns the corresponding [`MenuResult`] when the highlighted item
    /// is a volume slider and the value actually changed; `None` otherwise.
    pub fn adjust(&mut self, delta: i32) -> Option<MenuResult> {
        if self.message.is_some() {
            return None;
        }
        let action = self.items().get(self.cursor)?.action;
        if matches!(
            action,
            MenuAction::SfxVolume
                | MenuAction::MusicVolume
                | MenuAction::ScreenSize
                | MenuAction::MouseSensitivity
        ) {
            self.push_sound(SLIDER_SOUND);
        }
        match action {
            MenuAction::SfxVolume => {
                let new = (i32::from(self.sfx_volume) + delta).clamp(0, 15) as u8;
                if new == self.sfx_volume {
                    return None;
                }
                self.sfx_volume = new;
                Some(MenuResult::SfxVolumeChanged(new))
            }
            MenuAction::MusicVolume => {
                let new = (i32::from(self.music_volume) + delta).clamp(0, 15) as u8;
                if new == self.music_volume {
                    return None;
                }
                self.music_volume = new;
                Some(MenuResult::MusicVolumeChanged(new))
            }
            MenuAction::ScreenSize => {
                let old = self.options.screenblocks;
                let new = step(old, delta, MIN_SCREENBLOCKS, MAX_SCREENBLOCKS);
                (new != old).then(|| {
                    self.options.screenblocks = new;
                    MenuResult::ScreenSizeChanged(new)
                })
            }
            MenuAction::MouseSensitivity => {
                let old = self.options.mouse_sensitivity;
                let new = step(old, delta, 0, MAX_MOUSE_SENSITIVITY);
                (new != old).then(|| {
                    self.options.mouse_sensitivity = new;
                    MenuResult::MouseSensitivityChanged(new)
                })
            }
            _ => None,
        }
    }

    /// Open the menu on the Main page, silently (`M_StartControlPanel`).
    /// Does nothing if it is already open.
    pub const fn open(&mut self) {
        if self.active {
            return;
        }
        self.active = true;
        self.go_to(MenuPage::Main);
    }

    /// `currentMenu->lastOn = itemOn`.
    const fn remember_cursor(&mut self) {
        self.last_on[self.page as usize] = self.cursor;
    }

    /// Deactivate the menu silently, dropping any message box or half-typed
    /// save name (`M_ClearMenus`).
    pub fn close(&mut self) {
        self.active = false;
        self.message = None;
        self.save_entry = None;
    }

    /// Escape (`key_menu_activate`): open the menu, or close it from any
    /// page. A message box or a save name being typed takes Escape itself.
    pub fn toggle(&mut self) {
        if self.message.is_some() || self.save_entry.is_some() {
            return;
        }
        if self.active {
            self.remember_cursor();
            self.close();
            self.push_sound(CLOSE_SOUND);
        } else {
            self.open();
            self.push_sound(OPEN_SOUND);
        }
    }

    /// `M_SetupNextMenu`: show `page` with the cursor where it last was.
    const fn go_to(&mut self, page: MenuPage) -> MenuResult {
        self.page = page;
        self.cursor = self.last_on[page as usize];
        MenuResult::PageChange
    }

    /// Whether this is The Ultimate Doom, the only release with four
    /// episodes.
    const fn is_ultimate(&self) -> bool {
        !self.is_doom2 && self.episodes_listed == 4
    }

    /// Where Read This! and F1 lead (`M_Init`'s version hacks): The
    /// Ultimate Doom skips straight to the second page.
    const fn first_help_page(&self) -> MenuPage {
        if self.is_ultimate() {
            MenuPage::ReadThis2
        } else {
            MenuPage::ReadThis1
        }
    }

    const fn toggle_messages(&mut self) -> MenuResult {
        self.options.show_messages = !self.options.show_messages;
        MenuResult::MessagesToggled(self.options.show_messages)
    }

    const fn toggle_detail(&mut self) -> MenuResult {
        self.options.low_detail = !self.options.low_detail;
        MenuResult::DetailToggled(self.options.low_detail)
    }

    /// `M_QuitDOOM`.
    fn ask_quit(&mut self) -> MenuResult {
        let text = message::quit_message(self.is_doom2, self.skull_tic);
        self.start_message(text, Some(MessageRoutine::Quit));
        MenuResult::MessageShown
    }

    /// `M_EndGame`.
    fn ask_end_game(&mut self) -> Option<MenuResult> {
        if !self.usergame {
            self.push_sound(REFUSED_SOUND);
            return None;
        }
        if self.netgame {
            return Some(self.refuse_netgame(crate::strings::NETEND));
        }
        self.start_message(
            crate::tables::deh_string(message::END_GAME_MESSAGE),
            Some(MessageRoutine::EndGame),
        );
        Some(MenuResult::MessageShown)
    }

    /// Say why a network game cannot do what was asked.
    fn refuse_netgame(&mut self, text: &str) -> MenuResult {
        self.start_message(crate::tables::deh_string(text), None);
        MenuResult::MessageShown
    }

    /// Whether the menu is currently active/visible.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// The current menu page.
    #[must_use]
    pub const fn page(&self) -> MenuPage {
        self.page
    }

    /// The current cursor position (index into `items()`).
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// The currently-selected episode (set when the player picks one on the
    /// Episode page, or always 1 for Doom 2).
    #[must_use]
    pub const fn selected_episode(&self) -> u8 {
        self.selected_episode
    }

    /// Skull cursor animation frame: 0 or 1, toggling every `SKULL_TOGGLE_TICS`.
    #[must_use]
    pub const fn skull_frame(&self) -> u8 {
        ((self.skull_tic / SKULL_TOGGLE_TICS) % 2) as u8
    }

    /// Return the items for the current page.
    #[must_use]
    pub fn items(&self) -> &[MenuItem] {
        match self.page {
            MenuPage::Main => {
                if self.is_doom2 {
                    MAIN_ITEMS_DOOM2
                } else {
                    MAIN_ITEMS_DOOM1
                }
            }
            MenuPage::Episode => &EPISODE_ITEMS[..usize::from(self.episodes_listed)],
            MenuPage::Skill => SKILL_ITEMS,
            MenuPage::Load => LOAD_ITEMS,
            MenuPage::Save => SAVE_ITEMS,
            MenuPage::Options => OPTIONS_ITEMS,
            MenuPage::Sound => SOUND_ITEMS,
            MenuPage::ReadThis1 if !self.is_doom2 => READ_THIS_NEXT_ITEMS,
            MenuPage::ReadThis1 | MenuPage::ReadThis2 => READ_THIS_LAST_ITEMS,
        }
    }

    /// Move the cursor up, wrapping, and skipping empty rows.
    pub fn move_up(&mut self) {
        self.move_cursor(|cursor, len| if cursor == 0 { len - 1 } else { cursor - 1 });
    }

    /// Move the cursor down, wrapping, and skipping empty rows.
    pub fn move_down(&mut self) {
        self.move_cursor(|cursor, len| (cursor + 1) % len);
    }

    /// Step the cursor until it lands on a real row, with a sound per step.
    fn move_cursor(&mut self, next: impl Fn(usize, usize) -> usize) {
        if self.message.is_some() || self.save_entry.is_some() {
            return;
        }
        let len = self.items().len();
        if !self.items().iter().any(|i| i.enabled) {
            return;
        }
        let mut cursor = self.cursor.min(len - 1);
        loop {
            cursor = next(cursor, len);
            self.push_sound(MOVE_SOUND);
            if self.items()[cursor].enabled {
                break;
            }
        }
        self.cursor = cursor;
    }

    /// Jump to the next row with this shortcut, wrapping round to the
    /// current one. Case does not matter.
    ///
    /// As in vanilla, this only moves the cursor, and sliders have shortcuts
    /// too.
    pub fn shortcut(&mut self, ch: char) {
        if self.message.is_some() || self.save_entry.is_some() {
            return;
        }
        let ch = ch.to_ascii_lowercase();
        let len = self.items().len();
        let found = (1..=len)
            .map(|offset| (self.cursor + offset) % len)
            .find(|&row| self.items()[row].shortcut == Some(ch));
        if let Some(row) = found {
            self.cursor = row;
            self.push_sound(MOVE_SOUND);
        }
    }

    /// Activate the currently-highlighted item.
    ///
    /// Returns `Some(MenuResult)` if the caller needs to take action
    /// (start game, load, save, quit).  Returns `None` for no-ops,
    /// disabled items and empty Load slots.
    pub fn select(&mut self) -> Option<MenuResult> {
        if self.message.is_some() || self.save_entry.is_some() {
            return None;
        }
        let item = self.items().get(self.cursor)?;
        if !item.enabled {
            return None;
        }
        let action = item.action;
        if let MenuAction::LoadSlot(n) = action
            && self
                .save_names
                .get(usize::from(n))
                .is_none_or(Option::is_none)
        {
            return None;
        }
        self.remember_cursor();
        // Vanilla runs the item, then plays its sound over any the item made.
        let result = self.activate(action);
        if !matches!(
            action,
            MenuAction::SfxVolume
                | MenuAction::MusicVolume
                | MenuAction::ScreenSize
                | MenuAction::MouseSensitivity
        ) {
            self.push_sound(SELECT_SOUND);
        }
        result
    }

    /// The highlighted item's vanilla `routine`.
    fn activate(&mut self, action: MenuAction) -> Option<MenuResult> {
        match action {
            // `M_NewGame`: only New Game leads to these two.
            MenuAction::GoTo(MenuPage::Episode | MenuPage::Skill) if self.netgame => {
                Some(self.refuse_netgame(crate::strings::NEWGAME))
            }
            MenuAction::GoTo(MenuPage::Load) => Some(self.open_load_page()),
            MenuAction::GoTo(MenuPage::Save) => self.open_save_page(),
            MenuAction::GoTo(page) => Some(self.go_to(page)),
            MenuAction::ReadThis => {
                let page = self.first_help_page();
                Some(self.go_to(page))
            }
            MenuAction::FinishReadThis => Some(self.go_to(MenuPage::Main)),
            MenuAction::SelectEpisode(ep) if ep > self.episodes_playable => {
                self.start_message(crate::tables::deh_string(SHAREWARE_EPISODE_MESSAGE), None);
                Some(MenuResult::MessageShown)
            }
            MenuAction::SelectEpisode(ep) => {
                self.selected_episode = ep;
                Some(self.go_to(MenuPage::Skill))
            }
            MenuAction::SelectSkill(4) => {
                let episode = self.selected_episode;
                self.start_message(
                    crate::tables::deh_string(message::NIGHTMARE_MESSAGE),
                    Some(MessageRoutine::Nightmare { episode }),
                );
                Some(MenuResult::MessageShown)
            }
            MenuAction::SelectSkill(sk) => Some(MenuResult::StartGame {
                episode: self.selected_episode,
                skill: sk,
            }),
            MenuAction::LoadSlot(n) => Some(MenuResult::LoadGame(n)),
            MenuAction::SaveSlot(n) => {
                self.start_save_entry(n);
                None
            }
            MenuAction::Quit => Some(self.ask_quit()),
            MenuAction::EndGame => self.ask_end_game(),
            // Enter on a slider moves it right, as in vanilla `M_Responder`.
            MenuAction::SfxVolume
            | MenuAction::MusicVolume
            | MenuAction::ScreenSize
            | MenuAction::MouseSensitivity => self.adjust(1),
            MenuAction::ToggleMessages => Some(self.toggle_messages()),
            MenuAction::ToggleDetail => Some(self.toggle_detail()),
            MenuAction::Noop => None,
        }
    }

    /// Backspace (`key_menu_back`): back to the previous page. The main
    /// menu and The Ultimate Doom's help screen have none, so there it does
    /// nothing.
    pub fn back(&mut self) {
        if self.message.is_some() || self.save_entry.is_some() {
            return;
        }
        self.remember_cursor();
        let previous = match self.page {
            MenuPage::Main => return,
            MenuPage::ReadThis2 if self.is_ultimate() => return,
            MenuPage::Skill if !self.is_doom2 => MenuPage::Episode,
            MenuPage::Sound => MenuPage::Options,
            MenuPage::ReadThis2 => MenuPage::ReadThis1,
            MenuPage::Episode
            | MenuPage::Skill
            | MenuPage::Load
            | MenuPage::Save
            | MenuPage::Options
            | MenuPage::ReadThis1 => MenuPage::Main,
        };
        self.go_to(previous);
        self.push_sound(OPEN_SOUND);
    }

    /// Advance the skull cursor animation by one tic.
    pub const fn tick(&mut self) {
        self.skull_tic = self.skull_tic.wrapping_add(1);
    }
}

// ---------------------------------------------------------------------------
// TitleScreen
// ---------------------------------------------------------------------------

/// Which phase of the title/demo sequence we are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitlePhase {
    /// Showing the title graphic (TITLEPIC).
    Title,
    /// Running a demo playback.
    Demo(u8),
    /// Showing the credits screen (CREDIT).
    Credits,
}

/// Tics the title graphic is shown before transitioning to credits.
const TITLE_DURATION: u32 = 350;

/// Tics the credits graphic is shown before cycling back to the title.
const CREDITS_DURATION: u32 = 200;

/// Title screen attract-mode timing.
///
/// The timer-driven loop currently cycles through `Title -> Credits -> Title`.
/// `Demo(_)` remains representable for future real playback, but normal ticking
/// intentionally stays out of demo phases until that playback path exists.
pub struct TitleScreen {
    /// Current tic in the current phase.
    tic: u32,
    /// Which title screen phase we're in.
    phase: TitlePhase,
}

impl TitleScreen {
    /// Create a new title screen starting at the Title phase.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tic: 0,
            phase: TitlePhase::Title,
        }
    }

    /// Create a title screen starting in a specific phase.
    #[must_use]
    pub const fn from_phase(phase: TitlePhase) -> Self {
        Self { tic: 0, phase }
    }

    /// Advance the title screen by one tic.
    ///
    /// Auto-transitions:
    /// - Title (350 tics) -> Credits
    /// - Demo(n) is expected to be driven externally (demo playback); when
    ///   the demo ends, the caller should call `advance_from_demo()`.
    /// - Credits (200 tics) -> Title
    pub const fn tick(&mut self) {
        self.tic += 1;

        match self.phase {
            TitlePhase::Title => {
                if self.tic >= TITLE_DURATION {
                    self.phase = TitlePhase::Credits;
                    self.tic = 0;
                }
            }
            TitlePhase::Demo(n) => {
                // Demo playback is not timer-driven yet.
                let _ = n; // suppress unused warning
            }
            TitlePhase::Credits => {
                if self.tic >= CREDITS_DURATION {
                    self.advance_after_credits();
                }
            }
        }
    }

    /// Transition from credits to the next phase.
    const fn advance_after_credits(&mut self) {
        self.phase = TitlePhase::Title;
        self.tic = 0;
    }

    /// Called when a demo finishes playback (either naturally or via timeout).
    ///
    /// Transitions: Demo(0) -> Credits, Demo(1) -> Title, Demo(2) -> Credits.
    pub const fn advance_from_demo(&mut self) {
        if let TitlePhase::Demo(n) = self.phase {
            if n % 2 == 0 {
                // Even demos (0, 2) -> Credits
                self.phase = TitlePhase::Credits;
            } else {
                // Odd demos (1) -> Title
                self.phase = TitlePhase::Title;
            }
            self.tic = 0;
        } else {
            // Not in a demo phase; ignore.
        }
    }

    /// The current phase.
    #[must_use]
    pub const fn phase(&self) -> TitlePhase {
        self.phase
    }

    /// Reset to the Title phase (e.g. when returning from gameplay).
    pub const fn reset(&mut self) {
        self.phase = TitlePhase::Title;
        self.tic = 0;
    }

    /// The current tic within the current phase.
    #[must_use]
    pub const fn tic(&self) -> u32 {
        self.tic
    }
}

impl Default for TitleScreen {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // =======================================================================
    // GameMenu: construction and basic state
    // =======================================================================

    #[test]
    fn new_starts_inactive() {
        let menu = GameMenu::new(GameVersion::Doom1);
        assert!(!menu.is_active());
    }

    #[test]
    fn new_doom2_starts_inactive() {
        let menu = GameMenu::new(GameVersion::Doom2);
        assert!(!menu.is_active());
    }

    #[test]
    fn open_activates_menu() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        assert!(menu.is_active());
        assert_eq!(menu.page(), MenuPage::Main);
        assert_eq!(menu.cursor(), 0);
    }

    #[test]
    fn close_deactivates_menu() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.close();
        assert!(!menu.is_active());
    }

    #[test]
    fn open_resets_to_main_page() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        // Navigate away
        menu.select(); // "New Game" -> Episode
        assert_eq!(menu.page(), MenuPage::Episode);
        menu.open();
        assert_eq!(menu.page(), MenuPage::Episode, "already open");
        menu.close();
        menu.open();
        assert_eq!(menu.page(), MenuPage::Main);
        assert_eq!(menu.cursor(), 0);
    }

    // =======================================================================
    // Page item counts
    // =======================================================================

    #[test]
    fn main_page_has_6_items() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        assert_eq!(menu.items().len(), 6);
    }

    #[test]
    fn main_page_doom2_has_5_items() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        assert_eq!(menu.items().len(), 5);
    }

    #[test]
    fn episode_page_has_3_items() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        assert_eq!(menu.page(), MenuPage::Episode);
        assert_eq!(menu.items().len(), 3);
    }

    #[test]
    fn skill_page_has_5_items() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.select(); // SelectEpisode(1) -> Skill
        assert_eq!(menu.page(), MenuPage::Skill);
        assert_eq!(menu.items().len(), 5);
    }

    #[test]
    fn load_page_has_6_items() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 2; // "Load Game"
        menu.select(); // -> Load
        assert_eq!(menu.page(), MenuPage::Load);
        assert_eq!(menu.items().len(), 6);
    }

    #[test]
    fn save_page_has_6_items() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.set_game_status(true, true);
        menu.cursor = 3; // "Save Game"
        menu.select(); // -> Save
        assert_eq!(menu.page(), MenuPage::Save);
        assert_eq!(menu.items().len(), 6);
    }

    #[test]
    fn options_page_has_8_rows() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 1; // "Options"
        menu.select(); // -> Options
        assert_eq!(menu.page(), MenuPage::Options);
        assert_eq!(menu.items().len(), 8);
    }

    // =======================================================================
    // Navigation: move_up / move_down
    // =======================================================================

    #[test]
    fn move_down_increments_cursor() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        assert_eq!(menu.cursor(), 0);
        menu.move_down();
        assert_eq!(menu.cursor(), 1);
    }

    #[test]
    fn move_down_wraps_from_last_to_0() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        let len = menu.items().len();
        for _ in 0..len {
            menu.move_down();
        }
        assert_eq!(menu.cursor(), 0);
    }

    #[test]
    fn move_up_wraps_from_0_to_last() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        assert_eq!(menu.cursor(), 0);
        menu.move_up();
        assert_eq!(menu.cursor(), menu.items().len() - 1);
    }

    #[test]
    fn move_up_decrements_cursor() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.move_down(); // 1
        menu.move_down(); // 2
        menu.move_up(); // 1
        assert_eq!(menu.cursor(), 1);
    }

    #[test]
    fn cursor_stays_in_bounds_main() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        for _ in 0..20 {
            menu.move_down();
        }
        assert!(menu.cursor() < menu.items().len());
    }

    #[test]
    fn cursor_stays_in_bounds_episode() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        for _ in 0..20 {
            menu.move_up();
        }
        assert!(menu.cursor() < menu.items().len());
    }

    #[test]
    fn cursor_stays_in_bounds_skill() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.select(); // -> Skill
        for _ in 0..30 {
            menu.move_down();
        }
        assert!(menu.cursor() < menu.items().len());
    }

    // =======================================================================
    // Navigation: back()
    // =======================================================================

    #[test]
    fn back_from_main_does_nothing() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.back();
        assert!(menu.is_active());
        assert_eq!(menu.page(), MenuPage::Main);
    }

    #[test]
    fn back_from_episode_goes_to_main() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        assert_eq!(menu.page(), MenuPage::Episode);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    #[test]
    fn back_from_skill_goes_to_episode_doom1() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.select(); // -> Skill
        assert_eq!(menu.page(), MenuPage::Skill);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Episode);
    }

    #[test]
    fn back_from_skill_goes_to_main_doom2() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        menu.select(); // -> Skill (skips episode in Doom 2)
        assert_eq!(menu.page(), MenuPage::Skill);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    #[test]
    fn back_from_load_goes_to_main() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 2; // "Load Game"
        menu.select(); // -> Load
        assert_eq!(menu.page(), MenuPage::Load);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    #[test]
    fn back_from_save_goes_to_main() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.set_game_status(true, true);
        menu.cursor = 3; // "Save Game"
        menu.select(); // -> Save
        assert_eq!(menu.page(), MenuPage::Save);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    #[test]
    fn back_from_options_goes_to_main() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 1; // "Options"
        menu.select(); // -> Options
        assert_eq!(menu.page(), MenuPage::Options);
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    // =======================================================================
    // select() results
    // =======================================================================

    #[test]
    fn select_new_game_doom1_goes_to_episode() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        let result = menu.select(); // "New Game" -> Episode
        assert_eq!(result, Some(MenuResult::PageChange));
        assert_eq!(menu.page(), MenuPage::Episode);
    }

    #[test]
    fn select_new_game_doom2_goes_to_skill() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        let result = menu.select(); // "New Game" -> Skill (Doom 2)
        assert_eq!(result, Some(MenuResult::PageChange));
        assert_eq!(menu.page(), MenuPage::Skill);
    }

    #[test]
    fn select_episode_stores_episode_and_goes_to_skill() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.move_down(); // cursor = 1 (Shores of Hell, ep 2)
        let result = menu.select();
        assert_eq!(result, Some(MenuResult::PageChange));
        assert_eq!(menu.page(), MenuPage::Skill);
        assert_eq!(menu.selected_episode(), 2);
    }

    #[test]
    fn select_skill_returns_start_game_with_correct_episode() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.move_down(); // ep 2
        menu.select(); // -> Skill
        let result = menu.select();
        assert_eq!(
            result,
            Some(MenuResult::StartGame {
                episode: 2,
                skill: 2,
            })
        );
    }

    #[test]
    fn select_skill_returns_start_game_episode1() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode
        menu.select(); // ep 1 -> Skill
        let result = menu.select(); // skill 2, the default
        assert_eq!(
            result,
            Some(MenuResult::StartGame {
                episode: 1,
                skill: 2,
            })
        );
    }

    #[test]
    fn select_load_slot_returns_load_game() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 2; // "Load Game"
        menu.select(); // -> Load
        menu.move_down();
        menu.move_down(); // slot 3 (index 2)
        assert_eq!(menu.select(), None, "empty slot");
        menu.set_save_names([const { Some(String::new()) }; SAVE_SLOTS]);
        let result = menu.select();
        assert_eq!(result, Some(MenuResult::LoadGame(2)));
    }

    #[test]
    fn select_save_slot_returns_save_game() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.set_game_status(true, true);
        menu.cursor = 3; // "Save Game"
        menu.select(); // -> Save
        menu.move_down(); // slot 2 (index 1)
        assert_eq!(menu.select(), None, "asks for a name first");
        menu.save_name_key(SaveNameKey::Char('a'), 0);
        let result = menu.save_name_key(SaveNameKey::Enter, 0);
        assert_eq!(result, Some(MenuResult::SaveGame(1)));
    }

    #[test]
    fn select_quit_returns_quit() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 5; // "Quit Game"
        let result = menu.select();
        assert_eq!(result, Some(MenuResult::MessageShown));
        assert!(menu.message_needs_input());
        let outcome = menu.message_key(MenuKey::Yes);
        assert!(matches!(
            outcome,
            MessageKeyOutcome::Dismissed(Some(MenuResult::Quit { .. }))
        ));
    }

    #[test]
    fn select_noop_returns_none() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 1; // "Options"
        menu.select(); // -> Options page
        menu.cursor = 4; // an empty row
        let result = menu.select();
        assert!(result.is_none());
    }

    #[test]
    fn select_disabled_item_returns_none() {
        // We cannot easily create disabled items in the static arrays,
        // but we can test the code path by verifying the logic:
        // If we set cursor out of bounds, select returns None.
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 99; // out of bounds
        let result = menu.select();
        assert!(result.is_none());
    }

    // =======================================================================
    // Doom 2 mode
    // =======================================================================

    #[test]
    fn doom2_new_game_goes_directly_to_skill() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        let result = menu.select();
        assert_eq!(result, Some(MenuResult::PageChange));
        assert_eq!(menu.page(), MenuPage::Skill);
    }

    #[test]
    fn doom2_selected_episode_always_1() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        assert_eq!(menu.selected_episode(), 1);
        menu.select(); // -> Skill
        let result = menu.select(); // skill 2, the default
        assert_eq!(
            result,
            Some(MenuResult::StartGame {
                episode: 1,
                skill: 2,
            })
        );
    }

    #[test]
    fn doom2_back_from_skill_goes_to_main() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        menu.select(); // -> Skill
        menu.back();
        assert_eq!(menu.page(), MenuPage::Main);
    }

    // =======================================================================
    // Skull animation
    // =======================================================================

    #[test]
    fn skull_frame_starts_at_0() {
        let menu = GameMenu::new(GameVersion::Doom1);
        assert_eq!(menu.skull_frame(), 0);
    }

    #[test]
    fn skull_frame_toggles_every_8_tics() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        // Frames 0-7: skull_frame = 0
        for _ in 0..SKULL_TOGGLE_TICS {
            assert_eq!(menu.skull_frame(), 0);
            menu.tick();
        }
        // Frames 8-15: skull_frame = 1
        for _ in 0..SKULL_TOGGLE_TICS {
            assert_eq!(menu.skull_frame(), 1);
            menu.tick();
        }
        // Frames 16-23: skull_frame = 0 again
        assert_eq!(menu.skull_frame(), 0);
    }

    #[test]
    fn tick_advances_skull_tic() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        assert_eq!(menu.skull_tic, 0);
        menu.tick();
        assert_eq!(menu.skull_tic, 1);
        menu.tick();
        assert_eq!(menu.skull_tic, 2);
    }

    // =======================================================================
    // Edge cases
    // =======================================================================

    #[test]
    fn multiple_episode_selections_update_correctly() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.select(); // -> Episode

        // Select episode 1
        menu.select(); // ep 1 -> Skill
        assert_eq!(menu.selected_episode(), 1);

        // Go back and choose ep 3
        menu.back(); // -> Episode
        menu.move_down();
        menu.move_down(); // cursor 2 (Inferno, ep 3)
        menu.select(); // ep 3 -> Skill
        assert_eq!(menu.selected_episode(), 3);
    }

    #[test]
    fn open_close_open_preserves_doom2_mode() {
        let mut menu = GameMenu::new(GameVersion::Doom2);
        menu.open();
        menu.close();
        menu.open();
        assert!(menu.is_doom2);
        // Verify Doom 2 behavior still works
        let result = menu.select(); // -> Skill
        assert_eq!(result, Some(MenuResult::PageChange));
        assert_eq!(menu.page(), MenuPage::Skill);
    }

    #[test]
    fn main_menu_labels_are_correct() {
        let _menu = GameMenu::new(GameVersion::Doom1);
        let items = MAIN_ITEMS_DOOM1;
        assert_eq!(items[0].label, "New Game");
        assert_eq!(items[1].label, "Options");
        assert_eq!(items[2].label, "Load Game");
        assert_eq!(items[3].label, "Save Game");
        assert_eq!(items[4].label, "Read This!");
        assert_eq!(items[5].label, "Quit Game");
    }

    #[test]
    fn episode_labels_are_correct() {
        assert_eq!(EPISODE_ITEMS[0].label, "Knee-Deep in the Dead");
        assert_eq!(EPISODE_ITEMS[1].label, "The Shores of Hell");
        assert_eq!(EPISODE_ITEMS[2].label, "Inferno");
    }

    #[test]
    fn skill_labels_are_correct() {
        assert_eq!(SKILL_ITEMS[0].label, "I'm too young to die");
        assert_eq!(SKILL_ITEMS[1].label, "Hey, not too rough");
        assert_eq!(SKILL_ITEMS[2].label, "Hurt me plenty");
        assert_eq!(SKILL_ITEMS[3].label, "Ultra-Violence");
        assert_eq!(SKILL_ITEMS[4].label, "Nightmare!");
    }

    #[test]
    fn load_items_have_correct_slots() {
        for (i, item) in LOAD_ITEMS.iter().enumerate() {
            assert_eq!(item.action, MenuAction::LoadSlot(i as u8));
        }
    }

    #[test]
    fn save_items_have_correct_slots() {
        for (i, item) in SAVE_ITEMS.iter().enumerate() {
            assert_eq!(item.action, MenuAction::SaveSlot(i as u8));
        }
    }

    #[test]
    fn all_main_items_enabled() {
        for item in MAIN_ITEMS_DOOM1 {
            assert!(item.enabled);
        }
        for item in MAIN_ITEMS_DOOM2 {
            assert!(item.enabled);
        }
    }

    #[test]
    fn select_all_skill_levels() {
        for skill in 0..5u8 {
            let mut menu = GameMenu::new(GameVersion::Doom1);
            menu.open();
            menu.select(); // -> Episode
            menu.select(); // ep 1 -> Skill
            menu.cursor = skill as usize;
            let mut result = menu.select();
            if skill == 4 {
                // Nightmare asks first (`M_VerifyNightmare`).
                assert_eq!(result, Some(MenuResult::MessageShown));
                result = match menu.message_key(MenuKey::Yes) {
                    MessageKeyOutcome::Dismissed(r) => r,
                    MessageKeyOutcome::Ignored => None,
                };
            }
            assert_eq!(result, Some(MenuResult::StartGame { episode: 1, skill }));
        }
    }

    #[test]
    fn select_all_load_slots() {
        for slot in 0..6u8 {
            let mut menu = GameMenu::new(GameVersion::Doom1);
            menu.open();
            menu.set_save_names([const { Some(String::new()) }; SAVE_SLOTS]);
            menu.cursor = 2; // "Load Game"
            menu.select(); // -> Load
            menu.cursor = slot as usize;
            let result = menu.select();
            assert_eq!(result, Some(MenuResult::LoadGame(slot)));
        }
    }

    #[test]
    fn select_all_save_slots() {
        for slot in 0..6u8 {
            let mut menu = GameMenu::new(GameVersion::Doom1);
            menu.open();
            menu.set_game_status(true, true);
            menu.cursor = 3; // "Save Game"
            menu.select(); // -> Save
            menu.cursor = slot as usize;
            menu.select();
            menu.save_name_key(SaveNameKey::Char('a'), 0);
            let result = menu.save_name_key(SaveNameKey::Enter, 0);
            assert_eq!(result, Some(MenuResult::SaveGame(slot)));
        }
    }

    #[test]
    fn select_all_episodes() {
        for ep_idx in 0..3u8 {
            let mut menu = GameMenu::new(GameVersion::Doom1);
            menu.open();
            menu.select(); // -> Episode
            menu.cursor = ep_idx as usize;
            menu.select(); // -> Skill
            assert_eq!(menu.selected_episode(), ep_idx + 1);
            assert_eq!(menu.page(), MenuPage::Skill);
        }
    }

    // =======================================================================
    // TitleScreen
    // =======================================================================

    #[test]
    fn title_screen_starts_at_title() {
        let ts = TitleScreen::new();
        assert_eq!(ts.phase(), TitlePhase::Title);
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn title_screen_default_starts_at_title() {
        let ts = TitleScreen::default();
        assert_eq!(ts.phase(), TitlePhase::Title);
    }

    #[test]
    fn title_phase_lasts_350_tics() {
        let mut ts = TitleScreen::new();
        for _ in 0..349 {
            ts.tick();
            assert_eq!(ts.phase(), TitlePhase::Title);
        }
        ts.tick(); // tic 350
        assert_eq!(ts.phase(), TitlePhase::Credits);
    }

    #[test]
    fn title_transitions_to_credits() {
        let mut ts = TitleScreen::new();
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }
        assert_eq!(ts.phase(), TitlePhase::Credits);
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn credits_phase_lasts_200_tics() {
        let mut ts = TitleScreen::new();
        // Title -> Credits
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }
        assert_eq!(ts.phase(), TitlePhase::Credits);
        // Credits lasts 200 tics
        for _ in 0..199 {
            ts.tick();
            assert_eq!(ts.phase(), TitlePhase::Credits);
        }
        ts.tick(); // tic 200
        assert_eq!(ts.phase(), TitlePhase::Title);
    }

    #[test]
    fn demo_0_advances_to_credits() {
        let mut ts = TitleScreen::new();
        ts.phase = TitlePhase::Demo(0);
        ts.advance_from_demo();
        assert_eq!(ts.phase(), TitlePhase::Credits);
    }

    #[test]
    fn demo_1_advances_to_title() {
        let mut ts = TitleScreen::new();
        ts.phase = TitlePhase::Demo(1);
        ts.advance_from_demo();
        assert_eq!(ts.phase(), TitlePhase::Title);
    }

    #[test]
    fn reset_goes_back_to_title() {
        let mut ts = TitleScreen::new();
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }
        assert_eq!(ts.phase(), TitlePhase::Credits);
        ts.reset();
        assert_eq!(ts.phase(), TitlePhase::Title);
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn tic_returns_current_tic() {
        let mut ts = TitleScreen::new();
        assert_eq!(ts.tic(), 0);
        ts.tick();
        assert_eq!(ts.tic(), 1);
        ts.tick();
        assert_eq!(ts.tic(), 2);
    }

    #[test]
    fn title_screen_cycles_through_phases() {
        let mut ts = TitleScreen::new();

        // Phase 1: Title
        assert_eq!(ts.phase(), TitlePhase::Title);
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }

        // Phase 2: Credits
        assert_eq!(ts.phase(), TitlePhase::Credits);
        for _ in 0..CREDITS_DURATION {
            ts.tick();
        }

        // Phase 3: Title (cycle complete)
        assert_eq!(ts.phase(), TitlePhase::Title);
    }

    #[test]
    fn reset_from_credits() {
        let mut ts = TitleScreen::new();
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }
        assert_eq!(ts.phase(), TitlePhase::Credits);
        ts.reset();
        assert_eq!(ts.phase(), TitlePhase::Title);
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn advance_from_demo_noop_when_not_in_demo() {
        let mut ts = TitleScreen::new();
        ts.advance_from_demo(); // should be no-op (we're in Title)
        assert_eq!(ts.phase(), TitlePhase::Title);
    }

    #[test]
    fn demo_2_advances_to_credits() {
        let mut ts = TitleScreen::new();
        // Force phase to Demo(2) for testing
        ts.phase = TitlePhase::Demo(2);
        ts.tic = 0;
        ts.advance_from_demo();
        assert_eq!(ts.phase(), TitlePhase::Credits);
    }

    #[test]
    fn tic_resets_on_phase_transition() {
        let mut ts = TitleScreen::new();
        for _ in 0..TITLE_DURATION {
            ts.tick();
        }
        // Just transitioned to Credits
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn timer_driven_title_loop_never_enters_demo_phase() {
        let mut ts = TitleScreen::new();
        for _ in 0..(TITLE_DURATION + CREDITS_DURATION + TITLE_DURATION) {
            ts.tick();
            assert!(
                !matches!(ts.phase(), TitlePhase::Demo(_)),
                "timer-driven title loop should stay out of demo phases until playback exists"
            );
        }
    }

    #[test]
    fn select_out_of_bounds_item_returns_none() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.cursor = 999;
        assert_eq!(menu.select(), None);
    }

    #[test]
    fn title_screen_from_phase_sets_state() {
        let ts = TitleScreen::from_phase(TitlePhase::Credits);
        assert_eq!(ts.phase(), TitlePhase::Credits);
        assert_eq!(ts.tic(), 0);
    }

    #[test]
    fn title_screen_demo_phase_tick_does_not_transition() {
        let mut ts = TitleScreen::from_phase(TitlePhase::Demo(1));
        for _ in 0..1000 {
            ts.tick();
        }
        assert_eq!(ts.phase(), TitlePhase::Demo(1));
        assert_eq!(ts.tic(), 1000);
    }

    #[test]
    fn ultimate_lists_four_episodes() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        assert_eq!(EPISODE_ITEMS.len(), 4);
        menu.select(); // -> Episode
        assert_eq!(menu.items().len(), 3, "registered default");
        menu.set_episodes(4);
        assert_eq!(menu.items().len(), 4);
        menu.move_up(); // wraps to the last item
        assert_eq!(menu.items()[menu.cursor()].label, "Thy Flesh Consumed");
        menu.select(); // SelectEpisode(4) -> Skill
        assert_eq!(menu.page(), MenuPage::Skill);
        let result = menu.select();
        assert_eq!(
            result,
            Some(MenuResult::StartGame {
                episode: 4,
                skill: 2
            })
        );
        // Shrinking the list keeps the cursor on a listed item.
        menu.back();
        assert_eq!(menu.page(), MenuPage::Episode);
        menu.move_up();
        menu.set_episodes(3);
        assert!(menu.cursor() < 3);
    }

    #[test]
    fn shareware_locks_episodes_two_and_three() {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.set_episodes(1);
        menu.open();
        menu.select(); // -> Episode
        assert_eq!(menu.items().len(), 3);
        menu.move_down();
        assert_eq!(menu.select(), Some(MenuResult::MessageShown));
        assert_eq!(menu.message(), Some(SHAREWARE_EPISODE_MESSAGE));
        assert_eq!(
            menu.message_key(MenuKey::Other),
            MessageKeyOutcome::Dismissed(None)
        );
        assert!(!menu.is_active());
        menu.open();
        menu.select(); // -> Episode
        assert_eq!(menu.page(), MenuPage::Episode);
        menu.move_up(); // back from the locked episode
        menu.select();
        assert_eq!(menu.page(), MenuPage::Skill);
        assert!(!menu.is_doom2());
        menu.set_episodes(0);
        menu.set_episodes(9);
    }
}
