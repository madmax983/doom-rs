//! Drawing the 3D view into its window: vanilla `R_RenderPlayerView`'s
//! frame buffer layout, `R_DrawColumnLow`'s doubled columns and
//! `R_FillBackScreen`.
//!
//! The renderer draws a frame in view-local coordinates (columns
//! `0..view.width`, rows `0..view.height`) into a scratch [`Framebuffer`].
//! [`blit_view`] then copies it to the screen at
//! `(view.window_x, view.window_y)`, doubling every column in low detail.
//! When the window is narrower than the screen, [`draw_view_border`] first
//! fills the area around it with the border flat and bevel patches.

use doom_types::ViewWindow;
use doom_types::limits::{FB_HEIGHT, FB_WIDTH};
use doom_types::view_size::STATUS_BAR_HEIGHT;

use crate::framebuffer::Framebuffer;
use crate::texture_compose::PatchImage;

/// Copy a view-local frame from `view_fb` into its window on `screen`.
///
/// High detail copies row by row. Low detail writes each rendered column
/// to two adjacent screen pixels, as `R_DrawColumnLow` does.
pub fn blit_view(screen: &mut Framebuffer, view_fb: &Framebuffer, view: &ViewWindow) {
    let width = view.width_usize().min(FB_WIDTH);
    let height = view.height_usize().min(FB_HEIGHT);
    let wx = view.window_x as usize;
    let wy = view.window_y as usize;
    let shift = view.detail.shift();
    for y in 0..height.min(FB_HEIGHT.saturating_sub(wy)) {
        let src = &view_fb.data[y * FB_WIDTH..y * FB_WIDTH + width];
        let row = (wy + y) * FB_WIDTH + wx;
        if shift == 0 {
            let len = width.min(FB_WIDTH - wx);
            screen.data[row..row + len].copy_from_slice(&src[..len]);
        } else {
            let len = (width << shift).min(FB_WIDTH - wx);
            let dst = &mut screen.data[row..row + len];
            for (pair, &pixel) in dst.chunks_mut(2).zip(src) {
                pair.fill(pixel);
            }
        }
    }
}

/// Patches and flat that frame a small view window (`R_FillBackScreen`).
pub struct ViewBorder<'a> {
    /// The 64×64 background flat (`FLOOR7_2`, or `GRNROCK` in Doom II).
    pub flat: Option<&'a [u8]>,
    /// `brdr_t`, `brdr_b`, `brdr_l`, `brdr_r`.
    pub edges: [Option<&'a PatchImage>; 4],
    /// `brdr_tl`, `brdr_tr`, `brdr_bl`, `brdr_br`.
    pub corners: [Option<&'a PatchImage>; 4],
}

/// Border flat for the game mode (`R_FillBackScreen`).
#[must_use]
pub const fn border_flat_name(commercial: bool) -> &'static str {
    if commercial { "GRNROCK" } else { "FLOOR7_2" }
}

/// Border patch lump names in [`ViewBorder::edges`] then
/// [`ViewBorder::corners`] order.
pub const BORDER_PATCHES: [&str; 8] = [
    "BRDR_T", "BRDR_B", "BRDR_L", "BRDR_R", "BRDR_TL", "BRDR_TR", "BRDR_BL", "BRDR_BR",
];

/// Fill the screen above the status bar with the border flat and draw the
/// bevel around the view window (`R_FillBackScreen`). Does nothing for a
/// full-width window.
pub fn draw_view_border(fb: &mut Framebuffer, view: &ViewWindow, border: &ViewBorder<'_>) {
    if !view.has_border() {
        return;
    }
    let rows = (FB_HEIGHT - STATUS_BAR_HEIGHT as usize).min(FB_HEIGHT);
    match border.flat {
        Some(flat) if flat.len() >= 64 * 64 => {
            for y in 0..rows {
                let src = &flat[(y & 63) * 64..(y & 63) * 64 + 64];
                let row = &mut fb.data[y * FB_WIDTH..(y + 1) * FB_WIDTH];
                for chunk in row.chunks_mut(64) {
                    chunk.copy_from_slice(&src[..chunk.len()]);
                }
            }
        }
        _ => fb.fill_rect(0, 0, FB_WIDTH, rows, 0),
    }

    let x0 = view.window_x as i32;
    let y0 = view.window_y as i32;
    let w = view.scaled_width as i32;
    let h = view.height as i32;
    let [top, bottom, left, right] = border.edges;
    let mut x = 0;
    while x < w {
        if let Some(p) = top {
            fb.draw_patch_vanilla(x0 + x, y0 - 8, p);
        }
        if let Some(p) = bottom {
            fb.draw_patch_vanilla(x0 + x, y0 + h, p);
        }
        x += 8;
    }
    let mut y = 0;
    while y < h {
        if let Some(p) = left {
            fb.draw_patch_vanilla(x0 - 8, y0 + y, p);
        }
        if let Some(p) = right {
            fb.draw_patch_vanilla(x0 + w, y0 + y, p);
        }
        y += 8;
    }
    let corners = [
        (x0 - 8, y0 - 8),
        (x0 + w, y0 - 8),
        (x0 - 8, y0 + h),
        (x0 + w, y0 + h),
    ];
    for (patch, (cx, cy)) in border.corners.iter().zip(corners) {
        if let Some(p) = patch {
            fb.draw_patch_vanilla(cx, cy, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture_compose::PatchPost;
    use doom_types::Detail;

    fn painted_bounds(fb: &Framebuffer, pixel: u8) -> Option<(usize, usize, usize, usize)> {
        let mut out: Option<(usize, usize, usize, usize)> = None;
        for y in 0..FB_HEIGHT {
            for x in 0..FB_WIDTH {
                if fb.data[y * FB_WIDTH + x] == pixel {
                    out = Some(out.map_or((x, y, x, y), |(a, b, c, d)| {
                        (a.min(x), b.min(y), c.max(x), d.max(y))
                    }));
                }
            }
        }
        out
    }

    #[test]
    fn high_detail_blit_copies_into_window() {
        let view = ViewWindow::new(9, Detail::High);
        let mut view_fb = Framebuffer::new();
        view_fb.fill_rect(0, 0, view.width_usize(), view.height_usize(), 7);
        let mut screen = Framebuffer::new();
        blit_view(&mut screen, &view_fb, &view);
        assert_eq!(
            painted_bounds(&screen, 7),
            Some((16, 12, 16 + 287, 12 + 143))
        );
    }

    #[test]
    fn low_detail_blit_doubles_columns() {
        let view = ViewWindow::new(10, Detail::Low);
        let mut view_fb = Framebuffer::new();
        for x in 0..view.width_usize() {
            view_fb.draw_column(x, 0, view.height_usize() - 1, x as u8);
        }
        let mut screen = Framebuffer::new();
        blit_view(&mut screen, &view_fb, &view);
        for x in 0..320 {
            assert_eq!(screen.get_pixel(x, 0), Some((x / 2) as u8));
            assert_eq!(screen.get_pixel(x, 167), Some((x / 2) as u8));
        }
        assert_eq!(
            screen.get_pixel(5, 168),
            Some(0),
            "status bar rows untouched"
        );
    }

    #[test]
    fn full_window_has_no_border() {
        let mut fb = Framebuffer::new();
        fb.clear(9);
        let border = ViewBorder {
            flat: None,
            edges: [None; 4],
            corners: [None; 4],
        };
        draw_view_border(&mut fb, &ViewWindow::new(10, Detail::High), &border);
        assert_eq!(painted_bounds(&fb, 0), None);
    }

    #[test]
    fn border_tiles_flat_above_status_bar_and_frames_window() {
        let flat: Vec<u8> = (0..4096u32).map(|i| (i % 64) as u8 + 100).collect();
        let edge = PatchImage {
            width: 8,
            height: 8,
            left_offset: 0,
            top_offset: 0,
            columns: (0..8)
                .map(|_| {
                    vec![PatchPost {
                        y_offset: 0,
                        pixels: vec![1; 8],
                    }]
                })
                .collect(),
        };
        let border = ViewBorder {
            flat: Some(&flat),
            edges: [Some(&edge); 4],
            corners: [Some(&edge); 4],
        };
        let view = ViewWindow::new(5, Detail::High);
        let mut fb = Framebuffer::new();
        fb.clear(250);
        draw_view_border(&mut fb, &view, &border);
        // Flat tiles across the screen with a 64-pixel period.
        assert_eq!(fb.get_pixel(0, 0), Some(100));
        assert_eq!(fb.get_pixel(65, 3), Some(101));
        // Status bar rows untouched.
        assert_eq!(fb.get_pixel(0, 168), Some(250));
        // Bevel: an 8-pixel frame around the 160x80 window at (80, 44).
        assert_eq!(
            painted_bounds(&fb, 1),
            Some((72, 36, 80 + 160 + 7, 44 + 80 + 7))
        );
    }

    #[test]
    fn border_flat_follows_game_mode() {
        assert_eq!(border_flat_name(false), "FLOOR7_2");
        assert_eq!(border_flat_name(true), "GRNROCK");
    }
}
