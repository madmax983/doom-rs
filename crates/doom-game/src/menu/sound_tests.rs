//! The sound each menu key makes (`M_Responder`).

use super::*;

const SILENT: [&str; 0] = [];

fn sounds_of(menu: &mut GameMenu, act: impl FnOnce(&mut GameMenu)) -> Vec<&'static str> {
    menu.take_sounds();
    act(menu);
    menu.take_sounds()
}

fn open_menu(version: GameVersion) -> GameMenu {
    let mut menu = GameMenu::new(version);
    menu.set_game_status(true, true);
    menu.open();
    menu
}

#[test]
fn escape_opens_with_swtchn_and_closes_any_page_with_swtchx() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    assert_eq!(sounds_of(&mut menu, GameMenu::toggle), [OPEN_SOUND]);
    assert!(menu.is_active());
    menu.select(); // Episode page
    assert_eq!(sounds_of(&mut menu, GameMenu::toggle), [CLOSE_SOUND]);
    assert!(!menu.is_active());
}

#[test]
fn opening_and_closing_from_code_is_silent() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.open();
    menu.close();
    assert_eq!(menu.take_sounds(), SILENT);
}

#[test]
fn cursor_sounds_once_per_row_stepped_over() {
    let mut menu = open_menu(GameVersion::Doom1);
    assert_eq!(sounds_of(&mut menu, GameMenu::move_down), [MOVE_SOUND]);
    assert_eq!(sounds_of(&mut menu, GameMenu::move_up), [MOVE_SOUND]);
    menu.page = MenuPage::Options;
    menu.cursor = 3; // Screen Size, with an empty row below
    assert_eq!(
        sounds_of(&mut menu, GameMenu::move_down),
        [MOVE_SOUND, MOVE_SOUND]
    );
    assert_eq!(menu.cursor(), 5);
}

#[test]
fn picking_an_item_fires_the_pistol() {
    let mut menu = open_menu(GameVersion::Doom1);
    let select = |menu: &mut GameMenu| {
        menu.select();
    };
    assert_eq!(sounds_of(&mut menu, select), [SELECT_SOUND]);
    // A message box opened by an item does too.
    menu.page = MenuPage::Main;
    menu.cursor = 5; // Quit
    assert_eq!(sounds_of(&mut menu, select), [SELECT_SOUND]);
    assert!(menu.message().is_some());
}

#[test]
fn sliders_click_even_at_the_end_stop_and_toggles_do_not_slide() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.set_volumes(15, 0);
    menu.page = MenuPage::Sound;
    let right = |menu: &mut GameMenu| {
        menu.adjust(1);
    };
    assert_eq!(sounds_of(&mut menu, right), [SLIDER_SOUND]);
    assert_eq!(menu.sfx_volume(), 15);
    // Enter on a slider slides it instead of firing the pistol.
    let select = |menu: &mut GameMenu| {
        menu.select();
    };
    assert_eq!(sounds_of(&mut menu, select), [SLIDER_SOUND]);
    menu.page = MenuPage::Options;
    menu.cursor = 1; // Messages
    assert_eq!(sounds_of(&mut menu, right), SILENT);
}

#[test]
fn backspace_sounds_only_where_there_is_a_previous_page() {
    let mut menu = open_menu(GameVersion::Doom1);
    assert_eq!(sounds_of(&mut menu, GameMenu::back), SILENT);
    assert!(menu.is_active(), "Backspace never closes the menu");
    menu.select(); // Episode
    assert_eq!(sounds_of(&mut menu, GameMenu::back), [OPEN_SOUND]);
    assert_eq!(menu.page(), MenuPage::Main);
}

#[test]
fn answering_a_box_sounds_swtchx_except_a_confirmed_quit() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.hotkey(MenuHotkey::Quit);
    let answer = |key| {
        move |menu: &mut GameMenu| {
            menu.message_key(key);
        }
    };
    assert_eq!(sounds_of(&mut menu, answer(MenuKey::Other)), SILENT);
    // The menu was open, so the hotkey did nothing; ask from closed.
    menu.close();
    menu.hotkey(MenuHotkey::Quit);
    assert_eq!(sounds_of(&mut menu, answer(MenuKey::No)), [CLOSE_SOUND]);
    menu.hotkey(MenuHotkey::Quit);
    assert_eq!(
        sounds_of(&mut menu, answer(MenuKey::Yes)),
        SILENT,
        "the quit sound plays instead"
    );
}

#[test]
fn refused_end_game_says_oof_from_f7_but_is_covered_by_the_pistol_in_the_menu() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    let f7 = |menu: &mut GameMenu| {
        assert_eq!(menu.hotkey(MenuHotkey::EndGame), None);
    };
    assert_eq!(sounds_of(&mut menu, f7), [OPEN_SOUND, REFUSED_SOUND]);
    assert!(!menu.is_active());
    menu.open();
    menu.page = MenuPage::Options;
    let select = |menu: &mut GameMenu| {
        menu.select();
    };
    assert_eq!(sounds_of(&mut menu, select), [REFUSED_SOUND, SELECT_SOUND]);
}

#[test]
fn an_empty_load_slot_is_silent() {
    let mut menu = open_menu(GameVersion::Doom1);
    menu.page = MenuPage::Load;
    let select = |menu: &mut GameMenu| {
        assert_eq!(menu.select(), None);
    };
    assert_eq!(sounds_of(&mut menu, select), SILENT);
}
