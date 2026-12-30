//! Save names, quicksave and quickload, the function keys and Read This!.

use super::saves::{SAVE_NAME_LEN, SAVE_NAME_WIDTH};
use super::*;
use crate::strings::{QSAVESPOT, SAVEDEAD};

/// A game in progress with "HANGAR" saved in slot 1.
fn playing() -> GameMenu {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_game_status(true, true);
    let mut names = [const { None }; SAVE_SLOTS];
    names[1] = Some("HANGAR".to_string());
    menu.set_save_names(names);
    menu
}

fn type_name(menu: &mut GameMenu, name: &str) {
    for ch in name.chars() {
        assert_eq!(menu.save_name_key(SaveNameKey::Char(ch), 0), None);
    }
}

/// Quicksave into `slot` for the first time.
fn pick_quick_slot(menu: &mut GameMenu, slot: usize) {
    assert_eq!(
        menu.hotkey(MenuHotkey::QuickSave),
        Some(MenuResult::PageChange)
    );
    menu.cursor = slot;
    menu.select();
    type_name(menu, "x");
    assert!(menu.save_name_key(SaveNameKey::Enter, 0).is_some());
}

#[test]
fn first_quicksave_opens_the_save_page_and_the_save_picks_the_slot() {
    let mut menu = playing();
    assert_eq!(menu.quick_slot(), QuickSlot::Unset);
    pick_quick_slot(&mut menu, 3);
    assert_eq!(menu.quick_slot(), QuickSlot::Slot(3));
    assert!(!menu.is_active());
    assert_eq!(menu.save_name(3), "X");
}

#[test]
fn later_quicksaves_ask_with_the_slot_name() {
    let mut menu = playing();
    pick_quick_slot(&mut menu, 1);
    assert_eq!(
        menu.hotkey(MenuHotkey::QuickSave),
        Some(MenuResult::MessageShown)
    );
    assert_eq!(
        menu.message(),
        Some("quicksave over your game named\n\n'HANGARX'?\n\npress y or n.")
    );
    assert_eq!(
        menu.message_key(MenuKey::No),
        MessageKeyOutcome::Dismissed(None)
    );
    menu.hotkey(MenuHotkey::QuickSave);
    assert_eq!(
        menu.message_key(MenuKey::Yes),
        MessageKeyOutcome::Dismissed(Some(MenuResult::SaveGame(1)))
    );
    assert!(!menu.is_active());
}

#[test]
fn quickload_asks_with_the_slot_name() {
    let mut menu = playing();
    pick_quick_slot(&mut menu, 1);
    menu.hotkey(MenuHotkey::QuickLoad);
    assert_eq!(
        menu.message(),
        Some("do you want to quickload the game named\n\n'HANGARX'?\n\npress y or n.")
    );
    assert_eq!(
        menu.message_key(MenuKey::Yes),
        MessageKeyOutcome::Dismissed(Some(MenuResult::LoadGame(1)))
    );
}

#[test]
fn quickload_without_a_slot_says_so() {
    let mut menu = playing();
    menu.hotkey(MenuHotkey::QuickLoad);
    assert_eq!(menu.message(), Some(QSAVESPOT));
    assert!(!menu.message_needs_input());
    // A quicksave that was never finished is still no slot.
    menu.message_key(MenuKey::Other);
    menu.hotkey(MenuHotkey::QuickSave);
    menu.toggle();
    menu.hotkey(MenuHotkey::QuickLoad);
    assert_eq!(menu.message(), Some(QSAVESPOT));
}

#[test]
fn an_abandoned_quicksave_makes_the_next_normal_save_the_quick_slot() {
    let mut menu = playing();
    menu.hotkey(MenuHotkey::QuickSave);
    menu.toggle();
    assert_eq!(menu.quick_slot(), QuickSlot::Picking);
    menu.hotkey(MenuHotkey::Save);
    menu.cursor = 1;
    menu.select();
    menu.save_name_key(SaveNameKey::Enter, 0);
    assert_eq!(menu.quick_slot(), QuickSlot::Slot(1));
}

#[test]
fn a_normal_save_does_not_move_the_quick_slot() {
    let mut menu = playing();
    pick_quick_slot(&mut menu, 3);
    menu.hotkey(MenuHotkey::Save);
    menu.cursor = 1;
    menu.select();
    menu.save_name_key(SaveNameKey::Enter, 0);
    assert_eq!(menu.quick_slot(), QuickSlot::Slot(3));
}

#[test]
fn quicksave_needs_a_game_in_a_level() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    assert_eq!(menu.hotkey(MenuHotkey::QuickSave), None);
    assert_eq!(menu.take_sounds(), [OPEN_SOUND, REFUSED_SOUND]);
    menu.set_game_status(true, false);
    assert_eq!(menu.hotkey(MenuHotkey::QuickSave), None);
    assert!(!menu.is_active());
    assert_eq!(menu.quick_slot(), QuickSlot::Unset);
}

#[test]
fn names_are_upper_case_hu_font_text_of_limited_length_and_width() {
    let mut menu = playing();
    menu.hotkey(MenuHotkey::Save);
    menu.select(); // slot 0, empty
    assert_eq!(menu.naming_slot(), Some(0));
    assert_eq!(menu.save_name(0), "", "an empty slot starts blank");
    type_name(&mut menu, "e1 é{~ok_");
    assert_eq!(menu.save_name(0), "E1 OK_");
    menu.save_name_key(SaveNameKey::Char('z'), SAVE_NAME_WIDTH);
    assert_eq!(menu.save_name(0), "E1 OK_", "too wide");
    type_name(&mut menu, &"i".repeat(40));
    assert_eq!(menu.save_name(0).len(), SAVE_NAME_LEN);
    menu.save_name_key(SaveNameKey::Backspace, 0);
    assert_eq!(menu.save_name(0).len(), SAVE_NAME_LEN - 1);
}

#[test]
fn escape_restores_the_old_name_and_stays_on_the_page() {
    let mut menu = playing();
    menu.hotkey(MenuHotkey::Save);
    menu.cursor = 1;
    menu.select();
    type_name(&mut menu, " two");
    // The rest of the menu is deaf while typing.
    menu.move_down();
    menu.back();
    menu.toggle();
    assert_eq!(menu.select(), None);
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Save, 1));
    assert_eq!(menu.save_name(1), "HANGAR TWO");
    menu.save_name_key(SaveNameKey::Escape, 0);
    assert_eq!(menu.save_name(1), "HANGAR");
    assert_eq!(menu.naming_slot(), None);
    assert_eq!(menu.page(), MenuPage::Save);
}

#[test]
fn enter_on_an_empty_name_saves_nothing() {
    let mut menu = playing();
    menu.hotkey(MenuHotkey::Save);
    menu.select();
    assert_eq!(menu.save_name_key(SaveNameKey::Enter, 0), None);
    assert_eq!(menu.naming_slot(), None);
    assert!(menu.is_active());
    assert_eq!(menu.save_name_key(SaveNameKey::Char('a'), 0), None);
}

#[test]
fn empty_slots_read_empty_slot() {
    let menu = playing();
    assert_eq!(menu.save_name(0), "empty slot");
    assert_eq!(menu.save_name(1), "HANGAR");
    assert_eq!(menu.save_name(99), "empty slot");
}

#[test]
fn function_keys_map_to_the_vanilla_hotkeys() {
    let keys: Vec<_> = (0..=12).map(MenuHotkey::from_function_key).collect();
    assert_eq!(keys[1], Some(MenuHotkey::Help));
    assert_eq!(keys[6], Some(MenuHotkey::QuickSave));
    assert_eq!(keys[9], Some(MenuHotkey::QuickLoad));
    assert_eq!(keys[10], Some(MenuHotkey::Quit));
    assert_eq!(keys[11], Some(MenuHotkey::Gamma));
    assert_eq!((keys[0], keys[12]), (None, None));
}

#[test]
fn f11_cycles_the_gamma_level_without_a_sound() {
    let mut menu = playing();
    let _ = menu.take_sounds();
    for level in [1, 2, 3, 4, 0, 1] {
        assert_eq!(
            menu.hotkey(MenuHotkey::Gamma),
            Some(MenuResult::GammaChanged(level))
        );
        assert_eq!(menu.options().gamma, level);
    }
    assert!(!menu.is_active());
    assert_eq!(menu.take_sounds(), [""; 0]);
    menu.open();
    assert_eq!(menu.hotkey(MenuHotkey::Gamma), None, "not from the menu");
}

#[test]
fn hotkeys_open_their_pages_and_toggle_their_settings() {
    let mut menu = playing();
    for (key, page) in [
        (MenuHotkey::Save, MenuPage::Save),
        (MenuHotkey::Load, MenuPage::Load),
        (MenuHotkey::Volume, MenuPage::Sound),
    ] {
        assert_eq!(menu.hotkey(key), Some(MenuResult::PageChange));
        assert_eq!(menu.page(), page);
        assert_eq!(menu.hotkey(MenuHotkey::Quit), None, "menu is open");
        menu.close();
    }
    assert_eq!(
        menu.hotkey(MenuHotkey::Detail),
        Some(MenuResult::DetailToggled(true))
    );
    assert_eq!(
        menu.hotkey(MenuHotkey::Messages),
        Some(MenuResult::MessagesToggled(false))
    );
    assert!(!menu.is_active());
    menu.hotkey(MenuHotkey::EndGame);
    assert_eq!(menu.message(), Some(message::END_GAME_MESSAGE));

    let mut title = GameMenu::new(GameVersion::Doom1);
    title.hotkey(MenuHotkey::Save);
    assert_eq!(title.message(), Some(SAVEDEAD));
}

#[test]
fn doom1_reads_two_help_pages_then_returns_to_the_main_menu() {
    let mut menu = playing();
    menu.open();
    menu.cursor = 4;
    assert_eq!(menu.items()[4].label, "Read This!");
    menu.select();
    assert_eq!(menu.page(), MenuPage::ReadThis1);
    menu.select();
    assert_eq!(menu.page(), MenuPage::ReadThis2);
    menu.back();
    assert_eq!(menu.page(), MenuPage::ReadThis1);
    menu.back();
    assert_eq!(menu.page(), MenuPage::Main);
    menu.close();
    menu.hotkey(MenuHotkey::Help);
    assert_eq!(menu.page(), MenuPage::ReadThis1);
    menu.select();
    menu.select();
    assert_eq!(menu.page(), MenuPage::Main);
}

#[test]
fn ultimate_doom_has_one_help_page_with_no_way_back() {
    let mut menu = playing();
    menu.set_episodes(4);
    menu.hotkey(MenuHotkey::Help);
    assert_eq!(menu.page(), MenuPage::ReadThis2);
    menu.back();
    assert_eq!(menu.page(), MenuPage::ReadThis2);
    menu.select();
    assert_eq!(menu.page(), MenuPage::Main);
    menu.cursor = 4;
    menu.select();
    assert_eq!(menu.page(), MenuPage::ReadThis2);
}

#[test]
fn doom2_has_help_only_on_f1() {
    let mut menu = GameMenu::new(GameVersion::Doom2);
    menu.hotkey(MenuHotkey::Help);
    assert_eq!(menu.page(), MenuPage::ReadThis1);
    menu.select();
    assert_eq!(menu.page(), MenuPage::Main);
    assert!(menu.items().iter().all(|i| i.label != "Read This!"));
}
