//! Drawing for the vanilla finale (`F_Drawer` in Chocolate Doom's
//! `f_finale.c`).
//!
//! The state lives in [`doom_game::finale::Finale`]; this module only reads it.
//! Every draw follows vanilla's 320x200 coordinates: the story text starts at
//! (10, 10) with 11-pixel lines, the cast name is centred on y = 180, and the
//! cast sprite stands on (160, 170).

use doom_game::finale::{
    ArtScreen, Finale, FinaleStage, art_screen, bunny_end_stage, bunny_scrolled,
};
use doom_game::states::STATES;
use doom_game::states::sprite_names::SPRITE_NAMES;
use doom_wad::WadStack;

use crate::framebuffer::Framebuffer;
use crate::patch_cache::PatchCache;
use crate::sprite::{SpriteCache, SpriteFrame};
use crate::texture_compose::PatchImage;
use crate::wad_font::WadFont;

const SCREEN_W: i32 = 320;
const SCREEN_H: usize = 200;

/// Width vanilla advances for a character the HU font does not have.
const MISSING_GLYPH_ADVANCE: i32 = 4;

/// What the finale drawer needs besides the finale itself.
pub struct FinaleAssets<'a> {
    /// Patch cache for art screens, `BOSSBACK` and the `END` letters.
    pub cache: &'a mut PatchCache,
    /// The loaded WADs (flats are read straight from here).
    pub wad: &'a WadStack,
    /// The `STCFN` HU font.
    pub font: &'a WadFont,
    /// Sprites for the cast call.
    pub sprites: Option<&'a SpriteCache>,
    /// The Ultimate Doom shows `CREDIT` after episode 1 instead of `HELP2`.
    pub ultimate: bool,
}

/// `F_Drawer`: draw the current finale stage.
pub fn draw_finale(fb: &mut Framebuffer, assets: &mut FinaleAssets<'_>, finale: &Finale) {
    match finale.stage() {
        FinaleStage::Text => draw_text_stage(fb, assets, finale),
        FinaleStage::ArtScreen => draw_art_screen(fb, assets, finale),
        FinaleStage::Cast => draw_cast(fb, assets, finale),
    }
}

/// Fill the screen with a 64x64 flat, as `F_TextWrite` does.
pub fn tile_flat(fb: &mut Framebuffer, flat: &[u8]) {
    if flat.len() < 64 * 64 {
        fb.clear(0);
        return;
    }
    for (y, row) in fb.data.chunks_exact_mut(SCREEN_W as usize).enumerate() {
        let src = &flat[(y & 63) * 64..(y & 63) * 64 + 64];
        for (x, px) in row.iter_mut().enumerate() {
            *px = src[x & 63];
        }
    }
}

/// `F_TextWrite`: tiled flat background plus the first
/// [`Finale::text_chars`] characters of the text.
fn draw_text_stage(fb: &mut Framebuffer, assets: &FinaleAssets<'_>, finale: &Finale) {
    match assets.wad.lump_data(finale.flat()) {
        Some(flat) => tile_flat(fb, flat),
        None => fb.clear(0),
    }
    draw_story_text(fb, assets.font, finale.text(), finale.text_chars());
}

/// Draw up to `count` characters of `text` from (10, 10) in the HU font.
pub fn draw_story_text(fb: &mut Framebuffer, font: &WadFont, text: &str, count: u32) {
    let mut cx = 10;
    let mut cy = 10;
    for &c in text.as_bytes().iter().take(count as usize) {
        if c == b'\n' {
            cx = 10;
            cy += 11;
            continue;
        }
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

/// Pixel width of `text` in the HU font, as `F_CastPrint` measures it.
#[must_use]
pub fn hu_text_width(font: &WadFont, text: &str) -> i32 {
    text.bytes()
        .map(|c| {
            font.glyph_patch(c.to_ascii_uppercase())
                .map_or(MISSING_GLYPH_ADVANCE, |g| i32::from(g.width))
        })
        .sum()
}

/// `F_CastPrint`: `text` centred on the screen at y = 180.
pub fn draw_cast_name(fb: &mut Framebuffer, font: &WadFont, text: &str) {
    let mut cx = SCREEN_W / 2 - hu_text_width(font, text) / 2;
    for c in text.bytes() {
        match font.glyph_patch(c.to_ascii_uppercase()) {
            Some(glyph) => {
                fb.draw_patch_vanilla(cx, 180, glyph);
                cx += i32::from(glyph.width);
            }
            None => cx += MISSING_GLYPH_ADVANCE,
        }
    }
}

/// `F_ArtScreenDrawer`.
fn draw_art_screen(fb: &mut Framebuffer, assets: &mut FinaleAssets<'_>, finale: &Finale) {
    match art_screen(finale.episode(), assets.ultimate) {
        ArtScreen::Patch(name) => {
            if let Some(p) = assets.cache.get(name, assets.wad) {
                let p = p.clone();
                fb.draw_patch_vanilla(0, 0, &p);
            }
        }
        ArtScreen::Bunny => draw_bunny(fb, assets, finale.count()),
        ArtScreen::Nothing => {}
    }
}

/// Copy patch column `col` to screen column `x`, ignoring the patch offsets
/// (`F_DrawPatchCol`).
fn draw_patch_column(fb: &mut Framebuffer, x: usize, patch: &PatchImage, col: usize) {
    let Some(posts) = patch.columns.get(col) else {
        return;
    };
    for post in posts {
        for (row, &color) in post.pixels.iter().enumerate() {
            let y = usize::from(post.y_offset) + row;
            if y < SCREEN_H {
                fb.data[y * SCREEN_W as usize + x] = color;
            }
        }
    }
}

/// `F_BunnyScroll`: the `PFUB2`/`PFUB1` panorama and the "THE END" stamp.
fn draw_bunny(fb: &mut Framebuffer, assets: &mut FinaleAssets<'_>, count: u32) {
    let p1 = assets.cache.get("PFUB2", assets.wad).cloned();
    let p2 = assets.cache.get("PFUB1", assets.wad).cloned();
    let scrolled = bunny_scrolled(count);
    for x in 0..SCREEN_W {
        let src = x + scrolled;
        let (patch, col) = if src < SCREEN_W {
            (p1.as_ref(), src)
        } else {
            (p2.as_ref(), src - SCREEN_W)
        };
        if let Some(patch) = patch {
            draw_patch_column(fb, x as usize, patch, col as usize);
        }
    }
    if let Some(stage) = bunny_end_stage(count) {
        let name = format!("END{stage}");
        if let Some(p) = assets.cache.get(&name, assets.wad) {
            let p = p.clone();
            fb.draw_patch_vanilla((SCREEN_W - 13 * 8) / 2, (200 - 8 * 8) / 2, &p);
        }
    }
}

/// `F_CastDrawer`: `BOSSBACK`, the member's name and its current frame.
fn draw_cast(fb: &mut Framebuffer, assets: &mut FinaleAssets<'_>, finale: &Finale) {
    match assets.cache.get("BOSSBACK", assets.wad) {
        Some(p) => {
            let p = p.clone();
            fb.draw_patch_vanilla(0, 0, &p);
        }
        None => fb.clear(0),
    }
    let cast = finale.cast();
    draw_cast_name(fb, assets.font, cast.member().name);

    let Some(state) = STATES.get(usize::from(cast.state)) else {
        return;
    };
    let Some(sprite) = SPRITE_NAMES.get(usize::from(state.sprite)) else {
        return;
    };
    let frame = state.frame & !doom_game::mobj::MobjStateEntry::FF_FULLBRIGHT;
    if let Some((patch, flip)) = assets
        .sprites
        .and_then(|cache| cache.find_vanilla_frame(sprite, frame, 1))
    {
        draw_sprite_frame(fb, SCREEN_W / 2, 170, patch, flip);
    }
}

/// `V_DrawPatch` / `V_DrawPatchFlipped` for a sprite frame: the origin
/// `(x, y)` lands on the frame's offsets.
pub fn draw_sprite_frame(fb: &mut Framebuffer, x: i32, y: i32, frame: &SpriteFrame, flip: bool) {
    let left = x - i32::from(frame.left_offset);
    let top = y - i32::from(frame.top_offset);
    let w = usize::from(frame.width);
    let h = usize::from(frame.height);
    for col in 0..w {
        let src_col = if flip { w - 1 - col } else { col };
        let sx = left + col as i32;
        if !(0..SCREEN_W).contains(&sx) {
            continue;
        }
        for row in 0..h {
            let sy = top + row as i32;
            if !(0..SCREEN_H as i32).contains(&sy) {
                continue;
            }
            if let Some(color) = frame.pixels[src_col * h + row] {
                fb.data[sy as usize * SCREEN_W as usize + sx as usize] = color;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
