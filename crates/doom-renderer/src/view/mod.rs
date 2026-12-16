//! The vanilla 3D view: a fixed-point port of `r_main.c`, `r_bsp.c`,
//! `r_segs.c`, `r_plane.c`, `r_things.c`, `r_sky.c` and the `r_draw.c`
//! column/span drawers.
//!
//! Everything is integer math on vanilla's 16.16 `fixed_t` and 32-bit
//! binary angles, using the original lookup tables, so a frame matches
//! Chocolate Doom pixel for pixel (see ADR 0014 and `tools/oracle`).
//!
//! # Frame order (`R_RenderPlayerView`)
//! ```mermaid
//! flowchart LR
//!     A[R_SetupFrame] --> B[R_RenderBSPNode]
//!     B -->|R_AddLine| C[R_StoreWallRange]
//!     C -->|R_RenderSegLoop| D[walls + visplane spans + clip arrays]
//!     B -->|R_AddSprites| E[vissprites]
//!     D --> F[R_DrawPlanes]
//!     F --> G[R_DrawMasked: sprites, masked midtextures, psprites]
//! ```
//!
//! The view is drawn view-local into the top-left `viewwidth x viewheight`
//! corner of the framebuffer; [`crate::blit_view`] copies it into the screen
//! window and doubles columns in low detail, which is what vanilla's
//! `R_DrawColumnLow` / `R_DrawSpanLow` produce.

mod bsp;
mod draw;
pub mod math;
mod planes;
mod segs;
pub mod setup;
mod things;

use crate::prelude::*;
use doom_map::Level;
use doom_types::ViewWindow;
use doom_wad::lump::LumpName;
use hashbrown::HashMap;

use crate::anim::AnimState;
use crate::colormap::ColormapCache;
use crate::colormap::IDENTITY_COLORMAP;
use crate::flat_cache::FlatCache;
use crate::framebuffer::Framebuffer;
use crate::sprite::SpriteCache;
use crate::texture::{TextureCache, WallTexture};
use crate::texture_columns::Post;
use math::{cosine, sine};
use setup::ViewTables;

pub use setup::{LIGHTLEVELS, MAXLIGHTSCALE};

/// Widest view (`SCREENWIDTH`).
const MAXWIDTH: usize = 320;
/// Tallest view (`SCREENHEIGHT`).
const MAXHEIGHT: usize = 200;
/// Vanilla `MAXDRAWSEGS`: walls past this many are dropped (the classic
/// "drawseg overflow" missing walls), as in Chocolate Doom.
const MAXDRAWSEGS: usize = 256;
/// Vanilla `MAXVISSPRITES`: sprites past this many are not drawn.
const MAXVISSPRITES: usize = 128;

/// Where the viewer is and how the frame is lit (`R_SetupFrame`).
#[derive(Clone, Copy)]
pub struct Viewer<'a> {
    /// `viewx` (16.16).
    pub x: i32,
    /// `viewy` (16.16).
    pub y: i32,
    /// `viewz`, the eye height (16.16).
    pub z: i32,
    /// `viewangle`.
    pub angle: u32,
    /// `player->extralight` (gun flashes).
    pub extralight: i32,
    /// `fixedcolormap` (light amplification, invulnerability), if any.
    pub fixed_colormap: Option<&'a [u8; 256]>,
    /// Partial invisibility draws the weapon with fuzz (`pw_invisibility`
    /// above 4 seconds or blinking).
    pub shadow_weapon: bool,
}

/// A thing to draw as a sprite (the fields `R_ProjectSprite` reads).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThingSprite {
    /// `x` (16.16).
    pub x: i32,
    /// `y` (16.16).
    pub y: i32,
    /// `z` (16.16).
    pub z: i32,
    /// Facing angle.
    pub angle: u32,
    /// `sprite` (`spritenum_t`).
    pub sprite: u16,
    /// `frame`, with [`FF_FULLBRIGHT`].
    pub frame: u8,
    /// Mobj flags (`MF_SHADOW`, `MF_TRANSLATION`).
    pub flags: u32,
}

/// A player weapon sprite (`pspdef_t` with its state's sprite and frame).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerSprite {
    /// `sprite` of the psprite's state.
    pub sprite: u16,
    /// `frame` of the psprite's state, with [`FF_FULLBRIGHT`].
    pub frame: u8,
    /// `sx` (16.16).
    pub sx: i32,
    /// `sy` (16.16).
    pub sy: i32,
}

/// `FF_FULLBRIGHT` as stored in a state's `u8` frame.
pub const FF_FULLBRIGHT: u8 = 0x80;
/// `FF_FRAMEMASK` for a `u8` frame.
const FF_FRAMEMASK: u8 = 0x7F;
/// `MF_SHADOW`.
const MF_SHADOW: u32 = 0x0004_0000;
/// `MF_TRANSLATION`.
const MF_TRANSLATION: u32 = 0x0C00_0000;
/// `MF_TRANSSHIFT`.
const MF_TRANSSHIFT: u32 = 26;

/// Everything a frame is drawn from.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    /// The level, with the game's live sector heights, lights and textures.
    pub level: &'a Level,
    /// The camera.
    pub viewer: Viewer<'a>,
    /// Wall textures (untextured walls are skipped without them).
    pub textures: Option<&'a TextureCache>,
    /// Flats (planes are skipped without them).
    pub flats: Option<&'a FlatCache>,
    /// COLORMAP (identity lighting without it).
    pub colormaps: Option<&'a ColormapCache>,
    /// Sprites (no things or weapon without them).
    pub sprites: Option<&'a SpriteCache>,
    /// Texture/flat animation (`P_UpdateSpecials`): the level holds base
    /// names, shown as the frame for [`Self::anim_time`].
    pub anim: Option<&'a AnimState>,
    /// `leveltime` when `P_UpdateSpecials` last ran (the level time before
    /// the latest tic's increment).
    pub anim_time: u32,
    /// The sky texture (`skytexture`).
    pub sky_texture: [u8; 8],
    /// Things to draw, oldest sector link first: the renderer head-inserts
    /// them into per-sector lists like `P_SetThingPosition`, and that order
    /// decides how equal-scale sprites overlap.
    pub things: &'a [ThingSprite],
    /// The weapon and its flash, in `ps_weapon`, `ps_flash` order.
    pub psprites: &'a [PlayerSprite],
}

/// What a frame reports back to the game.
#[derive(Debug, Default)]
pub struct ViewOutput {
    /// Linedefs `R_StoreWallRange` reached this frame (`ML_MAPPED`).
    pub mapped_lines: Vec<usize>,
}

/// A solid-wall range in the clip list (`cliprange_t`).
#[derive(Clone, Copy, Debug)]
struct ClipRange {
    first: i32,
    last: i32,
}

/// Where a drawseg's sprite clip array lives (`sprtopclip` pointers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipRef {
    /// `NULL`.
    None,
    /// `screenheightarray`.
    ScreenHeight,
    /// `negonearray`.
    NegOne,
    /// `openings + base`, indexed by screen column.
    Openings(isize),
}

const SIL_BOTTOM: u8 = 1;
const SIL_TOP: u8 = 2;
const SIL_BOTH: u8 = 3;
/// `MAXSHORT`: a masked column already drawn.
const MASKED_DONE: i16 = i16::MAX;

/// A drawn wall range kept for sprite clipping (`drawseg_t`).
#[derive(Clone, Copy, Debug)]
struct DrawSeg {
    seg: usize,
    x1: i32,
    x2: i32,
    scale1: i32,
    scale2: i32,
    scalestep: i32,
    silhouette: u8,
    bsilheight: i32,
    tsilheight: i32,
    sprtopclip: ClipRef,
    sprbottomclip: ClipRef,
    /// `maskedtexturecol` as a base into the openings, if the seg has a
    /// masked middle texture.
    maskedtexturecol: Option<isize>,
}

/// A floor or ceiling area to draw (`visplane_t`).
#[derive(Clone)]
struct Visplane {
    height: i32,
    pic: [u8; 8],
    lightlevel: i32,
    minx: i32,
    maxx: i32,
    /// `top[x]` at index `x + 1`; 0xff is "no column" (the pads at both ends
    /// are vanilla's `pad1`/`pad2`).
    top: [u8; MAXWIDTH + 2],
    bottom: [u8; MAXWIDTH + 2],
}

impl Visplane {
    const fn new() -> Self {
        Self {
            height: 0,
            pic: [0; 8],
            lightlevel: 0,
            minx: 0,
            maxx: -1,
            top: [0xFF; MAXWIDTH + 2],
            bottom: [0; MAXWIDTH + 2],
        }
    }
}

/// How a vissprite is lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpriteLight {
    /// `colormap == NULL`: fuzz.
    Shadow,
    /// A COLORMAP row.
    Row(u8),
    /// The fixed colormap.
    Fixed,
}

/// A projected sprite (`vissprite_t`).
#[derive(Clone, Copy, Debug)]
struct VisSprite {
    x1: i32,
    x2: i32,
    gx: i32,
    gy: i32,
    gz: i32,
    gzt: i32,
    startfrac: i32,
    scale: i32,
    xiscale: i32,
    texturemid: i32,
    patch: LumpName,
    light: SpriteLight,
    mobjflags: u32,
}

/// A sprite lump in post form, as `R_DrawVisSprite` walks it.
struct Patch {
    width: i32,
    leftoffset: i32,
    topoffset: i32,
    /// Per column: range of `posts`.
    columns: Vec<(u32, u32)>,
    posts: Vec<crate::texture_columns::Post>,
    data: Vec<u8>,
}

impl Patch {
    /// Parse a picture lump the way `R_DrawVisSprite` reads it: each post
    /// keeps the [`COLUMN_READ`](crate::texture_columns::COLUMN_READ) bytes from its first pixel on. With `flip`
    /// the columns are taken right to left, which draws exactly what
    /// vanilla's mirrored column walk draws. `None` for a malformed header.
    fn from_lump(lump: &[u8], flip: bool) -> Option<Self> {
        use crate::texture_columns::{for_each_post, readable_from};
        let field = |at: usize| Some(i16::from_le_bytes([*lump.get(at)?, *lump.get(at + 1)?]));
        let width = field(0)?;
        let width_cols = usize::try_from(width).ok()?;
        let mut columns = Vec::with_capacity(width_cols);
        let mut posts = Vec::new();
        let mut data = Vec::new();
        for i in 0..width_cols {
            let col = if flip { width_cols - 1 - i } else { i };
            let at = 8 + col * 4;
            let ofs = lump.get(at..at + 4)?;
            let ofs = u32::from_le_bytes([ofs[0], ofs[1], ofs[2], ofs[3]]) as usize;
            let first = posts.len() as u32;
            for_each_post(lump, ofs, |topdelta, pixels, from| {
                posts.push(Post {
                    topdelta,
                    length: pixels.len() as i32,
                    data: data.len() as u32,
                });
                data.extend_from_slice(&readable_from(lump, from));
            });
            columns.push((first, posts.len() as u32 - first));
        }
        Some(Self {
            width: i32::from(width),
            leftoffset: i32::from(field(4)?),
            topoffset: i32::from(field(6)?),
            columns,
            posts,
            data,
        })
    }

    /// A patch from a decoded frame, for caches built without lumps: each
    /// run of opaque pixels is a post, padded to [`COLUMN_READ`](crate::texture_columns::COLUMN_READ) bytes with
    /// the pixels that follow it in the column.
    fn from_frame(frame: &crate::sprite::SpriteFrame) -> Self {
        let h = usize::from(frame.height);
        let mut columns = Vec::with_capacity(usize::from(frame.width));
        let mut posts = Vec::new();
        let mut data = Vec::new();
        for col in frame.pixels.chunks(h.max(1)).take(usize::from(frame.width)) {
            let first = posts.len() as u32;
            let flat: Vec<u8> = col.iter().map(|p| p.unwrap_or(0)).collect();
            let mut row = 0;
            while row < col.len() {
                if col[row].is_none() {
                    row += 1;
                    continue;
                }
                let start = row;
                while row < col.len() && col[row].is_some() {
                    row += 1;
                }
                posts.push(Post {
                    topdelta: start as i32,
                    length: (row - start) as i32,
                    data: data.len() as u32,
                });
                data.extend_from_slice(&crate::texture_columns::readable_from(&flat, start));
            }
            columns.push((first, posts.len() as u32 - first));
        }
        Self {
            width: i32::from(frame.width),
            leftoffset: i32::from(frame.left_offset),
            topoffset: i32::from(frame.top_offset),
            columns,
            posts,
            data,
        }
    }
}

/// The sprite lumps of one frame (`spriteframe_t`).
#[derive(Clone, Copy)]
struct SpriteFrameDef {
    rotate: bool,
    lumps: [Option<LumpName>; 8],
}

/// Scratch memory reused across frames (the `r_*.c` arrays).
struct FrameState {
    solidsegs: Vec<ClipRange>,
    drawsegs: Vec<DrawSeg>,
    openings: Vec<i16>,
    visplanes: Vec<Visplane>,
    num_visplanes: usize,
    floorplane: Option<usize>,
    ceilingplane: Option<usize>,
    floorclip: [i16; MAXWIDTH],
    ceilingclip: [i16; MAXWIDTH],
    spanstart: [i32; MAXHEIGHT],
    cachedheight: [i32; MAXHEIGHT],
    cacheddistance: [i32; MAXHEIGHT],
    cachedxstep: [i32; MAXHEIGHT],
    cachedystep: [i32; MAXHEIGHT],
    vissprites: Vec<VisSprite>,
    /// `R_SortVisSprites` order (indices into `vissprites`), kept to reuse
    /// its allocation.
    vissprite_order: Vec<usize>,
    sector_things: Vec<u32>,
    thing_next: Vec<u32>,
    sector_seen: Vec<bool>,
    mapped_lines: Vec<usize>,
    /// `fuzzpos`, carried across frames like vanilla's global.
    fuzzpos: usize,
    sprite_defs: HashMap<(u16, u8), SpriteFrameDef>,
    patches: HashMap<LumpName, Patch>,
}

/// The vanilla 3D view renderer. Keep one alive across frames: it caches
/// the view-size tables and reuses its scratch buffers.
pub struct ViewRenderer {
    tables: Option<ViewTables>,
    state: FrameState,
}

impl Default for ViewRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// `NF_SUBSECTOR`.
const NF_SUBSECTOR: u16 = 0x8000;
/// No thing in a sector list.
const NO_THING: u32 = u32::MAX;

impl ViewRenderer {
    /// An empty renderer; tables are built on the first frame.
    #[must_use]
    pub fn new() -> Self {
        Self {
            tables: None,
            state: FrameState {
                solidsegs: Vec::with_capacity(64),
                drawsegs: Vec::with_capacity(MAXDRAWSEGS),
                openings: Vec::with_capacity(MAXWIDTH * 64),
                visplanes: Vec::new(),
                num_visplanes: 0,
                floorplane: None,
                ceilingplane: None,
                floorclip: [0; MAXWIDTH],
                ceilingclip: [0; MAXWIDTH],
                spanstart: [0; MAXHEIGHT],
                cachedheight: [0; MAXHEIGHT],
                cacheddistance: [0; MAXHEIGHT],
                cachedxstep: [0; MAXHEIGHT],
                cachedystep: [0; MAXHEIGHT],
                vissprites: Vec::with_capacity(MAXVISSPRITES),
                vissprite_order: Vec::with_capacity(MAXVISSPRITES),
                sector_things: Vec::new(),
                thing_next: Vec::new(),
                sector_seen: Vec::new(),
                mapped_lines: Vec::new(),
                fuzzpos: 0,
                sprite_defs: HashMap::new(),
                patches: HashMap::new(),
            },
        }
    }

    /// The tables for `view`, rebuilt when the window changes
    /// (`R_ExecuteSetViewSize`).
    fn tables_for(&mut self, view: &ViewWindow) -> &ViewTables {
        if self.tables.as_ref().is_none_or(|t| t.view != *view) {
            self.tables = Some(ViewTables::new(view));
        }
        self.tables.get_or_insert_with(|| ViewTables::new(view))
    }

    /// Forget cached sprite lumps (call after the sprite cache changes, e.g.
    /// a new WAD set).
    pub fn clear_sprite_cache(&mut self) {
        self.state.sprite_defs.clear();
        self.state.patches.clear();
    }

    /// Draw the player's view of `scene` into `fb` (`R_RenderPlayerView`).
    ///
    /// The frame is view-local: columns `0..view.width`, rows
    /// `0..view.height`. Copy it to the screen with [`crate::blit_view`].
    pub fn render(
        &mut self,
        fb: &mut Framebuffer,
        scene: &Scene<'_>,
        view: &ViewWindow,
    ) -> ViewOutput {
        self.tables_for(view);
        let Some(tables) = self.tables.as_ref() else {
            return ViewOutput::default();
        };
        let st = &mut self.state;
        let mut frame = Frame::setup(tables, st, scene, fb);
        frame.clear();
        frame.link_things();
        if scene.level.nodes.is_empty() {
            if !scene.level.ssectors.is_empty() {
                frame.subsector(0);
            }
        } else {
            frame.render_bsp_node(scene.level.nodes.len() as u16 - 1);
        }
        frame.draw_planes();
        frame.draw_masked();
        ViewOutput {
            mapped_lines: core::mem::take(&mut frame.st.mapped_lines),
        }
    }
}

/// One frame in flight: the view globals of `R_SetupFrame` plus the scratch.
struct Frame<'f, 's> {
    t: &'f ViewTables,
    st: &'f mut FrameState,
    scene: &'f Scene<'s>,
    fb: &'f mut Framebuffer,
    viewx: i32,
    viewy: i32,
    viewz: i32,
    viewangle: u32,
    viewsin: i32,
    viewcos: i32,
    extralight: i32,
    basexscale: i32,
    baseyscale: i32,
    sky: Option<&'s WallTexture>,
    /// `frontsector`: the sector of the subsector being drawn.
    frontsector: usize,
    /// `rw_angle1`: the angle to the seg's first vertex, from `R_AddLine`.
    rw_angle1: u32,
}

/// A seg resolved to its vertices, sides and sectors (`seg_t`).
#[derive(Clone, Copy)]
struct SegInfo {
    index: usize,
    v1x: i32,
    v1y: i32,
    v2x: i32,
    v2y: i32,
    angle: u32,
    offset: i32,
    linedef: usize,
    sidedef: usize,
    front: usize,
    back: Option<usize>,
}

impl<'f, 's> Frame<'f, 's> {
    fn setup(
        t: &'f ViewTables,
        st: &'f mut FrameState,
        scene: &'f Scene<'s>,
        fb: &'f mut Framebuffer,
    ) -> Self {
        let v = &scene.viewer;
        let sky = scene.textures.and_then(|c| c.get(&scene.sky_texture));
        Self {
            t,
            st,
            scene,
            fb,
            viewx: v.x,
            viewy: v.y,
            viewz: v.z,
            viewangle: v.angle,
            viewsin: sine(v.angle),
            viewcos: cosine(v.angle),
            extralight: v.extralight,
            basexscale: 0,
            baseyscale: 0,
            sky,
            frontsector: 0,
            rw_angle1: 0,
        }
    }

    const fn level(&self) -> &'s Level {
        self.scene.level
    }

    /// `R_ClearClipSegs`, `R_ClearDrawSegs`, `R_ClearPlanes`, `R_ClearSprites`.
    fn clear(&mut self) {
        let w = self.t.viewwidth;
        let h = self.t.viewheight as i16;
        let st = &mut *self.st;
        st.solidsegs.clear();
        st.solidsegs.push(ClipRange {
            first: -0x7FFF_FFFF,
            last: -1,
        });
        st.solidsegs.push(ClipRange {
            first: w,
            last: 0x7FFF_FFFF,
        });
        st.drawsegs.clear();
        st.openings.clear();
        st.num_visplanes = 0;
        st.floorplane = None;
        st.ceilingplane = None;
        for x in 0..w as usize {
            st.floorclip[x] = h;
            st.ceilingclip[x] = -1;
        }
        st.cachedheight = [0; MAXHEIGHT];
        st.vissprites.clear();
        st.mapped_lines.clear();
        // Left to right mapping.
        let angle = self.viewangle.wrapping_sub(math::ANG90);
        // Scale will be unit scale at SCREENWIDTH/2 distance.
        self.basexscale = math::fixed_div(cosine(angle), self.t.centerxfrac);
        self.baseyscale = -math::fixed_div(sine(angle), self.t.centerxfrac);
    }

    /// Build the per-sector thing lists (`sector->thinglist`): a thing is
    /// linked at the head, so later things come first, as after vanilla's
    /// `P_SetThingPosition`. [`Scene::things`] must therefore list things
    /// oldest link first (see `MobjSlab::sector_link_order`) for
    /// equal-scale sprites to overlap as in vanilla.
    fn link_things(&mut self) {
        let level = self.scene.level;
        let st = &mut *self.st;
        st.sector_things.clear();
        st.sector_things.resize(level.sectors.len(), NO_THING);
        st.sector_seen.clear();
        st.sector_seen.resize(level.sectors.len(), false);
        st.thing_next.clear();
        st.thing_next.resize(self.scene.things.len(), NO_THING);
        for (i, thing) in self.scene.things.iter().enumerate() {
            let Some(sector) = subsector_sector(level, point_in_subsector(level, thing.x, thing.y))
            else {
                continue;
            };
            st.thing_next[i] = st.sector_things[sector];
            st.sector_things[sector] = i as u32;
        }
    }

    /// COLORMAP row `row`.
    #[inline]
    fn colormap(&self, row: u8) -> &'s [u8; 256] {
        self.scene
            .colormaps
            .map_or(&IDENTITY_COLORMAP, |c| c.get(row))
    }

    /// A wall texture by (possibly animated) name; `None` for `-`.
    fn texture(&self, name: [u8; 8]) -> Option<&'s WallTexture> {
        if name[0] == b'-' || name[0] == 0 {
            return None;
        }
        let cache = self.scene.textures?;
        self.scene.anim.map_or_else(
            || cache.get(&name),
            |anim| cache.get(&anim.wall_at(&name, self.scene.anim_time)),
        )
    }

    /// Resolve a seg's geometry and sectors.
    fn seg_info(&self, idx: usize) -> Option<SegInfo> {
        let level = self.scene.level;
        let seg = level.segs.get(idx)?;
        let line = level.linedefs.get(usize::from(seg.linedef))?;
        let v1 = level.vertexes.get(usize::from(seg.from_vertex))?;
        let v2 = level.vertexes.get(usize::from(seg.to_vertex))?;
        let (side, other) = if seg.direction == 0 {
            (line.right_sidedef, line.left_sidedef)
        } else {
            (line.left_sidedef, line.right_sidedef)
        };
        let sidedef = level.sidedefs.get(usize::from(side))?;
        let front = usize::from(sidedef.sector);
        if front >= level.sectors.len() {
            return None;
        }
        let back = if line.is_two_sided() && other != 0xFFFF {
            level
                .sidedefs
                .get(usize::from(other))
                .map(|sd| usize::from(sd.sector))
                .filter(|&s| s < level.sectors.len())
        } else {
            None
        };
        Some(SegInfo {
            index: idx,
            v1x: i32::from(v1.x) << 16,
            v1y: i32::from(v1.y) << 16,
            v2x: i32::from(v2.x) << 16,
            v2y: i32::from(v2.y) << 16,
            angle: u32::from(seg.angle) << 16,
            offset: i32::from(seg.offset as i16) << 16,
            linedef: usize::from(seg.linedef),
            sidedef: usize::from(side),
            front,
            back,
        })
    }

    /// `R_PointToAngle`: angle from the viewer.
    #[inline]
    fn point_to_angle(&self, x: i32, y: i32) -> u32 {
        math::point_to_angle2(self.viewx, self.viewy, x, y)
    }
}

/// The sector a subsector belongs to (`sub->sector`: its first seg's side).
fn subsector_sector(level: &Level, ss: usize) -> Option<usize> {
    let sub = level.ssectors.get(ss)?;
    let seg = level.segs.get(usize::from(sub.first_seg))?;
    let line = level.linedefs.get(usize::from(seg.linedef))?;
    let side = if seg.direction == 0 {
        line.right_sidedef
    } else {
        line.left_sidedef
    };
    let sector = usize::from(level.sidedefs.get(usize::from(side))?.sector);
    (sector < level.sectors.len()).then_some(sector)
}

/// `R_PointInSubsector`: the subsector containing `(x, y)` (16.16), which
/// is where `P_SetThingPosition` links a thing.
#[must_use]
pub fn point_in_subsector(level: &Level, x: i32, y: i32) -> usize {
    // Single subsector is a special case.
    if level.nodes.is_empty() {
        return 0;
    }
    let mut nodenum = level.nodes.len() as u16 - 1;
    while nodenum & NF_SUBSECTOR == 0 {
        let Some(node) = level.nodes.get(usize::from(nodenum)) else {
            return 0;
        };
        let side = math::point_on_side(
            x,
            y,
            i32::from(node.x) << 16,
            i32::from(node.y) << 16,
            i32::from(node.dx) << 16,
            i32::from(node.dy) << 16,
        );
        nodenum = if side {
            node.left_child
        } else {
            node.right_child
        };
    }
    usize::from(nodenum & !NF_SUBSECTOR)
}

/// Whether a flat name is the sky (`skyflatnum`).
const fn is_sky(pic: [u8; 8]) -> bool {
    crate::sky::is_sky_flat(&pic)
}

#[cfg(test)]
mod tests;
