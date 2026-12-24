//! Vanilla menu message boxes (`M_StartMessage` and the strings in
//! `d_englsh.h` / `dstrings.c`).
//!
//! A message box replaces the menu on screen until the player answers it.
//! Boxes that ask a question (quit, Nightmare, end game, quicksave and
//! quickload) only take `y`, `n`, space or Escape; the rest go away on any
//! key. Either way the menu closes afterwards, as in vanilla `M_Responder`.

use crate::prelude::*;

/// `PRESSKEY`.
pub const PRESS_KEY: &str = "press a key.";
/// `PRESSYN`.
pub const PRESS_YN: &str = "press y or n.";
/// `DOSY`: the line under every quit message.
pub const DOSY: &str = "(press y to quit to dos.)";

/// `SWSTRING`: a shareware player picked episode 2 or 3.
pub const SHAREWARE_EPISODE_MESSAGE: &str = crate::strings::SWSTRING;
/// `NIGHTMARE`: confirmation before starting on Nightmare.
pub const NIGHTMARE_MESSAGE: &str = crate::strings::NIGHTMARE;
/// `ENDGAME`: confirmation before ending the game.
pub const END_GAME_MESSAGE: &str = crate::strings::ENDGAME;
/// `SAVEDEAD`: Save Game picked without a game in progress.
pub const SAVE_DEAD_MESSAGE: &str = crate::strings::SAVEDEAD;

/// `doom1_endmsg`: quit messages for Doom 1.
pub const QUIT_MESSAGES_DOOM1: [&str; 8] = [
    "are you sure you want to\nquit this great game?",
    "please don't leave, there's more\ndemons to toast!",
    "let's beat it -- this is turning\ninto a bloodbath!",
    "i wouldn't leave if i were you.\ndos is much worse.",
    "you're trying to say you like dos\nbetter than me, right?",
    "don't leave yet -- there's a\ndemon around that corner!",
    "ya know, next time you come in here\ni'm gonna toast ya.",
    "go ahead and leave. see if i care.",
];

/// `doom2_endmsg`: quit messages for Doom II, TNT and Plutonia.
pub const QUIT_MESSAGES_DOOM2: [&str; 8] = [
    "are you sure you want to\nquit this great game?",
    "you want to quit?\nthen, thou hast lost an eighth!",
    "don't go now, there's a \ndimensional shambler waiting\nat the dos prompt!",
    "get outta here and go back\nto your boring programs.",
    "if i were your boss, i'd \n deathmatch ya in a minute!",
    "look, bud. you leave now\nand you forfeit your body count!",
    "just leave. when you come\nback, i'll be waiting with a bat.",
    "you're lucky i don't smack\nyou for thinking about leaving.",
];

/// `quitsounds`: played when a Doom 1 player confirms quitting.
pub const QUIT_SOUNDS_DOOM1: [&str; 8] = [
    "DSPLDETH", "DSDMPAIN", "DSPOPAIN", "DSSLOP", "DSTELEPT", "DSPOSIT1", "DSPOSIT3", "DSSGTATK",
];

/// `quitsounds2`: played when a Doom II player confirms quitting.
pub const QUIT_SOUNDS_DOOM2: [&str; 8] = [
    "DSVILACT", "DSGETPOW", "DSBOSCUB", "DSSLOP", "DSSKESWG", "DSKNTDTH", "DSBSPACT", "DSSGTATK",
];

/// Tics the game waits after the quit sound before exiting: vanilla
/// `I_WaitVBL(105)` sleeps 105/70 of a second.
pub const QUIT_DELAY_TICS: u32 = 53;

/// `M_QuitDOOM`: the quit message for this tic, with the `DOSY` line.
/// Vanilla runs both the message and the `"%s\n\n" DOSY` format through
/// `DEH_String`, so a `DeHackEd` `Text` patch can replace either.
#[must_use]
pub fn quit_message(doom2: bool, gametic: u32) -> String {
    let messages = if doom2 {
        &QUIT_MESSAGES_DOOM2
    } else {
        &QUIT_MESSAGES_DOOM1
    };
    let message = crate::tables::deh_string(messages[gametic as usize % messages.len()]);
    crate::tables::deh_string(QUIT_FORMAT).replacen("%s", message, 1)
}

/// The `DEH_snprintf` format `M_QuitDOOM` builds the quit box from.
const QUIT_FORMAT: &str = "%s\n\n(press y to quit to dos.)";

/// `M_QuitResponse`: the quit sound for this tic, `(gametic >> 2) & 7`.
#[must_use]
pub const fn quit_sound(doom2: bool, gametic: u32) -> &'static str {
    let index = ((gametic >> 2) & 7) as usize;
    if doom2 {
        QUIT_SOUNDS_DOOM2[index]
    } else {
        QUIT_SOUNDS_DOOM1[index]
    }
}

/// What a message box does when the player answers `y`
/// (vanilla `messageRoutine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRoutine {
    /// `M_QuitResponse`.
    Quit,
    /// `M_VerifyNightmare`: start the given episode on Nightmare.
    Nightmare {
        /// Episode chosen on the episode page.
        episode: u8,
    },
    /// `M_EndGameResponse`: back to the title screen.
    EndGame,
    /// `M_QuickSaveResponse`: overwrite the quicksave slot.
    QuickSave {
        /// The quicksave slot (0-5).
        slot: u8,
    },
    /// `M_QuickLoadResponse`: load the quicksave slot.
    QuickLoad {
        /// The quicksave slot (0-5).
        slot: u8,
    },
}

/// A message box on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuMessage {
    /// Text, with `\n` line breaks.
    pub text: String,
    /// What `y` does. `None` means any key dismisses the box
    /// (`messageNeedsInput` is false).
    pub routine: Option<MessageRoutine>,
}

impl MenuMessage {
    /// Whether only `y`, `n`, space and Escape dismiss this box.
    #[must_use]
    pub const fn needs_input(&self) -> bool {
        self.routine.is_some()
    }
}

/// A key pressed while a message box is up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    /// `key_menu_confirm` (`y`).
    Yes,
    /// `key_menu_abort` (`n`).
    No,
    /// Space bar.
    Space,
    /// Escape.
    Escape,
    /// Any other key.
    Other,
}

impl MenuKey {
    /// Map a typed character to a message key (`y`/`n` in either case).
    #[must_use]
    pub const fn from_char(ch: char) -> Self {
        match ch {
            'y' | 'Y' => Self::Yes,
            'n' | 'N' => Self::No,
            ' ' => Self::Space,
            '\u{1b}' => Self::Escape,
            _ => Self::Other,
        }
    }

    /// Whether this key answers a question box (vanilla accepts space,
    /// Escape, confirm and abort; every other key is ignored).
    #[must_use]
    pub const fn answers_question(self) -> bool {
        !matches!(self, Self::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_message_cycles_through_eight_with_dosy_line() {
        assert_eq!(
            quit_message(false, 0),
            "are you sure you want to\nquit this great game?\n\n(press y to quit to dos.)"
        );
        assert_eq!(quit_message(false, 9), quit_message(false, 1));
        assert!(quit_message(true, 1).starts_with("you want to quit?"));
        assert!(quit_message(false, 7).starts_with("go ahead and leave."));
    }

    #[test]
    fn quit_sound_uses_gametic_shifted_by_two() {
        assert_eq!(quit_sound(false, 0), "DSPLDETH");
        assert_eq!(quit_sound(false, 3), "DSPLDETH");
        assert_eq!(quit_sound(false, 4), "DSDMPAIN");
        assert_eq!(quit_sound(false, 31), "DSSGTATK");
        assert_eq!(quit_sound(false, 32), "DSPLDETH");
        assert_eq!(quit_sound(true, 8), "DSBOSCUB");
    }

    #[test]
    fn only_question_keys_answer_a_question() {
        for key in [MenuKey::Yes, MenuKey::No, MenuKey::Space, MenuKey::Escape] {
            assert!(key.answers_question());
        }
        assert!(!MenuKey::Other.answers_question());
        assert_eq!(MenuKey::from_char('Y'), MenuKey::Yes);
        assert_eq!(MenuKey::from_char('n'), MenuKey::No);
        assert_eq!(MenuKey::from_char(' '), MenuKey::Space);
        assert_eq!(MenuKey::from_char('\u{1b}'), MenuKey::Escape);
        assert_eq!(MenuKey::from_char('q'), MenuKey::Other);
    }

    #[test]
    fn needs_input_follows_routine() {
        let plain = MenuMessage {
            text: SAVE_DEAD_MESSAGE.to_string(),
            routine: None,
        };
        assert!(!plain.needs_input());
        let question = MenuMessage {
            text: END_GAME_MESSAGE.to_string(),
            routine: Some(MessageRoutine::EndGame),
        };
        assert!(question.needs_input());
    }

    #[test]
    fn strings_match_d_englsh() {
        assert!(SHAREWARE_EPISODE_MESSAGE.ends_with(PRESS_KEY));
        assert!(SAVE_DEAD_MESSAGE.ends_with(PRESS_KEY));
        assert!(NIGHTMARE_MESSAGE.ends_with(PRESS_YN));
        assert!(END_GAME_MESSAGE.ends_with(PRESS_YN));
    }
}
