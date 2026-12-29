//! App-level menu navigation: letter keys, Q, and netgames.

use clap::Parser;
use doom_game::menu::MenuPage;
use doom_net::{NetClient, NetConfig, RelayServer};
use doom_tui::{DoomApp, TicInput};

use crate::menu_message_tests::{enter, escape, key};
use crate::net_mode::NetGameApp;
use crate::tests::make_doom_game;
use crate::{Args, starts_at_title};

#[test]
fn letters_drive_the_open_menu_to_a_new_game() {
    let mut game = make_doom_game();
    game.tick(escape());
    game.tick(key('n'));
    // The letter goes before an Enter typed in the same tic.
    game.tick(TicInput {
        menu_select: true,
        ..key('n')
    });
    assert_eq!(game.menu.page(), MenuPage::Episode);
    game.tick(enter());
    game.tick(key('u'));
    game.tick(enter());
    assert!(!game.menu.is_active());
    assert_eq!(game.skill, doom_game::Skill::Hard);
}

#[test]
fn q_finds_quit_game_while_the_menu_is_open() {
    let mut game = make_doom_game();
    assert!(!game.captures_text(), "Q quits during play");
    game.tick(escape());
    assert!(game.captures_text());
    game.tick(key('q'));
    assert_eq!(game.menu.items()[game.menu.cursor()].label, "Quit Game");
    game.tick(enter());
    assert!(game.menu.message().is_some(), "asks first");
    assert!(game.captures_text());
    game.tick(key('n'));
    assert!(!game.captures_text());
}

#[test]
fn a_connected_game_refuses_new_game() {
    let server = RelayServer::bind(
        "127.0.0.1:0",
        NetConfig {
            port: 0,
            ..NetConfig::default()
        },
    )
    .expect("bind");
    let address = server.local_addr().expect("address").to_string();
    let client = NetClient::connect(&address, 0).expect("connect");
    let mut app = NetGameApp::new(make_doom_game(), client);
    app.tick(escape());
    app.tick(enter());
    assert_eq!(
        app.inner().menu.message(),
        Some(doom_game::strings::NEWGAME)
    );
}

#[test]
fn a_netgame_starts_in_a_level_like_a_warp() {
    for (extra, title) in [
        (vec![], true),
        (vec!["--warp", "E1M2"], false),
        (vec!["--connect", "127.0.0.1:5029"], false),
    ] {
        let args = Args::try_parse_from([vec!["doom-app", "--iwad", "doom1.wad"], extra].concat())
            .expect("args");
        assert_eq!(starts_at_title(&args), title);
    }
}
