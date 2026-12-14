#![allow(missing_docs)] // criterion_group! generates an undocumented fn.
//! Criterion benchmarks for the vanilla 3D view.
//!
//! Run with:
//!   cargo bench -p doom-renderer --bench `renderer_bench`
//!
//! Groups:
//! - `Framebuffer::clear` — the cost of wiping the back buffer each frame.
//! - `view room` — a full `R_RenderPlayerView` (BSP, walls, visplanes, one
//!   sprite) of a textured 256x256 room, at full and low detail.
//!
//! The real-world number is the timedemo (`doom-app --warp E1M1 --timedemo
//! DEMO1.lmp`); these catch regressions in the inner loops without an IWAD.

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use doom_map::Level;
use doom_map::lumps::{Blockmap, Linedef, Reject, Sector, Seg, Sidedef, Ssector, Vertex};
use doom_renderer::view::{Scene, ThingSprite, ViewRenderer, Viewer};
use doom_renderer::{FlatCache, Framebuffer, SpriteCache, TextureCache};
use doom_types::{Detail, Fixed16_16, ViewWindow};
use doom_wad::WadFile;

const FRAC: i32 = 1 << 16;

fn name8(name: &str) -> [u8; 8] {
    let mut raw = [0u8; 8];
    raw[..name.len()].copy_from_slice(name.as_bytes());
    raw
}

fn wad(lumps: &[(&str, Vec<u8>)]) -> WadFile {
    let mut data = b"IWAD".to_vec();
    data.extend_from_slice(
        &i32::try_from(lumps.len())
            .expect("lump count")
            .to_le_bytes(),
    );
    data.extend_from_slice(&0i32.to_le_bytes());
    let mut at = Vec::new();
    for (_, payload) in lumps {
        at.push((data.len(), payload.len()));
        data.extend_from_slice(payload);
    }
    let dir = i32::try_from(data.len()).expect("wad size");
    data[8..12].copy_from_slice(&dir.to_le_bytes());
    for ((name, _), (pos, len)) in lumps.iter().zip(at) {
        data.extend_from_slice(&i32::try_from(pos).expect("pos").to_le_bytes());
        data.extend_from_slice(&i32::try_from(len).expect("len").to_le_bytes());
        data.extend_from_slice(&name8(name));
    }
    WadFile::parse(data).expect("bench wad parses")
}

/// A picture with a different colour per row, each column one post.
fn picture(width: u16, height: u8, left: i16, top: i16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&u16::from(height).to_le_bytes());
    out.extend_from_slice(&left.to_le_bytes());
    out.extend_from_slice(&top.to_le_bytes());
    let table = out.len();
    out.resize(table + 4 * usize::from(width), 0);
    for col in 0..usize::from(width) {
        let ofs = u32::try_from(out.len()).expect("offset");
        out[table + col * 4..table + col * 4 + 4].copy_from_slice(&ofs.to_le_bytes());
        out.extend_from_slice(&[0, height, 0]);
        out.extend(0..height);
        out.extend_from_slice(&[0, 0xFF]);
    }
    out
}

fn assets() -> (TextureCache, FlatCache, SpriteCache) {
    let mut texture1 = 1i32.to_le_bytes().to_vec();
    texture1.extend_from_slice(&8i32.to_le_bytes());
    texture1.extend_from_slice(&name8("WALL"));
    texture1.extend_from_slice(&0i32.to_le_bytes());
    texture1.extend_from_slice(&64u16.to_le_bytes());
    texture1.extend_from_slice(&128u16.to_le_bytes());
    texture1.extend_from_slice(&0i32.to_le_bytes());
    texture1.extend_from_slice(&1i16.to_le_bytes());
    for v in [0i16, 0, 0, 1, 0] {
        texture1.extend_from_slice(&v.to_le_bytes());
    }
    let mut pnames = 1i32.to_le_bytes().to_vec();
    pnames.extend_from_slice(&name8("WALLP"));
    let flat: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let w = wad(&[
        ("PNAMES", pnames),
        ("TEXTURE1", texture1),
        ("WALLP", picture(64, 128, 0, 0)),
        ("F_START", Vec::new()),
        ("FLOOR", flat.clone()),
        ("CEIL", flat),
        ("F_END", Vec::new()),
        ("S_START", Vec::new()),
        ("BAR1A0", picture(23, 32, 11, 32)),
        ("S_END", Vec::new()),
    ]);
    (
        TextureCache::load(&w),
        FlatCache::load(&w),
        SpriteCache::load(&w),
    )
}

/// A 256x256 room around the origin: one sector, one subsector, no nodes.
fn room() -> Level {
    let vertexes = vec![
        Vertex { x: -128, y: 128 },
        Vertex { x: 128, y: 128 },
        Vertex { x: 128, y: -128 },
        Vertex { x: -128, y: -128 },
    ];
    let walls = [
        (0u16, 1u16, 0u16),
        (1, 2, 0xC000),
        (2, 3, 0x8000),
        (3, 0, 0x4000),
    ];
    let mut linedefs = Vec::new();
    let mut sidedefs = Vec::new();
    let mut segs = Vec::new();
    for (i, &(v1, v2, angle)) in (0u16..).zip(walls.iter()) {
        linedefs.push(Linedef {
            from_vertex: v1,
            to_vertex: v2,
            flags: 1,
            special: 0,
            tag: 0,
            right_sidedef: i,
            left_sidedef: 0xFFFF,
        });
        sidedefs.push(Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: name8("-"),
            lower_texture: name8("-"),
            middle_texture: name8("WALL"),
            sector: 0,
        });
        segs.push(Seg {
            from_vertex: v1,
            to_vertex: v2,
            angle,
            linedef: i,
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
            ceil_flat: name8("CEIL"),
            light_level: 160,
            special: 0,
            tag: 0,
        }],
        reject: Reject::parse_lump(&[0], 1).expect("reject"),
        blockmap: Blockmap::parse_lump(&bm).expect("blockmap"),
    }
}

fn bench_framebuffer_clear(c: &mut Criterion) {
    let mut fb = Framebuffer::new();
    c.bench_function("Framebuffer::clear 320x200", |b| {
        b.iter(|| fb.clear(black_box(0)));
    });
}

fn bench_view_room(c: &mut Criterion) {
    let (textures, flats, sprites) = assets();
    let level = room();
    let barrel = (0..u16::MAX)
        .find(|&i| doom_game::tables::sprite_name(i) == Some("BAR1"))
        .expect("BAR1 sprite");
    let things = [ThingSprite {
        x: 0,
        y: 0,
        z: 0,
        angle: 0,
        sprite: barrel,
        frame: 0,
        flags: 0,
    }];
    let scene = Scene {
        level: &level,
        viewer: Viewer {
            x: -100 * FRAC,
            y: -20 * FRAC,
            z: 41 * FRAC,
            // About 20 degrees left of east, so three walls are in view.
            angle: 0x0E00_0000,
            extralight: 0,
            fixed_colormap: None,
            shadow_weapon: false,
        },
        textures: Some(&textures),
        flats: Some(&flats),
        colormaps: None,
        sprites: Some(&sprites),
        anim: None,
        anim_time: 0,
        sky_texture: name8("SKY1"),
        things: &things,
        psprites: &[],
    };
    let mut renderer = ViewRenderer::new();
    let mut fb = Framebuffer::new();
    let low = ViewWindow::new(11, Detail::Low);
    for (label, view) in [("full", ViewWindow::FULL), ("low detail", low)] {
        c.bench_function(&format!("view room {label}"), |b| {
            b.iter(|| renderer.render(&mut fb, black_box(&scene), &view));
        });
    }
}

criterion_group!(benches, bench_framebuffer_clear, bench_view_room);
criterion_main!(benches);
