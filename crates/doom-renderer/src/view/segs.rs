//! `r_segs.c`: wall ranges, the per-column wall loop and masked middle
//! textures.

use super::draw::{draw_column, draw_masked_column};
use super::math::{ANG90, ANG180, FRACBITS, FRACUNIT, fixed_div, fixed_mul, point_to_dist, sine};
use super::setup::{LIGHTLEVELS, LIGHTSCALESHIFT, LIGHTSEGSHIFT, MAXLIGHTSCALE};
use super::{
    ClipRef, DrawSeg, Frame, MASKED_DONE, MAXDRAWSEGS, SIL_BOTH, SIL_BOTTOM, SIL_TOP, SegInfo,
    is_sky,
};
use crate::texture::WallTexture;
use doom_map::lumps::{FLAG_DONTPEGBOTTOM, FLAG_DONTPEGTOP};
use doom_types::trig::{ANGLETOFINESHIFT, FINESINE, FINETANGENT};

const HEIGHTBITS: u32 = 12;
const HEIGHTUNIT: i32 = 1 << HEIGHTBITS;

/// The `rw_*` globals of one `R_StoreWallRange` call.
struct WallRange<'s> {
    x: i32,
    stopx: i32,
    scale: i32,
    scalestep: i32,
    centerangle: u32,
    offset: i32,
    distance: i32,
    midtexturemid: i32,
    toptexturemid: i32,
    bottomtexturemid: i32,
    midtexture: Option<&'s WallTexture>,
    toptexture: Option<&'s WallTexture>,
    bottomtexture: Option<&'s WallTexture>,
    maskedtexture: bool,
    maskedtexturecol: isize,
    segtextured: bool,
    markfloor: bool,
    markceiling: bool,
    /// `walllights` as a `scalelight` row number (`None` under a fixed
    /// colormap).
    walllights: Option<usize>,
    topfrac: i32,
    topstep: i32,
    bottomfrac: i32,
    bottomstep: i32,
    pixhigh: i32,
    pixhighstep: i32,
    pixlow: i32,
    pixlowstep: i32,
}

/// `walllights` row for a light number, nudged for axis-aligned walls
/// ("fake contrast").
fn wall_lightnum(light_level: i16, extralight: i32, seg: &SegInfo) -> i32 {
    let mut lightnum = (i32::from(light_level) >> LIGHTSEGSHIFT) + extralight;
    if seg.v1y == seg.v2y {
        lightnum -= 1;
    } else if seg.v1x == seg.v2x {
        lightnum += 1;
    }
    lightnum.clamp(0, LIGHTLEVELS as i32 - 1)
}

impl<'s> Frame<'_, 's> {
    /// `R_ScaleFromGlobalAngle`: the wall scale at view angle `visangle`.
    fn scale_from_global_angle(&self, visangle: u32, normalangle: u32, distance: i32) -> i32 {
        let anglea = ANG90.wrapping_add(visangle.wrapping_sub(self.viewangle));
        let angleb = ANG90.wrapping_add(visangle.wrapping_sub(normalangle));
        // Both sines are always positive.
        let sinea = sine(anglea);
        let sineb = sine(angleb);
        let num = fixed_mul(self.t.projection, sineb) << self.t.detailshift;
        let den = fixed_mul(distance, sinea);
        if den > num >> FRACBITS {
            fixed_div(num, den).clamp(256, 64 * FRACUNIT)
        } else {
            64 * FRACUNIT
        }
    }

    /// `R_StoreWallRange`: draw columns `start..=stop` of a seg and record
    /// the drawseg for sprite clipping.
    #[allow(clippy::too_many_lines)]
    pub(super) fn store_wall_range(&mut self, seg: &SegInfo, start: i32, stop: i32) {
        // Don't overflow and crash.
        if self.st.drawsegs.len() == MAXDRAWSEGS {
            return;
        }
        let level = self.level();
        let sidedef = &level.sidedefs[seg.sidedef];
        let linedef = &level.linedefs[seg.linedef];
        let frontsector = &level.sectors[self.frontsector];
        let backsector = seg.back.map(|b| &level.sectors[b]);

        // Mark the segment as visible for auto map.
        if self.st.mapped_lines.last() != Some(&seg.linedef) {
            self.st.mapped_lines.push(seg.linedef);
        }

        // Calculate rw_distance for scale calculation.
        let normalangle = seg.angle.wrapping_add(ANG90);
        let mut offsetangle = (normalangle.wrapping_sub(self.rw_angle1) as i32).unsigned_abs();
        if offsetangle > ANG90 {
            offsetangle = ANG90;
        }
        let distangle = ANG90 - offsetangle;
        let hyp = point_to_dist(self.viewx, self.viewy, seg.v1x, seg.v1y);
        let distance = fixed_mul(hyp, sine(distangle));

        let mut ds = DrawSeg {
            seg: seg.index,
            x1: start,
            x2: stop,
            scale1: 0,
            scale2: 0,
            scalestep: 0,
            silhouette: 0,
            bsilheight: 0,
            tsilheight: 0,
            sprtopclip: ClipRef::None,
            sprbottomclip: ClipRef::None,
            maskedtexturecol: None,
        };

        // Calculate scale at both ends and step.
        let scale1 = self.scale_from_global_angle(
            self.viewangle
                .wrapping_add(self.t.xtoviewangle[start as usize]),
            normalangle,
            distance,
        );
        ds.scale1 = scale1;
        // A one-column range never steps (vanilla leaves a stale step that
        // is only ever multiplied by zero).
        let mut scalestep = 0;
        if stop > start {
            ds.scale2 = self.scale_from_global_angle(
                self.viewangle
                    .wrapping_add(self.t.xtoviewangle[stop as usize]),
                normalangle,
                distance,
            );
            scalestep = (ds.scale2 - scale1) / (stop - start);
            ds.scalestep = scalestep;
        } else {
            ds.scale2 = ds.scale1;
        }

        // Calculate texture boundaries and decide if floor / ceiling marks
        // are needed.
        let mut worldtop = frontsector.ceil_height.0.wrapping_sub(self.viewz);
        let mut worldbottom = frontsector.floor_height.0.wrapping_sub(self.viewz);
        let mut worldhigh = 0;
        let mut worldlow = 0;

        let mut w = WallRange {
            x: start,
            stopx: stop + 1,
            scale: scale1,
            scalestep,
            centerangle: 0,
            offset: 0,
            distance,
            midtexturemid: 0,
            toptexturemid: 0,
            bottomtexturemid: 0,
            midtexture: None,
            toptexture: None,
            bottomtexture: None,
            maskedtexture: false,
            maskedtexturecol: 0,
            segtextured: false,
            markfloor: false,
            markceiling: false,
            walllights: None,
            topfrac: 0,
            topstep: 0,
            bottomfrac: 0,
            bottomstep: 0,
            pixhigh: 0,
            pixhighstep: 0,
            pixlow: 0,
            pixlowstep: 0,
        };

        let rowoffset = i32::from(sidedef.y_offset) << FRACBITS;
        match backsector {
            None => {
                // Single sided line.
                w.midtexture = self.texture(sidedef.middle_texture);
                // A single sided line is terminal, so it must mark ends.
                w.markfloor = true;
                w.markceiling = true;
                w.midtexturemid = if linedef.flags & FLAG_DONTPEGBOTTOM != 0 {
                    let height = w
                        .midtexture
                        .map_or(0, |t| (t.logical_height as i32) << FRACBITS);
                    // Bottom of texture at bottom.
                    frontsector
                        .floor_height
                        .0
                        .wrapping_add(height)
                        .wrapping_sub(self.viewz)
                } else {
                    // Top of texture at top.
                    worldtop
                };
                w.midtexturemid = w.midtexturemid.wrapping_add(rowoffset);
                ds.silhouette = SIL_BOTH;
                ds.sprtopclip = ClipRef::ScreenHeight;
                ds.sprbottomclip = ClipRef::NegOne;
                ds.bsilheight = i32::MAX;
                ds.tsilheight = i32::MIN;
            }
            Some(back) => {
                // Two sided line.
                if frontsector.floor_height.0 > back.floor_height.0 {
                    ds.silhouette = SIL_BOTTOM;
                    ds.bsilheight = frontsector.floor_height.0;
                } else if back.floor_height.0 > self.viewz {
                    ds.silhouette = SIL_BOTTOM;
                    ds.bsilheight = i32::MAX;
                }
                if frontsector.ceil_height.0 < back.ceil_height.0 {
                    ds.silhouette |= SIL_TOP;
                    ds.tsilheight = frontsector.ceil_height.0;
                } else if back.ceil_height.0 < self.viewz {
                    ds.silhouette |= SIL_TOP;
                    ds.tsilheight = i32::MIN;
                }
                if back.ceil_height.0 <= frontsector.floor_height.0 {
                    ds.sprbottomclip = ClipRef::NegOne;
                    ds.bsilheight = i32::MAX;
                    ds.silhouette |= SIL_BOTTOM;
                }
                if back.floor_height.0 >= frontsector.ceil_height.0 {
                    ds.sprtopclip = ClipRef::ScreenHeight;
                    ds.tsilheight = i32::MIN;
                    ds.silhouette |= SIL_TOP;
                }

                worldhigh = back.ceil_height.0.wrapping_sub(self.viewz);
                worldlow = back.floor_height.0.wrapping_sub(self.viewz);

                // Hack to allow height changes in outdoor areas.
                if is_sky(frontsector.ceil_flat) && is_sky(back.ceil_flat) {
                    worldtop = worldhigh;
                }

                w.markfloor = worldlow != worldbottom
                    || !super::bsp::same_pic(back.floor_flat, frontsector.floor_flat)
                    || back.light_level != frontsector.light_level;
                w.markceiling = worldhigh != worldtop
                    || !super::bsp::same_pic(back.ceil_flat, frontsector.ceil_flat)
                    || back.light_level != frontsector.light_level;

                if back.ceil_height.0 <= frontsector.floor_height.0
                    || back.floor_height.0 >= frontsector.ceil_height.0
                {
                    // Closed door.
                    w.markceiling = true;
                    w.markfloor = true;
                }

                if worldhigh < worldtop {
                    // Top texture.
                    w.toptexture = self.texture(sidedef.upper_texture);
                    w.toptexturemid = if linedef.flags & FLAG_DONTPEGTOP != 0 {
                        // Top of texture at top.
                        worldtop
                    } else {
                        let height = w
                            .toptexture
                            .map_or(0, |t| (t.logical_height as i32) << FRACBITS);
                        // Bottom of texture.
                        back.ceil_height
                            .0
                            .wrapping_add(height)
                            .wrapping_sub(self.viewz)
                    };
                }
                if worldlow > worldbottom {
                    // Bottom texture.
                    w.bottomtexture = self.texture(sidedef.lower_texture);
                    w.bottomtexturemid = if linedef.flags & FLAG_DONTPEGBOTTOM != 0 {
                        // Bottom of texture at bottom, top of texture at top.
                        worldtop
                    } else {
                        worldlow
                    };
                }
                w.toptexturemid = w.toptexturemid.wrapping_add(rowoffset);
                w.bottomtexturemid = w.bottomtexturemid.wrapping_add(rowoffset);

                // Allocate space for masked texture tables.
                if self.texture(sidedef.middle_texture).is_some() {
                    // Masked midtexture.
                    w.maskedtexture = true;
                    let base = self.st.openings.len() as isize - start as isize;
                    w.maskedtexturecol = base;
                    ds.maskedtexturecol = Some(base);
                    let len = self.st.openings.len() + (stop + 1 - start) as usize;
                    self.st.openings.resize(len, 0);
                }
            }
        }

        // Calculate rw_offset (only needed for textured lines).
        w.segtextured = w.midtexture.is_some()
            || w.toptexture.is_some()
            || w.bottomtexture.is_some()
            || w.maskedtexture;

        if w.segtextured {
            let mut offsetangle = normalangle.wrapping_sub(self.rw_angle1);
            if offsetangle > ANG180 {
                offsetangle = offsetangle.wrapping_neg();
            }
            if offsetangle > ANG90 {
                offsetangle = ANG90;
            }
            let mut offset = fixed_mul(hyp, sine(offsetangle));
            if normalangle.wrapping_sub(self.rw_angle1) < ANG180 {
                offset = offset.wrapping_neg();
            }
            w.offset = offset
                .wrapping_add(i32::from(sidedef.x_offset) << FRACBITS)
                .wrapping_add(seg.offset);
            w.centerangle = ANG90.wrapping_add(self.viewangle).wrapping_sub(normalangle);

            // Calculate light table. Use different light tables for
            // horizontal / vertical / diagonal.
            if self.scene.viewer.fixed_colormap.is_none() {
                let lightnum = wall_lightnum(frontsector.light_level, self.extralight, seg);
                w.walllights = Some(lightnum as usize);
            }
        }

        // If a floor / ceiling plane is on the wrong side of the view plane,
        // it is definitely invisible and doesn't need to be marked.
        if frontsector.floor_height.0 >= self.viewz {
            // Above view plane.
            w.markfloor = false;
        }
        if frontsector.ceil_height.0 <= self.viewz && !is_sky(frontsector.ceil_flat) {
            // Below view plane.
            w.markceiling = false;
        }

        // Calculate incremental stepping values for texture edges.
        worldtop >>= 4;
        worldbottom >>= 4;
        let centeryfrac4 = self.t.centeryfrac >> 4;
        w.topstep = fixed_mul(w.scalestep, worldtop).wrapping_neg();
        w.topfrac = centeryfrac4.wrapping_sub(fixed_mul(worldtop, w.scale));
        w.bottomstep = fixed_mul(w.scalestep, worldbottom).wrapping_neg();
        w.bottomfrac = centeryfrac4.wrapping_sub(fixed_mul(worldbottom, w.scale));

        if backsector.is_some() {
            worldhigh >>= 4;
            worldlow >>= 4;
            if worldhigh < worldtop {
                w.pixhigh = centeryfrac4.wrapping_sub(fixed_mul(worldhigh, w.scale));
                w.pixhighstep = fixed_mul(w.scalestep, worldhigh).wrapping_neg();
            }
            if worldlow > worldbottom {
                w.pixlow = centeryfrac4.wrapping_sub(fixed_mul(worldlow, w.scale));
                w.pixlowstep = fixed_mul(w.scalestep, worldlow).wrapping_neg();
            }
        }

        // Render it.
        if w.markceiling
            && let Some(pl) = self.st.ceilingplane
        {
            self.st.ceilingplane = Some(self.check_plane(pl, w.x, w.stopx - 1));
        }
        if w.markfloor
            && let Some(pl) = self.st.floorplane
        {
            self.st.floorplane = Some(self.check_plane(pl, w.x, w.stopx - 1));
        }

        self.render_seg_loop(&mut w);

        // Save sprite clipping info.
        if (ds.silhouette & SIL_TOP != 0 || w.maskedtexture) && ds.sprtopclip == ClipRef::None {
            let base = self.st.openings.len() as isize - start as isize;
            let clip = &self.st.ceilingclip[start as usize..w.stopx as usize];
            self.st.openings.extend_from_slice(clip);
            ds.sprtopclip = ClipRef::Openings(base);
        }
        if (ds.silhouette & SIL_BOTTOM != 0 || w.maskedtexture) && ds.sprbottomclip == ClipRef::None
        {
            let base = self.st.openings.len() as isize - start as isize;
            let clip = &self.st.floorclip[start as usize..w.stopx as usize];
            self.st.openings.extend_from_slice(clip);
            ds.sprbottomclip = ClipRef::Openings(base);
        }
        if w.maskedtexture && ds.silhouette & SIL_TOP == 0 {
            ds.silhouette |= SIL_TOP;
            ds.tsilheight = i32::MIN;
        }
        if w.maskedtexture && ds.silhouette & SIL_BOTTOM == 0 {
            ds.silhouette |= SIL_BOTTOM;
            ds.bsilheight = i32::MAX;
        }
        self.st.drawsegs.push(ds);
    }

    /// `R_RenderSegLoop`: draw the wall columns and mark the planes.
    fn render_seg_loop(&mut self, w: &mut WallRange<'s>) {
        let viewheight = self.t.viewheight;
        let centery = self.t.centery;
        let fixed = self.scene.viewer.fixed_colormap;
        while w.x < w.stopx {
            let x = w.x as usize;
            let ceilingclip = i32::from(self.st.ceilingclip[x]);
            let floorclip = i32::from(self.st.floorclip[x]);

            // Mark floor / ceiling areas.
            let mut yl = (w.topfrac + HEIGHTUNIT - 1) >> HEIGHTBITS;
            // No space above wall?
            if yl < ceilingclip + 1 {
                yl = ceilingclip + 1;
            }
            if w.markceiling {
                let top = ceilingclip + 1;
                let mut bottom = yl - 1;
                if bottom >= floorclip {
                    bottom = floorclip - 1;
                }
                if top <= bottom
                    && let Some(pl) = self.st.ceilingplane
                {
                    let plane = &mut self.st.visplanes[pl];
                    plane.top[x + 1] = top as u8;
                    plane.bottom[x + 1] = bottom as u8;
                }
            }

            let mut yh = w.bottomfrac >> HEIGHTBITS;
            if yh >= floorclip {
                yh = floorclip - 1;
            }
            if w.markfloor {
                let mut top = yh + 1;
                let bottom = floorclip - 1;
                if top <= ceilingclip {
                    top = ceilingclip + 1;
                }
                if top <= bottom
                    && let Some(pl) = self.st.floorplane
                {
                    let plane = &mut self.st.visplanes[pl];
                    plane.top[x + 1] = top as u8;
                    plane.bottom[x + 1] = bottom as u8;
                }
            }

            // Texturecolumn and lighting are independent of wall tiers.
            let mut texturecolumn = 0;
            let mut iscale = 0;
            let mut colormap = fixed.unwrap_or(&crate::colormap::IDENTITY_COLORMAP);
            if w.segtextured {
                // Calculate texture offset.
                let angle = (w.centerangle.wrapping_add(self.t.xtoviewangle[x]) >> ANGLETOFINESHIFT)
                    as usize;
                texturecolumn = w
                    .offset
                    .wrapping_sub(fixed_mul(finetangent_or_beyond(angle), w.distance))
                    >> FRACBITS;
                // Calculate lighting.
                if let Some(lights) = w.walllights {
                    let index = ((w.scale >> LIGHTSCALESHIFT) as usize).min(MAXLIGHTSCALE - 1);
                    colormap = self.colormap(self.t.scalelight[lights][index]);
                }
                iscale = (0xFFFF_FFFFu32 / w.scale as u32) as i32;
            }

            // Draw the wall tiers.
            if let Some(tex) = w.midtexture {
                // Single sided line.
                draw_column(
                    self.fb,
                    x,
                    yl,
                    yh,
                    centery,
                    iscale,
                    w.midtexturemid,
                    tex_column(tex, texturecolumn),
                    colormap,
                );
                self.st.ceilingclip[x] = viewheight as i16;
                self.st.floorclip[x] = -1;
            } else {
                // Two sided line.
                if let Some(tex) = w.toptexture {
                    // Top wall.
                    let mut mid = w.pixhigh >> HEIGHTBITS;
                    w.pixhigh = w.pixhigh.wrapping_add(w.pixhighstep);
                    if mid >= floorclip {
                        mid = floorclip - 1;
                    }
                    if mid >= yl {
                        draw_column(
                            self.fb,
                            x,
                            yl,
                            mid,
                            centery,
                            iscale,
                            w.toptexturemid,
                            tex_column(tex, texturecolumn),
                            colormap,
                        );
                        self.st.ceilingclip[x] = mid as i16;
                    } else {
                        self.st.ceilingclip[x] = (yl - 1) as i16;
                    }
                } else if w.markceiling {
                    // No top wall.
                    self.st.ceilingclip[x] = (yl - 1) as i16;
                }

                let ceilingclip = i32::from(self.st.ceilingclip[x]);
                if let Some(tex) = w.bottomtexture {
                    // Bottom wall.
                    let mut mid = (w.pixlow + HEIGHTUNIT - 1) >> HEIGHTBITS;
                    w.pixlow = w.pixlow.wrapping_add(w.pixlowstep);
                    // No space above wall?
                    if mid <= ceilingclip {
                        mid = ceilingclip + 1;
                    }
                    if mid <= yh {
                        draw_column(
                            self.fb,
                            x,
                            mid,
                            yh,
                            centery,
                            iscale,
                            w.bottomtexturemid,
                            tex_column(tex, texturecolumn),
                            colormap,
                        );
                        self.st.floorclip[x] = mid as i16;
                    } else {
                        self.st.floorclip[x] = (yh + 1) as i16;
                    }
                } else if w.markfloor {
                    // No bottom wall.
                    self.st.floorclip[x] = (yh + 1) as i16;
                }

                if w.maskedtexture {
                    // Save texturecol for backdrawing of masked mid texture.
                    let at = (w.maskedtexturecol + w.x as isize) as usize;
                    self.st.openings[at] = texturecolumn as i16;
                }
            }

            w.scale = w.scale.wrapping_add(w.scalestep);
            w.topfrac = w.topfrac.wrapping_add(w.topstep);
            w.bottomfrac = w.bottomfrac.wrapping_add(w.bottomstep);
            w.x += 1;
        }
    }

    /// `R_RenderMaskedSegRange`: draw the masked middle texture of drawseg
    /// `ds_idx` over columns `x1..=x2`.
    pub(super) fn render_masked_seg_range(&mut self, ds_idx: usize, x1: i32, x2: i32) {
        let ds = self.st.drawsegs[ds_idx];
        let Some(maskedcol) = ds.maskedtexturecol else {
            return;
        };
        let Some(seg) = self.seg_info(ds.seg) else {
            return;
        };
        let level = self.level();
        let sidedef = &level.sidedefs[seg.sidedef];
        let linedef = &level.linedefs[seg.linedef];
        let frontsector = &level.sectors[seg.front];
        let Some(backsector) = seg.back.map(|b| &level.sectors[b]) else {
            return;
        };
        let Some(tex) = self.texture(sidedef.middle_texture) else {
            return;
        };

        let fixed = self.scene.viewer.fixed_colormap;
        let walllights = &self.t.scalelight
            [wall_lightnum(frontsector.light_level, self.extralight, &seg) as usize];

        let scalestep = ds.scalestep;
        let mut spryscale = ds.scale1.wrapping_add((x1 - ds.x1).wrapping_mul(scalestep));

        // Find positioning.
        let mut texturemid = if linedef.flags & FLAG_DONTPEGBOTTOM != 0 {
            frontsector
                .floor_height
                .0
                .max(backsector.floor_height.0)
                .wrapping_add((tex.logical_height as i32) << FRACBITS)
                .wrapping_sub(self.viewz)
        } else {
            frontsector
                .ceil_height
                .0
                .min(backsector.ceil_height.0)
                .wrapping_sub(self.viewz)
        };
        texturemid = texturemid.wrapping_add(i32::from(sidedef.y_offset) << FRACBITS);

        // Draw the columns.
        let mask = tex.width_mask() as i32;
        for x in x1..=x2 {
            let at = (maskedcol + x as isize) as usize;
            let col = self.st.openings[at];
            // Calculate lighting.
            if col != MASKED_DONE {
                let colormap = fixed.map_or_else(
                    || {
                        let index =
                            ((spryscale >> LIGHTSCALESHIFT) as usize).min(MAXLIGHTSCALE - 1);
                        self.colormap(walllights[index])
                    },
                    |f| f,
                );
                let sprtopscreen = self
                    .t
                    .centeryfrac
                    .wrapping_sub(fixed_mul(texturemid, spryscale));
                let iscale = (0xFFFF_FFFFu32 / spryscale as u32) as i32;
                let column = (i32::from(col) & mask) as usize;
                let (mfloor, mceiling) = (
                    self.clip_value(ds.sprbottomclip, x),
                    self.clip_value(ds.sprtopclip, x),
                );
                draw_masked_column(
                    self.fb,
                    x as usize,
                    tex.columns.column_posts(column),
                    &tex.columns.post_data,
                    sprtopscreen,
                    spryscale,
                    iscale,
                    texturemid,
                    self.t.centery,
                    mfloor,
                    mceiling,
                    super::draw::Ink::Colormap(colormap),
                );
                self.st.openings[at] = MASKED_DONE;
            }
            spryscale = spryscale.wrapping_add(scalestep);
        }
    }

    /// Read a drawseg clip array at column `x`.
    pub(super) fn clip_value(&self, clip: ClipRef, x: i32) -> i32 {
        match clip {
            ClipRef::None | ClipRef::ScreenHeight => self.t.viewheight,
            ClipRef::NegOne => -1,
            ClipRef::Openings(base) => i32::from(self.st.openings[(base + x as isize) as usize]),
        }
    }
}

/// `R_GetColumn` for walls: the 128 bytes `R_DrawColumn` may read.
#[inline]
fn tex_column(tex: &WallTexture, col: i32) -> &[u8] {
    tex.columns.read((col & tex.width_mask() as i32) as usize)
}

/// `finetangent[angle]`. Vanilla never indexes past the table for a wall
/// in view; if it did, it would read on into `finesine`, which follows
/// `finetangent` in `tables.c`.
#[inline]
fn finetangent_or_beyond(angle: usize) -> i32 {
    FINETANGENT
        .get(angle)
        .copied()
        .unwrap_or_else(|| FINESINE[(angle - FINETANGENT.len()) % FINESINE.len()])
}
