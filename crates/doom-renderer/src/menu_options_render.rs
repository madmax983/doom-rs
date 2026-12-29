//! The values on vanilla's Options and Sound pages: the Messages and
//! Graphic Detail patches and the slider thermometers (`M_DrawOptions`,
//! `M_DrawSound`, `M_DrawThermo`).

use doom_game::menu::{GameMenu, MenuPage};
use doom_wad::WadStack;

use crate::framebuffer::Framebuffer;
use crate::patch_cache::PatchCache;

/// Vanilla `LINEHEIGHT`.
const LINE_HEIGHT: i32 = 16;
/// `OptionsDef.x`, `OptionsDef.y`.
const OPTIONS_X: i32 = 60;
const OPTIONS_Y: i32 = 37;
/// `SoundDef.x`, `SoundDef.y`.
const SOUND_X: i32 = 80;
const SOUND_Y: i32 = 64;

/// Options rows (`options_e`).
const ROW_MESSAGES: i32 = 1;
const ROW_DETAIL: i32 = 2;
const ROW_SCREEN_SIZE: i32 = 3;
const ROW_MOUSE: i32 = 5;
/// Sound rows (`sound_e`).
const ROW_SFX: i32 = 0;
const ROW_MUSIC: i32 = 2;

/// Draw one patch by name at (x, y), if the WAD has it.
fn draw_named(
    fb: &mut Framebuffer,
    cache: &mut PatchCache,
    wad: &WadStack,
    name: &str,
    x: i32,
    y: i32,
) {
    if let Some(patch) = cache.get(name, wad) {
        let p = patch.clone();
        fb.draw_patch_vanilla(x, y, &p);
    }
}

/// `M_DrawThermo`: left cap, `width` middle pieces, right cap, then the
/// knob over middle piece `dot`. Every piece is 8 pixels wide.
pub fn draw_thermo(
    fb: &mut Framebuffer,
    cache: &mut PatchCache,
    wad: &WadStack,
    (x, y): (i32, i32),
    width: i32,
    dot: i32,
) {
    let mut xx = x;
    draw_named(fb, cache, wad, "M_THERML", xx, y);
    xx += 8;
    for _ in 0..width {
        draw_named(fb, cache, wad, "M_THERMM", xx, y);
        xx += 8;
    }
    draw_named(fb, cache, wad, "M_THERMR", xx, y);
    draw_named(fb, cache, wad, "M_THERMO", x + 8 + dot * 8, y);
}

/// Draw the current values for the Options or Sound page; other pages
/// have none.
pub fn draw_option_values(
    fb: &mut Framebuffer,
    menu: &GameMenu,
    cache: &mut PatchCache,
    wad: &WadStack,
) {
    match menu.page() {
        MenuPage::Options => {
            let o = menu.options();
            let detail = if o.low_detail { "M_GDLOW" } else { "M_GDHIGH" };
            draw_named(
                fb,
                cache,
                wad,
                detail,
                OPTIONS_X + 175,
                OPTIONS_Y + LINE_HEIGHT * ROW_DETAIL,
            );
            let msgs = if o.show_messages {
                "M_MSGON"
            } else {
                "M_MSGOFF"
            };
            draw_named(
                fb,
                cache,
                wad,
                msgs,
                OPTIONS_X + 120,
                OPTIONS_Y + LINE_HEIGHT * ROW_MESSAGES,
            );
            draw_thermo(
                fb,
                cache,
                wad,
                (OPTIONS_X, OPTIONS_Y + LINE_HEIGHT * (ROW_MOUSE + 1)),
                10,
                i32::from(o.mouse_sensitivity),
            );
            draw_thermo(
                fb,
                cache,
                wad,
                (OPTIONS_X, OPTIONS_Y + LINE_HEIGHT * (ROW_SCREEN_SIZE + 1)),
                9,
                i32::from(o.screen_size()),
            );
        }
        MenuPage::Sound => {
            draw_thermo(
                fb,
                cache,
                wad,
                (SOUND_X, SOUND_Y + LINE_HEIGHT * (ROW_SFX + 1)),
                16,
                i32::from(menu.sfx_volume()),
            );
            draw_thermo(
                fb,
                cache,
                wad,
                (SOUND_X, SOUND_Y + LINE_HEIGHT * (ROW_MUSIC + 1)),
                16,
                i32::from(menu.music_volume()),
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finale::tests::{iwad, patch};
    use doom_game::menu::{GameVersion, OptionSettings};

    /// One-pixel-tall 8-wide thermometer pieces in distinct colours, and
    /// 2x2 toggle patches.
    fn wad() -> WadStack {
        iwad(&[
            ("M_THERML", patch(8, 1, 10, 0, 0)),
            ("M_THERMM", patch(8, 1, 11, 0, 0)),
            ("M_THERMR", patch(8, 1, 12, 0, 0)),
            ("M_THERMO", patch(8, 1, 13, 0, 0)),
            ("M_GDHIGH", patch(2, 2, 20, 0, 0)),
            ("M_GDLOW", patch(2, 2, 21, 0, 0)),
            ("M_MSGON", patch(2, 2, 22, 0, 0)),
            ("M_MSGOFF", patch(2, 2, 23, 0, 0)),
        ])
    }

    fn px(fb: &Framebuffer, x: i32, y: i32) -> Option<u8> {
        fb.get_pixel(usize::try_from(x).ok()?, usize::try_from(y).ok()?)
    }

    #[test]
    fn thermo_layout_matches_m_draw_thermo() {
        let wad = wad();
        let mut cache = PatchCache::new();
        let mut fb = Framebuffer::new();
        draw_thermo(&mut fb, &mut cache, &wad, (10, 5), 3, 1);
        assert_eq!(px(&fb, 10, 5), Some(10));
        assert_eq!(px(&fb, 18, 5), Some(11));
        assert_eq!(px(&fb, 26, 5), Some(13), "knob over the second piece");
        assert_eq!(px(&fb, 34, 5), Some(11));
        assert_eq!(px(&fb, 42, 5), Some(12));
        assert_eq!(px(&fb, 50, 5), Some(0));
    }

    fn menu_on(page_index: usize) -> GameMenu {
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        menu.move_down(); // Options
        menu.select();
        for _ in 0..page_index {
            menu.move_down();
        }
        menu
    }

    #[test]
    fn options_page_shows_toggles_and_thermometers() {
        let wad = wad();
        let mut cache = PatchCache::new();
        let mut fb = Framebuffer::new();
        let mut menu = menu_on(0);
        menu.set_options(OptionSettings {
            gamma: 0,
            show_messages: false,
            low_detail: true,
            screenblocks: 5,
            mouse_sensitivity: 9,
        });
        draw_option_values(&mut fb, &menu, &mut cache, &wad);
        assert_eq!(px(&fb, 235, 69), Some(21), "M_GDLOW");
        assert_eq!(px(&fb, 180, 53), Some(23), "M_MSGOFF");
        // Screen size thermometer at y = 37 + 16 * 4; knob at dot 2.
        assert_eq!(px(&fb, 60 + 8 + 2 * 8, 101), Some(13));
        assert_eq!(px(&fb, 60 + 8 * 10, 101), Some(12), "9 pieces then the cap");
        // Mouse thermometer at y = 37 + 16 * 6; knob at dot 9.
        assert_eq!(px(&fb, 60 + 8 + 9 * 8, 133), Some(13));
    }

    #[test]
    fn sound_page_shows_both_volume_thermometers() {
        let wad = wad();
        let mut cache = PatchCache::new();
        let mut fb = Framebuffer::new();
        let mut menu = menu_on(5); // Sound Volume row
        assert_eq!(menu.select(), Some(doom_game::menu::MenuResult::PageChange));
        menu.set_volumes(15, 0);
        draw_option_values(&mut fb, &menu, &mut cache, &wad);
        assert_eq!(px(&fb, 80 + 8 + 15 * 8, 80), Some(13));
        assert_eq!(px(&fb, 80 + 8, 112), Some(13));
        assert_eq!(px(&fb, 80 + 8 * 17, 112), Some(12));
    }

    #[test]
    fn other_pages_draw_nothing() {
        let wad = wad();
        let mut cache = PatchCache::new();
        let mut fb = Framebuffer::new();
        let mut menu = GameMenu::new(GameVersion::Doom1);
        menu.open();
        draw_option_values(&mut fb, &menu, &mut cache, &wad);
        assert!(fb.data.iter().all(|&p| p == 0));
    }
}
