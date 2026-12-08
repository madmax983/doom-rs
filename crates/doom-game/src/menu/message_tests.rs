//! Message-box behaviour of [`GameMenu`] (vanilla `M_StartMessage` and the
//! message half of `M_Responder`).

use super::message::{END_GAME_MESSAGE, NIGHTMARE_MESSAGE, SAVE_DEAD_MESSAGE};
use super::*;

fn menu_on_skill_page(episode_cursor: usize) -> GameMenu {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.open();
    menu.select(); // -> Episode
    menu.cursor = episode_cursor;
    menu.select(); // -> Skill
    menu
}

#[test]
fn nightmare_asks_first_and_yes_starts_the_game() {
    let mut menu = menu_on_skill_page(1);
    menu.cursor = 4;
    assert_eq!(menu.select(), Some(MenuResult::MessageShown));
    assert_eq!(menu.message(), Some(NIGHTMARE_MESSAGE));
    assert!(menu.is_active());
    assert_eq!(
        menu.message_key(MenuKey::Yes),
        MessageKeyOutcome::Dismissed(Some(MenuResult::StartGame {
            episode: 2,
            skill: 4
        }))
    );
    assert_eq!(menu.message(), None);
    assert!(!menu.is_active(), "vanilla clears the menu after a message");
}

#[test]
fn nightmare_no_closes_the_menu_without_starting() {
    let mut menu = menu_on_skill_page(0);
    menu.cursor = 4;
    menu.select();
    assert_eq!(
        menu.message_key(MenuKey::No),
        MessageKeyOutcome::Dismissed(None)
    );
    assert!(!menu.is_active());
}

#[test]
fn other_skills_start_immediately() {
    let mut menu = menu_on_skill_page(0);
    menu.cursor = 3;
    assert_eq!(
        menu.select(),
        Some(MenuResult::StartGame {
            episode: 1,
            skill: 3
        })
    );
    assert_eq!(menu.message(), None);
}

#[test]
fn question_box_ignores_other_keys_and_navigation() {
    let mut menu = GameMenu::new(GameVersion::Doom2);
    menu.open();
    menu.cursor = 4; // Quit Game
    menu.select();
    let text = menu.message().map(str::to_string);
    assert_eq!(menu.message_key(MenuKey::Other), MessageKeyOutcome::Ignored);
    assert_eq!(menu.select(), None);
    assert_eq!(menu.adjust(1), None);
    menu.back();
    assert_eq!(menu.message().map(str::to_string), text);
    assert!(menu.is_active());
    assert_eq!(
        menu.message_key(MenuKey::Escape),
        MessageKeyOutcome::Dismissed(None)
    );
}

#[test]
fn quit_message_and_sound_follow_the_tic() {
    let mut menu = GameMenu::new(GameVersion::Doom2);
    for _ in 0..9 {
        menu.tick();
    }
    menu.open();
    menu.cursor = 4;
    menu.select();
    assert_eq!(
        menu.message().map(str::to_string),
        Some(message::quit_message(true, 9))
    );
    for _ in 0..3 {
        menu.tick();
    }
    assert_eq!(
        menu.message_key(MenuKey::Yes),
        MessageKeyOutcome::Dismissed(Some(MenuResult::Quit {
            sound: message::quit_sound(true, 12)
        }))
    );
}

#[test]
fn save_without_a_game_shows_savedead() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.open();
    menu.cursor = 3; // Save Game
    assert_eq!(menu.select(), Some(MenuResult::MessageShown));
    assert_eq!(menu.message(), Some(SAVE_DEAD_MESSAGE));
    assert!(!menu.message_needs_input());
    assert_eq!(
        menu.message_key(MenuKey::Other),
        MessageKeyOutcome::Dismissed(None)
    );
    assert_eq!(menu.page(), MenuPage::Main);
}

#[test]
fn save_outside_a_level_does_nothing() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_game_status(true, false);
    menu.open();
    menu.cursor = 3;
    assert_eq!(menu.select(), None);
    assert_eq!(menu.page(), MenuPage::Main);
    assert_eq!(menu.message(), None);
}

#[test]
fn end_game_is_refused_without_a_game() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.open();
    menu.cursor = 1; // Options
    menu.select();
    assert_eq!(menu.items()[0].label, "End Game");
    menu.cursor = 0;
    assert_eq!(menu.select(), Some(MenuResult::Refused));
    assert_eq!(menu.message(), None);
}

#[test]
fn end_game_asks_and_yes_ends() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.set_game_status(true, true);
    menu.open();
    menu.cursor = 1;
    menu.select();
    menu.cursor = 0;
    assert_eq!(menu.select(), Some(MenuResult::MessageShown));
    assert_eq!(menu.message(), Some(END_GAME_MESSAGE));
    assert_eq!(
        menu.message_key(MenuKey::Yes),
        MessageKeyOutcome::Dismissed(Some(MenuResult::EndGame))
    );
}

#[test]
fn space_answers_without_confirming() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    menu.start_message(END_GAME_MESSAGE, Some(MessageRoutine::EndGame));
    assert!(menu.is_active(), "starting a message opens the menu");
    assert_eq!(
        menu.message_key(MenuKey::Space),
        MessageKeyOutcome::Dismissed(None)
    );
}

#[test]
fn keys_without_a_message_are_ignored_and_close_drops_it() {
    let mut menu = GameMenu::new(GameVersion::Doom1);
    assert_eq!(menu.message_key(MenuKey::Yes), MessageKeyOutcome::Ignored);
    menu.start_message(SAVE_DEAD_MESSAGE, None);
    menu.close();
    assert_eq!(menu.message(), None);
}
