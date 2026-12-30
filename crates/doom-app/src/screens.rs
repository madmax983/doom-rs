//! Which screen was drawn last, and the melt from it to the next one
//! (`wipegamestate` and the wipe loop of `D_Display`).

use doom_game::MRandom;
use doom_game::finale::FinaleStage;
use doom_renderer::{Framebuffer, ScreenWipe};

/// The kinds of screen the game melts between (`gamestate_t`; each finale
/// stage also melts in).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The title and credit pages.
    Title,
    /// A level.
    Level,
    /// The tally and the map between levels.
    Intermission,
    /// One stage of the finale.
    Finale(FinaleStage),
}

/// Vanilla's melt loop, spread over the calls of the host's event loop.
///
/// A melt stops the game: no tic runs from the first frame of the new screen
/// until the frame after the melt has ended.
#[derive(Default)]
pub struct ScreenChanges {
    /// The screen drawn last; `None` right after a level load, so that even
    /// level to level melts.
    drawn: Option<Screen>,
    /// Whether anything has been drawn yet.
    any_drawn: bool,
    /// Whether melts are shown. Off, a change of screen only draws a melt's
    /// random bytes, which the status bar face needs.
    enabled: bool,
    melt: Option<Box<ScreenWipe>>,
}

impl ScreenChanges {
    /// Show melts from now on, or stop doing so.
    pub const fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// A level was loaded, so its first frame is a new screen even after
    /// another level (`G_DoLoadLevel` sets `wipegamestate` to -1).
    pub const fn level_loaded(&mut self) {
        self.drawn = None;
    }

    /// Whether the current game (or title screen) has been drawn.
    pub const fn has_drawn(&self) -> bool {
        self.drawn.is_some()
    }

    /// Whether a melt is under way.
    pub fn melting(&self) -> bool {
        self.melt.as_ref().is_some_and(|melt| !melt.is_done())
    }

    /// Advance a melt by one tic. Returns `false` once there is none, and the
    /// game may run.
    pub fn tick_melt(&mut self) -> bool {
        match &mut self.melt {
            Some(melt) if !melt.is_done() => {
                melt.tick();
                true
            }
            _ => {
                self.melt = None;
                false
            }
        }
    }

    /// Draw the melt over `fb`, if one is up. The last frame of a melt stays
    /// until the game has run again.
    pub fn draw_melt(&self, fb: &mut Framebuffer) -> bool {
        self.melt.as_ref().map(|melt| melt.render(fb)).is_some()
    }

    /// Whether drawing `screen` changes the screen. The title is what a game
    /// starts from, so it never melts in first.
    pub fn changes_to(&self, screen: Screen) -> bool {
        self.drawn != Some(screen) && (self.any_drawn || screen != Screen::Title)
    }

    /// `screen` has been drawn into `end`; `start` holds the frame before it
    /// if this is a change to show as a melt.
    pub fn drew(
        &mut self,
        screen: Screen,
        start: Option<Framebuffer>,
        end: &mut Framebuffer,
        random: &mut MRandom,
    ) {
        let changed = self.changes_to(screen);
        self.drawn = Some(screen);
        self.any_drawn = true;
        if !changed {
            return;
        }
        match start {
            Some(start) => {
                let mut melt = ScreenWipe::new(start, end.clone(), random);
                // Vanilla never shows the frame before the first step.
                melt.tick();
                melt.render(end);
                self.melt = Some(Box::new(melt));
            }
            None => random.skip_melt(),
        }
    }

    /// Whether melts are shown.
    pub const fn enabled(&self) -> bool {
        self.enabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(color: u8) -> Framebuffer {
        let mut fb = Framebuffer::new();
        fb.clear(color);
        fb
    }

    fn show(screens: &mut ScreenChanges, screen: Screen, random: &mut MRandom) {
        let start = (screens.enabled() && screens.changes_to(screen)).then(|| frame(1));
        screens.drew(screen, start, &mut frame(2), random);
    }

    #[test]
    fn only_a_change_of_screen_melts() {
        let mut screens = ScreenChanges::default();
        screens.set_enabled(true);
        let mut random = MRandom::default();
        show(&mut screens, Screen::Title, &mut random);
        assert!(!screens.melting(), "the title is the first screen");
        show(&mut screens, Screen::Level, &mut random);
        assert!(screens.melting());
        assert_eq!(random.index(), 64);
        while screens.tick_melt() {}
        show(&mut screens, Screen::Level, &mut random);
        assert!(!screens.melting());
        screens.level_loaded();
        show(&mut screens, Screen::Level, &mut random);
        assert!(screens.melting(), "from level to level too");
        while screens.tick_melt() {}
        show(&mut screens, Screen::Finale(FinaleStage::Text), &mut random);
        while screens.tick_melt() {}
        show(&mut screens, Screen::Finale(FinaleStage::Cast), &mut random);
        assert!(screens.melting());
        while screens.tick_melt() {}
        show(&mut screens, Screen::Title, &mut random);
        assert!(screens.melting(), "back to the title");
    }

    #[test]
    fn a_melt_ends_on_the_new_screen_and_holds_it_until_the_next_tic() {
        let mut screens = ScreenChanges::default();
        screens.set_enabled(true);
        show(&mut screens, Screen::Level, &mut MRandom::default());
        while screens.melting() {
            assert!(screens.tick_melt());
        }
        let mut fb = frame(9);
        assert!(screens.draw_melt(&mut fb));
        assert!(fb.data.iter().all(|&p| p == 2));
        assert!(!screens.tick_melt(), "now the game runs");
        assert!(!screens.draw_melt(&mut fb));
    }

    #[test]
    fn with_melts_off_only_the_random_bytes_are_drawn() {
        let mut screens = ScreenChanges::default();
        let mut random = MRandom::default();
        show(&mut screens, Screen::Level, &mut random);
        assert!(!screens.melting());
        assert_eq!(random.index(), 64);
    }
}
