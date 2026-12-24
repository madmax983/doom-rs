//! Vanilla menu message boxes (the `messageToPrint` branch of `M_Drawer`).
//!
//! The text is drawn in the HU font, each line centred horizontally and the
//! block centred vertically, straight over whatever is on screen. The menu
//! itself is not drawn while a message is up.

use doom_game::menu::GameMenu;

use crate::finale::hu_text_width;
use crate::framebuffer::Framebuffer;
use crate::wad_font::WadFont;

const SCREEN_W: i32 = 320;
const SCREEN_H: i32 = 200;

/// Advance for a character the HU font lacks (vanilla `M_WriteText`).
const MISSING_GLYPH_ADVANCE: i32 = 4;

/// Height of a line: `hu_font[0]->height` (the `STCFN033` patch), or the
/// shareware value 7 when the font did not load.
#[must_use]
pub fn hu_line_height(font: &WadFont) -> i32 {
    font.glyph_patch(b'!').map_or(7, |g| i32::from(g.height))
}

/// `M_StringHeight`: one line height per line.
#[must_use]
pub fn message_height(font: &WadFont, text: &str) -> i32 {
    let lines = i32::try_from(text.matches('\n').count()).unwrap_or(i32::MAX - 1) + 1;
    hu_line_height(font).saturating_mul(lines)
}

/// `M_WriteText` for one line: upper-cased glyphs, unknown characters
/// advance four pixels, and drawing stops at the right edge.
pub(crate) fn write_line(fb: &mut Framebuffer, font: &WadFont, mut cx: i32, cy: i32, line: &str) {
    for c in line.bytes() {
        let Some(glyph) = font.glyph_patch(c.to_ascii_uppercase()) else {
            cx += MISSING_GLYPH_ADVANCE;
            continue;
        };
        let w = i32::from(glyph.width);
        if cx + w > SCREEN_W {
            break;
        }
        fb.draw_patch_vanilla(cx, cy, glyph);
        cx += w;
    }
}

/// Draw `text` as `M_Drawer` draws a message box.
pub fn draw_message_text(fb: &mut Framebuffer, font: &WadFont, text: &str) {
    let mut y = SCREEN_H / 2 - message_height(font, text) / 2;
    let line_height = hu_line_height(font);
    for line in text.split('\n') {
        let x = SCREEN_W / 2 - hu_text_width(font, line) / 2;
        write_line(fb, font, x, y, line);
        y += line_height;
    }
}

/// Draw the menu's message box, if one is up. Returns whether it drew one
/// (callers then skip the rest of the menu, as `M_Drawer` does).
pub fn draw_menu_message(fb: &mut Framebuffer, menu: &GameMenu, font: &WadFont) -> bool {
    let Some(text) = menu.message() else {
        return false;
    };
    draw_message_text(fb, font, text);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finale::tests::{iwad, patch};
    use crate::patch_cache::PatchCache;
    use doom_game::menu::{GameVersion, SHAREWARE_EPISODE_MESSAGE};

    /// '!' is 3x7 (colour 9), 'A' 6x7 (colour 1), 'B' 5x7 (colour 2).
    fn font() -> WadFont {
        let wad = iwad(&[
            ("STCFN033", patch(3, 7, 9, 0, 0)),
            ("STCFN065", patch(6, 7, 1, 0, 0)),
            ("STCFN066", patch(5, 7, 2, 0, 0)),
        ]);
        let mut cache = PatchCache::new();
        WadFont::load(&mut cache, &wad)
    }

    fn row(fb: &Framebuffer, y: usize) -> Vec<usize> {
        (0..320)
            .filter(|&x| fb.get_pixel(x, y).is_some_and(|p| p != 0))
            .collect()
    }

    #[test]
    fn height_is_one_glyph_height_per_line() {
        let f = font();
        assert_eq!(hu_line_height(&f), 7);
        assert_eq!(message_height(&f, "a"), 7);
        assert_eq!(message_height(&f, "a\n\nb"), 21);
        let empty = WadFont::load(&mut PatchCache::new(), &iwad(&[]));
        assert_eq!(hu_line_height(&empty), 7);
    }

    #[test]
    fn lines_are_centred_and_block_is_centred_vertically() {
        let f = font();
        let mut fb = Framebuffer::new();
        // Two lines: height 14, so y starts at 100 - 7 = 93.
        draw_message_text(&mut fb, &f, "ab\na");
        // "AB" is 11 wide: x = 160 - 5 = 155.
        assert_eq!(row(&fb, 93), (155..166).collect::<Vec<_>>());
        assert_eq!(fb.get_pixel(155, 93), Some(1));
        assert_eq!(fb.get_pixel(161, 93), Some(2));
        // "A" is 6 wide on the next line (y = 100): x = 160 - 3 = 157.
        assert_eq!(row(&fb, 100), (157..163).collect::<Vec<_>>());
        assert_eq!(row(&fb, 92), Vec::<usize>::new());
        assert_eq!(row(&fb, 107), Vec::<usize>::new());
    }

    #[test]
    fn unknown_characters_advance_four() {
        let f = font();
        let mut fb = Framebuffer::new();
        // "A?B": '?' missing, width 6 + 4 + 5 = 15: x = 160 - 7 = 153.
        draw_message_text(&mut fb, &f, "a?b");
        let y = 100 - 3; // one line of height 7: 100 - 7/2
        assert_eq!(fb.get_pixel(153, y), Some(1));
        assert_eq!(fb.get_pixel(159, y), Some(0));
        assert_eq!(fb.get_pixel(163, y), Some(2));
    }

    #[test]
    fn long_lines_stop_at_the_right_edge() {
        let f = font();
        let mut fb = Framebuffer::new();
        write_line(&mut fb, &f, 310, 0, "aa");
        assert_eq!(row(&fb, 0), (310..316).collect::<Vec<_>>());
    }

    #[test]
    fn draws_only_when_the_menu_has_a_message() {
        let f = font();
        let mut fb = Framebuffer::new();
        let mut menu = GameMenu::new(GameVersion::Doom1);
        assert!(!draw_menu_message(&mut fb, &menu, &f));
        menu.start_message(SHAREWARE_EPISODE_MESSAGE, None);
        assert!(draw_menu_message(&mut fb, &menu, &f));
    }
}
