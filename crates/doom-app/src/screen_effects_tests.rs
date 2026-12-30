//! Palette flashes, gamma, the screen melt, and level exits in live play and
//! in demos.

use doom_demo::{DemoPlayer, DemoRecorder, LmpHeader};
use doom_game::intermission::IntermissionStage;
use doom_game::player::KEY_BLUE_CARD;
use doom_game::{ExitRequest, GamePhase, Skill};
use doom_renderer::{Framebuffer, PaletteLut};
use doom_tui::{DoomApp, TicInput};
use doom_types::TicCmd;
use doom_types::bt::BT_USE;

use crate::DoomGame;
use crate::demo_mode::{DemoPlaybackApp, DemoRecordingWrapper};
use crate::menu_message_tests::{enter, escape};
use crate::tests::{build_minimal_wad_stack_for_maps, make_doom_game, play_through_intermission};

fn game_with_two_maps() -> DoomGame {
    let mut game = make_doom_game();
    game.attach_wad_for_transitions(
        Skill::Medium,
        build_minimal_wad_stack_for_maps(&["E1M1", "E1M2"]),
    );
    game
}

/// One tic and its frame.
fn show(app: &mut impl DoomApp, fb: &mut Framebuffer) {
    app.tick(TicInput::default());
    app.render(fb);
}

fn demo(cmds: impl IntoIterator<Item = TicCmd>) -> DemoPlayer {
    let mut recorder = DemoRecorder::new(LmpHeader::new_singleplayer(2, 1, 1));
    for cmd in cmds {
        recorder.record_tic(&cmd);
    }
    DemoPlayer::parse(&recorder.to_bytes().expect("demo bytes")).expect("demo")
}

fn in_level(game: &DoomGame) -> bool {
    matches!(game.phase_controller.phase(), GamePhase::Playing)
}

fn tally_stage(game: &DoomGame) -> Option<IntermissionStage> {
    match game.phase_controller.phase() {
        GamePhase::Intermission { tally, .. } => Some(tally.stage()),
        _ => None,
    }
}

#[test]
fn the_palette_follows_the_players_counters_in_play_and_in_demos() {
    let mut fb = Framebuffer::new();
    let mut game = make_doom_game();
    game.gs.player.damage_count = 20;
    show(&mut game, &mut fb);
    assert_eq!(game.active_palette(), 4, "19 left: (19 + 7) / 8, from 1");
    for _ in 0..19 {
        show(&mut game, &mut fb);
    }
    assert_eq!(game.active_palette(), 0);

    let mut app = DemoPlaybackApp::new(make_doom_game(), demo([TicCmd::default(); 8]));
    app.inner_mut().gs.player.bonus_count = 6;
    show(&mut app, &mut fb);
    assert_eq!(app.active_palette(), 10);
    for _ in 0..6 {
        show(&mut app, &mut fb);
    }
    assert_eq!(app.active_palette(), 0);
}

/// The old flash looked at the health; vanilla only at `damagecount`.
#[test]
fn losing_health_alone_does_not_flash() {
    let mut game = make_doom_game();
    game.tick(TicInput::default());
    game.gs.player.set_health_capped(50, 100);
    show(&mut game, &mut Framebuffer::new());
    assert_eq!(game.active_palette(), 0);
}

#[test]
fn chex_quest_flashes_green() {
    let mut game = make_doom_game();
    game.set_game_identity(
        crate::iwad::GameMode::Retail,
        crate::iwad::GameMission::PackChex,
    );
    game.gs.player.damage_count = 20;
    show(&mut game, &mut Framebuffer::new());
    assert_eq!(game.active_palette(), 13);
}

#[test]
fn f11_steps_the_gamma_and_drops_a_running_tint() {
    let f11 = TicInput {
        function_key: Some(11),
        ..TicInput::default()
    };
    let mut fb = Framebuffer::new();
    let mut game = make_doom_game();
    game.gs.player.damage_count = 30;
    show(&mut game, &mut fb);
    assert_eq!(game.active_palette(), 5);
    game.tick(f11);
    game.render(&mut fb);
    assert_eq!(game.menu.options().gamma, 1);
    assert_eq!(
        game.hud_messages.active_messages()[0].text(),
        "Gamma correction level 1"
    );
    assert_eq!(
        game.active_palette(),
        PaletteLut::display_index(1, 0),
        "the tint returns with its next step"
    );
    for _ in 0..8 {
        show(&mut game, &mut fb);
    }
    assert_eq!(game.active_palette(), PaletteLut::display_index(1, 4));
    for _ in 0..4 {
        game.tick(f11);
    }
    assert_eq!(game.menu.options().gamma, 0, "past 4 comes 0");
}

#[test]
fn a_melt_holds_the_game_and_the_keys_pressed_meanwhile() {
    let mut game = make_doom_game();
    game.screens.set_enabled(true);
    let mut fb = Framebuffer::new();
    game.render(&mut fb);
    assert!(
        fb.data.iter().all(|&p| p == 0),
        "nothing before the first tic"
    );

    show(&mut game, &mut fb);
    assert!(game.melting());
    let random = game.gs.m_random.index();
    game.tick(escape());
    assert!(!game.menu.is_active());
    let mut tics = 0;
    while game.melting() {
        show(&mut game, &mut fb);
        tics += 1;
        assert!(tics < 60);
    }
    assert_eq!(game.gs.tic_num, 1);
    assert_eq!(game.gs.m_random.index(), random);
    // The frame stays until the next tic, which sees the Escape.
    let last = fb.clone();
    game.render(&mut fb);
    assert_eq!(fb.data, last.data);
    show(&mut game, &mut fb);
    assert!(game.menu.is_active());
}

#[test]
fn a_recording_has_no_tics_from_a_melt() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("melt.lmp");
    let mut game = make_doom_game();
    game.screens.set_enabled(true);
    let recorder = DemoRecorder::new(LmpHeader::new_singleplayer(2, 1, 1));
    let mut app = DemoRecordingWrapper::new(game, recorder, path.clone());
    let mut fb = Framebuffer::new();
    show(&mut app, &mut fb);
    while app.melting() {
        show(&mut app, &mut fb);
    }
    show(&mut app, &mut fb);
    drop(app);
    let bytes = std::fs::read(path).expect("demo");
    assert_eq!(DemoPlayer::parse(&bytes).expect("demo").tic_count(), 2);
}

#[test]
fn a_demo_plays_through_the_exit_into_the_next_level() {
    let mut game = game_with_two_maps();
    game.gs.exit_request = Some(ExitRequest::Normal);
    let presses = (0..200).map(|i| TicCmd {
        buttons: if i % 2 == 1 { BT_USE } else { 0 },
        ..TicCmd::default()
    });
    let mut app = DemoPlaybackApp::new(game, demo(presses));
    let mut fb = Framebuffer::new();
    show(&mut app, &mut fb);
    assert_eq!(tally_stage(app.inner()), Some(IntermissionStage::Tally));
    for _ in 0..199 {
        show(&mut app, &mut fb);
    }
    assert!(in_level(app.inner()));
    assert_eq!(app.inner().gs.level_name, "E1M2");
    assert!(app.is_finished(), "one command per tic, tally included");
}

#[test]
fn the_tally_waits_for_a_key_and_runs_behind_the_menu() {
    let mut game = game_with_two_maps();
    game.gs.exit_request = Some(ExitRequest::Normal);
    game.tick(escape());
    assert_eq!(tally_stage(&game), Some(IntermissionStage::Tally));
    for _ in 0..2_000 {
        game.tick(TicInput::default());
    }
    assert!(game.menu.is_active());
    assert_eq!(
        tally_stage(&game),
        Some(IntermissionStage::Tally),
        "vanilla never moves on by itself"
    );
    game.tick(escape());
    game.tick(enter());
    assert_eq!(tally_stage(&game), Some(IntermissionStage::NextLocation));
}

#[test]
fn the_next_level_keeps_the_random_streams_and_drops_the_keys() {
    let mut game = game_with_two_maps();
    game.gs.player.keys = KEY_BLUE_CARD;
    game.gs.player.set_health_capped(42, 100);
    for _ in 0..7 {
        let _ = game.gs.rng.next_byte();
    }
    let random = game.gs.rng.index();
    game.gs.exit_request = Some(ExitRequest::Normal);
    play_through_intermission(&mut game);
    assert_eq!(game.gs.level_name, "E1M2");
    assert_eq!(game.gs.player.keys, 0);
    assert_eq!(game.gs.player.health(), 42);
    // `P_SpawnMobj` draws one byte for the player (`lastlook`).
    assert_eq!(game.gs.rng.index(), random + 1);
}

#[test]
fn a_player_who_died_at_the_exit_starts_the_next_level_afresh() {
    let mut game = game_with_two_maps();
    game.gs.player.apply_damage(500);
    game.gs.exit_request = Some(ExitRequest::Normal);
    play_through_intermission(&mut game);
    assert_eq!(game.gs.level_name, "E1M2");
    assert_eq!(game.gs.player.health(), 100);
}

#[test]
fn a_dead_player_starts_the_level_over_with_the_use_button() {
    let mut game = game_with_two_maps();
    game.screens.set_enabled(true);
    let mut fb = Framebuffer::new();
    show(&mut game, &mut fb);
    while game.melting() {
        show(&mut game, &mut fb);
    }
    game.gs.player.apply_damage(500);
    let random = game.gs.rng.index();
    for _ in 0..50 {
        show(&mut game, &mut fb);
    }
    assert!(game.gs.player.is_dead());
    game.tick(TicInput {
        buttons: BT_USE,
        ..TicInput::default()
    });
    assert!(game.gs.player.is_dead(), "it happens in the next tic");
    show(&mut game, &mut fb);
    assert_eq!(game.gs.player.health(), 100);
    assert_eq!(game.gs.tic_num, 1);
    assert_eq!(game.gs.level_name, "E1M1");
    assert_eq!(game.gs.rng.index(), random + 1, "no new random stream");
    assert!(game.melting());
}
