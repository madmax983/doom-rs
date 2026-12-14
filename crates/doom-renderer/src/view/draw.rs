//! `r_draw.c`: the column and span drawers, as Chocolate Doom implements
//! them (bit-exact with vanilla's output).
//!
//! The view is drawn view-local with the full 320-byte framebuffer stride,
//! so `x`/`y` here are view coordinates.

use super::math::{FRACBITS, FRACUNIT};
use crate::framebuffer::Framebuffer;
use crate::texture_columns::{COLUMN_READ, Post};

const STRIDE: usize = 320;

/// The classic Doom fuzz offset table — 50 entries of +1 or -1.
///
/// `fuzzoffset[]` (`r_draw.c`): the row above or below whose pixel a fuzz
/// pixel darkens.
const FUZZ_TABLE: [i32; 50] = [
    1, -1, 1, -1, 1, 1, -1, 1, 1, -1, 1, 1, 1, -1, 1, 1, 1, -1, -1, -1, -1, 1, -1, -1, 1, 1, 1, 1,
    -1, 1, -1, 1, 1, -1, -1, 1, 1, -1, -1, -1, -1, 1, 1, 1, 1, -1, 1, 1, -1, 1,
];

/// `R_DrawColumn`: rows `yl..=yh` of column `x`, stepping `iscale` texels
/// per row from `texturemid` at the horizon row `centery`. `source` is the
/// column as `R_GetColumn` returned it; reads wrap with `& 127`.
#[allow(clippy::too_many_arguments)]
#[inline]
pub(super) fn draw_column(
    fb: &mut Framebuffer,
    x: usize,
    yl: i32,
    yh: i32,
    centery: i32,
    iscale: i32,
    texturemid: i32,
    source: &[u8],
    colormap: &[u8; 256],
) {
    if yh < yl || yl < 0 || source.len() < 128 {
        return;
    }
    let mut frac = texturemid.wrapping_add((yl - centery).wrapping_mul(iscale));
    let mut at = yl as usize * STRIDE + x;
    for _ in yl..=yh {
        fb.data[at] = colormap[usize::from(source[((frac >> FRACBITS) & 127) as usize])];
        at += STRIDE;
        frac = frac.wrapping_add(iscale);
    }
}

/// `R_DrawSpan`: row `y` from `x1` to `x2`, with Chocolate's packed 6.10
/// fixed-point position (equivalent to vanilla's assembly).
#[allow(clippy::too_many_arguments)]
#[inline]
pub(super) fn draw_span(
    fb: &mut Framebuffer,
    y: i32,
    x1: i32,
    x2: i32,
    xfrac: i32,
    yfrac: i32,
    xstep: i32,
    ystep: i32,
    source: &[u8; 4096],
    colormap: &[u8; 256],
) {
    if x2 < x1 || x1 < 0 {
        return;
    }
    let (xfrac, yfrac, xstep, ystep) = (xfrac as u32, yfrac as u32, xstep as u32, ystep as u32);
    let mut position = ((xfrac << 10) & 0xFFFF_0000) | ((yfrac >> 6) & 0x0000_FFFF);
    let step = ((xstep << 10) & 0xFFFF_0000) | ((ystep >> 6) & 0x0000_FFFF);
    let row = y as usize * STRIDE;
    for x in x1 as usize..=x2 as usize {
        // Calculate current texture index in u,v.
        let ytemp = (position >> 4) & 0x0FC0;
        let xtemp = position >> 26;
        let spot = (xtemp | ytemp) as usize;
        fb.data[row + x] = colormap[usize::from(source[spot])];
        position = position.wrapping_add(step);
    }
}

/// How a masked column is coloured.
pub(super) enum Ink<'a> {
    /// `R_DrawColumn` through a colormap.
    Colormap(&'a [u8; 256]),
    /// `R_DrawTranslatedColumn`: a player colour translation, then the
    /// colormap.
    Translated(&'a [u8; 256], &'a [u8; 256]),
    /// `R_DrawFuzzColumn`: darken what is behind (`colormaps[6*256]`).
    Fuzz {
        /// COLORMAP row 6.
        dark: &'a [u8; 256],
        /// `fuzzpos`.
        pos: &'a mut usize,
        /// `viewheight`.
        viewheight: i32,
    },
}

/// `R_DrawMaskedColumn`: draw the posts of a sprite or masked texture
/// column, clipped to `mceilingclip < y < mfloorclip`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_masked_column(
    fb: &mut Framebuffer,
    x: usize,
    posts: &[Post],
    data: &[u8],
    sprtopscreen: i32,
    spryscale: i32,
    iscale: i32,
    texturemid: i32,
    centery: i32,
    mfloorclip: i32,
    mceilingclip: i32,
    mut ink: Ink<'_>,
) {
    for post in posts {
        // Calculate unclipped screen coordinates for post.
        let topscreen = sprtopscreen.wrapping_add(spryscale.wrapping_mul(post.topdelta));
        let bottomscreen = topscreen.wrapping_add(spryscale.wrapping_mul(post.length));
        let mut yl = topscreen.wrapping_add(FRACUNIT - 1) >> FRACBITS;
        let mut yh = bottomscreen.wrapping_sub(1) >> FRACBITS;
        if yh >= mfloorclip {
            yh = mfloorclip - 1;
        }
        if yl <= mceilingclip {
            yl = mceilingclip + 1;
        }
        if yl > yh {
            continue;
        }
        // The post's pixels and what follows them: vanilla reads on past a
        // short post (`& 127`) into the bytes after it in the lump.
        let start = post.data as usize;
        let source = &data[start..(start + COLUMN_READ).min(data.len())];
        let mid = texturemid.wrapping_sub(post.topdelta << FRACBITS);
        match &mut ink {
            Ink::Colormap(cm) => post_column(fb, x, yl, yh, centery, iscale, mid, source, |p| {
                cm[usize::from(p)]
            }),
            Ink::Translated(tr, cm) => {
                post_column(fb, x, yl, yh, centery, iscale, mid, source, |p| {
                    cm[usize::from(tr[usize::from(p)])]
                });
            }
            Ink::Fuzz {
                dark,
                pos,
                viewheight,
            } => fuzz_column(fb, x, yl, yh, *viewheight, dark, pos),
        }
    }
}

/// `R_DrawColumn` over one post. Reads wrap with `& 127` like vanilla;
/// `source` holds the [`COLUMN_READ`] bytes from the post's first pixel on.
#[allow(clippy::too_many_arguments)]
#[inline]
fn post_column(
    fb: &mut Framebuffer,
    x: usize,
    yl: i32,
    yh: i32,
    centery: i32,
    iscale: i32,
    texturemid: i32,
    source: &[u8],
    ink: impl Fn(u8) -> u8,
) {
    if yl < 0 || source.is_empty() {
        return;
    }
    let last = source.len() - 1;
    let mut frac = texturemid.wrapping_add((yl - centery).wrapping_mul(iscale));
    let mut at = yl as usize * STRIDE + x;
    for _ in yl..=yh {
        let i = ((frac >> FRACBITS) & 127) as usize;
        fb.data[at] = ink(source[i.min(last)]);
        at += STRIDE;
        frac = frac.wrapping_add(iscale);
    }
}

/// `R_DrawFuzzColumn`: darken the pixel one row above or below, walking
/// the fuzz table. Never touches the view's first or last row.
fn fuzz_column(
    fb: &mut Framebuffer,
    x: usize,
    yl: i32,
    yh: i32,
    viewheight: i32,
    dark: &[u8; 256],
    pos: &mut usize,
) {
    // Adjust borders. Low...
    let yl = if yl == 0 { 1 } else { yl };
    // .. and high.
    let yh = if yh == viewheight - 1 {
        viewheight - 2
    } else {
        yh
    };
    if yh < yl || yl < 1 {
        return;
    }
    let mut at = yl as usize * STRIDE + x;
    for _ in yl..=yh {
        let from = (at as isize + FUZZ_TABLE[*pos] as isize * STRIDE as isize) as usize;
        fb.data[at] = dark[usize::from(fb.data[from])];
        *pos += 1;
        if *pos == FUZZ_TABLE.len() {
            *pos = 0;
        }
        at += STRIDE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: [u8; 256] = {
        let mut t = [0u8; 256];
        let mut i = 0;
        while i < 256 {
            t[i] = i as u8;
            i += 1;
        }
        t
    };

    #[test]
    fn column_steps_from_texturemid_at_the_horizon() {
        let mut fb = Framebuffer::new();
        let source: Vec<u8> = (0..128).collect();
        // One texel per row, row 10 is the horizon at texel 0.
        draw_column(&mut fb, 3, 8, 12, 10, FRACUNIT, 0, &source, &ID);
        let col: Vec<u8> = (8..=12).map(|y| fb.data[y * STRIDE + 3]).collect();
        // Rows above the horizon wrap to the bottom of the 128-texel window.
        assert_eq!(col, vec![126, 127, 0, 1, 2]);
    }

    #[test]
    fn span_reads_the_flat_like_chocolate() {
        let mut fb = Framebuffer::new();
        let mut flat = [0u8; 4096];
        for (i, t) in flat.iter_mut().enumerate() {
            *t = (i % 251) as u8;
        }
        // Step one texel in x per pixel from (0, 0).
        draw_span(&mut fb, 0, 0, 3, 0, 0, FRACUNIT, 0, &flat, &ID);
        assert_eq!(&fb.data[..4], &[0, 1, 2, 3]);
        // y in 16.16 picks the row: y = 1.0 is row 1 (64 texels on).
        draw_span(&mut fb, 1, 0, 0, 0, FRACUNIT, 0, 0, &flat, &ID);
        assert_eq!(fb.data[STRIDE], 64);
    }

    #[test]
    fn masked_column_clips_and_skips_gaps() {
        let mut fb = Framebuffer::new();
        fb.data.fill(9);
        let posts = [
            Post {
                topdelta: 0,
                length: 2,
                data: 0,
            },
            Post {
                topdelta: 4,
                length: 2,
                data: 2,
            },
        ];
        let data = [1, 2, 3, 4];
        // Scale 1: texel row == screen row from sprtopscreen 0.
        draw_masked_column(
            &mut fb,
            0,
            &posts,
            &data,
            0,
            FRACUNIT,
            FRACUNIT,
            100 << 16,
            100,
            5,
            -1,
            Ink::Colormap(&ID),
        );
        let col: Vec<u8> = (0..7).map(|y| fb.data[y * STRIDE]).collect();
        // Rows 0-1 post one, 2-3 gap, row 4 post two, row 5 clipped.
        assert_eq!(col, vec![1, 2, 9, 9, 3, 9, 9]);
    }

    #[test]
    fn fuzz_skips_view_edges_and_advances() {
        let mut fb = Framebuffer::new();
        for y in 0..10 {
            for x in 0..2 {
                fb.data[y * STRIDE + x] = y as u8 * 10;
            }
        }
        let mut dark = ID;
        dark[10] = 200;
        let mut pos = 0;
        fuzz_column(&mut fb, 0, 0, 9, 10, &dark, &mut pos);
        // Rows 1..=8 were drawn.
        assert_eq!(pos, 8);
        assert_eq!(fb.data[0], 0);
        assert_eq!(fb.data[9 * STRIDE], 90);
        // Row 1 reads row 2 (table starts +1): 20.
        assert_eq!(fb.data[STRIDE], 20);
    }
}
