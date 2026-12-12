//! Tests for the vanilla automap port.

use super::*;
use crate::finale::FinaleMission;
use crate::mobj::Mobj;
use crate::phase::MapId;
use crate::player::powers::PW_ALLMAP;
use crate::{GameState, MobjHandle};
use doom_map::lumps::{Blockmap, Linedef, Reject, Sector, Sidedef, Ssector, Thing, Vertex};
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, Fixed16_16};

const FB_LEN: usize = (AM_WIDTH * AM_HEIGHT) as usize;
const SIDE_NONE: u16 = 0xFFFF;

fn sector(floor: i32, ceil: i32) -> Sector {
    Sector {
        floor_height: Fixed16_16::from_int(floor),
        ceil_height: Fixed16_16::from_int(ceil),
        floor_flat: *b"FLAT1\0\0\0",
        ceil_flat: *b"FLAT2\0\0\0",
        light_level: 192,
        special: 0,
        tag: 0,
    }
}

const fn side(sector: u16) -> Sidedef {
    Sidedef {
        x_offset: 0,
        y_offset: 0,
        upper_texture: *b"--------",
        lower_texture: *b"--------",
        middle_texture: *b"--------",
        sector,
    }
}

const fn line(from: u16, to: u16, flags: u16, special: u16, right: u16, left: u16) -> Linedef {
    Linedef {
        from_vertex: from,
        to_vertex: to,
        flags,
        special,
        tag: 0,
        right_sidedef: right,
        left_sidedef: left,
    }
}

/// A level from vertexes and linedefs, with sectors 0 (0..128), 1 (floor
/// 24) and 2 (ceiling 96) and one sidedef per sector.
fn level(vertexes: Vec<Vertex>, linedefs: Vec<Linedef>) -> Level {
    let sectors = vec![sector(0, 128), sector(24, 128), sector(0, 96)];
    let mut bm = vec![0u8; 14];
    bm[4..6].copy_from_slice(&1u16.to_le_bytes());
    bm[6..8].copy_from_slice(&1u16.to_le_bytes());
    bm[8..10].copy_from_slice(&5u16.to_le_bytes());
    bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
    Level {
        name: "TEST".to_owned(),
        things: Vec::<Thing>::new(),
        linedefs,
        sidedefs: vec![side(0), side(1), side(2)],
        vertexes,
        segs: vec![],
        ssectors: vec![Ssector {
            seg_count: 0,
            first_seg: 0,
        }],
        nodes: vec![],
        reject: Reject::parse_lump(&[0u8; 2], 3).expect("reject"),
        blockmap: Blockmap::parse_lump(&bm).expect("blockmap"),
        sectors,
    }
}

const fn v(x: i16, y: i16) -> Vertex {
    Vertex { x, y }
}

/// One horizontal line from (-64, 32) to (64, 32) plus a frame of
/// vertexes so the map is 512 x 512 around the origin.
fn one_line_level(l: Linedef) -> Level {
    level(
        vec![v(-64, 32), v(64, 32), v(-256, -256), v(256, 256)],
        vec![l],
    )
}

fn game_with_player(x: i32, y: i32) -> GameState {
    let mut gs = GameState::new("E1M1");
    let mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::from_int(x),
        Fixed16_16::from_int(y),
        Bam(0),
    );
    gs.player.handle = gs.mobjslab.alloc(mo);
    gs
}

fn opened(level: &Level) -> AutomapState {
    let mut am = AutomapState::new();
    am.start("E1M1", level, (0, 0));
    am.ticker((0, 0));
    am
}

fn render(am: &AutomapState, level: &Level, gs: &GameState) -> Vec<u8> {
    let mut fb = vec![0xEE; 320 * 200];
    am.draw(&mut fb, level, gs);
    fb
}

fn count(fb: &[u8], color: u8) -> usize {
    fb[..FB_LEN].iter().filter(|&&c| c == color).count()
}

const fn fixed(units: i32) -> i32 {
    units << 16
}

// -- walls ------------------------------------------------------------------

#[test]
fn unmapped_lines_are_not_drawn() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let fb = render(&opened(&lvl), &lvl, &gs);
    assert_eq!(count(&fb, WALLCOLORS), 0);
}

#[test]
fn mapped_one_sided_line_is_red_and_horizontal() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut gs = game_with_player(0, 0);
    gs.map_lines([0], 1);
    let am = opened(&lvl);
    let fb = render(&am, &lvl, &gs);
    let red: Vec<usize> = (0..FB_LEN).filter(|&i| fb[i] == WALLCOLORS).collect();
    assert_ne!(red, [] as [usize; 0]);
    // One row, above the centre (y = 32 is north), symmetric about x = 160.
    let row = red[0] / 320;
    assert!(red.iter().all(|&i| i / 320 == row));
    assert!(row < 84);
    let xs: Vec<i32> = red.iter().map(|&i| (i % 320) as i32).collect();
    let (lo, hi) = (xs[0], *xs.last().unwrap());
    // The window snaps to whole pixels in follow mode, so allow a couple.
    assert!((160 - lo - (hi - 160)).abs() <= 3, "{lo}..{hi}");
    // 128 units across at scale_mtof pixels per unit.
    let expected = (128 * i64::from(am.scale())) >> 16;
    assert!((i64::from(hi - lo) - expected).abs() <= 1);
}

#[test]
fn rows_below_the_automap_are_left_alone() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let fb = render(&opened(&lvl), &lvl, &gs);
    assert!(fb[..FB_LEN].iter().all(|&c| c != 0xEE));
    assert!(fb[FB_LEN..].iter().all(|&c| c == 0xEE));
}

fn color_of_mapped(l: Linedef, cheating: u8) -> Vec<u8> {
    let lvl = one_line_level(l);
    let mut gs = game_with_player(0, 0);
    gs.map_lines([0], 1);
    let mut am = opened(&lvl);
    am.cheating = cheating;
    let fb = render(&am, &lvl, &gs);
    // Everything but the background, the player arrow and the crosshair
    // dot (which shares TSWALLCOLORS).
    let dot = (320 * 169) / 2;
    let mut colors: Vec<u8> = fb[..FB_LEN]
        .iter()
        .enumerate()
        .filter(|&(i, &c)| i != dot && c != BACKGROUND && c != WHITE)
        .map(|(_, &c)| c)
        .collect();
    colors.dedup();
    colors
}

#[test]
fn two_sided_line_colors_follow_am_draw_walls() {
    // Same heights: hidden unless cheating, then gray.
    assert_eq!(color_of_mapped(line(0, 1, 4, 0, 0, 0), 0), [] as [u8; 0]);
    assert_eq!(color_of_mapped(line(0, 1, 4, 0, 0, 0), 1), [TSWALLCOLORS]);
    // Floor change: brown. Ceiling change: yellow.
    assert_eq!(color_of_mapped(line(0, 1, 4, 0, 0, 1), 0), [FDWALLCOLORS]);
    assert_eq!(color_of_mapped(line(0, 1, 4, 0, 0, 2), 0), [CDWALLCOLORS]);
    // Teleporter: mid red, before every other rule.
    assert_eq!(color_of_mapped(line(0, 1, 4, 39, 0, 1), 0), [REDS + 8]);
    // Secret door: a wall, even with iddt.
    assert_eq!(color_of_mapped(line(0, 1, 0x24, 0, 0, 1), 0), [WALLCOLORS]);
    assert_eq!(color_of_mapped(line(0, 1, 0x24, 0, 0, 1), 1), [WALLCOLORS]);
}

#[test]
fn back_sector_comes_from_the_second_sidedef_not_the_flag() {
    // No ML_TWOSIDED, but a left sidedef: vanilla treats it as two-sided.
    assert_eq!(color_of_mapped(line(0, 1, 0, 0, 0, 1), 0), [FDWALLCOLORS]);
}

#[test]
fn dont_draw_lines_show_only_with_iddt() {
    assert_eq!(
        color_of_mapped(line(0, 1, 0x80, 0, 0, SIDE_NONE), 0),
        [] as [u8; 0]
    );
    assert_eq!(
        color_of_mapped(line(0, 1, 0x80, 0, 0, SIDE_NONE), 1),
        [WALLCOLORS]
    );
}

#[test]
fn iddt_shows_unmapped_lines() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let mut am = opened(&lvl);
    am.cheating = 1;
    assert!(count(&render(&am, &lvl, &gs), WALLCOLORS) > 0);
}

#[test]
fn computer_map_shows_unmapped_lines_in_gray() {
    let lvl = level(
        vec![
            v(-64, 8),
            v(64, 8),
            v(-64, -8),
            v(64, -8),
            v(-256, -256),
            v(256, 256),
        ],
        vec![
            line(0, 1, 0, 0, 0, SIDE_NONE),
            line(2, 3, 0x80, 0, 0, SIDE_NONE),
        ],
    );
    let mut gs = game_with_player(0, 0);
    gs.player.powers[PW_ALLMAP] = 1;
    let fb = render(&opened(&lvl), &lvl, &gs);
    let gray = count(&fb, GRAYS + 3);
    assert!(gray > 0);
    // Only the first line: ML_DONTDRAW stays hidden on the computer map.
    let rows: alloc::collections::BTreeSet<usize> = (0..FB_LEN)
        .filter(|&i| fb[i] == GRAYS + 3)
        .map(|i| i / 320)
        .collect();
    assert_eq!(rows.len(), 1);
    // A mapped line keeps its own colour.
    gs.map_lines([0], 2);
    let fb = render(&opened(&lvl), &lvl, &gs);
    assert_eq!(count(&fb, GRAYS + 3), 0);
    assert!(count(&fb, WALLCOLORS) > 0);
}

// -- player, things, crosshair ---------------------------------------------

#[test]
fn player_arrow_is_white_and_iddt_draws_the_cheat_arrow() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let mut am = opened(&lvl);
    let plain = count(&render(&am, &lvl, &gs), WHITE);
    assert!(plain > 0);
    am.cheating = 1;
    let cheat = count(&render(&am, &lvl, &gs), WHITE);
    assert!(cheat > plain, "{cheat} <= {plain}");
}

#[test]
fn iddt_level_two_draws_every_thing() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut gs = game_with_player(0, 0);
    let imp = Mobj::new(
        MobjKind::Imp,
        Fixed16_16::from_int(48),
        Fixed16_16::from_int(-48),
        Bam(0),
    );
    gs.mobjslab.alloc(imp);
    let mut hidden = Mobj::new(
        MobjKind::Imp,
        Fixed16_16::from_int(-48),
        Fixed16_16::from_int(-48),
        Bam(0),
    );
    hidden.flags |= crate::mobj::flags::MF_NOSECTOR;
    gs.mobjslab.alloc(hidden);

    let mut am = opened(&lvl);
    am.cheating = 1;
    assert_eq!(count(&render(&am, &lvl, &gs), THINGCOLORS), 0);
    am.cheating = 2;
    let fb = render(&am, &lvl, &gs);
    assert!(count(&fb, THINGCOLORS) > 0);
    // Nothing green on the left half below the centre: the MF_NOSECTOR
    // thing is not drawn.
    let left_low = (90..AM_HEIGHT as usize)
        .flat_map(|y| (0..150).map(move |x| y * 320 + x))
        .filter(|&i| fb[i] == THINGCOLORS)
        .count();
    assert_eq!(left_low, 0);
}

#[test]
fn crosshair_is_one_gray_dot_at_the_centre() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut gs = game_with_player(0, 0);
    // Move the player away so the arrow does not cover the dot.
    if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
        mo.x = Fixed16_16::from_int(200);
    }
    let am = opened(&lvl);
    let fb = render(&am, &lvl, &gs);
    assert_eq!(fb[(320 * 169) / 2], XHAIRCOLORS);
}

#[test]
fn missing_player_mobj_draws_no_arrow() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut gs = GameState::new("E1M1");
    gs.player.handle = MobjHandle::default();
    let fb = render(&opened(&lvl), &lvl, &gs);
    assert_eq!(count(&fb, WHITE), 0);
}

#[test]
fn inactive_automap_draws_nothing() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let mut am = opened(&lvl);
    am.stop();
    let fb = render(&am, &lvl, &gs);
    assert!(fb.iter().all(|&c| c == 0xEE));
}

#[test]
fn grid_toggles_with_messages() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let gs = game_with_player(0, 0);
    let mut am = opened(&lvl);
    assert_eq!(count(&render(&am, &lvl, &gs), GRIDCOLORS), 0);
    let r = am.responder(AmKey::Grid, (0, 0));
    assert!(r.eaten);
    assert_eq!(r.message.as_deref(), Some("Grid ON"));
    let fb = render(&am, &lvl, &gs);
    assert!(count(&fb, GRIDCOLORS) > 0);
    let r = am.responder(AmKey::Grid, (0, 0));
    assert_eq!(r.message.as_deref(), Some("Grid OFF"));
    assert!(!am.grid);
}

#[test]
fn lines_off_the_window_are_clipped_not_dropped() {
    // A line far longer than the window still draws, clipped to the frame.
    let lvl = level(
        vec![v(-4000, 0), v(4000, 0), v(-4000, 4000), v(4000, -4000)],
        vec![line(0, 1, 0, 0, 0, SIDE_NONE)],
    );
    // The arrow is drawn away from the line (the window follows (0, 0)).
    let mut gs = game_with_player(0, 1000);
    gs.map_lines([0], 1);
    let mut am = opened(&lvl);
    for _ in 0..200 {
        am.responder(AmKey::ZoomIn, (0, 0));
        am.ticker((0, 0));
    }
    let fb = render(&am, &lvl, &gs);
    let full_rows = (0..AM_HEIGHT as usize)
        .filter(|&y| (0..320).all(|x| fb[y * 320 + x] == WALLCOLORS))
        .count();
    assert_eq!(full_rows, 1, "clipped line spans the whole width");
    // A line wholly outside the window draws nothing.
    let lvl = level(
        vec![v(3000, 3000), v(3100, 3000), v(-4000, -4000), v(4000, 4000)],
        vec![line(0, 1, 0, 0, 0, SIDE_NONE)],
    );
    let fb = render(&am, &lvl, &gs);
    assert_eq!(count(&fb, WALLCOLORS), 0);
}

#[test]
fn clip_handles_every_edge() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let am = opened(&lvl);
    let (cx, cy) = am.center();
    let far = fixed(10_000);
    for (dx, dy) in [(far, 0), (-far, 0), (0, far), (0, -far), (far, far / 3)] {
        let (a, b) = am
            .clip_mline(((cx, cy), (cx + dx, cy + dy)))
            .expect("crosses the frame");
        let on_frame =
            |(x, y): (i32, i32)| (0..AM_WIDTH).contains(&x) && (0..AM_HEIGHT).contains(&y);
        assert!(on_frame(a) && on_frame(b), "{a:?} {b:?}");
    }
    // Both ends past the same edge: rejected.
    assert!(
        am.clip_mline(((cx + far, cy), (cx + far, cy + 1)))
            .is_none()
    );
    assert!(
        am.clip_mline(((cx, cy + far), (cx + 1, cy + far)))
            .is_none()
    );
}

// -- window: start, follow, zoom, pan ---------------------------------------

#[test]
fn level_init_picks_the_vanilla_entry_scale() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let am = opened(&lvl);
    // 512 x 512 map: min scale fits 168 rows over 512 units.
    let min = fixed_div(168 << 16, fixed(512));
    assert_eq!(am.min_scale_mtof, min);
    assert_eq!(am.scale(), fixed_div(min, INIT_SCALE_DIV));
    assert_eq!(am.max_scale_mtof, fixed_div(168 << 16, 2 * PLAYERRADIUS));
}

#[test]
fn entry_scale_falls_back_when_it_would_pass_the_maximum() {
    // A tiny map: fit-to-map over 0.7 is past the 32-unit maximum.
    let lvl = level(vec![v(0, 0), v(8, 8)], vec![line(0, 1, 0, 0, 0, SIDE_NONE)]);
    let am = opened(&lvl);
    assert_eq!(am.scale(), am.min_scale_mtof);
}

#[test]
fn follow_mode_centres_on_the_player() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    am.ticker((fixed(100), fixed(-50)));
    // Centred to the nearest pixel (`FTOM(MTOF(x))`).
    let (cx, cy) = am.center();
    let pixel = am.ftom(1);
    assert!((cx - fixed(100)).abs() <= pixel);
    assert!((cy - fixed(-50)).abs() <= pixel);
}

#[test]
fn panning_needs_follow_off() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    let before = am.center();
    assert!(!am.responder(AmKey::PanEast, (0, 0)).eaten);
    am.ticker((0, 0));
    assert_eq!(am.center(), before);

    let r = am.responder(AmKey::Follow, (0, 0));
    assert_eq!(r.message.as_deref(), Some("Follow Mode OFF"));
    let step = am.ftom(F_PANINC);
    for (key, (dx, dy)) in [
        (AmKey::PanEast, (step, 0)),
        (AmKey::PanNorth, (0, step)),
        (AmKey::PanWest, (-step, 0)),
        (AmKey::PanSouth, (0, -step)),
    ] {
        let (x0, y0) = am.center();
        assert!(am.responder(key, (0, 0)).eaten);
        am.ticker((0, 0));
        assert_eq!(am.center(), (x0 + dx, y0 + dy), "{key:?}");
    }
    // One press is one tic of panning.
    let still = am.center();
    am.ticker((0, 0));
    assert_eq!(am.center(), still);
    // The player moving no longer moves the window.
    am.ticker((fixed(200), fixed(200)));
    assert_eq!(am.center(), still);
    let r = am.responder(AmKey::Follow, (0, 0));
    assert_eq!(r.message.as_deref(), Some("Follow Mode ON"));
}

#[test]
fn panning_stops_at_the_map_edge() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    am.responder(AmKey::Follow, (0, 0));
    for _ in 0..1000 {
        am.responder(AmKey::PanEast, (0, 0));
        am.ticker((0, 0));
    }
    assert_eq!(am.center().0, fixed(256));
}

#[test]
fn zoom_steps_by_two_percent_and_clamps() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    let s0 = am.scale();
    am.responder(AmKey::ZoomIn, (0, 0));
    am.ticker((0, 0));
    assert_eq!(am.scale(), fixed_mul(s0, M_ZOOMIN));
    am.responder(AmKey::ZoomOut, (0, 0));
    am.ticker((0, 0));
    assert_eq!(am.scale(), fixed_mul(fixed_mul(s0, M_ZOOMIN), M_ZOOMOUT));
    for _ in 0..500 {
        am.responder(AmKey::ZoomIn, (0, 0));
        am.ticker((0, 0));
    }
    assert_eq!(am.scale(), am.max_scale_mtof);
    for _ in 0..500 {
        am.responder(AmKey::ZoomOut, (0, 0));
        am.ticker((0, 0));
    }
    assert_eq!(am.scale(), am.min_scale_mtof);
}

#[test]
fn max_zoom_key_shows_the_map_and_goes_back() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    let s0 = am.scale();
    assert!(am.responder(AmKey::MaxZoom, (0, 0)).eaten);
    assert_eq!(am.scale(), am.min_scale_mtof);
    am.responder(AmKey::MaxZoom, (0, 0));
    assert!((am.scale() - s0).abs() <= 1, "{} vs {s0}", am.scale());
    // With follow off, going back restores the old window position.
    am.responder(AmKey::Follow, (0, 0));
    am.responder(AmKey::PanWest, (0, 0));
    am.ticker((0, 0));
    let spot = am.center();
    am.responder(AmKey::MaxZoom, (0, 0));
    am.responder(AmKey::MaxZoom, (fixed(99), fixed(99)));
    assert!((am.center().0 - spot.0).abs() <= 1);
}

#[test]
fn toggle_closes_and_keys_do_nothing_while_closed() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    assert!(am.responder(AmKey::Toggle, (0, 0)).eaten);
    assert!(!am.active);
    assert_eq!(am.responder(AmKey::Grid, (0, 0)), AmResponse::default());
    assert!(!am.grid);
    let before = am.center();
    am.ticker((fixed(64), 0));
    assert_eq!(am.center(), before);
}

// -- marks ------------------------------------------------------------------

#[test]
fn marks_fill_ten_slots_and_clear() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    let r = am.responder(AmKey::Mark, (0, 0));
    assert_eq!(r.message.as_deref(), Some("Marked Spot 0"));
    assert_eq!(am.marks()[0], Some(am.center()));
    let pos = am.mark_positions();
    assert_eq!(pos.len(), 1);
    let (slot, x, y) = pos[0];
    assert_eq!(slot, 0);
    assert!((x - 160).abs() <= 1 && (y - 84).abs() <= 1, "{x},{y}");
    for i in 1..NUM_MARKS {
        let r = am.responder(AmKey::Mark, (0, 0));
        assert_eq!(
            r.message.as_deref(),
            Some(format!("Marked Spot {i}").as_str())
        );
    }
    // The eleventh mark wraps to slot 0.
    let r = am.responder(AmKey::Mark, (0, 0));
    assert_eq!(r.message.as_deref(), Some("Marked Spot 0"));
    let r = am.responder(AmKey::ClearMarks, (0, 0));
    assert_eq!(r.message.as_deref(), Some("All Marks Cleared"));
    assert!(am.marks().iter().all(Option::is_none));
    assert_eq!(am.mark_positions(), []);
}

#[test]
fn marks_off_screen_are_not_placed() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    am.responder(AmKey::Mark, (0, 0));
    for _ in 0..300 {
        am.responder(AmKey::ZoomIn, (0, 0));
        am.ticker((0, 0));
    }
    am.ticker((fixed(250), fixed(250)));
    assert_eq!(am.mark_positions(), []);
}

#[test]
fn marks_last_until_a_new_level_opens() {
    let lvl = one_line_level(line(0, 1, 0, 0, 0, SIDE_NONE));
    let mut am = opened(&lvl);
    am.responder(AmKey::Mark, (0, 0));
    am.responder(AmKey::Toggle, (0, 0));
    am.start("E1M1", &lvl, (0, 0));
    assert!(am.marks()[0].is_some());
    am.stop();
    am.start("E1M2", &lvl, (0, 0));
    assert!(am.marks()[0].is_none());
}

// -- keys, cheat, titles ------------------------------------------------------

#[test]
fn key_bindings_match_vanilla_defaults() {
    assert_eq!(AmKey::from_char(b'-'), Some(AmKey::ZoomOut));
    assert_eq!(AmKey::from_char(b'='), Some(AmKey::ZoomIn));
    assert_eq!(AmKey::from_char(b'0'), Some(AmKey::MaxZoom));
    assert_eq!(AmKey::from_char(b'F'), Some(AmKey::Follow));
    assert_eq!(AmKey::from_char(b'g'), Some(AmKey::Grid));
    assert_eq!(AmKey::from_char(b'm'), Some(AmKey::Mark));
    assert_eq!(AmKey::from_char(b'c'), Some(AmKey::ClearMarks));
    assert_eq!(AmKey::from_char(b'x'), None);
}

#[test]
fn iddt_cycles_through_three_levels() {
    let mut am = AutomapState::default();
    for expected in [1, 2, 0, 1] {
        am.cycle_cheat();
        assert_eq!(am.cheating, expected);
    }
}

#[test]
fn level_titles_by_mission() {
    assert_eq!(
        level_title(FinaleMission::Doom, MapId::new(1, 1)),
        "E1M1: Hangar"
    );
    assert_eq!(
        level_title(FinaleMission::Doom, MapId::new(4, 9)),
        "E4M9: Fear"
    );
    assert_eq!(
        level_title(FinaleMission::Doom, MapId::new(5, 1)),
        "NEWLEVEL"
    );
    assert_eq!(level_title(FinaleMission::Doom, MapId::new(6, 1)), "");
    assert_eq!(level_title(FinaleMission::Doom, MapId::new(1, 10)), "");
    assert_eq!(level_title(FinaleMission::Doom, MapId::new(0, 1)), "");
    assert_eq!(
        level_title(FinaleMission::Doom2, MapId::doom2(32)),
        "level 32: grosse"
    );
    assert_eq!(
        level_title(FinaleMission::Plutonia, MapId::doom2(1)),
        "level 1: congo"
    );
    assert_eq!(
        level_title(FinaleMission::Tnt, MapId::doom2(32)),
        "level 32: caribbean"
    );
    // A Doom 1 map under a Doom II mission still reads `mapnames[]`.
    assert_eq!(
        level_title(FinaleMission::Tnt, MapId::new(1, 2)),
        "E1M2: Nuclear Plant"
    );
    assert_eq!(level_title(FinaleMission::Doom2, MapId::doom2(33)), "");
    assert_eq!(level_title(FinaleMission::Doom2, MapId::doom2(0)), "");
}

#[test]
fn map_lines_grows_and_ignores_out_of_range() {
    let mut gs = GameState::new("E1M1");
    gs.map_lines([2, 99], 4);
    assert_eq!(gs.mapped_lines, [false, false, true, false]);
    gs.map_lines([0], 2);
    assert_eq!(gs.mapped_lines, [true, false, true, false]);
}

#[test]
fn an_empty_level_neither_panics_nor_hangs() {
    let lvl = level(vec![], vec![]);
    let gs = game_with_player(0, 0);
    let mut am = opened(&lvl);
    am.grid = true;
    for key in [
        AmKey::ZoomIn,
        AmKey::MaxZoom,
        AmKey::Follow,
        AmKey::PanEast,
        AmKey::Mark,
    ] {
        am.responder(key, (0, 0));
        am.ticker((0, 0));
        let _ = render(&am, &lvl, &gs);
        let _ = am.mark_positions();
    }
}
