//! App-level save slots, quicksave and quickload, the menu function keys
//! and the help screens.

use doom_game::GamePhase;
use doom_game::menu::{MenuPage, QuickSlot};
use doom_tui::{DoomApp, TicInput};
use doom_types::Fixed16_16;

use crate::DoomGame;
use crate::menu_message_tests::{enter, escape, key};
use crate::tests::make_doom_game;

fn function_key(number: u8) -> TicInput {
    TicInput {
        function_key: Some(number),
        ..TicInput::default()
    }
}

fn game_saving_to(dir: &tempfile::TempDir) -> DoomGame {
    let mut game = make_doom_game();
    game.save_dir = dir.path().to_path_buf();
    game
}

fn type_text(game: &mut DoomGame, text: &str) {
    for ch in text.chars() {
        game.tick(key(ch));
    }
}

/// F6, pick the slot under the cursor, name it, Enter.
fn first_quicksave(game: &mut DoomGame, name: &str) {
    game.tick(function_key(6));
    assert_eq!(game.menu.page(), MenuPage::Save);
    game.tick(enter());
    assert!(game.captures_text(), "Q must not quit while typing");
    type_text(game, name);
    game.tick(enter());
    assert!(!game.captures_text());
    assert!(!game.menu.is_active());
}

fn first_ceiling(game: &DoomGame) -> Fixed16_16 {
    game.level.sectors[0].ceil_height
}

#[test]
fn quicksave_then_quickload_restores_the_game_and_its_level() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    game.level.sectors[0].ceil_height = Fixed16_16::from_int(72);
    first_quicksave(&mut game, "quick q");
    assert_eq!(game.menu.quick_slot(), QuickSlot::Slot(0));
    assert!(dir.path().join("doom_save_0.bin").exists());
    assert_eq!(game.hud_messages.active_messages()[0].text(), "game saved.");
    let saved_tic = game.gs.tic_num;

    for _ in 0..10 {
        game.tick(TicInput::default());
    }
    game.level.sectors[0].ceil_height = Fixed16_16::ZERO;

    game.tick(function_key(9));
    assert_eq!(
        game.menu.message(),
        Some("do you want to quickload the game named\n\n'QUICK Q'?\n\npress y or n.")
    );
    game.tick(key('y'));
    assert!(!game.menu.is_active());
    assert_eq!(first_ceiling(&game), Fixed16_16::from_int(72));
    // The save was made before that tic ran, and so was the load.
    assert_eq!(game.gs.tic_num, saved_tic);
}

#[test]
fn a_second_quicksave_asks_before_overwriting() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    first_quicksave(&mut game, "a");
    let path = dir.path().join("doom_save_0.bin");
    std::fs::remove_file(&path).expect("remove");

    game.tick(function_key(6));
    game.tick(key('n'));
    assert!(!path.exists());
    game.tick(function_key(6));
    assert_eq!(
        game.menu.message(),
        Some("quicksave over your game named\n\n'A'?\n\npress y or n.")
    );
    game.tick(key('y'));
    assert_eq!(
        crate::savegame::save_description(&path).as_deref(),
        Some("A")
    );
}

#[test]
fn a_save_loads_from_the_title_screen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    first_quicksave(&mut game, "a");
    game.start_title();
    game.tick(function_key(3));
    assert_eq!(game.menu.page(), MenuPage::Load);
    assert_eq!(game.menu.save_name(0), "A");
    assert_eq!(game.menu.save_name(1), "empty slot");
    game.tick(enter());
    assert!(game.title_screen.is_none());
    assert!(matches!(game.phase_controller.phase(), GamePhase::Playing));
}

#[test]
fn a_failed_load_changes_nothing_and_says_so_with_messages_off() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    first_quicksave(&mut game, "a");
    std::fs::write(dir.path().join("doom_save_0.bin"), b"DRS1junk").expect("write");
    let mut options = game.menu.options();
    options.show_messages = false;
    game.menu.set_options(options);
    let before = first_ceiling(&game);
    game.load_slot(0);
    assert_eq!(first_ceiling(&game), before);
    assert!(game.hud_messages_visible());
    assert!(
        game.hud_messages.active_messages()[0]
            .text()
            .starts_with("Load failed")
    );
}

#[test]
fn a_letter_and_enter_in_one_tic_both_count() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    game.tick(function_key(2));
    game.tick(enter());
    game.tick(TicInput {
        menu_select: true,
        ..key('z')
    });
    assert_eq!(game.menu.save_name(0), "Z");
    assert!(!game.menu.is_active());
}

#[test]
fn typing_a_name_takes_backspace_and_escape_and_moves_nothing_else() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    game.tick(function_key(2));
    game.tick(enter());
    let blocks = game.menu.options().screenblocks;
    type_text(&mut game, "a-`b\x08");
    assert_eq!(game.menu.save_name(0), "A-");
    assert_eq!(game.menu.options().screenblocks, blocks);
    assert!(!game.console.visible);
    game.tick(escape());
    assert_eq!(game.menu.save_name(0), "empty slot");
    assert!(game.menu.is_active(), "Escape only stops the typing");
    game.tick(escape());
    assert!(!game.menu.is_active());
}

#[test]
fn escape_closes_the_menu_from_any_page_and_backspace_goes_back() {
    let mut game = make_doom_game();
    game.tick(function_key(4));
    assert_eq!(game.menu.page(), MenuPage::Sound);
    game.tick(key('\x08'));
    assert_eq!(game.menu.page(), MenuPage::Options);
    game.tick(escape());
    assert!(!game.menu.is_active());
}

#[test]
fn f1_shows_help_and_the_console_keeps_its_keys() {
    let mut game = make_doom_game();
    game.tick(function_key(1));
    assert_eq!(game.menu.page(), MenuPage::ReadThis1);
    game.tick(escape());
    game.tick(key('`'));
    assert!(game.console.visible);
    game.tick(function_key(1));
    assert!(!game.menu.is_active());
}

#[test]
fn the_menu_works_over_the_intermission() {
    let mut game = make_doom_game();
    game.gs.exit_request = Some(doom_game::ExitRequest::Normal);
    game.phase_controller.tick(&mut game.gs);
    assert!(matches!(
        game.phase_controller.phase(),
        GamePhase::Intermission { .. }
    ));
    game.tick(escape());
    assert!(game.menu.is_active(), "Escape opens the menu, not a skip");
    game.tick(enter());
    assert_eq!(game.menu.page(), MenuPage::Episode);
    game.tick(escape());
    // Saving is refused outside a level.
    game.tick(function_key(6));
    assert!(!game.menu.is_active());
    assert_eq!(game.menu.quick_slot(), QuickSlot::Unset);
    assert!(matches!(
        game.phase_controller.phase(),
        GamePhase::Intermission { .. }
    ));
}

/// `S_StartSound` draws a pitch byte from `M_Random` for every menu sound,
/// also the ones cut off by a later one, and the face reads that stream.
#[test]
fn menu_sounds_draw_from_the_faces_random_stream() {
    let mut game = make_doom_game();
    let mut fb = doom_renderer::Framebuffer::new();
    game.tick(TicInput::default());
    game.render(&mut fb);
    let start = game.gs.m_random.index();
    // One byte for the opening sound, one for `ST_Ticker`.
    game.tick(escape());
    assert_eq!(game.gs.m_random.index(), start.wrapping_add(2));
    // No sound: only `ST_Ticker`.
    game.tick(TicInput::default());
    assert_eq!(game.gs.m_random.index(), start.wrapping_add(3));
}

/// The sound that confirms a load comes before `G_InitNew` restarts
/// `M_Random`, so it leaves no trace in the loaded game's stream.
#[test]
fn a_load_restarts_the_faces_random_stream() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut game = game_saving_to(&dir);
    let mut fb = doom_renderer::Framebuffer::new();
    first_quicksave(&mut game, "a");
    game.render(&mut fb);
    game.tick(function_key(9));
    game.tick(key('y'));
    // `ST_Ticker` of the first loaded tic.
    assert_eq!(game.gs.m_random.index(), 1);
    game.render(&mut fb);
    assert_eq!(game.gs.m_random.index(), 65);
}
