//! One tic of the whole game, in vanilla's order: the menu sees the keys
//! first (`M_Responder`), then `G_Ticker` changes the screen if the last tic
//! asked to and runs a tic of whatever is up now.
//!
//! Live play and demos meet in [`DoomGame::game_tic`].

use doom_game::{AmKey, GamePhase};
use doom_tui::TicInput;
use doom_types::TicCmd;
use doom_types::bt::{BT_ATTACK, BT_USE};

use crate::net_mode::ticinput_to_ticcmd;
use crate::{DoomGame, PlayerStateCarry, menu_message_key};

/// Keys pressed while a melt keeps the game from seeing them. Vanilla's event
/// queue holds them until the melt is over; of keys that share a slot, the
/// last one wins.
pub fn keep_presses(kept: &mut TicInput, now: &TicInput) {
    if now.chatchar != 0 {
        kept.chatchar = now.chatchar;
    }
    kept.console_char = now.console_char.or(kept.console_char);
    kept.function_key = now.function_key.or(kept.function_key);
    kept.tab_pressed |= now.tab_pressed;
    kept.escape_pressed |= now.escape_pressed;
    kept.menu_up |= now.menu_up;
    kept.menu_down |= now.menu_down;
    kept.menu_select |= now.menu_select;
    kept.menu_left |= now.menu_left;
    kept.menu_right |= now.menu_right;
}

/// Only what holds down a key: the rest went to the menu.
fn held_movement(input: TicInput) -> TicInput {
    TicInput {
        forward_move: input.forward_move,
        side_move: input.side_move,
        angle_turn: input.angle_turn,
        ..TicInput::default()
    }
}

impl DoomGame {
    /// Advance by one tic of real time: a step of the melt, or a game tic
    /// with the player's keys.
    pub(crate) fn host_tic(&mut self, input: TicInput) {
        self.last_cmd = None;
        if self.screens.tick_melt() {
            keep_presses(&mut self.kept_input, &input);
            return;
        }
        let mut keys = std::mem::take(&mut self.kept_input);
        keep_presses(&mut keys, &input);
        let input = TicInput {
            forward_move: input.forward_move,
            side_move: input.side_move,
            angle_turn: input.angle_turn,
            buttons: input.buttons,
            wait_pressed: input.wait_pressed,
            ..keys
        };

        self.tick_quit_countdown();
        self.update_menu_game_status();
        self.menu.tick();
        let on_title = self.title_screen.is_some();
        let used = self.menu_responder(&input);
        if let Some(title) = self.title_screen.as_mut() {
            title.tick();
            // Vanilla `G_Responder`: on the title screen any key opens the menu.
            if on_title && !used && menu_message_key(&input).is_some() {
                self.menu.open();
            }
            return;
        }
        // A key the menu used reaches nothing else; held movement keys do.
        let input = if used || on_title {
            held_movement(input)
        } else {
            input
        };

        let cmd = match self.phase_controller.phase() {
            GamePhase::Playing => self.level_responder(input),
            _ => self.interlude_responder(&input),
        };
        self.last_cmd = Some(cmd);
        self.game_tic(cmd, self.menu.is_active());
    }

    /// The keys of the intermission and finale: a new key press reaches the
    /// cast call (`F_Responder`), and Enter counts as the use button. An open
    /// menu keeps them all.
    fn interlude_responder(&mut self, input: &TicInput) -> TicCmd {
        let button_down = input.buttons & (BT_ATTACK | BT_USE) != 0;
        let new_button = button_down && !self.button_down;
        self.button_down = button_down;
        if self.menu.is_active() {
            return TicCmd::default();
        }
        let pressed = new_button
            || input.menu_select
            || input.escape_pressed
            || input.console_char.is_some()
            || input.tab_pressed
            || input.menu_up
            || input.menu_down
            || input.menu_left
            || input.menu_right;
        if pressed {
            self.phase_controller.finale_key_down();
        }
        let mut cmd = ticinput_to_ticcmd(*input);
        if input.menu_select {
            cmd.buttons |= BT_USE;
        }
        cmd
    }

    /// The keys of a level outside the menu: console, automap, view size and
    /// cheats. Returns the player's command.
    fn level_responder(&mut self, mut input: TicInput) -> TicCmd {
        // Handle console / cheat input before forwarding movement to the
        // game simulation.
        if let Some(ch) = input.console_char {
            if ch == '`' || ch == '~' {
                // Toggle the console overlay on backtick/tilde.
                self.console.toggle();
            } else if self.console.visible {
                // Console is open: feed characters to the input line.
                if ch == '\n' {
                    // Enter: submit the line, try to apply as a cheat.
                    let line = self.console.submit();
                    if !line.is_empty() {
                        let display = self.console_cheat(&line).map_or_else(
                            || format!("(ERR) UNKNOWN COMMAND {line}"),
                            |msg| format!("(OK) {msg}"),
                        );
                        self.console.print(display);
                    }
                } else {
                    self.console.type_char(ch);
                }
            }
        }

        // `AM_Responder`: Tab opens the automap or closes it.
        if input.tab_pressed {
            if self.automap.active {
                self.automap.responder(AmKey::Toggle, self.player_map_pos());
            } else {
                let pos = self.player_map_pos();
                self.automap
                    .start(self.gs.level_name.as_str(), &self.level, pos);
            }
        }

        // `M_Responder`: `-` / `=` shrink / grow the view outside the automap
        // (where they zoom instead), with the `sfx_stnmov` click.
        if !self.automap.active {
            let delta = match input.chatchar {
                b'-' => -1,
                b'=' => 1,
                _ => 0,
            };
            if delta != 0 {
                let _ = self.menu.size_display(delta);
                self.draw_ui_sound_pitch();
                self.play_ui_sound("DSSTNMOV");
            }
        }

        // `ST_Responder` / `AM_Responder`: every key typed during play is
        // offered to the vanilla cheats (one detector, one state).
        if input.chatchar != 0 && !self.console.visible {
            let mut cheats = std::mem::take(&mut self.cheats);
            self.cheat_key(&mut cheats, input.chatchar);
            self.cheats = cheats;
        }

        // `AM_Responder`'s map keys while the automap is up. Pan keys are
        // used up outside follow mode, so the player does not walk.
        if self.automap.active && !self.console.visible && !self.menu.is_active() {
            let pan = [
                (input.menu_right, AmKey::PanEast),
                (input.menu_left, AmKey::PanWest),
                (input.menu_up, AmKey::PanNorth),
                (input.menu_down, AmKey::PanSouth),
            ];
            let keys = AmKey::from_char(input.chatchar).into_iter().chain(
                pan.into_iter()
                    .filter_map(|(down, key)| down.then_some(key)),
            );
            let pos = self.player_map_pos();
            for key in keys {
                let response = self.automap.responder(key, pos);
                if let Some(message) = response.message {
                    self.gs.player.message = Some(message);
                }
            }
            if !self.automap.follow {
                input.forward_move = 0;
                input.angle_turn = 0;
            }
        }
        ticinput_to_ticcmd(input)
    }

    /// `G_Ticker`: change the screen if the last tic asked for it, then run
    /// one tic of the screen that is up now. `paused`: the menu is open, which
    /// stops the level but neither the tally nor the finale.
    pub(crate) fn game_tic(&mut self, cmd: TicCmd, paused: bool) {
        if std::mem::take(&mut self.gs.reborn) {
            // `G_DoReborn` outside a netgame: play the level again.
            let map_id = self.phase_controller.current_map();
            self.load_map_after_intermission(map_id, PlayerStateCarry::Carry);
        } else if let Some(map_id) = self.phase_controller.should_load_map() {
            self.load_map_after_intermission(map_id, PlayerStateCarry::Carry);
        }
        let was_level = matches!(self.phase_controller.phase(), GamePhase::Playing);
        self.phase_controller.set_buttons(cmd.buttons);
        self.phase_controller.tick(&mut self.gs);
        match self.phase_controller.phase() {
            GamePhase::Playing => self.level_tic(cmd, paused),
            GamePhase::Intermission { next_map, .. } => {
                let next_map = *next_map;
                if was_level {
                    self.automap.stop();
                    self.start_intermission_music(next_map);
                }
                self.play_queued_sounds();
            }
            GamePhase::Finale { .. } => {
                self.automap.stop();
                self.play_queued_sounds();
                self.play_finale_audio();
            }
            GamePhase::TitleScreen => {}
        }
    }

    /// One tic of a level: `P_Ticker`, `ST_Ticker`, `AM_Ticker`, `HU_Ticker`.
    fn level_tic(&mut self, cmd: TicCmd, paused: bool) {
        self.tick_hud_messages();
        let kills = self.gs.player.kill_count;
        let items = self.gs.player.item_count;
        let health = self.gs.player.health();
        if paused && self.gs.tic_num > 0 {
            // The menu stops `P_Ticker` (past a level's first tic, which
            // places the eyes) but not `ST_Ticker`.
            self.gs.st_ticker();
        } else {
            self.gs.tick(cmd, Some(&mut self.level));
            self.ensure_player_psprites_initialized();
        }
        self.show_player_message();
        self.play_queued_sounds();
        // Animated flats and walls.
        self.anim_state.tick();
        if self.debug_log.is_some() {
            self.log_level_tic(kills, items, health);
        }
        // `AM_Ticker`: follow the player, zoom and pan.
        let pos = self.player_map_pos();
        self.automap.ticker(pos);
    }

    /// Hand the sounds the game started this tic to the mixer, whose channel
    /// priorities follow `S_StartSound`.
    fn play_queued_sounds(&mut self) {
        let events = std::mem::take(&mut self.gs.sound.sound_queue);
        #[cfg(feature = "sound_ripples")]
        self.cogmind_state
            .effects
            .spawn_sound_ripples(&events, &self.gs);
        self.handle_sound_events(events);
        self.refresh_sound_spatial();
    }

    /// Write what changed this tic to the debug log.
    fn log_level_tic(&mut self, kills: u32, items: u32, health: i32) {
        if self.gs.player.kill_count > kills {
            self.dlog(&format!("kill count={}", self.gs.player.kill_count));
        }
        if self.gs.player.item_count > items {
            self.dlog(&format!("pickup items={}", self.gs.player.item_count));
        }
        let now = self.gs.player.health();
        if now < health {
            self.dlog(&format!("damage -{} health={now}", health - now));
        }
        // A snapshot once per second of game time.
        if self.gs.tic_num.is_multiple_of(35) {
            self.dlog_player_snapshot();
            self.dlog_live_enemies();
        }
        self.dlog_death_events();
    }
}
