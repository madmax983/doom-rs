//! Automap presentation: the map itself comes from
//! [`doom_game::AutomapState::draw`] (`AM_Drawer`); this module adds what
//! needs WAD patches, the `AMMNUM` map marks (`AM_drawMarks`) and the
//! level-name title (`HU_Drawer`'s `w_title`).

use doom_game::{AutomapState, GameState};
use doom_map::Level;
use doom_wad::WadStack;

use crate::framebuffer::Framebuffer;
use crate::patch_cache::PatchCache;
use crate::wad_font::WadFont;

/// `HU_TITLEX`.
const HU_TITLEX: i32 = 0;
/// The screen width `HUlib_drawTextLine` stops at.
const SCREENWIDTH: i32 = 320;
/// Advance for a space or a character outside the font.
const SPACE_ADVANCE: i32 = 4;

/// `AM_Drawer` into `fb`: the map for the console player of `gs` on
/// `level`, then the marks as `AMMNUM0`-`AMMNUM9` patches. Does nothing
/// while the automap is closed.
pub fn draw_automap(
    fb: &mut Framebuffer,
    automap: &AutomapState,
    level: &Level,
    gs: &GameState,
    cache: &mut PatchCache,
    wad: &WadStack,
) {
    if !automap.active {
        return;
    }
    automap.draw(&mut fb.data[..], level, gs);
    for (slot, x, y) in automap.mark_positions() {
        if let Some(patch) = cache.get(&format!("AMMNUM{slot}"), wad) {
            fb.draw_patch_vanilla(x, y, patch);
        }
    }
}

/// `HU_Drawer`'s `w_title`: `title` in the HU font at the bottom left of
/// the automap (`HU_TITLEX`, `HU_TITLEY` = 167 minus the font height), as
/// `HUlib_drawTextLine` draws it: upper case, no gap between glyphs, 4
/// pixels for a space or a character outside the font, and the line cut
/// where the next glyph would pass the right edge.
pub fn draw_automap_title(fb: &mut Framebuffer, font: &WadFont, title: &str) {
    let height = font.glyph_patch(b'!').map_or(7, |g| i32::from(g.height));
    let y = 167 - height;
    let mut x = HU_TITLEX;
    for c in title.bytes().map(|c| c.to_ascii_uppercase()) {
        if let Some(glyph) = font.glyph_patch(c).filter(|_| c != b' ') {
            let w = i32::from(glyph.width);
            if x + w > SCREENWIDTH {
                break;
            }
            fb.draw_patch_vanilla(x, y, glyph);
            x += w;
        } else {
            x += SPACE_ADVANCE;
            if x >= SCREENWIDTH {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use doom_game::automap::AM_HEIGHT;
    use doom_map::lumps::{Blockmap, Linedef, Reject, Sector, Sidedef, Ssector, Vertex};
    use doom_types::Fixed16_16;

    fn level() -> Level {
        let mut bm = vec![0u8; 14];
        bm[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        Level {
            name: "E1M1".to_owned(),
            things: vec![],
            linedefs: vec![Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0,
                special: 0,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: 0xFFFF,
            }],
            sidedefs: vec![Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"--------",
                lower_texture: *b"--------",
                middle_texture: *b"--------",
                sector: 0,
            }],
            vertexes: vec![Vertex { x: -64, y: 0 }, Vertex { x: 64, y: 0 }],
            segs: vec![],
            ssectors: vec![Ssector {
                seg_count: 0,
                first_seg: 0,
            }],
            nodes: vec![],
            sectors: vec![Sector {
                floor_height: Fixed16_16::from_int(0),
                ceil_height: Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 160,
                special: 0,
                tag: 0,
            }],
            reject: Reject::parse_lump(&[0], 1).expect("reject"),
            blockmap: Blockmap::parse_lump(&bm).expect("blockmap"),
        }
    }

    #[test]
    fn draws_the_map_above_the_status_bar_only_when_open() {
        let lvl = level();
        let mut gs = GameState::new("E1M1");
        gs.map_lines([0], 1);
        let mut fb = Framebuffer::new();
        fb.clear(7);
        let mut cache = PatchCache::new();
        let wad = WadStack::new();
        let mut am = AutomapState::new();
        draw_automap(&mut fb, &am, &lvl, &gs, &mut cache, &wad);
        assert!(fb.data.iter().all(|&c| c == 7));

        am.start("E1M1", &lvl, (0, 0));
        am.responder(doom_game::AmKey::Mark, (0, 0));
        draw_automap(&mut fb, &am, &lvl, &gs, &mut cache, &wad);
        let split = (320 * AM_HEIGHT) as usize;
        assert!(fb.data[..split].contains(&doom_game::automap::WALLCOLORS));
        assert!(fb.data[split..].iter().all(|&c| c == 7));
    }

    /// A `w` x `h` patch of one colour, origin at its top left.
    fn solid_patch(w: u16, h: u8, color: u8) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&u16::from(h).to_le_bytes());
        out.extend_from_slice(&0i16.to_le_bytes());
        out.extend_from_slice(&0i16.to_le_bytes());
        let header = 8 + 4 * usize::from(w);
        let column_len = 5 + usize::from(h);
        for c in 0..usize::from(w) {
            out.extend_from_slice(&((header + c * column_len) as u32).to_le_bytes());
        }
        for _ in 0..w {
            out.extend_from_slice(&[0, h, 0]);
            out.extend(core::iter::repeat_n(color, usize::from(h)));
            out.extend_from_slice(&[0, 0xFF]);
        }
        out
    }

    fn wad(lumps: &[(&str, Vec<u8>)]) -> WadStack {
        let mut data = b"IWAD".to_vec();
        data.extend_from_slice(&(lumps.len() as i32).to_le_bytes());
        data.extend_from_slice(&0i32.to_le_bytes());
        let mut offsets = Vec::new();
        for (_, bytes) in lumps {
            offsets.push((data.len(), bytes.len()));
            data.extend_from_slice(bytes);
        }
        let dir = data.len() as i32;
        data[8..12].copy_from_slice(&dir.to_le_bytes());
        for ((name, _), (pos, len)) in lumps.iter().zip(offsets) {
            data.extend_from_slice(&(pos as i32).to_le_bytes());
            data.extend_from_slice(&(len as i32).to_le_bytes());
            let mut n = [0u8; 8];
            n[..name.len()].copy_from_slice(name.as_bytes());
            data.extend_from_slice(&n);
        }
        let mut stack = WadStack::new();
        stack.push_iwad(data).expect("iwad");
        stack
    }

    #[test]
    fn marks_are_drawn_as_ammnum_patches() {
        let lvl = level();
        let gs = GameState::new("E1M1");
        let wad = wad(&[("AMMNUM0", solid_patch(5, 6, 250))]);
        let mut cache = PatchCache::new();
        let mut fb = Framebuffer::new();
        let mut am = AutomapState::new();
        am.start("E1M1", &lvl, (0, 0));
        am.responder(doom_game::AmKey::Mark, (0, 0));
        draw_automap(&mut fb, &am, &lvl, &gs, &mut cache, &wad);
        let (_, x, y) = am.mark_positions()[0];
        assert_eq!(fb.get_pixel(x as usize, y as usize), Some(250));
        assert_eq!(fb.data.iter().filter(|&&c| c == 250).count(), 30);
    }

    #[test]
    fn title_follows_hulib_draw_text_line() {
        // '!' sets the line height (7 -> y = 160); 'A' is 6 wide.
        let wad = wad(&[
            ("STCFN033", solid_patch(3, 7, 1)),
            ("STCFN065", solid_patch(6, 7, 2)),
        ]);
        let font = WadFont::load(&mut PatchCache::new(), &wad);
        let mut fb = Framebuffer::new();
        draw_automap_title(&mut fb, &font, "a a");
        // 'A' at x 0..6, a 4-pixel space, 'A' at 10..16, no gaps.
        let row: Vec<u8> = (0..18).map(|x| fb.get_pixel(x, 160).unwrap()).collect();
        assert_eq!(row, [2, 2, 2, 2, 2, 2, 0, 0, 0, 0, 2, 2, 2, 2, 2, 2, 0, 0]);
        assert_eq!(fb.get_pixel(0, 159), Some(0));
        assert_eq!(fb.get_pixel(0, 166), Some(2));
        assert_eq!(fb.get_pixel(0, 167), Some(0));

        // The line stops before a glyph that would pass the right edge.
        let mut fb = Framebuffer::new();
        draw_automap_title(&mut fb, &font, &"A".repeat(60));
        let drawn = (0..320)
            .filter(|&x| fb.get_pixel(x, 160) == Some(2))
            .count();
        assert_eq!(drawn, 53 * 6);
    }

    #[test]
    fn title_without_a_font_draws_nothing() {
        let mut fb = Framebuffer::new();
        let font = WadFont::load(&mut PatchCache::new(), &WadStack::new());
        draw_automap_title(&mut fb, &font, &"E1M1: Hangar ".repeat(40));
        assert!(fb.data.iter().all(|&c| c == 0));
    }
}
