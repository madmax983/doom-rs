//! Which of the 14 `PLAYPAL` palettes tints the screen: red for damage and
//! berserk, gold for pickups, green for the radiation suit.
//!
//! A port of `ST_doPaletteStuff` (`st_stuff.c`). The tint is worked out from
//! the player each time the status bar is drawn; nothing here keeps time.

use crate::player::{PlayerState, powers};

/// `STARTREDPALS`.
const START_RED: u8 = 1;
/// `NUMREDPALS`.
const NUM_RED: u32 = 8;
/// `STARTBONUSPALS`.
const START_BONUS: u8 = 9;
/// `NUMBONUSPALS`.
const NUM_BONUS: u32 = 4;
/// `RADIATIONPAL`.
const RADIATION: u8 = 13;

/// The palette for `player`: damage or a fading berserk first, then pickups,
/// then the suit, which blinks during its last four seconds.
///
/// ```
/// use doom_game::{PlayerState, screen_palette::player_palette};
///
/// let mut player = PlayerState::default();
/// assert_eq!(player_palette(&player), 0);
/// player.bonus_count = 6;
/// assert_eq!(player_palette(&player), 10);
/// player.damage_count = 20;
/// assert_eq!(player_palette(&player), 4);
/// ```
#[must_use]
pub fn player_palette(player: &PlayerState) -> u8 {
    // Berserk starts at 12 and takes 64 tics per step to fade.
    let berserk = match player.powers[powers::PW_STRENGTH] {
        0 => 0,
        tics => 12u32.saturating_sub(tics >> 6),
    };
    let red = player.damage_count.max(berserk);
    if red != 0 {
        return START_RED + step(red, NUM_RED);
    }
    if player.bonus_count != 0 {
        return START_BONUS + step(player.bonus_count, NUM_BONUS);
    }
    let suit = player.powers[powers::PW_IRONFEET];
    if suit > 4 * 32 || suit & 8 != 0 {
        return RADIATION;
    }
    0
}

/// `(count + 7) >> 3`, held below `palettes`. Verified in
/// `proofs.rs::lemma_palette_step`.
fn step(count: u32, palettes: u32) -> u8 {
    (count.saturating_add(7) >> 3).min(palettes - 1) as u8
}

/// `st_palette`, and the palette the screen really shows.
///
/// Vanilla sets the screen's palette only when `st_palette` changes, and
/// changing the gamma sets the normal one behind its back. So F11 during a
/// flash drops the tint until the next step of the flash.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScreenPalette {
    /// `st_palette`; `None` stands for the -1 of `ST_initData`.
    last: Option<u8>,
    shown: u8,
}

impl ScreenPalette {
    /// The `PLAYPAL` index on screen.
    #[must_use]
    pub const fn shown(self) -> u8 {
        self.shown
    }

    /// `ST_doPaletteStuff`, on every frame drawn of a level.
    ///
    /// `chex`: Chex Quest turns red into the suit's green.
    pub fn draw_level(&mut self, player: &PlayerState, chex: bool) {
        let mut palette = player_palette(player);
        if chex && (START_RED..START_BONUS).contains(&palette) {
            palette = RADIATION;
        }
        if self.last != Some(palette) {
            self.last = Some(palette);
            self.shown = palette;
        }
    }

    /// `M_Responder`'s `I_SetPalette` after a gamma change.
    pub const fn gamma_changed(&mut self) {
        self.shown = 0;
    }

    /// Anything but a level is on screen, or a new level starts
    /// (`D_Display`, `ST_Stop`, `ST_initData`).
    pub const fn reset(&mut self) {
        *self = Self {
            last: None,
            shown: 0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(set: impl FnOnce(&mut PlayerState)) -> u8 {
        let mut player = PlayerState::default();
        set(&mut player);
        player_palette(&player)
    }

    #[test]
    fn damage_steps_every_eight_points() {
        let red = |n| palette(|p| p.damage_count = n);
        assert_eq!([red(0), red(1), red(8), red(9)], [0, 2, 2, 3]);
        assert_eq!([red(48), red(49), red(100)], [7, 8, 8]);
    }

    #[test]
    fn pickups_are_gold_and_yield_to_damage() {
        let gold = |n| palette(|p| p.bonus_count = n);
        assert_eq!([gold(1), gold(8), gold(9), gold(17)], [10, 10, 11, 12]);
        assert_eq!(gold(200), 12);
        assert_eq!(
            palette(|p| {
                p.bonus_count = 6;
                p.damage_count = 1;
            }),
            2
        );
    }

    #[test]
    fn berserk_fades_over_twelve_steps_of_64_tics() {
        let tint = |tics| palette(|p| p.powers[powers::PW_STRENGTH] = tics);
        assert_eq!([tint(1), tint(64 * 4), tint(64 * 11)], [3, 2, 2]);
        assert_eq!([tint(64 * 12), tint(u32::MAX)], [0, 0]);
        // Worse damage shows through.
        assert_eq!(
            palette(|p| {
                p.powers[powers::PW_STRENGTH] = 1;
                p.damage_count = 40;
            }),
            6
        );
    }

    #[test]
    fn the_suit_is_green_and_blinks_at_the_end() {
        let suit = |tics| palette(|p| p.powers[powers::PW_IRONFEET] = tics);
        assert_eq!([suit(2100), suit(129)], [13, 13]);
        assert_eq!([suit(128), suit(120), suit(8), suit(7)], [0, 13, 13, 0]);
    }

    #[test]
    fn chex_quest_never_shows_red() {
        let mut player = PlayerState::default();
        let mut screen = ScreenPalette::default();
        player.damage_count = 30;
        screen.draw_level(&player, true);
        assert_eq!(screen.shown(), 13);
        player.damage_count = 0;
        player.bonus_count = 1;
        screen.draw_level(&player, true);
        assert_eq!(screen.shown(), 10);
    }

    #[test]
    fn a_gamma_change_hides_the_tint_until_its_next_step() {
        let mut player = PlayerState::default();
        let mut screen = ScreenPalette::default();
        player.damage_count = 17;
        screen.draw_level(&player, false);
        assert_eq!(screen.shown(), 4);
        screen.gamma_changed();
        screen.draw_level(&player, false);
        assert_eq!(screen.shown(), 0);
        player.damage_count = 16;
        screen.draw_level(&player, false);
        assert_eq!(screen.shown(), 3);
        screen.reset();
        assert_eq!(screen.shown(), 0);
        screen.draw_level(&player, false);
        assert_eq!(screen.shown(), 3);
    }
}
