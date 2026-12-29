//! Save slots as the menu sees them: the names on the Load and Save pages
//! (`savegamestrings[]`), typing a name (`saveStringEnter`) and the
//! quicksave slot (`quickSaveSlot`).

use crate::prelude::*;

use super::sound::{OPEN_SOUND, REFUSED_SOUND};
use super::{GameMenu, MAX_GAMMA, MenuPage, MenuResult, MessageRoutine, message};

/// Slots on the Load and Save pages (`load_end`).
pub const SAVE_SLOTS: usize = 6;
/// Longest save name: `SAVESTRINGSIZE` (24) less its terminator.
pub const SAVE_NAME_LEN: usize = 23;
/// Typing stops once the name is this wide: `(SAVESTRINGSIZE - 2) * 8`.
pub const SAVE_NAME_WIDTH: i32 = 176;

/// `quickSaveSlot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickSlot {
    /// No slot yet (`-1`).
    Unset,
    /// Quicksave opened the Save page, so the next save picks the slot
    /// (`-2`). As in vanilla, backing out of the page does not cancel this.
    Picking,
    /// Quicksave and quickload use this slot.
    Slot(u8),
}

impl QuickSlot {
    /// `M_DoSave`: a finished save to `slot` settles a pending pick.
    #[must_use]
    pub const fn after_save(self, slot: u8) -> Self {
        match self {
            Self::Picking => Self::Slot(slot),
            other => other,
        }
    }
}

/// A key typed while a save name is being entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveNameKey {
    /// Any typed character; ones the HU font lacks are ignored.
    Char(char),
    /// Delete the last character.
    Backspace,
    /// Save under this name (does nothing for an empty one).
    Enter,
    /// Put the old name back.
    Escape,
}

/// The slot being named, and what it was called before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SaveEntry {
    slot: u8,
    old: Option<String>,
}

impl GameMenu {
    /// `M_ReadSaveStrings`: the names of the saves on disk, `None` for an
    /// empty slot. The caller refreshes them whenever the menu lands on the
    /// Load or Save page.
    pub fn set_save_names(&mut self, names: [Option<String>; SAVE_SLOTS]) {
        self.save_names = names;
    }

    /// The text shown for a slot: its name, or `EMPTYSTRING`.
    #[must_use]
    pub fn save_name(&self, slot: usize) -> &str {
        self.save_names
            .get(slot)
            .and_then(Option::as_deref)
            .unwrap_or_else(|| crate::tables::deh_string(crate::strings::EMPTYSTRING))
    }

    /// The slot whose name is being typed, if any.
    #[must_use]
    pub fn naming_slot(&self) -> Option<u8> {
        self.save_entry.as_ref().map(|e| e.slot)
    }

    /// The quicksave slot.
    #[must_use]
    pub const fn quick_slot(&self) -> QuickSlot {
        self.quick_slot
    }

    /// `M_SaveSelect`: start typing a name for `slot`. An empty slot starts
    /// blank, a used one from its old name.
    pub(super) fn start_save_entry(&mut self, slot: u8) {
        let Some(name) = self.save_names.get_mut(usize::from(slot)) else {
            return;
        };
        let old = name.clone();
        name.get_or_insert_with(String::new);
        self.save_entry = Some(SaveEntry { slot, old });
    }

    /// The `saveStringEnter` half of `M_Responder`. `width` is the name's
    /// current width in HU font pixels (`M_StringWidth`), which only the
    /// caller can measure.
    ///
    /// Enter on a non-empty name closes the menu and returns
    /// [`MenuResult::SaveGame`].
    pub fn save_name_key(&mut self, key: SaveNameKey, width: i32) -> Option<MenuResult> {
        let entry = self.save_entry.as_ref()?;
        let slot = entry.slot;
        let name = self.save_names.get_mut(usize::from(slot))?;
        match key {
            SaveNameKey::Backspace => {
                if let Some(text) = name {
                    text.pop();
                }
                None
            }
            SaveNameKey::Escape => {
                *name = self.save_entry.take().and_then(|e| e.old);
                None
            }
            SaveNameKey::Enter => {
                self.save_entry = None;
                if name.as_ref().is_none_or(String::is_empty) {
                    return None;
                }
                Some(self.do_save(slot))
            }
            SaveNameKey::Char(ch) => {
                let ch = ch.to_ascii_uppercase();
                let text = name.get_or_insert_with(String::new);
                // ' ' plus the HU font, `HU_FONTSTART` to `HU_FONTEND`.
                if (' '..='_').contains(&ch)
                    && text.len() < SAVE_NAME_LEN
                    && width < SAVE_NAME_WIDTH
                {
                    text.push(ch);
                }
                None
            }
        }
    }

    /// `M_DoSave`.
    pub(super) fn do_save(&mut self, slot: u8) -> MenuResult {
        self.close();
        self.quick_slot = self.quick_slot.after_save(slot);
        MenuResult::SaveGame(slot)
    }

    /// `M_LoadGame`: the Load page, or why there is none.
    pub(super) fn open_load_page(&mut self) -> MenuResult {
        if self.netgame {
            return self.refuse_netgame(crate::strings::LOADNET);
        }
        self.go_to(MenuPage::Load)
    }

    /// `M_SaveGame`: the Save page, or why there is none.
    pub(super) fn open_save_page(&mut self) -> Option<MenuResult> {
        if !self.usergame {
            self.start_message(crate::tables::deh_string(message::SAVE_DEAD_MESSAGE), None);
            return Some(MenuResult::MessageShown);
        }
        if !self.in_level {
            return None;
        }
        Some(self.go_to(MenuPage::Save))
    }

    /// `M_QuickSave`: ask to overwrite the quicksave slot, or open the Save
    /// page to pick one.
    pub(super) fn quick_save(&mut self) -> Option<MenuResult> {
        if !self.usergame {
            self.push_sound(REFUSED_SOUND);
            return None;
        }
        if !self.in_level {
            return None;
        }
        let QuickSlot::Slot(slot) = self.quick_slot else {
            self.open();
            self.quick_slot = QuickSlot::Picking;
            return Some(self.go_to(MenuPage::Save));
        };
        Some(self.ask_about_slot(
            crate::strings::QSPROMPT,
            slot,
            MessageRoutine::QuickSave { slot },
        ))
    }

    /// `M_QuickLoad`: ask to load the quicksave slot, or say there is none.
    pub(super) fn quick_load(&mut self) -> MenuResult {
        if self.netgame {
            return self.refuse_netgame(crate::strings::QLOADNET);
        }
        let QuickSlot::Slot(slot) = self.quick_slot else {
            self.start_message(crate::tables::deh_string(crate::strings::QSAVESPOT), None);
            return MenuResult::MessageShown;
        };
        self.ask_about_slot(
            crate::strings::QLPROMPT,
            slot,
            MessageRoutine::QuickLoad { slot },
        )
    }

    fn ask_about_slot(&mut self, format: &str, slot: u8, routine: MessageRoutine) -> MenuResult {
        let name = self.save_name(usize::from(slot));
        let text = crate::tables::deh_string(format).replacen("%s", name, 1);
        self.start_message(text, Some(routine));
        MenuResult::MessageShown
    }
}

/// A function key `M_Responder` handles while the menu is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuHotkey {
    /// F1 (`key_menu_help`): the first help screen.
    Help,
    /// F2 (`key_menu_save`): the Save page.
    Save,
    /// F3 (`key_menu_load`): the Load page.
    Load,
    /// F4 (`key_menu_volume`): the Sound Volume page.
    Volume,
    /// F5 (`key_menu_detail`): toggle graphic detail.
    Detail,
    /// F6 (`key_menu_qsave`).
    QuickSave,
    /// F7 (`key_menu_endgame`).
    EndGame,
    /// F8 (`key_menu_messages`): toggle HUD messages.
    Messages,
    /// F9 (`key_menu_qload`).
    QuickLoad,
    /// F10 (`key_menu_quit`).
    Quit,
    /// F11 (`key_menu_gamma`): the next gamma correction level.
    Gamma,
}

impl MenuHotkey {
    /// The hotkey on function key `number` (1 for F1), if it has one.
    #[must_use]
    pub const fn from_function_key(number: u8) -> Option<Self> {
        Some(match number {
            1 => Self::Help,
            2 => Self::Save,
            3 => Self::Load,
            4 => Self::Volume,
            5 => Self::Detail,
            6 => Self::QuickSave,
            7 => Self::EndGame,
            8 => Self::Messages,
            9 => Self::QuickLoad,
            10 => Self::Quit,
            11 => Self::Gamma,
            _ => return None,
        })
    }
}

impl GameMenu {
    /// The function keys of `M_Responder`. Does nothing while the menu or a
    /// message box is up.
    pub fn hotkey(&mut self, key: MenuHotkey) -> Option<MenuResult> {
        if self.active {
            return None;
        }
        if key != MenuHotkey::Gamma {
            self.push_sound(OPEN_SOUND);
        }
        match key {
            MenuHotkey::Help => {
                self.open();
                let page = self.first_help_page();
                Some(self.go_to(page))
            }
            MenuHotkey::Save => {
                self.open();
                self.open_save_page()
            }
            MenuHotkey::Load => {
                self.open();
                Some(self.open_load_page())
            }
            MenuHotkey::Volume => {
                self.open();
                let result = self.go_to(MenuPage::Sound);
                // Unlike the other keys, F4 ignores `lastOn`.
                self.cursor = 0;
                Some(result)
            }
            MenuHotkey::Detail => Some(self.toggle_detail()),
            MenuHotkey::QuickSave => self.quick_save(),
            MenuHotkey::EndGame => self.ask_end_game(),
            MenuHotkey::Messages => Some(self.toggle_messages()),
            MenuHotkey::QuickLoad => Some(self.quick_load()),
            MenuHotkey::Quit => Some(self.ask_quit()),
            MenuHotkey::Gamma => {
                let level = &mut self.options.gamma;
                *level = if *level >= MAX_GAMMA { 0 } else { *level + 1 };
                Some(MenuResult::GammaChanged(*level))
            }
        }
    }
}
