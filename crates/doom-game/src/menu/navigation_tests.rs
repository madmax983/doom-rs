//! Where the cursor goes: `lastOn`, `alphaKey`, and what a netgame refuses.

use super::*;
use crate::strings::{LOADNET, NETEND, NEWGAME, QLOADNET};

fn open_menu(version: GameVersion) -> GameMenu {
    let mut menu = GameMenu::new(version);
    menu.set_game_status(true, true);
    menu.open();
    menu
}

/// Press `keys` and return the row the cursor ends on.
fn press(menu: &mut GameMenu, keys: &str) -> usize {
    for ch in keys.chars() {
        menu.shortcut(ch);
    }
    menu.cursor()
}

#[test]
fn skill_page_starts_on_hurt_me_plenty() {
    for version in [GameVersion::Doom1, GameVersion::Doom2] {
        let mut menu = open_menu(version);
        while menu.page() != MenuPage::Skill {
            menu.select();
        }
        assert_eq!(menu.items()[menu.cursor()].label, "Hurt me plenty");
    }
}

#[test]
fn escape_enter_and_backspace_remember_the_row() {
    let mut menu = open_menu(GameVersion::Doom1);
    press(&mut menu, "o");
    menu.select(); // Options
    press(&mut menu, "g"); // Graphic Detail
    menu.back();
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Main, 1));
    menu.select();
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Options, 2));
    menu.move_up();
    menu.toggle();
    menu.toggle();
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Main, 1));
    menu.select();
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Options, 1));
}

#[test]
fn a_started_game_is_offered_again() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.select();
    press(&mut menu, "i"); // Inferno
    menu.select();
    press(&mut menu, "u"); // Ultra-Violence
    let started = Some(MenuResult::StartGame {
        episode: 3,
        skill: 3,
    });
    assert_eq!(menu.select(), started);
    menu.close();
    menu.open();
    menu.select();
    menu.select();
    assert_eq!(menu.select(), started);
}

#[test]
fn an_empty_load_slot_is_not_remembered_by_enter() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.hotkey(MenuHotkey::Load); // ignored: the menu is open
    menu.close();
    menu.hotkey(MenuHotkey::Load);
    press(&mut menu, "4");
    assert_eq!(menu.select(), None);
    menu.close();
    menu.hotkey(MenuHotkey::Load);
    assert_eq!(menu.cursor(), 0);
}

#[test]
fn load_and_save_pages_remember_separately() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_game_status(true, true);
    menu.hotkey(MenuHotkey::Save);
    press(&mut menu, "5");
    menu.toggle();
    menu.hotkey(MenuHotkey::Load);
    assert_eq!(menu.cursor(), 0);
    menu.toggle();
    menu.hotkey(MenuHotkey::QuickSave);
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Save, 4));
}

#[test]
fn volume_key_always_starts_on_the_sfx_slider() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.hotkey(MenuHotkey::Volume);
    press(&mut menu, "m");
    menu.toggle();
    menu.hotkey(MenuHotkey::Volume);
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Sound, 0));
}

#[test]
fn fewer_episodes_pull_the_remembered_row_back() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_episodes(4);
    menu.open();
    menu.select();
    menu.move_up(); // the fourth episode
    menu.toggle();
    menu.set_episodes(3);
    menu.open();
    menu.select();
    assert_eq!((menu.page(), menu.cursor()), (MenuPage::Episode, 2));
}

#[test]
fn shortcuts_match_m_menu_c() {
    let keys = |menu: &GameMenu| -> String {
        let shortcuts = menu.items().iter().map(|i| i.shortcut.unwrap_or('.'));
        shortcuts.collect()
    };
    let mut menu = open_menu(GameVersion::Doom2);
    assert_eq!(keys(&menu), "nolsq");
    menu = open_menu(GameVersion::Doom1);
    menu.set_episodes(4);
    for (page, expected) in [
        (MenuPage::Main, "nolsrq"),
        (MenuPage::Episode, "ktit"),
        (MenuPage::Skill, "ihhun"),
        (MenuPage::Options, "emgs.m.s"),
        (MenuPage::Sound, "s.m."),
        (MenuPage::Load, "123456"),
        (MenuPage::Save, "123456"),
        (MenuPage::ReadThis1, "."),
        (MenuPage::ReadThis2, "."),
    ] {
        menu.go_to(page);
        assert_eq!(keys(&menu), expected, "{page:?}");
    }
}

#[test]
fn shared_shortcuts_cycle_and_wrap() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.go_to(MenuPage::Options);
    assert_eq!(press(&mut menu, "m"), 1);
    assert_eq!(press(&mut menu, "m"), 5);
    assert_eq!(press(&mut menu, "M"), 1);
}

#[test]
fn shortcuts_click_only_when_they_match_and_never_select() {
    let mut menu = open_menu(GameVersion::Doom1);
    press(&mut menu, "n"); // already there: vanilla still clicks
    assert_eq!(menu.take_sounds(), [MOVE_SOUND]);
    assert_eq!(press(&mut menu, "x\n\u{8}"), 0);
    assert_eq!(menu.take_sounds(), [""; 0]);
    assert_eq!(press(&mut menu, "q"), 5);
    assert_eq!(menu.message(), None);
}

#[test]
fn shortcuts_wait_while_a_box_or_a_name_has_the_keys() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.start_message("hi", None);
    assert_eq!(press(&mut menu, "q"), 0);
    menu.close();
    menu.hotkey(MenuHotkey::Save);
    menu.select();
    assert!(menu.naming_slot().is_some());
    assert_eq!(press(&mut menu, "3"), 0);
}

#[test]
fn netgame_refuses_new_load_and_end_game_from_the_menu() {
    for version in [GameVersion::Doom1, GameVersion::Doom2] {
        for (path, text) in [("n", NEWGAME), ("l", LOADNET), ("oe", NETEND)] {
            let mut menu = open_menu(version);
            menu.set_netgame(true);
            let mut result = None;
            for ch in path.chars() {
                menu.shortcut(ch);
                result = menu.select();
            }
            assert_eq!(result, Some(MenuResult::MessageShown));
            assert_eq!(menu.message(), Some(text));
            assert!(!menu.message_needs_input());
        }
    }
}

#[test]
fn netgame_refuses_the_load_end_and_quickload_keys_but_saves() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_game_status(true, true);
    menu.set_netgame(true);
    for (key, text) in [
        (MenuHotkey::Load, LOADNET),
        (MenuHotkey::EndGame, NETEND),
        (MenuHotkey::QuickLoad, QLOADNET),
    ] {
        assert_eq!(menu.hotkey(key), Some(MenuResult::MessageShown));
        assert_eq!(menu.message(), Some(text));
        assert_eq!(
            menu.message_key(MenuKey::Other),
            MessageKeyOutcome::Dismissed(None)
        );
        assert!(!menu.is_active());
    }
    assert_eq!(menu.hotkey(MenuHotkey::Save), Some(MenuResult::PageChange));
    assert_eq!(menu.page(), MenuPage::Save);
}

#[test]
fn end_game_with_no_game_is_refused_before_the_netgame_check() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_netgame(true);
    assert_eq!(menu.hotkey(MenuHotkey::EndGame), None);
    assert_eq!(menu.message(), None);
}
