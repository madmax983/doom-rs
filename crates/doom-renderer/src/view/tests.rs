//! Tests for the vanilla view, on small synthetic levels and WADs.
//!
//! The pixel-for-pixel parity checks against Chocolate Doom live outside the
//! test suite (they need the shareware IWAD and an oracle build, see
//! ADR 0014); these pin the behaviour those checks established.

use super::*;
use doom_map::lumps::{Blockmap, Linedef, Reject, Sector, Seg, Sidedef, Ssector, Vertex};
use doom_types::{Detail, Fixed16_16};
use doom_wad::WadFile;

const FRAC: i32 = 1 << 16;
/// Value the frame buffer is cleared to, so undrawn pixels stand out.
const UNDRAWN: u8 = 0xFB;
const EAST_WALL: u8 = 10;
const NORTH_WALL: u8 = 11;
const SOUTH_WALL: u8 = 12;
const WEST_WALL: u8 = 13;
const FLOOR: u8 = 20;
const CEILING: u8 = 30;
const SKY: u8 = 50;
const SPRITE: u8 = 40;
/// A second sprite colour (barrel frame B), to see which of two sprites wins.
const SPRITE_B: u8 = 41;

// ---------------------------------------------------------------------------
// WAD building
// ---------------------------------------------------------------------------

fn wad(lumps: &[(&str, Vec<u8>)]) -> WadFile {
    let mut data = b"IWAD".to_vec();
    data.extend_from_slice(&(lumps.len() as i32).to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());
    let mut at = Vec::new();
    for (_, payload) in lumps {
        at.push((data.len(), payload.len()));
        data.extend_from_slice(payload);
    }
    let dir = data.len() as i32;
    data[8..12].copy_from_slice(&dir.to_le_bytes());
    for ((name, _), (pos, len)) in lumps.iter().zip(at) {
        data.extend_from_slice(&(pos as i32).to_le_bytes());
        data.extend_from_slice(&(len as i32).to_le_bytes());
        let mut raw = [0u8; 8];
        raw[..name.len()].copy_from_slice(name.as_bytes());
        data.extend_from_slice(&raw);
    }
    WadFile::parse(data).expect("test wad parses")
}

/// A picture lump of one colour, each column a single post.
fn picture(width: u16, height: u16, left: i16, top: i16, pixel: u8) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&left.to_le_bytes());
    out.extend_from_slice(&top.to_le_bytes());
    let table = out.len();
    out.resize(table + 4 * usize::from(width), 0);
    for col in 0..usize::from(width) {
        let ofs = out.len() as u32;
        out[table + col * 4..table + col * 4 + 4].copy_from_slice(&ofs.to_le_bytes());
        out.extend_from_slice(&[0, height as u8, 0]);
        out.extend(core::iter::repeat_n(pixel, usize::from(height)));
        out.extend_from_slice(&[0, 0xFF]);
    }
    out
}

/// TEXTURE1 with one single-patch texture per `(name, patch index)`.
fn texture1(textures: &[(&str, u16, u16, i16)]) -> Vec<u8> {
    let mut out = (textures.len() as i32).to_le_bytes().to_vec();
    let table = out.len();
    out.resize(table + 4 * textures.len(), 0);
    for (i, (name, width, height, patch)) in textures.iter().enumerate() {
        let ofs = out.len() as i32;
        out[table + i * 4..table + i * 4 + 4].copy_from_slice(&ofs.to_le_bytes());
        let mut raw = [0u8; 8];
        raw[..name.len()].copy_from_slice(name.as_bytes());
        out.extend_from_slice(&raw);
        out.extend_from_slice(&0i32.to_le_bytes()); // masked
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes()); // columndirectory
        out.extend_from_slice(&1i16.to_le_bytes()); // patchcount
        for v in [0i16, 0, *patch, 1, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

fn pnames(names: &[&str]) -> Vec<u8> {
    let mut out = (names.len() as i32).to_le_bytes().to_vec();
    for name in names {
        let mut raw = [0u8; 8];
        raw[..name.len()].copy_from_slice(name.as_bytes());
        out.extend_from_slice(&raw);
    }
    out
}

/// The sprite index `doom_game` gives a sprite name.
fn sprite_index(name: &str) -> u16 {
    (0..u16::MAX)
        .find(|&i| doom_game::tables::sprite_name(i) == Some(name))
        .expect("known sprite name")
}

struct Assets {
    textures: TextureCache,
    flats: FlatCache,
    sprites: SpriteCache,
}

fn assets() -> Assets {
    let w = wad(&[
        ("PNAMES", pnames(&["WE", "WN", "WS", "WW", "WSKY"])),
        (
            "TEXTURE1",
            texture1(&[
                ("EAST", 64, 128, 0),
                ("NORTH", 64, 128, 1),
                ("SOUTH", 64, 128, 2),
                ("WEST", 64, 128, 3),
                ("SKY1", 256, 128, 4),
            ]),
        ),
        ("WE", picture(64, 128, 0, 0, EAST_WALL)),
        ("WN", picture(64, 128, 0, 0, NORTH_WALL)),
        ("WS", picture(64, 128, 0, 0, SOUTH_WALL)),
        ("WW", picture(64, 128, 0, 0, WEST_WALL)),
        ("WSKY", picture(256, 128, 0, 0, SKY)),
        ("F_START", Vec::new()),
        ("FLOOR", vec![FLOOR; 4096]),
        ("CEIL", vec![CEILING; 4096]),
        ("F_SKY1", vec![0; 4096]),
        ("F_END", Vec::new()),
        ("S_START", Vec::new()),
        ("BAR1A0", picture(16, 32, 8, 32, SPRITE)),
        ("BAR1B0", picture(16, 32, 8, 32, SPRITE_B)),
        ("PISGA0", picture(57, 62, -126, -106, SPRITE)),
        ("S_END", Vec::new()),
    ]);
    Assets {
        textures: TextureCache::load(&w),
        flats: FlatCache::load(&w),
        sprites: SpriteCache::load(&w),
    }
}

// ---------------------------------------------------------------------------
// Levels
// ---------------------------------------------------------------------------

fn name8(name: &str) -> [u8; 8] {
    let mut raw = [0u8; 8];
    raw[..name.len()].copy_from_slice(name.as_bytes());
    raw
}

/// A 256x256 room centred on the origin: floor 0, ceiling 128, one
/// subsector and no nodes. Each wall has its own texture.
fn room(ceiling_flat: &str) -> Level {
    // Clockwise, so every wall's front (right) side faces in.
    let vertexes = vec![
        Vertex { x: -128, y: 128 },
        Vertex { x: 128, y: 128 },
        Vertex { x: 128, y: -128 },
        Vertex { x: -128, y: -128 },
    ];
    let walls = [
        ("NORTH", 0u16, 1u16, 0u16),
        ("EAST", 1, 2, 0xC000),
        ("SOUTH", 2, 3, 0x8000),
        ("WEST", 3, 0, 0x4000),
    ];
    let mut linedefs = Vec::new();
    let mut sidedefs = Vec::new();
    let mut segs = Vec::new();
    for (i, (tex, v1, v2, angle)) in walls.iter().enumerate() {
        linedefs.push(Linedef {
            from_vertex: *v1,
            to_vertex: *v2,
            flags: 1,
            special: 0,
            tag: 0,
            right_sidedef: i as u16,
            left_sidedef: 0xFFFF,
        });
        sidedefs.push(Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"-\0\0\0\0\0\0\0",
            lower_texture: *b"-\0\0\0\0\0\0\0",
            middle_texture: name8(tex),
            sector: 0,
        });
        segs.push(Seg {
            from_vertex: *v1,
            to_vertex: *v2,
            angle: *angle,
            linedef: i as u16,
            direction: 0,
            offset: 0,
        });
    }
    let mut bm = vec![0u8; 14];
    bm[4..6].copy_from_slice(&1u16.to_le_bytes());
    bm[6..8].copy_from_slice(&1u16.to_le_bytes());
    bm[8..10].copy_from_slice(&5u16.to_le_bytes());
    bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
    Level {
        name: "E1M1".to_owned(),
        things: vec![],
        linedefs,
        sidedefs,
        vertexes,
        segs,
        ssectors: vec![Ssector {
            seg_count: 4,
            first_seg: 0,
        }],
        nodes: vec![],
        sectors: vec![Sector {
            floor_height: Fixed16_16::from_int(0),
            ceil_height: Fixed16_16::from_int(128),
            floor_flat: name8("FLOOR"),
            ceil_flat: name8(ceiling_flat),
            light_level: 255,
            special: 0,
            tag: 0,
        }],
        reject: Reject::parse_lump(&[0], 1).expect("reject"),
        blockmap: Blockmap::parse_lump(&bm).expect("blockmap"),
    }
}

/// A viewer at `(x, y)` on the floor with vanilla's 41-unit eye height.
fn viewer(x: i32, y: i32, angle: u32) -> Viewer<'static> {
    Viewer {
        x: x * FRAC,
        y: y * FRAC,
        z: 41 * FRAC,
        angle,
        extralight: 0,
        fixed_colormap: None,
        shadow_weapon: false,
    }
}

fn scene<'a>(level: &'a Level, a: &'a Assets, viewer: Viewer<'a>) -> Scene<'a> {
    Scene {
        level,
        viewer,
        textures: Some(&a.textures),
        flats: Some(&a.flats),
        colormaps: None,
        sprites: Some(&a.sprites),
        anim: None,
        anim_time: 0,
        sky_texture: name8("SKY1"),
        things: &[],
        psprites: &[],
    }
}

fn render(scene: &Scene<'_>, view: &ViewWindow) -> (Framebuffer, ViewOutput) {
    let mut fb = Framebuffer::new();
    fb.clear(UNDRAWN);
    let out = ViewRenderer::new().render(&mut fb, scene, view);
    (fb, out)
}

/// Columns the view draws (`viewwidth`: half the window in low detail).
fn drawn_width(view: &ViewWindow) -> usize {
    view.width as usize
}

fn px(fb: &Framebuffer, x: usize, y: usize) -> u8 {
    fb.data[y * 320 + x]
}

fn column(fb: &Framebuffer, x: usize, rows: usize) -> Vec<u8> {
    (0..rows).map(|y| px(fb, x, y)).collect()
}

/// Ceiling, then wall, then floor, top to bottom: the rows where each
/// starts.
fn tiers(col: &[u8], wall: u8) -> (usize, usize) {
    let wall_top = col.iter().position(|&p| p == wall).expect("wall in column");
    let floor_top = col
        .iter()
        .position(|&p| p == FLOOR)
        .expect("floor in column");
    assert!(
        col[..wall_top].iter().all(|&p| p == CEILING),
        "ceiling above the wall: {col:?}"
    );
    assert!(
        col[wall_top..floor_top].iter().all(|&p| p == wall),
        "wall between: {col:?}"
    );
    assert!(
        col[floor_top..].iter().all(|&p| p == FLOOR),
        "floor below: {col:?}"
    );
    (wall_top, floor_top)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn room_fills_every_view_pixel_at_every_size() {
    let a = assets();
    let level = room("CEIL");
    for view in [
        ViewWindow::FULL,
        ViewWindow::new(10, Detail::High),
        ViewWindow::new(5, Detail::High),
        ViewWindow::new(11, Detail::Low),
        ViewWindow::new(3, Detail::Low),
    ] {
        let (fb, _) = render(&scene(&level, &a, viewer(-96, 0, 0)), &view);
        for y in 0..view.height as usize {
            for x in 0..drawn_width(&view) {
                assert_ne!(px(&fb, x, y), UNDRAWN, "({x}, {y}) undrawn in {view:?}");
            }
        }
        // Nothing outside the view-local window is touched.
        if drawn_width(&view) < 320 {
            assert_eq!(px(&fb, drawn_width(&view), 0), UNDRAWN);
        }
    }
}

/// Regression: every column once looked 45 degrees too far left, so the
/// middle of the view showed the wall to the left of the one ahead.
#[test]
fn each_column_looks_along_its_own_angle() {
    let a = assets();
    let level = room("CEIL");
    // Facing east from (-96, 0): east wall ahead, north to the left, south
    // to the right (the edge rays hit those walls at x = 32).
    let (fb, _) = render(&scene(&level, &a, viewer(-96, 0, 0)), &ViewWindow::FULL);
    let mid = 100;
    assert_eq!(px(&fb, 160, mid), EAST_WALL);
    assert_eq!(px(&fb, 0, mid), NORTH_WALL);
    assert_eq!(px(&fb, 319, mid), SOUTH_WALL);

    // Facing north the same room turns a quarter.
    let (fb, _) = render(
        &scene(&level, &a, viewer(0, -96, 0x4000_0000)),
        &ViewWindow::FULL,
    );
    assert_eq!(px(&fb, 160, mid), NORTH_WALL);
    assert_eq!(px(&fb, 0, mid), WEST_WALL);
    assert_eq!(px(&fb, 319, mid), EAST_WALL);
}

#[test]
fn walls_split_ceiling_and_floor_at_the_projected_heights() {
    let a = assets();
    let level = room("CEIL");
    let (fb, _) = render(&scene(&level, &a, viewer(-96, 0, 0)), &ViewWindow::FULL);
    // The east wall is 224 units away: scale = projection / distance =
    // 160 / 224, so its top (87 above the eye) is ~62 rows above the
    // horizon at row 100, and its foot (41 below) ~29 rows below.
    let (wall_top, floor_top) = tiers(&column(&fb, 160, 200), EAST_WALL);
    assert_eq!((wall_top, floor_top), (38, 130));
    // A nearer viewer sees a taller wall.
    let (fb, _) = render(&scene(&level, &a, viewer(0, 0, 0)), &ViewWindow::FULL);
    let (near_top, near_floor) = tiers(&column(&fb, 160, 200), EAST_WALL);
    assert!(near_top < wall_top && near_floor > floor_top);
}

#[test]
fn low_detail_draws_half_the_columns_with_the_same_rows() {
    let a = assets();
    let level = room("CEIL");
    let high = ViewWindow::FULL;
    let low = ViewWindow::new(11, Detail::Low);
    let (hi, _) = render(&scene(&level, &a, viewer(-96, 0, 0)), &high);
    let (lo, _) = render(&scene(&level, &a, viewer(-96, 0, 0)), &low);
    assert_eq!(drawn_width(&low), 160);
    assert_eq!(
        tiers(&column(&lo, 80, 200), EAST_WALL),
        tiers(&column(&hi, 160, 200), EAST_WALL)
    );
    assert_eq!(px(&lo, 0, 100), NORTH_WALL);
    assert_eq!(px(&lo, 159, 100), SOUTH_WALL);
}

#[test]
fn reports_the_lines_it_drew_for_the_automap() {
    let a = assets();
    let level = room("CEIL");
    let (_, out) = render(&scene(&level, &a, viewer(-96, 0, 0)), &ViewWindow::FULL);
    let mut lines = out.mapped_lines;
    lines.sort_unstable();
    // North, east and south are in view; the west wall is behind.
    assert_eq!(lines, vec![0, 1, 2]);
}

#[test]
fn a_fixed_colormap_recolours_everything_but_the_sky() {
    let a = assets();
    let level = room("F_SKY1");
    let fixed = [7u8; 256];
    let mut v = viewer(-96, 0, 0);
    v.fixed_colormap = Some(&fixed);
    let (fb, _) = render(&scene(&level, &a, v), &ViewWindow::FULL);
    let col = column(&fb, 160, 200);
    // Vanilla draws the sky with colormaps[0] even under invulnerability.
    assert_eq!(col[0], SKY);
    assert_eq!(col[100], 7);
    assert_eq!(col[199], 7);
}

#[test]
fn sprites_in_front_are_drawn_and_behind_are_not() {
    let a = assets();
    let level = room("CEIL");
    let barrel = sprite_index("BAR1");
    let thing = |x: i32| ThingSprite {
        x: x * FRAC,
        y: 0,
        z: 0,
        angle: 0,
        sprite: barrel,
        frame: 0,
        flags: 0,
    };
    let ahead = [thing(0)];
    let mut s = scene(&level, &a, viewer(-96, 0, 0));
    s.things = &ahead;
    let (fb, _) = render(&s, &ViewWindow::FULL);
    // 96 units ahead, standing on the floor: centred, its foot at the
    // floor's horizon row for that distance.
    assert_eq!(px(&fb, 160, 120), SPRITE);
    assert_eq!(px(&fb, 160, 166), SPRITE);
    assert_eq!(px(&fb, 160, 172), FLOOR);
    assert_eq!(px(&fb, 100, 120), EAST_WALL);

    let behind = [thing(-120)];
    s.things = &behind;
    let (fb, _) = render(&s, &ViewWindow::FULL);
    assert!((0..200).all(|y| (0..320).all(|x| px(&fb, x, y) != SPRITE)));
}

/// Two sprites at one spot have equal scales, so `R_SortVisSprites` keeps
/// their projection order, which is the sector's `thinglist` order. Things
/// are head-inserted (`P_SetThingPosition`), so the list runs newest link
/// first and the oldest link is drawn last, on top. The scene lists things
/// oldest link first.
#[test]
fn equal_scale_sprites_overlap_in_sector_list_order() {
    let a = assets();
    let level = room("CEIL");
    let barrel = sprite_index("BAR1");
    let thing = |frame: u8| ThingSprite {
        x: 0,
        y: 0,
        z: 0,
        angle: 0,
        sprite: barrel,
        frame,
        flags: 0,
    };
    let mut s = scene(&level, &a, viewer(-96, 0, 0));
    let a_older = [thing(0), thing(1)];
    s.things = &a_older;
    let (fb, _) = render(&s, &ViewWindow::FULL);
    assert_eq!(
        px(&fb, 160, 140),
        SPRITE,
        "the older link (frame A) is on top"
    );

    let b_older = [thing(1), thing(0)];
    s.things = &b_older;
    let (fb, _) = render(&s, &ViewWindow::FULL);
    assert_eq!(
        px(&fb, 160, 140),
        SPRITE_B,
        "the older link (frame B) is on top"
    );
}

/// A 57x62 pistol with vanilla offsets at `WEAPONTOP`: bottom row on the
/// last screen row at full screen, and 16 rows below a status-bar view.
#[test]
fn weapon_sprite_matches_vanilla_placement() {
    let a = assets();
    let level = room("CEIL");
    let pistol = [PlayerSprite {
        sprite: sprite_index("PISG"),
        frame: 0,
        sx: 0,
        sy: 32 * FRAC,
    }];
    let bounds = |view: &ViewWindow| {
        let mut s = scene(&level, &a, viewer(-96, 0, 0));
        s.psprites = &pistol;
        let (fb, _) = render(&s, view);
        let mut out: Option<(usize, usize, usize, usize)> = None;
        for y in 0..view.height as usize {
            for x in 0..drawn_width(view) {
                if px(&fb, x, y) == SPRITE {
                    out = Some(out.map_or((x, y, x, y), |(a, b, c, d)| {
                        (a.min(x), b.min(y), c.max(x), d.max(y))
                    }));
                }
            }
        }
        out
    };
    assert_eq!(bounds(&ViewWindow::FULL), Some((126, 138, 126 + 56, 199)));
    assert_eq!(
        bounds(&ViewWindow::new(10, Detail::High)),
        Some((126, 122, 126 + 56, 167))
    );
    // A smaller window scales the weapon down with it.
    let (x1, y1, x2, y2) = bounds(&ViewWindow::new(5, Detail::High)).expect("drawn");
    assert!(x2 - x1 < 30 && y2 - y1 < 40, "{:?}", (x1, y1, x2, y2));
}

#[test]
fn shadow_weapon_darkens_instead_of_drawing() {
    let a = assets();
    let level = room("CEIL");
    let pistol = [PlayerSprite {
        sprite: sprite_index("PISG"),
        frame: 0,
        sx: 0,
        sy: 32 * FRAC,
    }];
    let mut s = scene(&level, &a, viewer(-96, 0, 0));
    s.psprites = &pistol;
    s.viewer.shadow_weapon = true;
    let (fb, _) = render(&s, &ViewWindow::FULL);
    assert!((0..200).all(|y| (0..320).all(|x| px(&fb, x, y) != SPRITE)));
}

#[test]
fn rendering_twice_gives_the_same_frame() {
    let a = assets();
    let level = room("CEIL");
    let s = scene(&level, &a, viewer(-50, 30, 0x2000_0000));
    let mut r = ViewRenderer::new();
    let mut one = Framebuffer::new();
    let mut two = Framebuffer::new();
    r.render(&mut one, &s, &ViewWindow::FULL);
    r.render(&mut two, &s, &ViewWindow::FULL);
    assert_eq!(one.as_slice(), two.as_slice());
}

#[test]
fn point_in_subsector_without_nodes_is_subsector_zero() {
    assert_eq!(point_in_subsector(&room("CEIL"), 5 * FRAC, -7 * FRAC), 0);
}
