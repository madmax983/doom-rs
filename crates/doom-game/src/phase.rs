//! Game phase state machine and level transition logic.
//!
//! `GamePhaseController` drives the top-level flow:
//! `TitleScreen` -> `Playing` -> `Intermission` -> `Playing` / `Finale`.
//!
//! `MapId` encodes the current map identifier and knows how to compute the
//! next map for both Doom 1 (`ExMy`) and Doom 2 (`MAPxx`) progression.

use crate::finale::{Finale, FinaleAudio, FinaleMission, commercial_finale_after};
use crate::intermission::{self, Intermission};
use crate::prelude::*;
use crate::state::{ExitRequest, GameState};

// ---------------------------------------------------------------------------
// MapId
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MapFormat {
    Doom1,
    Doom2,
}

/// Identifies a specific map in Doom 1 (episode+map) or Doom 2 (map only).
///
/// For Doom 1: `episode` is 1-3, `map` is 1-9.
/// For Doom 2: `episode` remains `1` for demo/header compatibility, `map` is
/// 1-32, and `format` disambiguates `MAP01` from `E1M1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapId {
    /// Episode number (1-3 for Doom 1, 1 for Doom 2).
    pub episode: u8,
    /// Map number within the episode (1-9 for Doom 1, 1-32 for Doom 2).
    pub map: u8,
    format: MapFormat,
}

impl MapId {
    /// Create a new `MapId`.
    #[must_use]
    pub const fn new(episode: u8, map: u8) -> Self {
        Self {
            episode,
            map,
            format: MapFormat::Doom1,
        }
    }

    /// Create a Doom 2 `MapId` (episode is always 1).
    #[must_use]
    pub const fn doom2(map: u8) -> Self {
        Self {
            episode: 1,
            map,
            format: MapFormat::Doom2,
        }
    }

    /// Parse a canonical map name such as `E1M1` or `MAP01`.
    #[must_use]
    pub fn from_name(level_name: &str) -> Option<Self> {
        let upper = level_name.trim().to_ascii_uppercase();
        if let Some(rest) = upper.strip_prefix('E') {
            if let Some((ep_str, map_str)) = rest.split_once('M') {
                let episode = ep_str.parse::<u8>().ok()?;
                let map = map_str.parse::<u8>().ok()?;
                return Some(Self::new(episode, map));
            }
        }

        if let Some(rest) = upper.strip_prefix("MAP") {
            let map = rest.parse::<u8>().ok()?;
            return Some(Self::doom2(map));
        }

        None
    }

    /// Returns `true` if this is a Doom 2 map.
    #[must_use]
    pub const fn is_doom2(&self) -> bool {
        matches!(self.format, MapFormat::Doom2)
    }

    /// Compute the next map after this one.
    ///
    /// `secret_exit`: if `true`, the player found the secret exit.
    ///
    /// Returns `None` if this is the final map of the episode/game.
    ///
    /// # Doom 1 progression
    /// - E1M1..E1M7 -> E1M2..E1M8 (linear)
    /// - any secret exit -> `ExM9`
    /// - E1M9 -> E1M4, E2M9 -> E2M6, E3M9 -> E3M7, E4M9 -> E4M3
    /// - `ExM8` -> None (episode end)
    ///
    /// # Doom 2 progression
    /// - MAP01..MAP29 -> MAP02..MAP30 (linear, except below)
    /// - MAP15 + secret -> MAP31
    /// - MAP31 + secret -> MAP32
    /// - MAP31 normal -> MAP16
    /// - MAP32 normal -> MAP16
    /// - MAP30 -> None (game end)
    #[must_use]
    pub fn next_map(&self, secret_exit: bool) -> Option<Self> {
        if self.is_doom2() {
            return self.next_map_doom2(secret_exit);
        }

        // Doom 1: episodes 1-4, maps 1-9
        if (1..=4).contains(&self.episode) {
            return self.next_map_doom1(secret_exit);
        }

        None
    }

    /// Next map for Doom 1 (`ExMy` format), as `G_DoCompleted` picks it.
    ///
    /// Any secret exit leads to the episode's secret map 9. Leaving map 9
    /// returns to the map after that episode's secret exit: E1M4, E2M6, E3M7
    /// or E4M3.
    fn next_map_doom1(self, secret_exit: bool) -> Option<Self> {
        let ep = self.episode;
        let map = self.map;

        // ExM8 is the episode finale (`ga_victory`).
        if map == 8 {
            return None;
        }

        if secret_exit {
            return Some(Self::new(ep, 9));
        }

        if map == 9 {
            let back = match ep {
                1 => 4,
                2 => 6,
                3 => 7,
                4 => 3,
                _ => return None,
            };
            return Some(Self::new(ep, back));
        }

        // Normal linear progression: ExMn -> ExM(n+1)
        if (1..=7).contains(&map) {
            return Some(Self::new(ep, map + 1));
        }

        None
    }

    /// Next map for Doom 2 (`MAPxx` format).
    fn next_map_doom2(self, secret_exit: bool) -> Option<Self> {
        let map = self.map;

        // MAP30 is the final map
        if map == 30 {
            return None;
        }

        // MAP15 + secret -> MAP31
        if map == 15 && secret_exit {
            return Some(Self::doom2(31));
        }

        // MAP31 + secret -> MAP32
        if map == 31 && secret_exit {
            return Some(Self::doom2(32));
        }

        // MAP31 normal -> MAP16
        if map == 31 {
            return Some(Self::doom2(16));
        }

        // MAP32 -> MAP16
        if map == 32 {
            return Some(Self::doom2(16));
        }

        // Normal linear progression
        if (1..=29).contains(&map) {
            return Some(Self::doom2(map + 1));
        }

        None
    }

    /// Returns `true` if this is the final map of the episode (Doom 1) or game (Doom 2).
    #[must_use]
    pub const fn is_final_map(&self) -> bool {
        if self.is_doom2() {
            return self.map == 30;
        }
        // Doom 1: ExM8 ends the episode
        self.map == 8
    }

    /// Look up the par time for this map (in tics, 35 tics = 1 second).
    ///
    /// Delegates to `intermission::par_time` using the map name.
    #[must_use]
    pub fn par_time(&self) -> u32 {
        intermission::par_time(&self.map_name())
    }

    /// Return the canonical map name string (e.g., "E1M1" or "MAP01").
    #[must_use]
    pub fn map_name(&self) -> String {
        if self.is_doom2() {
            format!("MAP{:02}", self.map)
        } else {
            format!("E{}M{}", self.episode, self.map)
        }
    }
}

// ---------------------------------------------------------------------------
// GamePhase
// ---------------------------------------------------------------------------

/// Top-level game phase.
///
/// The game cycles through these phases:
/// `TitleScreen` -> `Playing` -> `Intermission` -> `Playing` ...
/// Doom 1's `ExM8` goes straight to `Finale` (vanilla `ga_victory`); Doom II's
/// story maps show the tally first and then the `Finale` text. A Doom 1 finale
/// and the Doom II cast call stay up until the player leaves through the menu.
#[derive(Debug, Clone)]
pub enum GamePhase {
    /// Title screen / demo playback.
    TitleScreen,
    /// Active gameplay.
    Playing,
    /// Intermission tally screen between levels.
    Intermission {
        /// The tally state machine (`wi_stuff.c`).
        tally: Box<Intermission>,
        /// The map the player will advance to next.
        next_map: MapId,
        /// A Doom II text screen comes before `next_map` (`G_WorldDone`).
        finale_after: bool,
        /// The level was left by its secret exit (`secretexit`).
        secret_exit: bool,
    },
    /// End-of-episode text, art screen or cast call (`f_finale.c`).
    Finale {
        /// The finale state machine.
        finale: Box<Finale>,
        /// The map a Doom II text screen leads to (`None` after MAP30 and
        /// for Doom 1, whose finale never loads another map).
        next_map: Option<MapId>,
    },
}

// ---------------------------------------------------------------------------
// GamePhaseController
// ---------------------------------------------------------------------------

/// Drives the top-level game phase state machine.
///
/// The caller invokes `tick()` at the start of each game tic, as `G_Ticker`
/// looks at `gameaction` first: an exit taken in one tic changes the screen
/// in the next. A map to load ([`Self::should_load_map`]) is likewise for the
/// start of the next tic; until then the old screen stays up.
#[derive(Debug, Clone)]
pub struct GamePhaseController {
    /// Current game phase.
    phase: GamePhase,
    /// Current map the player is on (or was on, during intermission).
    current_map: MapId,
    /// Tic counter for the current phase (reset on phase transitions).
    phase_tic: u32,
    /// The player's buttons this tic (`cmd.buttons`), read by the
    /// intermission and the finale.
    buttons: u8,
    /// Which game's finale texts to show.
    mission: FinaleMission,
    /// When a new map needs to be loaded, this is set to `Some(map_id)`.
    /// The caller reads it via `should_load_map()` and clears it via `clear_load_request()`.
    pending_load: Option<MapId>,
    /// An intermission has been left since the program started, so vanilla's
    /// "you are here" static is on.
    pointer_left_on: bool,
}

impl GamePhaseController {
    /// Create a new controller starting in the `Playing` phase on `start_map`.
    #[must_use]
    pub const fn new(start_map: MapId) -> Self {
        Self {
            phase: GamePhase::Playing,
            current_map: start_map,
            phase_tic: 0,
            buttons: 0,
            mission: FinaleMission::Doom,
            pending_load: None,
            pointer_left_on: false,
        }
    }

    /// Create a new controller starting at the title screen.
    #[must_use]
    pub const fn new_at_title() -> Self {
        Self {
            phase: GamePhase::TitleScreen,
            current_map: MapId::new(1, 1),
            phase_tic: 0,
            buttons: 0,
            mission: FinaleMission::Doom,
            pending_load: None,
            pointer_left_on: false,
        }
    }

    /// Go back to the title screen (`D_StartTitle`). What outlives a game, the
    /// IWAD's mission among it, stays.
    pub fn return_to_title(&mut self) {
        *self = Self {
            mission: self.mission,
            pointer_left_on: self.pointer_left_on,
            ..Self::new_at_title()
        };
    }

    /// Set which game's finale texts to show for Doom II maps: Doom II, TNT
    /// or Plutonia. Doom 1 maps always use the Doom texts.
    pub const fn set_mission(&mut self, mission: FinaleMission) {
        self.mission = mission;
    }

    /// The IWAD's game as set by [`Self::set_mission`] (`Doom` for every
    /// Doom 1 IWAD).
    #[must_use]
    pub const fn mission(&self) -> FinaleMission {
        self.mission
    }

    /// The finale mission for the current map.
    const fn finale_mission(&self) -> FinaleMission {
        if !self.current_map.is_doom2() {
            FinaleMission::Doom
        } else if matches!(self.mission, FinaleMission::Doom) {
            FinaleMission::Doom2
        } else {
            self.mission
        }
    }

    /// Return a reference to the current game phase.
    #[must_use]
    pub const fn phase(&self) -> &GamePhase {
        &self.phase
    }

    /// Return the current (or most recent) map.
    #[must_use]
    pub const fn current_map(&self) -> MapId {
        self.current_map
    }

    /// Return the phase tic counter.
    #[must_use]
    pub const fn phase_tic(&self) -> u32 {
        self.phase_tic
    }

    /// The running finale, if any.
    #[must_use]
    pub fn finale(&self) -> Option<&Finale> {
        match &self.phase {
            GamePhase::Finale { finale, .. } => Some(finale),
            _ => None,
        }
    }

    /// The main driver: advance the phase state machine by one tic.
    ///
    /// In `Playing`: checks `game_state.exit_request`. An exit starts the
    /// `Intermission` (or `Finale` after Doom 1's `ExM8`), which then runs its
    /// first tic at once.
    ///
    /// In `Intermission`: runs `WI_Ticker`, which ends by asking for the next
    /// map or starting a Doom II text screen.
    ///
    /// In `Finale`: runs `F_Ticker`. A Doom II text screen moves on to the
    /// next map when a button is down.
    ///
    /// In `TitleScreen`: waits for external input (via `advance_to_playing`).
    pub fn tick(&mut self, game_state: &mut GameState) {
        self.phase_tic += 1;
        let buttons = core::mem::take(&mut self.buttons);

        if matches!(self.phase, GamePhase::Playing) {
            self.tick_playing(game_state);
        }
        match &mut self.phase {
            GamePhase::Intermission { tally, .. } => {
                if tally.ticker(buttons, game_state) {
                    self.leave_intermission(game_state);
                }
            }
            GamePhase::Finale { finale, next_map } => {
                if finale.ticker(buttons != 0) {
                    self.pending_load = *next_map;
                }
            }
            GamePhase::TitleScreen | GamePhase::Playing => {}
        }
    }

    /// Enter the finale for the current map.
    fn start_finale(&mut self, next_map: Option<MapId>) {
        let map = self.current_map;
        let episode = if map.is_doom2() { 1 } else { map.episode };
        let finale = Finale::start(self.finale_mission(), episode, map.map);
        self.phase = GamePhase::Finale {
            finale: Box::new(finale),
            next_map,
        };
        self.phase_tic = 0;
    }

    /// Handle the `Playing` phase: check for exit requests.
    fn tick_playing(&mut self, game_state: &mut GameState) {
        let Some(exit_req) = game_state.exit_request.take() else {
            return;
        };
        let secret_exit = exit_req == ExitRequest::Secret;
        let map = self.current_map;
        game_state.finish_level();

        // G_DoCompleted: Doom 1's ExM8 skips the tally (`ga_victory`).
        if !map.is_doom2() && map.map == 8 {
            self.start_finale(None);
            return;
        }

        if !map.is_doom2() && map.map == 9 {
            game_state.player.did_secret = true;
        }
        let finale_after = map.is_doom2() && commercial_finale_after(map.map, secret_exit);
        let next_map = match map.next_map(secret_exit) {
            Some(next) => next,
            // MAP30: the tally, then the closing text and the cast call.
            None if finale_after => map,
            // No way on (an unknown map format): end like an episode.
            None => {
                self.start_finale(None);
                return;
            }
        };
        let mut tally = Intermission::new(
            game_state.compute_intermission_stats(),
            map,
            next_map,
            game_state.player.did_secret,
            game_state,
        );
        tally.set_pointer(self.pointer_left_on);
        self.phase = GamePhase::Intermission {
            tally: Box::new(tally),
            next_map,
            finale_after,
            secret_exit,
        };
        self.phase_tic = 0;
    }

    /// Leave the intermission (`G_WorldDone`): ask for the next map, or show
    /// a Doom II text screen first.
    fn leave_intermission(&mut self, game_state: &mut GameState) {
        let GamePhase::Intermission {
            next_map,
            finale_after,
            secret_exit,
            ..
        } = self.phase
        else {
            return;
        };
        self.pointer_left_on = true;
        if secret_exit {
            game_state.player.did_secret = true;
        }
        if finale_after {
            let next = (next_map != self.current_map).then_some(next_map);
            self.start_finale(next);
            return;
        }
        self.pending_load = Some(next_map);
    }

    /// Give the intermission or finale the player's buttons for this tic.
    /// Call before `tick`, which clears them.
    pub const fn set_buttons(&mut self, buttons: u8) {
        self.buttons = buttons;
    }

    /// Pass a key press to the finale (`F_Responder`). Returns `true` when the
    /// cast call used it to kill the monster on stage.
    pub fn finale_key_down(&mut self) -> bool {
        match &mut self.phase {
            GamePhase::Finale { finale, .. } => finale.key_down(),
            _ => false,
        }
    }

    /// Take the sounds and music changes the finale queued.
    pub fn take_finale_audio(&mut self) -> Vec<FinaleAudio> {
        match &mut self.phase {
            GamePhase::Finale { finale, .. } => finale.take_audio(),
            _ => Vec::new(),
        }
    }

    /// Leave the title screen for `current_map`. Does nothing elsewhere.
    pub fn advance_to_playing(&mut self) {
        if matches!(self.phase, GamePhase::TitleScreen) {
            self.start_new_game(self.current_map);
        }
    }

    /// Returns `Some(map_id)` when a new map needs to be loaded.
    ///
    /// The caller should load the map and then call `clear_load_request()`.
    #[must_use]
    pub const fn should_load_map(&self) -> Option<MapId> {
        self.pending_load
    }

    /// The pending map has been loaded (or could not be): play it.
    pub fn clear_load_request(&mut self) {
        if let Some(map) = self.pending_load.take() {
            self.current_map = map;
            self.phase = GamePhase::Playing;
            self.phase_tic = 0;
        }
    }

    /// Start a new game on the given map.
    ///
    /// Resets the controller to `Playing` phase on the given map.
    pub fn start_new_game(&mut self, map: MapId) {
        self.current_map = map;
        self.pending_load = Some(map);
        self.phase = GamePhase::Playing;
        self.phase_tic = 0;
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intermission::IntermissionStage;
    use crate::mobj::Mobj;
    use crate::player::PlayerState;
    use doom_types::bt::BT_USE;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

    #[test]
    fn the_title_keeps_the_mission_and_the_pointer() {
        let mut controller = GamePhaseController::new(MapId::new(1, 3));
        controller.set_mission(FinaleMission::Tnt);
        controller.pointer_left_on = true;
        controller.return_to_title();
        assert!(matches!(controller.phase(), GamePhase::TitleScreen));
        assert_eq!(controller.mission(), FinaleMission::Tnt);
        assert!(controller.pointer_left_on);
    }

    #[test]
    fn only_a_later_map_screen_starts_with_the_pointer_on() {
        let mut controller = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = GameState::new("E1M1");
        for first in [true, false] {
            gs.exit_request = Some(ExitRequest::Normal);
            let mut shown = None;
            for i in 0..200 {
                controller.set_buttons(if i % 2 == 1 { BT_USE } else { 0 });
                controller.tick(&mut gs);
                if let GamePhase::Intermission { tally, .. } = controller.phase()
                    && tally.stage() == IntermissionStage::NextLocation
                {
                    shown = Some(tally.pointer_on());
                    break;
                }
            }
            assert_eq!(shown, Some(!first));
            for i in 0..200 {
                controller.set_buttons(if i % 2 == 1 { BT_USE } else { 0 });
                controller.tick(&mut gs);
                if controller.should_load_map().is_some() {
                    controller.clear_load_request();
                    break;
                }
            }
        }
    }

    // =======================================================================
    // MapId tests
    // =======================================================================

    // --- next_map: Doom 1 Episode 1 ---

    #[test]
    fn next_map_e1m1_normal() {
        let id = MapId::new(1, 1);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 2)));
    }

    #[test]
    fn next_map_e1m2_normal() {
        let id = MapId::new(1, 2);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 3)));
    }

    #[test]
    fn next_map_e1m3_normal() {
        let id = MapId::new(1, 3);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 4)));
    }

    #[test]
    fn next_map_e1m3_secret() {
        let id = MapId::new(1, 3);
        assert_eq!(id.next_map(true), Some(MapId::new(1, 9)));
    }

    #[test]
    fn next_map_e1m4_normal() {
        let id = MapId::new(1, 4);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 5)));
    }

    #[test]
    fn next_map_e1m5_normal() {
        let id = MapId::new(1, 5);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 6)));
    }

    #[test]
    fn next_map_e1m6_normal() {
        let id = MapId::new(1, 6);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 7)));
    }

    #[test]
    fn next_map_e1m7_normal() {
        let id = MapId::new(1, 7);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 8)));
    }

    #[test]
    fn next_map_e1m8_ends_episode() {
        let id = MapId::new(1, 8);
        assert_eq!(id.next_map(false), None);
    }

    #[test]
    fn next_map_e1m9_returns_to_e1m4() {
        let id = MapId::new(1, 9);
        assert_eq!(id.next_map(false), Some(MapId::new(1, 4)));
    }

    // --- next_map: Doom 1 Episode 2 ---

    #[test]
    fn next_map_e2m1_normal() {
        let id = MapId::new(2, 1);
        assert_eq!(id.next_map(false), Some(MapId::new(2, 2)));
    }

    #[test]
    fn next_map_e2m3_secret() {
        let id = MapId::new(2, 3);
        assert_eq!(id.next_map(true), Some(MapId::new(2, 9)));
    }

    #[test]
    fn next_map_e2m8_ends_episode() {
        let id = MapId::new(2, 8);
        assert_eq!(id.next_map(false), None);
    }

    #[test]
    fn next_map_e2m9_returns_to_e2m6() {
        let id = MapId::new(2, 9);
        assert_eq!(id.next_map(false), Some(MapId::new(2, 6)));
    }

    // --- next_map: Doom 1 Episode 3 ---

    #[test]
    fn next_map_e3m1_normal() {
        let id = MapId::new(3, 1);
        assert_eq!(id.next_map(false), Some(MapId::new(3, 2)));
    }

    #[test]
    fn next_map_e3m3_secret() {
        let id = MapId::new(3, 3);
        assert_eq!(id.next_map(true), Some(MapId::new(3, 9)));
    }

    #[test]
    fn next_map_e3m8_ends_episode() {
        let id = MapId::new(3, 8);
        assert_eq!(id.next_map(false), None);
    }

    #[test]
    fn next_map_e3m9_returns_to_e3m7() {
        let id = MapId::new(3, 9);
        assert_eq!(id.next_map(false), Some(MapId::new(3, 7)));
    }

    // --- next_map: Doom 2 ---

    #[test]
    fn next_map_map01_normal() {
        let id = MapId::doom2(1);
        assert_eq!(id.next_map(false), Some(MapId::doom2(2)));
    }

    #[test]
    fn next_map_map14_normal() {
        let id = MapId::doom2(14);
        assert_eq!(id.next_map(false), Some(MapId::doom2(15)));
    }

    #[test]
    fn next_map_map15_normal() {
        let id = MapId::doom2(15);
        assert_eq!(id.next_map(false), Some(MapId::doom2(16)));
    }

    #[test]
    fn next_map_map15_secret() {
        let id = MapId::doom2(15);
        assert_eq!(id.next_map(true), Some(MapId::doom2(31)));
    }

    #[test]
    fn next_map_map16_normal() {
        let id = MapId::doom2(16);
        assert_eq!(id.next_map(false), Some(MapId::doom2(17)));
    }

    #[test]
    fn next_map_map29_normal() {
        let id = MapId::doom2(29);
        assert_eq!(id.next_map(false), Some(MapId::doom2(30)));
    }

    #[test]
    fn next_map_map30_ends_game() {
        let id = MapId::doom2(30);
        assert_eq!(id.next_map(false), None);
    }

    #[test]
    fn next_map_map31_normal_goes_to_map16() {
        let id = MapId::doom2(31);
        assert_eq!(id.next_map(false), Some(MapId::doom2(16)));
    }

    #[test]
    fn next_map_map31_secret_goes_to_map32() {
        let id = MapId::doom2(31);
        assert_eq!(id.next_map(true), Some(MapId::doom2(32)));
    }

    #[test]
    fn next_map_map32_goes_to_map16() {
        let id = MapId::doom2(32);
        assert_eq!(id.next_map(false), Some(MapId::doom2(16)));
    }

    // --- is_final_map ---

    #[test]
    fn is_final_map_e1m8() {
        assert!(MapId::new(1, 8).is_final_map());
    }

    #[test]
    fn is_final_map_e2m8() {
        assert!(MapId::new(2, 8).is_final_map());
    }

    #[test]
    fn is_final_map_e3m8() {
        assert!(MapId::new(3, 8).is_final_map());
    }

    #[test]
    fn is_final_map_map30() {
        assert!(MapId::doom2(30).is_final_map());
    }

    #[test]
    fn is_not_final_map_e1m1() {
        assert!(!MapId::new(1, 1).is_final_map());
    }

    #[test]
    fn is_not_final_map_e1m9() {
        assert!(!MapId::new(1, 9).is_final_map());
    }

    #[test]
    fn is_not_final_map_map15() {
        assert!(!MapId::doom2(15).is_final_map());
    }

    #[test]
    fn is_not_final_map_map31() {
        assert!(!MapId::doom2(31).is_final_map());
    }

    // --- par_time ---

    #[test]
    fn par_time_e1m1_lookup() {
        assert_eq!(MapId::new(1, 1).par_time(), 30 * 35);
    }

    #[test]
    fn par_time_e1m9_lookup() {
        assert_eq!(MapId::new(1, 9).par_time(), 165 * 35);
    }

    #[test]
    fn par_time_e2m1_lookup() {
        assert_eq!(MapId::new(2, 1).par_time(), 90 * 35);
    }

    #[test]
    fn par_time_map10_lookup() {
        // MAP10 par = 90 seconds
        assert_eq!(MapId::doom2(10).par_time(), 90 * 35);
    }

    #[test]
    fn par_time_map30_lookup() {
        // MAP30 par = 180 seconds
        assert_eq!(MapId::doom2(30).par_time(), 180 * 35);
    }

    // --- map_name ---

    #[test]
    fn map_name_e1m1() {
        assert_eq!(MapId::new(1, 1).map_name(), "E1M1");
    }

    #[test]
    fn map_name_e3m9() {
        assert_eq!(MapId::new(3, 9).map_name(), "E3M9");
    }

    #[test]
    fn map_name_map01() {
        assert_eq!(MapId::doom2(1).map_name(), "MAP01");
    }

    #[test]
    fn map_name_map10() {
        assert_eq!(MapId::doom2(10).map_name(), "MAP10");
    }

    #[test]
    fn map_name_map31() {
        assert_eq!(MapId::doom2(31).map_name(), "MAP31");
    }

    // =======================================================================
    // GamePhaseController tests
    // =======================================================================

    /// Helper: create a `GameState` with a player for testing.
    fn make_test_game_state(level_name: &str) -> GameState {
        let mut gs = GameState::new(level_name);
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    #[test]
    fn controller_starts_in_playing() {
        let ctrl = GamePhaseController::new(MapId::new(1, 1));
        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.current_map(), MapId::new(1, 1));
    }

    #[test]
    fn controller_starts_at_title() {
        let ctrl = GamePhaseController::new_at_title();
        assert!(matches!(ctrl.phase(), GamePhase::TitleScreen));
    }

    #[test]
    fn playing_to_intermission_on_normal_exit() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        assert!(gs.exit_request.is_none(), "exit_request must be consumed");
    }

    #[test]
    fn playing_to_intermission_on_secret_exit() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 3));
        let mut gs = make_test_game_state("E1M3");
        gs.exit_request = Some(ExitRequest::Secret);

        ctrl.tick(&mut gs);

        match ctrl.phase() {
            GamePhase::Intermission { next_map, .. } => {
                assert_eq!(*next_map, MapId::new(1, 9));
            }
            _ => panic!("expected Intermission phase"),
        }
    }

    #[test]
    fn intermission_next_map_is_correct() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        match ctrl.phase() {
            GamePhase::Intermission { next_map, .. } => {
                assert_eq!(*next_map, MapId::new(1, 2));
            }
            _ => panic!("expected Intermission phase"),
        }
    }

    /// Press use through the tally until it is over.
    fn leave_tally(ctrl: &mut GamePhaseController, gs: &mut GameState) {
        for tic in 0..100 {
            if !matches!(ctrl.phase(), GamePhase::Intermission { .. })
                || ctrl.should_load_map().is_some()
            {
                return;
            }
            ctrl.set_buttons(if tic % 2 == 0 { BT_USE } else { 0 });
            ctrl.tick(gs);
        }
        panic!("still in the intermission");
    }

    #[test]
    fn the_tally_waits_for_a_button_and_stays_up_until_the_load() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.exit_request = Some(ExitRequest::Normal);
        for _ in 0..5_000 {
            ctrl.tick(&mut gs);
        }
        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        assert_eq!(ctrl.should_load_map(), None);

        leave_tally(&mut ctrl, &mut gs);
        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        assert_eq!(ctrl.should_load_map(), Some(MapId::new(1, 2)));
        ctrl.clear_load_request();
        assert!(ctrl.should_load_map().is_none());
        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.current_map(), MapId::new(1, 2));
    }

    #[test]
    fn leaving_a_level_takes_powers_keys_and_tints_away() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        let player = gs.player.handle;
        gs.player.powers = [100; crate::player::NUM_POWERS];
        gs.player.keys = 0x3f;
        gs.player.damage_count = 40;
        gs.player.bonus_count = 6;
        gs.player.extra_light = 2;
        if let Some(mo) = gs.mobjslab.get_mut(player) {
            mo.flags |= crate::mobj::flags::MF_SHADOW;
        }
        gs.exit_request = Some(ExitRequest::Normal);
        ctrl.tick(&mut gs);
        let p = &gs.player;
        assert_eq!((p.powers, p.keys), ([0; crate::player::NUM_POWERS], 0));
        assert_eq!((p.damage_count, p.bonus_count, p.extra_light), (0, 0, 0));
        let mo = gs.mobjslab.get(player).expect("player");
        assert_eq!(mo.flags & crate::mobj::flags::MF_SHADOW, 0);
    }

    #[test]
    fn a_finished_secret_level_is_remembered() {
        // E1M9 marks itself; the exit into it only counts once left.
        for (map, exit, during) in [
            (MapId::new(1, 9), ExitRequest::Normal, true),
            (MapId::new(1, 3), ExitRequest::Secret, false),
        ] {
            let mut ctrl = GamePhaseController::new(map);
            let mut gs = make_test_game_state(&map.map_name());
            gs.exit_request = Some(exit);
            ctrl.tick(&mut gs);
            match ctrl.phase() {
                GamePhase::Intermission { tally, .. } => assert_eq!(tally.did_secret(), during),
                other => panic!("expected Intermission, got {other:?}"),
            }
            leave_tally(&mut ctrl, &mut gs);
            assert!(gs.player.did_secret);
        }
    }

    #[test]
    fn intermission_stats_are_captured() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.player.kill_count = 10;
        gs.stats.total_kills = 20;
        gs.stats.level_time = 350;
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        match ctrl.phase() {
            GamePhase::Intermission { tally, .. } => {
                assert_eq!(tally.stage(), IntermissionStage::Tally);
                assert_eq!(tally.left(), MapId::new(1, 1));
                assert_eq!(tally.next(), MapId::new(1, 2));
            }
            _ => panic!("expected Intermission"),
        }
        ctrl.set_buttons(BT_USE);
        ctrl.tick(&mut gs);
        match ctrl.phase() {
            GamePhase::Intermission { tally, .. } => {
                assert_eq!(tally.percentages()[0], Some(50));
                assert_eq!(tally.time(), Some(10));
            }
            _ => panic!("expected Intermission"),
        }
    }

    #[test]
    fn phase_tic_increments_during_intermission() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs); // transitions to Intermission, phase_tic = 0
        let tic_after_transition = ctrl.phase_tic();

        ctrl.tick(&mut gs); // phase_tic = 1
        assert!(ctrl.phase_tic() > tic_after_transition);
    }

    #[test]
    fn final_map_goes_to_finale() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 8));
        let mut gs = make_test_game_state("E1M8");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        assert!(matches!(ctrl.phase(), GamePhase::Finale { .. }));
    }

    #[test]
    fn doom1_finale_ignores_skip_and_stays_up() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 8));
        let mut gs = make_test_game_state("E1M8");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs); // -> Finale
        for _ in 0..10_000 {
            ctrl.set_buttons(BT_USE);
            ctrl.tick(&mut gs);
        }

        let finale = ctrl.finale().expect("still in the finale");
        assert_eq!(finale.stage(), crate::finale::FinaleStage::ArtScreen);
        assert_eq!(ctrl.should_load_map(), None);
    }

    #[test]
    fn title_screen_advance_to_playing() {
        let mut ctrl = GamePhaseController::new_at_title();
        ctrl.advance_to_playing();

        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert!(ctrl.should_load_map().is_some());
    }

    #[test]
    fn start_new_game() {
        let mut ctrl = GamePhaseController::new_at_title();
        ctrl.start_new_game(MapId::new(2, 1));

        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.current_map(), MapId::new(2, 1));
        assert_eq!(ctrl.should_load_map(), Some(MapId::new(2, 1)));
    }

    #[test]
    fn exit_request_consumed_after_transition() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        assert!(gs.exit_request.is_none());
    }

    #[test]
    fn no_exit_request_stays_in_playing() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");

        ctrl.tick(&mut gs);
        ctrl.tick(&mut gs);
        ctrl.tick(&mut gs);

        assert!(matches!(ctrl.phase(), GamePhase::Playing));
    }

    #[test]
    fn finale_starts_with_the_episode_text_and_music() {
        let mut ctrl = GamePhaseController::new(MapId::new(2, 8));
        let mut gs = make_test_game_state("E2M8");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs); // -> Finale
        for _ in 0..40 {
            ctrl.tick(&mut gs);
        }

        let finale = ctrl.finale().expect("finale");
        assert_eq!(finale.flat(), "SFLR6_1");
        assert_eq!(finale.text(), crate::finale::text::E2TEXT);
        assert_eq!(finale.text_chars(), 10);
        assert_eq!(
            ctrl.take_finale_audio(),
            vec![FinaleAudio::Music(crate::finale::MUSIC_VICTORY)]
        );
        assert_eq!(ctrl.take_finale_audio(), Vec::new());
        assert!(!ctrl.finale_key_down(), "keys do nothing outside the cast");
    }

    fn leave_doom2_map(map: u8, exit: ExitRequest) -> GamePhaseController {
        let mut ctrl = GamePhaseController::new(MapId::doom2(map));
        let mut gs = make_test_game_state(&format!("MAP{map:02}"));
        gs.exit_request = Some(exit);
        ctrl.tick(&mut gs); // -> Intermission
        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        leave_tally(&mut ctrl, &mut gs);
        ctrl
    }

    #[test]
    fn doom2_map06_shows_text_then_button_loads_map07() {
        let mut ctrl = leave_doom2_map(6, ExitRequest::Normal);
        let mut gs = make_test_game_state("MAP06");
        match ctrl.phase() {
            GamePhase::Finale { finale, next_map } => {
                assert_eq!(finale.flat(), "SLIME16");
                assert_eq!(*next_map, Some(MapId::doom2(7)));
            }
            other => panic!("expected Finale, got {other:?}"),
        }
        assert_eq!(ctrl.should_load_map(), None);
        // Buttons are ignored for the first 50 tics.
        for _ in 0..=crate::finale::COMMERCIAL_SKIP_DELAY {
            ctrl.set_buttons(BT_USE);
            ctrl.tick(&mut gs);
        }
        assert!(ctrl.finale().is_some());
        // No button: no change.
        ctrl.tick(&mut gs);
        assert!(ctrl.finale().is_some());
        ctrl.set_buttons(BT_USE);
        ctrl.tick(&mut gs);
        assert!(ctrl.finale().is_some(), "up until the map is loaded");
        assert_eq!(ctrl.should_load_map(), Some(MapId::doom2(7)));
        ctrl.clear_load_request();
        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.current_map(), MapId::doom2(7));
    }

    #[test]
    fn doom2_secret_exits_show_their_texts() {
        let ctrl = leave_doom2_map(15, ExitRequest::Secret);
        match ctrl.phase() {
            GamePhase::Finale { finale, next_map } => {
                assert_eq!(finale.text(), crate::finale::text::C5TEXT);
                assert_eq!(*next_map, Some(MapId::doom2(31)));
            }
            other => panic!("expected Finale, got {other:?}"),
        }
        let ctrl = leave_doom2_map(31, ExitRequest::Secret);
        assert!(matches!(
            ctrl.phase(),
            GamePhase::Finale { next_map: Some(m), .. } if *m == MapId::doom2(32)
        ));
        // Normal exits from MAP15 and MAP31 skip the text.
        let ctrl = leave_doom2_map(15, ExitRequest::Normal);
        assert_eq!(ctrl.should_load_map(), Some(MapId::doom2(16)));
    }

    #[test]
    fn final_doom_missions_use_their_own_texts() {
        let mut ctrl = GamePhaseController::new(MapId::doom2(11));
        ctrl.set_mission(FinaleMission::Plutonia);
        let mut gs = make_test_game_state("MAP11");
        gs.exit_request = Some(ExitRequest::Normal);
        ctrl.tick(&mut gs);
        leave_tally(&mut ctrl, &mut gs);
        let finale = ctrl.finale().expect("finale");
        assert_eq!(finale.mission(), FinaleMission::Plutonia);
        assert_eq!(finale.text(), crate::finale::text::P2TEXT);
    }

    #[test]
    fn doom2_map30_cast_call_loops_until_the_menu() {
        let mut ctrl = leave_doom2_map(30, ExitRequest::Normal);
        let mut gs = make_test_game_state("MAP30");
        assert!(matches!(
            ctrl.phase(),
            GamePhase::Finale { next_map: None, .. }
        ));
        for _ in 0..=crate::finale::COMMERCIAL_SKIP_DELAY {
            ctrl.tick(&mut gs);
        }
        ctrl.set_buttons(BT_USE);
        ctrl.tick(&mut gs);
        let finale = ctrl.finale().expect("cast");
        assert_eq!(finale.stage(), crate::finale::FinaleStage::Cast);
        assert!(ctrl.finale_key_down());
        for _ in 0..10_000 {
            ctrl.tick(&mut gs);
        }
        assert!(ctrl.finale().is_some());
        assert_eq!(ctrl.should_load_map(), None);
        ctrl.start_new_game(MapId::doom2(1));
        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.take_finale_audio(), Vec::new());
        assert!(!ctrl.finale_key_down());
    }

    #[test]
    fn doom2_map30_shows_the_tally_before_the_finale() {
        let mut ctrl = GamePhaseController::new(MapId::doom2(30));
        let mut gs = make_test_game_state("MAP30");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        assert!(matches!(
            ctrl.phase(),
            GamePhase::Intermission {
                finale_after: true,
                ..
            }
        ));
    }

    #[test]
    fn doom2_map15_secret_to_map31() {
        let mut ctrl = GamePhaseController::new(MapId::doom2(15));
        let mut gs = make_test_game_state("MAP15");
        gs.exit_request = Some(ExitRequest::Secret);

        ctrl.tick(&mut gs);

        match ctrl.phase() {
            GamePhase::Intermission { next_map, .. } => {
                assert_eq!(*next_map, MapId::doom2(31));
            }
            _ => panic!("expected Intermission"),
        }
    }

    #[test]
    fn doom2_map01_normal_exit_goes_to_map02() {
        let mut ctrl = GamePhaseController::new(MapId::doom2(1));
        let mut gs = make_test_game_state("MAP01");
        gs.exit_request = Some(ExitRequest::Normal);

        ctrl.tick(&mut gs);

        match ctrl.phase() {
            GamePhase::Intermission { next_map, .. } => {
                assert_eq!(*next_map, MapId::doom2(2));
            }
            _ => panic!("expected Intermission"),
        }
    }

    #[test]
    fn phase_tic_resets_on_transition() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");

        // Tick a few times in Playing
        for _ in 0..5 {
            ctrl.tick(&mut gs);
        }

        gs.exit_request = Some(ExitRequest::Normal);
        ctrl.tick(&mut gs); // -> Intermission

        // phase_tic should be reset (it's 0, then incremented to 1 on next tick)
        // After the transition tick, phase_tic was reset to 0 then incremented by 1
        // Actually: tick increments first, then checks exit. So phase_tic is some value,
        // but then reset to 0 during transition. Let's verify it resets.
        assert_eq!(ctrl.phase_tic(), 0);
    }

    #[test]
    fn doom1_secret_exit_always_leads_to_map9() {
        // G_DoCompleted: `if (secretexit) wminfo.next = 8;`
        assert_eq!(MapId::new(1, 1).next_map(true), Some(MapId::new(1, 9)));
        assert_eq!(MapId::new(4, 2).next_map(true), Some(MapId::new(4, 9)));
        // Doom II only routes secret exits from MAP15 and MAP31.
        assert_eq!(MapId::doom2(1).next_map(true), Some(MapId::doom2(2)));
    }

    #[test]
    fn doom1_map9_returns_to_the_episode_specific_map() {
        assert_eq!(MapId::new(1, 9).next_map(false), Some(MapId::new(1, 4)));
        assert_eq!(MapId::new(2, 9).next_map(false), Some(MapId::new(2, 6)));
        assert_eq!(MapId::new(3, 9).next_map(false), Some(MapId::new(3, 7)));
        assert_eq!(MapId::new(4, 9).next_map(false), Some(MapId::new(4, 3)));
        assert_eq!(MapId::new(5, 9).next_map(false), None);
    }

    #[test]
    fn episode4_progresses_like_the_others() {
        assert_eq!(MapId::new(4, 1).next_map(false), Some(MapId::new(4, 2)));
        assert_eq!(MapId::new(4, 8).next_map(false), None);
    }

    #[test]
    fn e1m8_secret_exit_still_ends_the_episode() {
        // G_DoCompleted checks `gamemap == 8` before the secret exit.
        let mut ctrl = GamePhaseController::new(MapId::new(1, 8));
        let mut gs = make_test_game_state("E1M8");
        gs.exit_request = Some(ExitRequest::Secret);

        ctrl.tick(&mut gs);

        assert!(matches!(ctrl.phase(), GamePhase::Finale { .. }));
    }

    #[test]
    fn multiple_level_transitions() {
        // Play through E1M1 -> E1M2 -> E1M3
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        let mut gs = make_test_game_state("E1M1");

        // Exit E1M1
        gs.exit_request = Some(ExitRequest::Normal);
        ctrl.tick(&mut gs);
        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        leave_tally(&mut ctrl, &mut gs);
        assert_eq!(ctrl.should_load_map(), Some(MapId::new(1, 2)));
        ctrl.clear_load_request();
        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert_eq!(ctrl.current_map(), MapId::new(1, 2));

        // Exit E1M2
        gs.exit_request = Some(ExitRequest::Normal);
        ctrl.tick(&mut gs);
        assert!(matches!(ctrl.phase(), GamePhase::Intermission { .. }));
        leave_tally(&mut ctrl, &mut gs);
        assert_eq!(ctrl.should_load_map(), Some(MapId::new(1, 3)));
    }

    #[test]
    fn advance_to_playing_noop_when_already_playing() {
        let mut ctrl = GamePhaseController::new(MapId::new(1, 1));
        ctrl.advance_to_playing(); // should be a no-op

        assert!(matches!(ctrl.phase(), GamePhase::Playing));
        assert!(ctrl.should_load_map().is_none());
    }

    #[test]
    fn map_id_equality() {
        assert_eq!(MapId::new(1, 1), MapId::new(1, 1));
        assert_ne!(MapId::new(1, 1), MapId::new(1, 2));
        assert_ne!(MapId::new(1, 1), MapId::new(2, 1));
        assert_ne!(MapId::new(1, 1), MapId::doom2(1));
    }

    #[test]
    fn map_id_copy() {
        let a = MapId::new(1, 1);
        let b = a; // Copy
        assert_eq!(a, b);
    }

    #[test]
    fn doom2_linear_progression_map20_to_map21() {
        let id = MapId::doom2(20);
        assert_eq!(id.next_map(false), Some(MapId::doom2(21)));
    }

    #[test]
    fn doom2_map32_secret_exit_still_goes_to_map16() {
        // MAP32 doesn't have a further secret — secret_exit is ignored
        let id = MapId::doom2(32);
        assert_eq!(id.next_map(true), Some(MapId::doom2(16)));
    }

    #[test]
    fn parse_map_name_distinguishes_doom1_from_doom2() {
        assert_eq!(MapId::from_name("E1M1"), Some(MapId::new(1, 1)));
        assert_eq!(MapId::from_name("MAP01"), Some(MapId::doom2(1)));
        assert_eq!(MapId::from_name("map09"), Some(MapId::doom2(9)));
    }
}

#[cfg(test)]
mod havoc_tests {
    use super::*;

    #[test]
    fn havoc_panic_from_name() {
        let name = "E❤M1";
        let _ = MapId::from_name(name);
    }
}
