//! App-level behaviour of vanilla menu message boxes: quit, End Game,
//! Nightmare and the title-screen menu.

use doom_game::GamePhase;
use doom_game::menu::message::{
    END_GAME_MESSAGE, NIGHTMARE_MESSAGE, QUIT_DELAY_TICS, SAVE_DEAD_MESSAGE,
};
use doom_tui::{DoomApp, TicInput};

use crate::tests::make_doom_game;
use crate::{DoomGame, menu_message_key};

pub fn key(ch: char) -> TicInput {
    TicInput {
        console_char: Some(ch),
        ..TicInput::default()
    }
}

pub fn escape() -> TicInput {
    TicInput {
        escape_pressed: true,
        ..TicInput::default()
    }
}

pub fn enter() -> TicInput {
    TicInput {
        menu_select: true,
        console_char: Some('\n'),
        ..TicInput::default()
    }
}

/// Open the in-game menu and pick main-menu item `index`.
fn pick_main_item(game: &mut DoomGame, index: usize) {
    game.tick(escape());
    assert!(game.menu.is_active());
    for _ in 0..index {
        game.menu.move_down();
    }
    game.tick(enter());
}

#[test]
fn quit_asks_ignores_other_keys_then_exits_after_the_delay() {
    let mut game = make_doom_game();
    pick_main_item(&mut game, 5);
    let text = game.menu.message().map(str::to_string).expect("quit box");
    assert!(text.ends_with("(press y to quit to dos.)"));

    game.tick(key('q'));
    assert_eq!(game.menu.message(), Some(text.as_str()), "q is ignored");
    game.tick(enter());
    assert!(game.menu.message().is_some(), "Enter is not y");

    game.tick(key('y'));
    assert!(game.menu.message().is_none());
    assert!(!game.menu.is_active());
    assert!(!game.wants_quit());
    for _ in 0..=QUIT_DELAY_TICS {
        game.tick(TicInput::default());
    }
    assert!(game.wants_quit());
}

#[test]
fn escape_or_n_backs_out_of_quit() {
    for answer in [escape(), key('n')] {
        let mut game = make_doom_game();
        pick_main_item(&mut game, 5);
        game.tick(answer);
        assert!(game.menu.message().is_none());
        assert!(!game.menu.is_active(), "vanilla clears the menu");
        for _ in 0..=QUIT_DELAY_TICS {
            game.tick(TicInput::default());
        }
        assert!(!game.wants_quit());
    }
}

#[test]
fn end_game_returns_to_the_title_and_any_key_opens_the_menu() {
    let mut game = make_doom_game();
    game.tick(escape());
    game.menu.move_down(); // Options
    game.tick(enter());
    game.tick(enter()); // End Game
    assert_eq!(game.menu.message(), Some(END_GAME_MESSAGE));
    game.tick(key('y'));
    assert!(game.title_screen.is_some());
    assert!(matches!(
        game.phase_controller.phase(),
        GamePhase::TitleScreen
    ));
    assert!(!game.menu.is_active());

    game.tick(key('x'));
    assert!(game.menu.is_active(), "any key opens the title menu");

    // No game now: Save Game says so, and End Game is refused.
    game.menu.move_down();
    game.menu.move_down();
    game.menu.move_down(); // Save Game
    game.tick(enter());
    assert_eq!(game.menu.message(), Some(SAVE_DEAD_MESSAGE));
    game.tick(key('z'));
    assert!(game.menu.message().is_none());
    assert!(!game.menu.is_active());
}

#[test]
fn nightmare_needs_a_yes() {
    let mut game = make_doom_game();
    pick_main_item(&mut game, 0); // New Game -> Episode
    game.tick(enter()); // Episode 1 -> Skill
    for _ in 0..4 {
        game.menu.move_down();
    }
    game.tick(enter());
    assert_eq!(game.menu.message(), Some(NIGHTMARE_MESSAGE));
    game.tick(key('y'));
    assert_eq!(game.skill, doom_game::Skill::Nightmare);
    assert!(!game.menu.is_active());
}

#[test]
fn message_keys_map_from_tic_input() {
    use doom_game::menu::MenuKey;
    assert_eq!(menu_message_key(&TicInput::default()), None);
    assert_eq!(menu_message_key(&escape()), Some(MenuKey::Escape));
    assert_eq!(menu_message_key(&key('Y')), Some(MenuKey::Yes));
    assert_eq!(menu_message_key(&key(' ')), Some(MenuKey::Space));
    let right = TicInput {
        menu_right: true,
        ..TicInput::default()
    };
    assert_eq!(menu_message_key(&right), Some(MenuKey::Other));
}

#[test]
fn rendering_a_message_without_a_wad_font_does_not_panic() {
    let mut game = make_doom_game();
    game.menu.start_message(SAVE_DEAD_MESSAGE, None);
    let mut fb = doom_renderer::Framebuffer::new();
    game.draw_menu_overlay(&mut fb);
}

#[test]
fn messages_off_hides_hud_messages_but_shows_the_toggle_note() {
    use doom_game::menu::MenuResult;
    let mut game = make_doom_game();
    game.handle_menu_result(MenuResult::MessagesToggled(false));
    game.menu.set_options(doom_game::menu::OptionSettings {
        show_messages: false,
        ..doom_game::menu::OptionSettings::default()
    });
    assert!(game.hud_messages_visible(), "the OFF note is forced");
    assert_eq!(
        game.hud_messages.active_messages()[0].text(),
        "Messages OFF"
    );
    // `HU_MSGTIMEOUT`: 4 seconds.
    for _ in 0..4 * 35 {
        assert!(game.hud_messages_visible());
        game.tick_hud_messages();
    }
    assert!(!game.hud_messages_visible());
    game.hud_messages.push("picked up a clip.".to_string(), 105);
    game.tick_hud_messages();
    assert!(
        game.hud_messages.is_empty(),
        "dropped while messages are off"
    );

    game.handle_menu_result(MenuResult::DetailToggled(true));
    assert_eq!(game.hud_messages.active_messages()[0].text(), "Low detail");
    game.handle_menu_result(MenuResult::ScreenSizeChanged(10));
    game.handle_menu_result(MenuResult::MouseSensitivityChanged(3));
}
