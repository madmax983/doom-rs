use super::*;
use doom_game::finale::FinaleMission;
use doom_wad::lump::LumpName;

/// A picture lump: every column one solid post of `colour`.
pub fn patch(width: u16, height: u16, colour: u8, left: i16, top: i16) -> Vec<u8> {
    let w = usize::from(width);
    let h = usize::from(height);
    let col_len = h + 5;
    let first = 8 + w * 4;
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&left.to_le_bytes());
    out.extend_from_slice(&top.to_le_bytes());
    for c in 0..w {
        let off = u32::try_from(first + c * col_len).expect("small patch");
        out.extend_from_slice(&off.to_le_bytes());
    }
    for _ in 0..w {
        out.push(0);
        out.push(u8::try_from(h).expect("short column"));
        out.push(0);
        out.extend(core::iter::repeat_n(colour, h));
        out.push(0);
        out.push(0xFF);
    }
    out
}

pub fn iwad(lumps: &[(&str, Vec<u8>)]) -> WadStack {
    let mut data = Vec::new();
    data.extend_from_slice(b"IWAD");
    data.extend_from_slice(&i32::try_from(lumps.len()).expect("few lumps").to_le_bytes());
    data.extend_from_slice(&0i32.to_le_bytes());
    let mut dir = Vec::new();
    for (name, bytes) in lumps {
        let pos = i32::try_from(data.len()).expect("small wad");
        data.extend_from_slice(bytes);
        dir.extend_from_slice(&pos.to_le_bytes());
        dir.extend_from_slice(
            &i32::try_from(bytes.len())
                .expect("small lump")
                .to_le_bytes(),
        );
        let mut n = [0u8; 8];
        for (i, b) in name.bytes().take(8).enumerate() {
            n[i] = b;
        }
        dir.extend_from_slice(&n);
    }
    let dir_off = i32::try_from(data.len()).expect("small wad");
    data[8..12].copy_from_slice(&dir_off.to_le_bytes());
    data.extend_from_slice(&dir);
    let mut stack = WadStack::new();
    stack.push_iwad(data).expect("test IWAD parses");
    stack
}

/// Glyph 'A' is 6 wide (colour 1), 'B' is 5 wide (colour 2), both 7 tall.
fn test_wad() -> WadStack {
    let mut flat = vec![0u8; 64 * 64];
    for (i, px) in flat.iter_mut().enumerate() {
        *px = u8::try_from(100 + (i % 64) % 8).expect("small");
    }
    let mut lumps = vec![
        ("STCFN065", patch(6, 7, 1, 0, 0)),
        ("STCFN066", patch(5, 7, 2, 0, 0)),
        ("SFLR6_1", flat),
        ("HELP2", patch(4, 4, 30, 0, 0)),
        ("CREDIT", patch(4, 4, 31, 0, 0)),
        ("VICTORY2", patch(4, 4, 32, 0, 0)),
        ("ENDPIC", patch(4, 4, 33, 0, 0)),
        ("PFUB2", patch(320, 2, 40, 0, 0)),
        ("PFUB1", patch(320, 2, 41, 0, 0)),
        ("BOSSBACK", patch(320, 200, 50, 0, 0)),
    ];
    for (stage, name) in ["END0", "END1", "END2", "END3", "END4", "END5", "END6"]
        .into_iter()
        .enumerate()
    {
        let colour = 60 + u8::try_from(stage).expect("seven stages");
        lumps.push((name, patch(2, 2, colour, 0, 0)));
    }
    iwad(&lumps)
}

fn font(cache: &mut PatchCache, wad: &WadStack) -> WadFont {
    WadFont::load(cache, wad)
}

fn px(fb: &Framebuffer, x: usize, y: usize) -> u8 {
    fb.get_pixel(x, y).expect("on screen")
}

fn frame(width: u16, height: u16, left: i16, top: i16, colour_by_col: bool) -> SpriteFrame {
    let mut pixels = Vec::new();
    for col in 0..width {
        for _ in 0..height {
            let c = if colour_by_col {
                u8::try_from(col).expect("narrow") + 1
            } else {
                9
            };
            pixels.push(Some(c));
        }
    }
    SpriteFrame {
        width,
        height,
        left_offset: left,
        top_offset: top,
        pixels,
    }
}

#[test]
fn tile_flat_repeats_every_64_pixels() {
    let mut flat = vec![0u8; 64 * 64];
    flat[0] = 7;
    flat[64 + 1] = 8;
    let mut fb = Framebuffer::new();
    tile_flat(&mut fb, &flat);
    assert_eq!(px(&fb, 0, 0), 7);
    assert_eq!(px(&fb, 64, 128), 7);
    assert_eq!(px(&fb, 256, 192), 7);
    assert_eq!(px(&fb, 65, 65), 8);
    fb.clear(3);
    tile_flat(&mut fb, &[1, 2, 3]);
    assert_eq!(px(&fb, 10, 10), 0, "a short flat clears the screen");
}

#[test]
fn story_text_follows_f_text_write() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    let mut fb = Framebuffer::new();
    // 'A' at x 10, a space advances 4, 'B' at x 20, newline, 'b' upper-cased.
    draw_story_text(&mut fb, &font, "A B\nb", 5);
    assert_eq!(px(&fb, 10, 10), 1);
    assert_eq!(px(&fb, 15, 16), 1);
    assert_eq!(px(&fb, 16, 10), 0, "space");
    assert_eq!(px(&fb, 20, 10), 2);
    assert_eq!(px(&fb, 10, 21), 2, "second line is 11 pixels lower");

    let mut fb = Framebuffer::new();
    draw_story_text(&mut fb, &font, "AB", 1);
    assert_eq!(px(&fb, 16, 10), 0, "only one character revealed");

    // A glyph that would cross the right edge ends the text.
    let mut fb = Framebuffer::new();
    let long = "A".repeat(60);
    draw_story_text(&mut fb, &font, &long, 60);
    assert_eq!(px(&fb, 309, 10), 1);
    assert_eq!(px(&fb, 316, 10), 0);
}

#[test]
fn cast_name_is_centred_on_row_180() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    assert_eq!(hu_text_width(&font, "AB a"), 6 + 5 + 4 + 6);
    let mut fb = Framebuffer::new();
    draw_cast_name(&mut fb, &font, "AB");
    // width 11: cx = 160 - 5 = 155.
    assert_eq!(px(&fb, 154, 180), 0);
    assert_eq!(px(&fb, 155, 180), 1);
    assert_eq!(px(&fb, 161, 186), 2);
    assert_eq!(px(&fb, 166, 180), 0);
}

#[test]
fn text_stage_draws_the_flat_and_the_revealed_text() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    let mut finale = Finale::start(FinaleMission::Doom, 2, 8);
    for _ in 0..200 {
        finale.ticker(false);
    }
    let mut fb = Framebuffer::new();
    let mut assets = FinaleAssets {
        cache: &mut cache,
        wad: &wad,
        font: &font,
        sprites: None,
        ultimate: false,
    };
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 3, 199), 103, "flat tiled underneath");
    assert_eq!(px(&fb, 300, 150), 100 + 4, "x 300 is flat column 44");

    // A missing flat clears to black.
    let mut finale = Finale::start(FinaleMission::Doom, 1, 8);
    finale.ticker(false);
    let mut fb = Framebuffer::new();
    fb.clear(5);
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 3, 199), 0);
}

fn art_finale(episode: u8, extra: u32) -> Finale {
    let mut finale = Finale::start(FinaleMission::Doom, episode, 8);
    let ticks = finale.text_duration() + 1 + extra;
    for _ in 0..ticks {
        finale.ticker(false);
    }
    assert_eq!(finale.stage(), FinaleStage::ArtScreen);
    finale
}

#[test]
fn art_screens_draw_their_patch() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    for (episode, ultimate, colour) in
        [(1, false, 30), (1, true, 31), (2, false, 32), (4, true, 33)]
    {
        let finale = art_finale(episode, 0);
        let mut fb = Framebuffer::new();
        let mut assets = FinaleAssets {
            cache: &mut cache,
            wad: &wad,
            font: &font,
            sprites: None,
            ultimate,
        };
        draw_finale(&mut fb, &mut assets, &finale);
        assert_eq!(px(&fb, 0, 0), colour, "episode {episode}");
        assert_eq!(px(&fb, 4, 4), 0);
    }
}

#[test]
fn bunny_scrolls_from_pfub1_to_pfub2_then_stamps_the_end() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    let mut assets = FinaleAssets {
        cache: &mut cache,
        wad: &wad,
        font: &font,
        sprites: None,
        ultimate: true,
    };
    // Start: scrolled 320, so every column comes from PFUB1.
    let finale = art_finale(3, 0);
    let mut fb = Framebuffer::new();
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!((px(&fb, 0, 0), px(&fb, 319, 1)), (41, 41));

    // Halfway (count 550): scrolled 160.
    let finale = art_finale(3, 550);
    assert_eq!(finale.count(), 550);
    let mut fb = Framebuffer::new();
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 159, 0), 40);
    assert_eq!(px(&fb, 160, 0), 41);

    // Count 1200: fully scrolled with END4 stamped at (108, 68).
    let finale = art_finale(3, 1200);
    let mut fb = Framebuffer::new();
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 319, 0), 40);
    assert_eq!(px(&fb, 108, 68), 64);
    assert_eq!(px(&fb, 110, 68), 0);
}

#[test]
fn cast_draws_bossback_name_and_sprite() {
    let wad = test_wad();
    let mut cache = PatchCache::new();
    let font = font(&mut cache, &wad);
    let mut sprites = SpriteCache::empty();
    sprites.insert(LumpName::from_str("POSSA1"), frame(4, 3, 2, 3, false));
    let mut finale = Finale::start(FinaleMission::Doom2, 1, 30);
    finale.start_cast();
    let mut fb = Framebuffer::new();
    let mut assets = FinaleAssets {
        cache: &mut cache,
        wad: &wad,
        font: &font,
        sprites: Some(&sprites),
        ultimate: false,
    };
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 5, 5), 50, "BOSSBACK");
    // The sprite's origin sits on (160, 170): top-left at (158, 167).
    assert_eq!(px(&fb, 158, 167), 9);
    assert_eq!(px(&fb, 161, 169), 9);
    assert_eq!(px(&fb, 162, 169), 50);
    assert_eq!(px(&fb, 158, 170), 50);

    // Without a BOSSBACK lump the screen is cleared.
    let empty = iwad(&[("DUMMY", vec![0])]);
    let mut cache = PatchCache::new();
    let mut assets = FinaleAssets {
        cache: &mut cache,
        wad: &empty,
        font: &font,
        sprites: None,
        ultimate: false,
    };
    let mut fb = Framebuffer::new();
    fb.clear(5);
    draw_finale(&mut fb, &mut assets, &finale);
    assert_eq!(px(&fb, 5, 5), 0);
}

#[test]
fn vanilla_frame_lookup_reads_both_halves_of_a_lump_name() {
    let mut sprites = SpriteCache::empty();
    sprites.insert(LumpName::from_str("SKELA1D1"), frame(1, 1, 0, 0, false));
    sprites.insert(LumpName::from_str("SKELB0"), frame(2, 1, 0, 0, false));
    sprites.insert(LumpName::from_str("SKELB1"), frame(3, 1, 0, 0, false));
    let (a, flip) = sprites.find_vanilla_frame("SKEL", 0, 1).expect("A1");
    assert_eq!((a.width, flip), (1, false));
    let (_, flip) = sprites
        .find_vanilla_frame("SKEL", 3, 1)
        .expect("D1 mirrored");
    assert!(flip);
    let (b, flip) = sprites.find_vanilla_frame("SKEL", 1, 1).expect("B0 wins");
    assert_eq!((b.width, flip), (2, false));
    assert!(sprites.find_vanilla_frame("SKEL", 2, 1).is_none());
    assert!(sprites.find_vanilla_frame("TROO", 0, 1).is_none());
}

#[test]
fn sprite_frames_draw_mirrored_and_clip() {
    let f = frame(3, 2, 0, 0, true);
    let mut fb = Framebuffer::new();
    draw_sprite_frame(&mut fb, 10, 10, &f, false);
    assert_eq!((px(&fb, 10, 10), px(&fb, 12, 11)), (1, 3));
    let mut fb = Framebuffer::new();
    draw_sprite_frame(&mut fb, 10, 10, &f, true);
    assert_eq!((px(&fb, 10, 10), px(&fb, 12, 11)), (3, 1));
    // Partly off every edge: no panic, visible part drawn.
    let mut fb = Framebuffer::new();
    draw_sprite_frame(&mut fb, -1, -1, &f, false);
    assert_eq!(px(&fb, 0, 0), 2);
    draw_sprite_frame(&mut fb, 318, 199, &f, false);
    assert_eq!(px(&fb, 319, 199), 2);
}
