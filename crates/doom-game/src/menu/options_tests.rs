//! The vanilla Options and Sound pages (`OptionsDef`, `SoundDef`).

use super::*;

fn options_menu() -> GameMenu {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.open();
    menu.cursor = 1; // Options
    menu.select();
    assert_eq!(menu.page(), MenuPage::Options);
    menu
}

#[test]
fn options_rows_match_vanilla_order() {
    let menu = options_menu();
    let labels: Vec<_> = menu.items().iter().map(|i| i.label).collect();
    assert_eq!(
        labels,
        [
            "End Game",
            "Messages",
            "Graphic Detail",
            "Screen Size",
            "",
            "Mouse Sensitivity",
            "",
            "Sound Volume"
        ]
    );
}

#[test]
fn cursor_skips_empty_rows_both_ways() {
    let mut menu = options_menu();
    menu.cursor = 3; // Screen Size
    menu.move_down();
    assert_eq!(menu.cursor(), 5, "row 4 is the screen-size thermometer");
    menu.move_down();
    assert_eq!(menu.cursor(), 7);
    menu.move_down();
    assert_eq!(menu.cursor(), 0, "wraps");
    menu.move_up();
    assert_eq!(menu.cursor(), 7);
    menu.move_up();
    assert_eq!(menu.cursor(), 5);
    menu.move_up();
    assert_eq!(menu.cursor(), 3);
}

#[test]
fn messages_and_detail_toggle() {
    let mut menu = options_menu();
    menu.cursor = 1;
    assert_eq!(menu.select(), Some(MenuResult::MessagesToggled(false)));
    assert!(!menu.options().show_messages);
    assert_eq!(menu.select(), Some(MenuResult::MessagesToggled(true)));
    menu.cursor = 2;
    assert_eq!(menu.select(), Some(MenuResult::DetailToggled(true)));
    assert!(menu.options().low_detail);
}

#[test]
fn screen_size_runs_three_to_eleven() {
    let mut menu = options_menu();
    menu.cursor = 3;
    assert_eq!(menu.options().screenblocks, 9);
    assert_eq!(menu.adjust(1), Some(MenuResult::ScreenSizeChanged(10)));
    assert_eq!(menu.select(), Some(MenuResult::ScreenSizeChanged(11)));
    assert_eq!(menu.adjust(1), None);
    for _ in 0..20 {
        menu.adjust(-1);
    }
    assert_eq!(menu.options().screenblocks, MIN_SCREENBLOCKS);
    assert_eq!(menu.options().screen_size(), 0);
}

#[test]
fn mouse_sensitivity_runs_zero_to_nine() {
    let mut menu = options_menu();
    menu.cursor = 5;
    for _ in 0..20 {
        menu.adjust(1);
    }
    assert_eq!(menu.options().mouse_sensitivity, MAX_MOUSE_SENSITIVITY);
    assert_eq!(
        menu.adjust(-3),
        Some(MenuResult::MouseSensitivityChanged(8))
    );
}

#[test]
fn sound_page_holds_the_volume_sliders() {
    let mut menu = options_menu();
    menu.cursor = 7;
    assert_eq!(menu.select(), Some(MenuResult::PageChange));
    assert_eq!(menu.page(), MenuPage::Sound);
    assert_eq!(menu.items().len(), 4);
    assert_eq!(menu.adjust(1), Some(MenuResult::SfxVolumeChanged(9)));
    assert_eq!(menu.select(), Some(MenuResult::SfxVolumeChanged(10)));
    menu.move_down();
    assert_eq!(menu.cursor(), 2);
    assert_eq!(menu.adjust(-1), Some(MenuResult::MusicVolumeChanged(7)));
    menu.move_down();
    assert_eq!(menu.cursor(), 0);
    menu.back();
    assert_eq!(menu.page(), MenuPage::Options);
}

#[test]
fn toggles_ignore_left_and_right() {
    let mut menu = options_menu();
    menu.cursor = 1;
    assert_eq!(menu.adjust(1), None);
    assert!(menu.options().show_messages);
}

#[test]
fn set_options_clamps() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_options(OptionSettings {
        show_messages: false,
        low_detail: true,
        screenblocks: 30,
        mouse_sensitivity: 50,
        gamma: 9,
    });
    let o = menu.options();
    assert_eq!((o.screenblocks, o.mouse_sensitivity), (11, 9));
    assert!(!o.show_messages && o.low_detail);
    assert_eq!(step(0, -5, 0, 9), 0);
    assert_eq!(OptionSettings::default().screen_size(), 6);
}

#[test]
fn moving_on_a_page_without_rows_does_nothing() {
    let mut menu = options_menu();
    menu.cursor = 99;
    menu.move_down();
    assert_eq!(menu.cursor(), 0);
}

#[test]
fn size_display_steps_and_clamps_like_m_size_display() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    assert_eq!(menu.options().screenblocks, 9);
    assert_eq!(
        menu.size_display(1),
        Some(MenuResult::ScreenSizeChanged(10))
    );
    assert_eq!(
        menu.size_display(5),
        Some(MenuResult::ScreenSizeChanged(11)),
        "one step per key"
    );
    assert_eq!(menu.size_display(1), None, "11 is the largest");
    for _ in 0..20 {
        let _ = menu.size_display(-1);
    }
    assert_eq!(menu.options().screenblocks, MIN_SCREENBLOCKS);
    assert_eq!(menu.size_display(-1), None, "3 is the smallest");
}
