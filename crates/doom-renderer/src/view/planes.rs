//! `r_plane.c` and `r_sky.c`: visplanes, floor/ceiling spans and the sky.

use super::draw::{draw_column, draw_span};
use super::math::{FRACBITS, cosine, fixed_mul, sine};
use super::setup::{LIGHTLEVELS, LIGHTSEGSHIFT, LIGHTZSHIFT, MAXLIGHTZ};
use super::{Frame, MAXWIDTH, Visplane, is_sky};

/// `ANGLETOSKYSHIFT`: sky texture columns per view angle.
const ANGLETOSKYSHIFT: u32 = 22;
/// `skytexturemid`: the sky's texture row at the horizon.
const SKYTEXTUREMID: i32 = 100 << FRACBITS;

impl Frame<'_, '_> {
    /// `R_FindPlane`: the visplane for a height, flat and light, creating it
    /// if needed.
    pub(super) fn find_plane(&mut self, height: i32, pic: [u8; 8], lightlevel: i32) -> usize {
        let (height, lightlevel) = if is_sky(pic) {
            // All skies map together.
            (0, 0)
        } else {
            (height, lightlevel)
        };
        let st = &mut *self.st;
        for (i, check) in st.visplanes[..st.num_visplanes].iter().enumerate() {
            if height == check.height
                && super::bsp::same_pic(pic, check.pic)
                && lightlevel == check.lightlevel
            {
                return i;
            }
        }
        // Vanilla stops with "R_FindPlane: no more visplanes" past 128;
        // keep going instead.
        let idx = st.num_visplanes;
        if idx == st.visplanes.len() {
            st.visplanes.push(Visplane::new());
        }
        st.num_visplanes += 1;
        let check = &mut st.visplanes[idx];
        check.height = height;
        check.pic = pic;
        check.lightlevel = lightlevel;
        check.minx = MAXWIDTH as i32;
        check.maxx = -1;
        check.top = [0xFF; MAXWIDTH + 2];
        idx
    }

    /// `R_CheckPlane`: extend `pl` to `start..=stop`, or split off a new
    /// visplane if those columns are already used.
    pub(super) fn check_plane(&mut self, pl: usize, start: i32, stop: i32) -> usize {
        let st = &mut *self.st;
        let plane = &st.visplanes[pl];
        let (intrl, unionl) = if start < plane.minx {
            (plane.minx, start)
        } else {
            (start, plane.minx)
        };
        let (intrh, unionh) = if stop > plane.maxx {
            (plane.maxx, stop)
        } else {
            (stop, plane.maxx)
        };

        let used = (intrl..=intrh).any(|x| plane.top[(x + 1) as usize] != 0xFF);
        if !used {
            let plane = &mut st.visplanes[pl];
            plane.minx = unionl;
            plane.maxx = unionh;
            // Use the same one.
            return pl;
        }

        // Make a new visplane.
        let (height, pic, lightlevel) = (plane.height, plane.pic, plane.lightlevel);
        let idx = st.num_visplanes;
        if idx == st.visplanes.len() {
            st.visplanes.push(Visplane::new());
        }
        st.num_visplanes += 1;
        let new = &mut st.visplanes[idx];
        new.height = height;
        new.pic = pic;
        new.lightlevel = lightlevel;
        new.minx = start;
        new.maxx = stop;
        new.top = [0xFF; MAXWIDTH + 2];
        idx
    }

    /// `R_MapPlane`: draw row `y` of the current plane from `x1` to `x2`.
    fn map_plane(&mut self, plane: &PlaneDraw<'_>, y: i32, x1: i32, x2: i32) {
        let yi = y as usize;
        let st = &mut *self.st;
        let (distance, xstep, ystep) = if plane.height == st.cachedheight[yi] {
            (
                st.cacheddistance[yi],
                st.cachedxstep[yi],
                st.cachedystep[yi],
            )
        } else {
            st.cachedheight[yi] = plane.height;
            let distance = fixed_mul(plane.height, self.t.yslope[yi]);
            st.cacheddistance[yi] = distance;
            let xstep = fixed_mul(distance, self.basexscale);
            st.cachedxstep[yi] = xstep;
            let ystep = fixed_mul(distance, self.baseyscale);
            st.cachedystep[yi] = ystep;
            (distance, xstep, ystep)
        };

        let length = fixed_mul(distance, self.t.distscale[x1 as usize]);
        let angle = self
            .viewangle
            .wrapping_add(self.t.xtoviewangle[x1 as usize]);
        let xfrac = self.viewx.wrapping_add(fixed_mul(cosine(angle), length));
        let yfrac = self
            .viewy
            .wrapping_neg()
            .wrapping_sub(fixed_mul(sine(angle), length));

        let colormap = self.scene.viewer.fixed_colormap.map_or_else(
            || {
                let index = ((distance >> LIGHTZSHIFT) as usize).min(MAXLIGHTZ - 1);
                self.colormap(plane.zlight[index])
            },
            |f| f,
        );
        draw_span(
            self.fb,
            y,
            x1,
            x2,
            xfrac,
            yfrac,
            xstep,
            ystep,
            plane.source,
            colormap,
        );
    }

    /// `R_MakeSpans`: close the spans that end at column `x - 1` and open
    /// the ones that start at `x`.
    fn make_spans(
        &mut self,
        plane: &PlaneDraw<'_>,
        x: i32,
        mut t1: i32,
        mut b1: i32,
        mut t2: i32,
        mut b2: i32,
    ) {
        while t1 < t2 && t1 <= b1 {
            let start = self.st.spanstart[t1 as usize];
            self.map_plane(plane, t1, start, x - 1);
            t1 += 1;
        }
        while b1 > b2 && b1 >= t1 {
            let start = self.st.spanstart[b1 as usize];
            self.map_plane(plane, b1, start, x - 1);
            b1 -= 1;
        }
        while t2 < t1 && t2 <= b2 {
            self.st.spanstart[t2 as usize] = x;
            t2 += 1;
        }
        while b2 > b1 && b2 >= t2 {
            self.st.spanstart[b2 as usize] = x;
            b2 -= 1;
        }
    }

    /// `R_DrawPlanes`: draw every visplane, and the sky.
    pub(super) fn draw_planes(&mut self) {
        for i in 0..self.st.num_visplanes {
            let (minx, maxx) = (self.st.visplanes[i].minx, self.st.visplanes[i].maxx);
            if minx > maxx {
                continue;
            }
            let pic = self.st.visplanes[i].pic;

            // Sky flat.
            if is_sky(pic) {
                self.draw_sky_plane(i);
                continue;
            }

            // Regular flat.
            let Some(flats) = self.scene.flats else {
                continue;
            };
            let name = self
                .scene
                .anim
                .map_or(pic, |a| a.flat_at(&pic, self.scene.anim_time));
            let plane = &self.st.visplanes[i];
            let light = ((plane.lightlevel >> LIGHTSEGSHIFT) + self.extralight)
                .clamp(0, LIGHTLEVELS as i32 - 1);
            let draw = PlaneDraw {
                height: plane.height.wrapping_sub(self.viewz).wrapping_abs(),
                zlight: &self.t.zlight[light as usize],
                source: flats.get(&name),
            };

            let plane = &mut self.st.visplanes[i];
            plane.top[(maxx + 2) as usize] = 0xFF;
            plane.top[minx as usize] = 0xFF;
            let stop = maxx + 1;
            for x in minx..=stop {
                let plane = &self.st.visplanes[i];
                let (t1, b1) = (plane.top[x as usize], plane.bottom[x as usize]);
                let (t2, b2) = (plane.top[(x + 1) as usize], plane.bottom[(x + 1) as usize]);
                self.make_spans(&draw, x, t1.into(), b1.into(), t2.into(), b2.into());
            }
        }
    }

    /// The sky part of `R_DrawPlanes`: one texture column per screen column,
    /// unlit (`colormaps[0]`, even under a fixed colormap).
    fn draw_sky_plane(&mut self, i: usize) {
        let Some(sky) = self.sky else {
            return;
        };
        let iscale = self.t.pspriteiscale >> self.t.detailshift;
        let colormap = self.colormap(0);
        let plane = &self.st.visplanes[i];
        let mask = sky.width_mask();
        for x in plane.minx..=plane.maxx {
            let yl = i32::from(plane.top[(x + 1) as usize]);
            let yh = i32::from(plane.bottom[(x + 1) as usize]);
            if yl <= yh {
                let angle =
                    self.viewangle.wrapping_add(self.t.xtoviewangle[x as usize]) >> ANGLETOSKYSHIFT;
                let source = sky.columns.read((angle & mask) as usize);
                draw_column(
                    self.fb,
                    x as usize,
                    yl,
                    yh,
                    self.t.centery,
                    iscale,
                    SKYTEXTUREMID,
                    source,
                    colormap,
                );
            }
        }
    }
}

/// The per-plane values `R_DrawPlanes` sets before mapping spans.
struct PlaneDraw<'a> {
    /// `planeheight`: distance from the eye to the plane.
    height: i32,
    /// `planezlight`.
    zlight: &'a [u8; MAXLIGHTZ],
    /// `ds_source`.
    source: &'a [u8; 4096],
}
