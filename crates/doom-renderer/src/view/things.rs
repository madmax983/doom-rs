//! `r_things.c`: sprite projection, sorting, clipping against drawsegs, and
//! the player's weapon sprites; plus `R_DrawMasked`.

use super::draw::{Ink, draw_masked_column};
use super::math::{FRACBITS, FRACUNIT, fixed_div, fixed_mul, point_on_side};
use super::setup::{LIGHTSCALESHIFT, LIGHTSEGSHIFT, MAXLIGHTSCALE};
use super::{
    FF_FRAMEMASK, FF_FULLBRIGHT, Frame, MAXVISSPRITES, MAXWIDTH, MF_SHADOW, MF_TRANSLATION,
    MF_TRANSSHIFT, NO_THING, Patch, PlayerSprite, SIL_BOTTOM, SIL_TOP, SpriteFrameDef, SpriteLight,
    ThingSprite, VisSprite,
};
use doom_wad::lump::LumpName;

/// `MINZ`: things nearer than this are not drawn.
const MINZ: i32 = FRACUNIT * 4;
/// `BASEYCENTER`: the weapon's vertical reference row.
const BASEYCENTER: i32 = 100;
/// `ANG45`.
const ANG45: u32 = 0x2000_0000;
/// Not yet clipped (`-2` in `R_DrawSprite`).
const UNCLIPPED: i16 = -2;

/// `translationtables`: green players' ramp (0x70..0x7f) recoloured to
/// gray, brown and red (`R_InitTranslationTables`).
const fn translation(table: usize) -> [u8; 256] {
    let mut t = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = if i >= 0x70 && i <= 0x7F {
            let base = match table {
                0 => 0x60,
                1 => 0x40,
                _ => 0x20,
            };
            (base + (i & 0xF)) as u8
        } else {
            i as u8
        };
        i += 1;
    }
    t
}

static TRANSLATIONS: [[u8; 256]; 3] = [translation(0), translation(1), translation(2)];

/// Sprite name (`sprnames[sprite]`) + frame letter + rotation digit.
fn lump_name(prefix: &str, frame: u8, rot: u8) -> LumpName {
    let mut raw = [0u8; 8];
    let p = prefix.as_bytes();
    raw[..p.len().min(4)].copy_from_slice(&p[..p.len().min(4)]);
    raw[4] = b'A' + frame;
    raw[5] = b'0' + rot;
    LumpName::from_raw(raw)
}

impl Frame<'_, '_> {
    /// `sprites[sprite].spriteframes[frame]` (`R_InitSprites`), looked up
    /// once and cached. Mirrored rotations are stored pre-flipped by
    /// [`crate::SpriteCache`], so no flip flag is needed.
    fn sprite_frame(&mut self, sprite: u16, frame: u8) -> Option<SpriteFrameDef> {
        if let Some(def) = self.st.sprite_defs.get(&(sprite, frame)) {
            return Some(*def);
        }
        let cache = self.scene.sprites?;
        let prefix = doom_game::tables::sprite_name(sprite)?;
        let single = lump_name(prefix, frame, 0);
        let def = if cache.get(single.raw()).is_some() {
            SpriteFrameDef {
                rotate: false,
                lumps: [Some(single); 8],
            }
        } else {
            let mut lumps = [None; 8];
            for (rot, lump) in lumps.iter_mut().enumerate() {
                let name = lump_name(prefix, frame, rot as u8 + 1);
                *lump = cache.get(name.raw()).map(|_| name);
            }
            if lumps.iter().all(Option::is_none) {
                return None;
            }
            SpriteFrameDef {
                rotate: true,
                lumps,
            }
        };
        self.st.sprite_defs.insert((sprite, frame), def);
        Some(def)
    }

    /// Make sure a sprite lump is converted to post form.
    fn load_patch(&mut self, name: LumpName) -> bool {
        if self.st.patches.contains_key(&name) {
            return true;
        }
        let Some(cache) = self.scene.sprites else {
            return false;
        };
        let patch = match cache.lump(name.raw()) {
            Some((lump, flip)) => Patch::from_lump(lump, flip),
            None => cache.get(name.raw()).map(Patch::from_frame),
        };
        let Some(patch) = patch else {
            return false;
        };
        self.st.patches.insert(name, patch);
        true
    }

    /// `R_AddSprites`: project the things of a sector, once per frame.
    pub(super) fn add_sprites(&mut self, sector: usize) {
        if self.st.sector_seen[sector] {
            return;
        }
        self.st.sector_seen[sector] = true;
        let light = i32::from(self.level().sectors[sector].light_level);
        let lightnum = (light >> LIGHTSEGSHIFT) + self.extralight;
        let mut thing = self.st.sector_things[sector];
        while thing != NO_THING {
            let t = self.scene.things[thing as usize];
            self.project_sprite(&t, lightnum);
            thing = self.st.thing_next[thing as usize];
        }
    }

    /// `R_ProjectSprite`: transform a thing into a vissprite.
    fn project_sprite(&mut self, thing: &ThingSprite, lightnum: i32) {
        // Transform the origin point.
        let tr_x = thing.x.wrapping_sub(self.viewx);
        let tr_y = thing.y.wrapping_sub(self.viewy);
        let gxt = fixed_mul(tr_x, self.viewcos);
        let gyt = fixed_mul(tr_y, self.viewsin).wrapping_neg();
        let tz = gxt.wrapping_sub(gyt);

        // Thing is behind view plane?
        if tz < MINZ {
            return;
        }
        let xscale = fixed_div(self.t.projection, tz);

        let gxt = fixed_mul(tr_x, self.viewsin).wrapping_neg();
        let gyt = fixed_mul(tr_y, self.viewcos);
        let mut tx = gyt.wrapping_add(gxt).wrapping_neg();

        // Too far off the side?
        if tx.wrapping_abs() > tz << 2 {
            return;
        }

        let Some(def) = self.sprite_frame(thing.sprite, thing.frame & FF_FRAMEMASK) else {
            return;
        };
        let lump = if def.rotate {
            // Choose a different rotation based on player view.
            let ang = self.point_to_angle(thing.x, thing.y);
            let rot = ang
                .wrapping_sub(thing.angle)
                .wrapping_add((ANG45 / 2).wrapping_mul(9))
                >> 29;
            def.lumps[rot as usize]
        } else {
            // Use single rotation for all views.
            def.lumps[0]
        };
        let Some(lump) = lump else {
            return;
        };
        if !self.load_patch(lump) {
            return;
        }
        let patch = &self.st.patches[&lump];
        let (offset, width, topoffset) = (
            patch.leftoffset << FRACBITS,
            patch.width << FRACBITS,
            patch.topoffset << FRACBITS,
        );

        // Calculate edges of the shape.
        tx = tx.wrapping_sub(offset);
        let x1 = self.t.centerxfrac.wrapping_add(fixed_mul(tx, xscale)) >> FRACBITS;
        // Off the right side?
        if x1 > self.t.viewwidth {
            return;
        }
        tx = tx.wrapping_add(width);
        let x2 = (self.t.centerxfrac.wrapping_add(fixed_mul(tx, xscale)) >> FRACBITS) - 1;
        // Off the left side.
        if x2 < 0 {
            return;
        }

        // Store information in a vissprite (vanilla drops sprites past
        // MAXVISSPRITES).
        if self.st.vissprites.len() == MAXVISSPRITES {
            return;
        }
        let iscale = fixed_div(FRACUNIT, xscale);
        let gzt = thing.z.wrapping_add(topoffset);
        let mut vis = VisSprite {
            x1: x1.max(0),
            x2: x2.min(self.t.viewwidth - 1),
            gx: thing.x,
            gy: thing.y,
            gz: thing.z,
            gzt,
            startfrac: 0,
            scale: xscale << self.t.detailshift,
            xiscale: iscale,
            texturemid: gzt.wrapping_sub(self.viewz),
            patch: lump,
            light: SpriteLight::Fixed,
            mobjflags: thing.flags,
        };
        if vis.x1 > x1 {
            vis.startfrac = vis
                .startfrac
                .wrapping_add(vis.xiscale.wrapping_mul(vis.x1 - x1));
        }

        vis.light = if thing.flags & MF_SHADOW != 0 {
            // Shadow draw.
            SpriteLight::Shadow
        } else if self.scene.viewer.fixed_colormap.is_some() {
            // Fixed map.
            SpriteLight::Fixed
        } else if thing.frame & FF_FULLBRIGHT != 0 {
            // Full bright.
            SpriteLight::Row(0)
        } else {
            // Diminished light.
            let index = ((xscale >> (LIGHTSCALESHIFT - self.t.detailshift)) as usize)
                .min(MAXLIGHTSCALE - 1);
            SpriteLight::Row(self.t.scalelight_row(lightnum)[index])
        };
        self.st.vissprites.push(vis);
    }

    /// `R_DrawVisSprite`: draw `vis` clipped to `clipbot`/`cliptop`.
    fn draw_vis_sprite(
        &mut self,
        vis: &VisSprite,
        clipbot: &[i16; MAXWIDTH],
        cliptop: &[i16; MAXWIDTH],
    ) {
        let fixed = self.scene.viewer.fixed_colormap;
        let dark = self.colormap(6);
        let colormap = match vis.light {
            SpriteLight::Row(r) => self.colormap(r),
            SpriteLight::Fixed => fixed.unwrap_or(&crate::colormap::IDENTITY_COLORMAP),
            SpriteLight::Shadow => dark,
        };
        let translation = (vis.mobjflags & MF_TRANSLATION) >> MF_TRANSSHIFT;
        let iscale = vis.xiscale.wrapping_abs() >> self.t.detailshift;
        let spryscale = vis.scale;
        let sprtopscreen = self
            .t
            .centeryfrac
            .wrapping_sub(fixed_mul(vis.texturemid, spryscale));
        let viewheight = self.t.viewheight;
        let centery = self.t.centery;

        let st = &mut *self.st;
        let Some(patch) = st.patches.get(&vis.patch) else {
            return;
        };
        let mut frac = vis.startfrac;
        for x in vis.x1..=vis.x2 {
            let texturecolumn = frac >> FRACBITS;
            frac = frac.wrapping_add(vis.xiscale);
            if texturecolumn < 0 || texturecolumn >= patch.width {
                continue;
            }
            let (first, count) = patch.columns[texturecolumn as usize];
            let posts = &patch.posts[first as usize..(first + count) as usize];
            let ink = match vis.light {
                SpriteLight::Shadow => Ink::Fuzz {
                    dark,
                    pos: &mut st.fuzzpos,
                    viewheight,
                },
                _ if translation != 0 => {
                    Ink::Translated(&TRANSLATIONS[translation as usize - 1], colormap)
                }
                _ => Ink::Colormap(colormap),
            };
            draw_masked_column(
                self.fb,
                x as usize,
                posts,
                &patch.data,
                sprtopscreen,
                spryscale,
                iscale,
                vis.texturemid,
                centery,
                i32::from(clipbot[x as usize]),
                i32::from(cliptop[x as usize]),
                ink,
            );
        }
    }

    /// `R_DrawSprite`: clip a vissprite against the drawsegs in front of it
    /// (drawing the masked middle textures it is behind first), then draw.
    fn draw_sprite(&mut self, spr: &VisSprite) {
        let mut clipbot = [UNCLIPPED; MAXWIDTH];
        let mut cliptop = [UNCLIPPED; MAXWIDTH];

        // Scan drawsegs from end to start for obscuring segs. The first
        // drawseg that has a greater scale is the clip seg.
        for ds_idx in (0..self.st.drawsegs.len()).rev() {
            let ds = self.st.drawsegs[ds_idx];
            // Determine if the drawseg obscures the sprite.
            if ds.x1 > spr.x2
                || ds.x2 < spr.x1
                || (ds.silhouette == 0 && ds.maskedtexturecol.is_none())
            {
                // Does not cover sprite.
                continue;
            }
            let r1 = ds.x1.max(spr.x1);
            let r2 = ds.x2.min(spr.x2);
            let (lowscale, scale) = if ds.scale1 > ds.scale2 {
                (ds.scale2, ds.scale1)
            } else {
                (ds.scale1, ds.scale2)
            };

            if scale < spr.scale
                || (lowscale < spr.scale && !self.point_on_seg_side(spr.gx, spr.gy, ds.seg))
            {
                // Masked mid texture?
                if ds.maskedtexturecol.is_some() {
                    self.render_masked_seg_range(ds_idx, r1, r2);
                }
                // Seg is behind sprite.
                continue;
            }

            // Clip this piece of the sprite.
            let mut silhouette = ds.silhouette;
            if spr.gz >= ds.bsilheight {
                silhouette &= !SIL_BOTTOM;
            }
            if spr.gzt <= ds.tsilheight {
                silhouette &= !SIL_TOP;
            }
            for x in r1..=r2 {
                let xi = x as usize;
                if silhouette & SIL_BOTTOM != 0 && clipbot[xi] == UNCLIPPED {
                    clipbot[xi] = self.clip_value(ds.sprbottomclip, x) as i16;
                }
                if silhouette & SIL_TOP != 0 && cliptop[xi] == UNCLIPPED {
                    cliptop[xi] = self.clip_value(ds.sprtopclip, x) as i16;
                }
            }
        }

        // All clipping has been performed, so draw the sprite. Check for
        // unclipped columns.
        for x in spr.x1..=spr.x2 {
            let xi = x as usize;
            if clipbot[xi] == UNCLIPPED {
                clipbot[xi] = self.t.viewheight as i16;
            }
            if cliptop[xi] == UNCLIPPED {
                cliptop[xi] = -1;
            }
        }
        self.draw_vis_sprite(spr, &clipbot, &cliptop);
    }

    /// `R_PointOnSegSide` for drawseg `seg`.
    fn point_on_seg_side(&self, x: i32, y: i32, seg: usize) -> bool {
        let Some(s) = self.seg_info(seg) else {
            return false;
        };
        point_on_side(
            x,
            y,
            s.v1x,
            s.v1y,
            s.v2x.wrapping_sub(s.v1x),
            s.v2y.wrapping_sub(s.v1y),
        )
    }

    /// `R_DrawPSprite`: one weapon sprite, lit by the player's sector.
    fn draw_psprite(&mut self, psp: &PlayerSprite, lightnum: i32) {
        let Some(def) = self.sprite_frame(psp.sprite, psp.frame & FF_FRAMEMASK) else {
            return;
        };
        let Some(lump) = def.lumps[0] else {
            return;
        };
        if !self.load_patch(lump) {
            return;
        }
        let patch = &self.st.patches[&lump];
        let (offset, width, topoffset) = (
            patch.leftoffset << FRACBITS,
            patch.width << FRACBITS,
            patch.topoffset << FRACBITS,
        );

        // Calculate edges of the shape.
        let mut tx = psp.sx.wrapping_sub(160 * FRACUNIT);
        tx = tx.wrapping_sub(offset);
        let x1 = self
            .t
            .centerxfrac
            .wrapping_add(fixed_mul(tx, self.t.pspritescale))
            >> FRACBITS;
        // Off the right side.
        if x1 > self.t.viewwidth {
            return;
        }
        tx = tx.wrapping_add(width);
        let x2 = (self
            .t
            .centerxfrac
            .wrapping_add(fixed_mul(tx, self.t.pspritescale))
            >> FRACBITS)
            - 1;
        // Off the left side.
        if x2 < 0 {
            return;
        }

        let mut vis = VisSprite {
            x1: x1.max(0),
            x2: x2.min(self.t.viewwidth - 1),
            gx: 0,
            gy: 0,
            gz: 0,
            gzt: 0,
            startfrac: 0,
            scale: self.t.pspritescale << self.t.detailshift,
            xiscale: self.t.pspriteiscale,
            texturemid: (BASEYCENTER << FRACBITS) + FRACUNIT / 2 - psp.sy.wrapping_sub(topoffset),
            patch: lump,
            light: SpriteLight::Fixed,
            mobjflags: 0,
        };
        if vis.x1 > x1 {
            vis.startfrac = vis
                .startfrac
                .wrapping_add(vis.xiscale.wrapping_mul(vis.x1 - x1));
        }
        vis.light = if self.scene.viewer.shadow_weapon {
            // Shadow draw.
            SpriteLight::Shadow
        } else if self.scene.viewer.fixed_colormap.is_some() {
            // Fixed color.
            SpriteLight::Fixed
        } else if psp.frame & FF_FULLBRIGHT != 0 {
            // Full bright.
            SpriteLight::Row(0)
        } else {
            // Local light.
            SpriteLight::Row(self.t.scalelight_row(lightnum)[MAXLIGHTSCALE - 1])
        };

        let clipbot = [self.t.viewheight as i16; MAXWIDTH];
        let cliptop = [-1i16; MAXWIDTH];
        self.draw_vis_sprite(&vis, &clipbot, &cliptop);
    }

    /// `R_DrawPlayerSprites`.
    fn draw_player_sprites(&mut self) {
        let level = self.level();
        let viewer = &self.scene.viewer;
        let light =
            super::subsector_sector(level, super::point_in_subsector(level, viewer.x, viewer.y))
                .map_or(0, |s| i32::from(level.sectors[s].light_level));
        // Get light level.
        let lightnum = (light >> LIGHTSEGSHIFT) + self.extralight;
        // Add all active psprites.
        for psp in self.scene.psprites {
            self.draw_psprite(psp, lightnum);
        }
    }

    /// `R_DrawMasked`: sprites back to front, then the masked middle
    /// textures not yet drawn, then the weapon.
    pub(super) fn draw_masked(&mut self) {
        // R_SortVisSprites: ascending scale, ties in projection order (its
        // selection sort takes the first of equal scales).
        let mut order = core::mem::take(&mut self.st.vissprite_order);
        order.clear();
        order.extend(0..self.st.vissprites.len());
        order.sort_unstable_by_key(|&i| (self.st.vissprites[i].scale, i));
        for &i in &order {
            let spr = self.st.vissprites[i];
            self.draw_sprite(&spr);
        }
        self.st.vissprite_order = order;

        // Render any remaining masked mid textures.
        for ds_idx in (0..self.st.drawsegs.len()).rev() {
            let ds = self.st.drawsegs[ds_idx];
            if ds.maskedtexturecol.is_some() {
                self.render_masked_seg_range(ds_idx, ds.x1, ds.x2);
            }
        }

        // Draw the psprites on top of everything but does not draw on side
        // views.
        self.draw_player_sprites();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translation_tables_only_touch_the_green_ramp() {
        for (n, base) in [(0, 0x60), (1, 0x40), (2, 0x20)] {
            let t = &TRANSLATIONS[n];
            assert_eq!(t[0x6F], 0x6F);
            assert_eq!(t[0x70], base);
            assert_eq!(t[0x7F], base + 15);
            assert_eq!(t[0x80], 0x80);
        }
    }

    #[test]
    fn lump_names_follow_the_sprite_scheme() {
        assert_eq!(lump_name("TROO", 0, 1).as_str(), "TROOA1");
        assert_eq!(lump_name("PLAY", 13, 0).as_str(), "PLAYN0");
    }
}
