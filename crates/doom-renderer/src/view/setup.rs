//! View-size dependent tables (`R_ExecuteSetViewSize`, `R_InitTextureMapping`,
//! `R_InitLightTables`).
//!
//! Vanilla rebuilds these globals whenever the screen size or detail level
//! changes. [`ViewTables::new`] computes the same values for a
//! [`ViewWindow`]; colormaps are stored as light indices (rows of COLORMAP)
//! instead of pointers.

use crate::prelude::*;
use doom_types::ViewWindow;
use doom_types::trig::{ANGLETOFINESHIFT, FINEANGLES, FINETANGENT};

use super::math::{ANG90, FRACBITS, FRACUNIT, cosine, fixed_div, fixed_mul};

/// Width of the full screen (`SCREENWIDTH`).
pub const SCREENWIDTH: i32 = 320;
/// Light levels (`LIGHTLEVELS`).
pub const LIGHTLEVELS: usize = 16;
/// Shift from a sector light level to a [`LIGHTLEVELS`] row (`LIGHTSEGSHIFT`).
pub const LIGHTSEGSHIFT: u32 = 4;
/// Wall/sprite light entries per light level (`MAXLIGHTSCALE`).
pub const MAXLIGHTSCALE: usize = 48;
/// Shift from a wall scale to a [`MAXLIGHTSCALE`] index (`LIGHTSCALESHIFT`).
pub const LIGHTSCALESHIFT: u32 = 12;
/// Flat light entries per light level (`MAXLIGHTZ`).
pub const MAXLIGHTZ: usize = 128;
/// Shift from a flat distance to a [`MAXLIGHTZ`] index (`LIGHTZSHIFT`).
pub const LIGHTZSHIFT: u32 = 20;
/// Normal (lit) colormaps in COLORMAP (`NUMCOLORMAPS`).
pub const NUMCOLORMAPS: i32 = 32;
/// Light fall-off divisor (`DISTMAP`).
const DISTMAP: i32 = 2;
/// Field of view in fine angles (`FIELDOFVIEW`, 90 degrees).
const FIELDOFVIEW: usize = 2048;

/// The view-size tables vanilla keeps in `r_main.c` / `r_plane.c` globals.
#[derive(Clone)]
pub struct ViewTables {
    /// The window these tables were built for.
    pub view: ViewWindow,
    /// `viewwidth`: rendered columns (halved in low detail).
    pub viewwidth: i32,
    /// `viewheight`.
    pub viewheight: i32,
    /// `detailshift` (1 in low detail).
    pub detailshift: u32,
    /// `centerx`.
    pub centerx: i32,
    /// `centery`.
    pub centery: i32,
    /// `centerxfrac`.
    pub centerxfrac: i32,
    /// `centeryfrac`.
    pub centeryfrac: i32,
    /// `projection` (equal to `centerxfrac`).
    pub projection: i32,
    /// `viewangletox[FINEANGLES/2]`: the column a fine view angle lands on.
    pub viewangletox: Vec<i32>,
    /// `xtoviewangle[viewwidth+1]`: the view angle of each column's left edge.
    pub xtoviewangle: Vec<u32>,
    /// `clipangle`: the view angle at the left screen edge.
    pub clipangle: u32,
    /// `yslope[viewheight]`, for flat distances.
    pub yslope: Vec<i32>,
    /// `distscale[viewwidth]`, for flat distances off the view axis.
    pub distscale: Vec<i32>,
    /// `scalelight[LIGHTLEVELS][MAXLIGHTSCALE]` as COLORMAP rows.
    pub scalelight: [[u8; MAXLIGHTSCALE]; LIGHTLEVELS],
    /// `zlight[LIGHTLEVELS][MAXLIGHTZ]` as COLORMAP rows.
    pub zlight: [[u8; MAXLIGHTZ]; LIGHTLEVELS],
    /// `pspritescale`.
    pub pspritescale: i32,
    /// `pspriteiscale`.
    pub pspriteiscale: i32,
}

impl ViewTables {
    /// Build the tables for `view` (`R_ExecuteSetViewSize`).
    #[must_use]
    pub fn new(view: &ViewWindow) -> Self {
        let detailshift = view.detail.shift();
        let viewwidth = view.width as i32;
        let viewheight = view.height as i32;
        let centery = viewheight / 2;
        let centerx = viewwidth / 2;
        let centerxfrac = centerx << FRACBITS;
        let centeryfrac = centery << FRACBITS;
        let projection = centerxfrac;

        let (viewangletox, xtoviewangle) = init_texture_mapping(viewwidth, centerxfrac);
        let clipangle = xtoviewangle[0];

        let pspritescale = FRACUNIT * viewwidth / SCREENWIDTH;
        let pspriteiscale = FRACUNIT * SCREENWIDTH / viewwidth;

        // Planes: `yslope` and `distscale`.
        let yslope = (0..viewheight)
            .map(|i| {
                let dy = (((i - viewheight / 2) << FRACBITS) + FRACUNIT / 2).abs();
                fixed_div(((viewwidth << detailshift) / 2) * FRACUNIT, dy)
            })
            .collect();
        let distscale = xtoviewangle[..viewwidth as usize]
            .iter()
            .map(|&angle| fixed_div(FRACUNIT, cosine(angle).abs()))
            .collect();

        // Wall/sprite lighting: `scalelight`.
        let mut scalelight = [[0u8; MAXLIGHTSCALE]; LIGHTLEVELS];
        for (i, row) in scalelight.iter_mut().enumerate() {
            let startmap = start_map(i);
            for (j, level) in row.iter_mut().enumerate() {
                let l = startmap - (j as i32) * SCREENWIDTH / (viewwidth << detailshift) / DISTMAP;
                *level = l.clamp(0, NUMCOLORMAPS - 1) as u8;
            }
        }

        Self {
            view: *view,
            viewwidth,
            viewheight,
            detailshift,
            centerx,
            centery,
            centerxfrac,
            centeryfrac,
            projection,
            viewangletox,
            xtoviewangle,
            clipangle,
            yslope,
            distscale,
            scalelight,
            zlight: init_light_tables(),
            pspritescale,
            pspriteiscale,
        }
    }

    /// `scalelight` row for a light number, clamped like vanilla.
    #[inline]
    #[must_use]
    pub fn scalelight_row(&self, lightnum: i32) -> &[u8; MAXLIGHTSCALE] {
        &self.scalelight[lightnum.clamp(0, LIGHTLEVELS as i32 - 1) as usize]
    }
}

/// The darkest COLORMAP row of light level `i` at distance 0.
const fn start_map(i: usize) -> i32 {
    ((LIGHTLEVELS as i32 - 1 - i as i32) * 2) * NUMCOLORMAPS / LIGHTLEVELS as i32
}

/// `R_InitTextureMapping`: `viewangletox` and `xtoviewangle`.
fn init_texture_mapping(viewwidth: i32, centerxfrac: i32) -> (Vec<i32>, Vec<u32>) {
    // Use tangent table to generate viewangletox: viewangletox will give the
    // next greatest x after the view angle.
    let focallength = fixed_div(centerxfrac, FINETANGENT[FINEANGLES / 4 + FIELDOFVIEW / 2]);
    let mut viewangletox: Vec<i32> = FINETANGENT[..FINEANGLES / 2]
        .iter()
        .map(|&tan| {
            if tan > FRACUNIT * 2 {
                -1
            } else if tan < -FRACUNIT * 2 {
                viewwidth + 1
            } else {
                let t = fixed_mul(tan, focallength);
                let t = (centerxfrac - t + FRACUNIT - 1) >> FRACBITS;
                t.clamp(-1, viewwidth + 1)
            }
        })
        .collect();

    // Scan viewangletox[] to generate xtoviewangle[]: xtoviewangle will give
    // the smallest view angle that maps to x.
    let xtoviewangle = (0..=viewwidth)
        .map(|x| {
            let i = viewangletox
                .iter()
                .position(|&t| t <= x)
                .unwrap_or(FINEANGLES / 2);
            ((i as u32) << ANGLETOFINESHIFT).wrapping_sub(ANG90)
        })
        .collect();

    // Take out the fencepost cases from viewangletox.
    for t in &mut viewangletox {
        if *t == -1 {
            *t = 0;
        } else if *t == viewwidth + 1 {
            *t = viewwidth;
        }
    }
    (viewangletox, xtoviewangle)
}

/// `R_InitLightTables`: `zlight`, which does not depend on the view size.
fn init_light_tables() -> [[u8; MAXLIGHTZ]; LIGHTLEVELS] {
    let mut zlight = [[0u8; MAXLIGHTZ]; LIGHTLEVELS];
    for (i, row) in zlight.iter_mut().enumerate() {
        let startmap = start_map(i);
        for (j, level) in row.iter_mut().enumerate() {
            let scale = fixed_div(
                (SCREENWIDTH / 2) * FRACUNIT,
                ((j as i32) + 1) << LIGHTZSHIFT,
            ) >> LIGHTSCALESHIFT;
            let l = startmap - scale / DISTMAP;
            *level = l.clamp(0, NUMCOLORMAPS - 1) as u8;
        }
    }
    zlight
}

#[cfg(test)]
mod tests {
    use super::*;
    use doom_types::Detail;

    #[test]
    fn full_view_matches_vanilla_constants() {
        let t = ViewTables::new(&ViewWindow::FULL);
        assert_eq!((t.viewwidth, t.viewheight), (320, 200));
        assert_eq!((t.centerx, t.centery), (160, 100));
        assert_eq!(t.projection, 160 << 16);
        assert_eq!(t.pspritescale, FRACUNIT);
        assert_eq!(t.pspriteiscale, FRACUNIT);
        // `clipangle = xtoviewangle[0]`: a little over 45 degrees, from
        // the column rounding in `R_InitTextureMapping`.
        assert_eq!(t.clipangle, 0x2008_0000);
        assert_eq!(t.xtoviewangle.len(), 321);
        assert_eq!(t.viewangletox.len(), 4096);
    }

    #[test]
    fn viewangletox_is_monotonic_and_clamped() {
        for view in [
            ViewWindow::FULL,
            ViewWindow::new(9, Detail::High),
            ViewWindow::new(3, Detail::Low),
        ] {
            let t = ViewTables::new(&view);
            assert!(t.viewangletox.windows(2).all(|w| w[0] >= w[1]));
            assert!(
                t.viewangletox
                    .iter()
                    .all(|&x| (0..=t.viewwidth).contains(&x))
            );
            // The middle of the view looks straight ahead.
            assert_eq!(t.xtoviewangle[t.centerx as usize] >> 24, 0);
        }
    }

    #[test]
    fn xtoviewangle_spans_the_field_of_view() {
        let t = ViewTables::new(&ViewWindow::FULL);
        // Left edge looks left (positive angle), right edge right.
        assert!(t.xtoviewangle[0] < ANG90);
        assert!(t.xtoviewangle[320] > 0xC000_0000);
        // Symmetric around the center.
        let left = t.xtoviewangle[0];
        let right = t.xtoviewangle[320];
        assert!((left.wrapping_add(right) as i32).abs() < (1 << 22));
    }

    #[test]
    fn light_tables_match_r_main() {
        let t = ViewTables::new(&ViewWindow::FULL);
        // startmap = (15 - level) * 2 * 32 / 16: level 15 starts at row 0,
        // level 8 at row 28, level 0 at 60 (clamped to the darkest, 31).
        assert_eq!(t.scalelight[15][0], 0);
        assert_eq!(t.scalelight[8][0], 28);
        assert_eq!(t.scalelight[0][0], 31);
        // At full width a wall gets one row brighter every 2 scale steps.
        assert_eq!(t.scalelight[8][4], 26);
        assert!(t.scalelight[8].windows(2).all(|w| w[0] >= w[1]));
        // zlight: the nearest flats are the brightest, the farthest are the
        // start map (scale 160 / 2048 rounds to nothing).
        assert_eq!(t.zlight[8][0], 0);
        assert_eq!(t.zlight[8][127], 28);
        assert!(t.zlight[8].windows(2).all(|w| w[0] <= w[1]));
    }

    #[test]
    fn low_detail_keeps_vertical_scale() {
        let hi = ViewTables::new(&ViewWindow::new(10, Detail::High));
        let lo = ViewTables::new(&ViewWindow::new(10, Detail::Low));
        assert_eq!(lo.viewwidth * 2, hi.viewwidth);
        assert_eq!(lo.yslope, hi.yslope);
        assert_eq!(lo.scalelight, hi.scalelight);
        assert_eq!(lo.pspriteiscale, 2 * hi.pspriteiscale);
    }

    #[test]
    fn yslope_is_symmetric_around_the_horizon() {
        let t = ViewTables::new(&ViewWindow::FULL);
        assert_eq!(t.yslope[99], t.yslope[100]);
        assert_eq!(t.yslope[0], t.yslope[199]);
        // Row 0 of a 200-row view: 160 / 99.5.
        assert_eq!(
            t.yslope[0],
            fixed_div(160 * FRACUNIT, (99 << 16) + FRACUNIT / 2)
        );
    }
}
