use super::*;
use crate::finale::tests::{iwad, patch};
use doom_game::{GameState, IntermissionStats, MapId};
use doom_types::bt::BT_USE;

const STATS: IntermissionStats = IntermissionStats {
    kills: 7,
    total_kills: 10,
    items: 1,
    total_items: 1,
    secrets: 0,
    total_secrets: 3,
    time_tics: 62 * 35,
    par_time_tics: 30 * 35,
};

/// Every patch is 4x4 in a color of its own.
fn wad() -> WadStack {
    let mut lumps = vec![
        ("WIMAP0", 1),
        ("WIF", 2),
        ("WIENTER", 3),
        ("WILV00", 4),
        ("WILV01", 5),
        ("WIOSTK", 6),
        ("WIPCNT", 7),
        ("WISPLAT", 8),
        ("WIURH0", 9),
        ("WICOLON", 10),
        ("WISUCKS", 11),
        ("WIPAR", 12),
        ("WIA00000", 13),
        ("INTERPIC", 14),
        ("CWILV01", 15),
    ];
    lumps.extend((20..).zip(DIGITS).map(|(color, name)| (name, color)));
    let lumps: Vec<_> = lumps
        .into_iter()
        .map(|(name, color)| (name, patch(4, 4, color, 0, 0)))
        .collect();
    iwad(&lumps)
}

fn draw(wi: &Intermission) -> Framebuffer {
    let mut fb = Framebuffer::new();
    draw_intermission(&mut fb, &mut PatchCache::new(), &wad(), wi);
    fb
}

fn run(left: MapId, next: MapId, stats: IntermissionStats, buttons: &[u8]) -> Intermission {
    let mut gs = GameState::new(&left.map_name());
    gs.player.attack_down = false;
    let mut wi = Intermission::new(stats, left, next, false, &mut gs);
    for &b in buttons {
        wi.ticker(b, &mut gs);
    }
    wi
}

#[test]
fn the_tally_is_laid_out_like_vanilla() {
    let wi = run(MapId::new(1, 1), MapId::new(1, 2), STATS, &[0; 11]);
    let fb = draw(&wi);
    let at = |x, y| fb.get_pixel(x, y).expect("on screen");
    assert_eq!(at(0, 0), 1, "WIMAP0");
    assert_eq!(at(158, 2), 4, "the level's name");
    assert_eq!(at(158, 7), 2, "then Finished!, 5/4 of a line below");
    assert_eq!(at(50, 50), 6);
    assert_eq!(at(270, 50), 0, "no number before the count starts");
    assert_eq!(at(224, 104), 13, "the first animation has started");

    let wi = run(MapId::new(1, 1), MapId::new(1, 2), STATS, &[BT_USE]);
    let fb = draw(&wi);
    let at = |x, y| fb.get_pixel(x, y).expect("on screen");
    // 70%, right-aligned against the percent sign.
    assert_eq!([at(262, 50), at(266, 50), at(270, 50)], [27, 20, 7]);
    // Lines are 3/2 of a digit apart; a lone 0 for no secrets.
    assert_eq!([at(266, 62), at(270, 62)], [20, 7]);
    // 1:02 and :30.
    let time: Vec<_> = (0..5).map(|i| at(124 + i * 4, 168)).collect();
    assert_eq!(time, [20, 21, 10, 20, 22]);
    assert_eq!(at(176, 168), 12);
    let par: Vec<_> = (0..3).map(|i| at(292 + i * 4, 168)).collect();
    assert_eq!(par, [10, 23, 20]);
}

#[test]
fn a_very_long_time_sucks() {
    let stats = IntermissionStats {
        time_tics: 3_600 * 35,
        ..STATS
    };
    let wi = run(MapId::new(1, 1), MapId::new(1, 2), stats, &[BT_USE]);
    assert_eq!(draw(&wi).get_pixel(140, 168), Some(11));
}

#[test]
fn the_map_marks_finished_levels_and_the_next_one() {
    let mut buttons = vec![BT_USE, 0, BT_USE];
    buttons.extend([0; 145]);
    let wi = run(MapId::new(1, 1), MapId::new(1, 2), STATS, &buttons);
    assert_eq!(wi.stage(), IntermissionStage::Leaving);
    let fb = draw(&wi);
    assert_eq!(fb.get_pixel(158, 2), Some(3), "Entering");
    assert_eq!(fb.get_pixel(158, 7), Some(5), "the next level");
    assert_eq!(fb.get_pixel(185, 164), Some(8), "E1M1 is done");
    assert_eq!(fb.get_pixel(148, 143), Some(9), "you are here");
    assert_eq!(fb.get_pixel(71, 24), Some(0), "no secret level");
}

#[test]
fn doom2_enters_without_a_map() {
    let buttons = [BT_USE, 0, BT_USE];
    let fb = draw(&run(MapId::doom2(1), MapId::doom2(2), STATS, &buttons));
    assert_eq!(fb.get_pixel(0, 0), Some(14));
    assert_eq!(fb.get_pixel(158, 7), Some(15));
    // MAP31 has no title.
    let fb = draw(&run(MapId::doom2(15), MapId::doom2(31), STATS, &buttons));
    assert_eq!(fb.get_pixel(158, 7), Some(0));
}

#[test]
fn patch_names_follow_the_lumps() {
    assert_eq!(level_name(3, 8), "WILV28");
    assert_eq!(level_name(0, 31), "CWILV31");
    assert_eq!(anim_patch(1, 9, 2), "WIA00902");
    assert_eq!(anim_patch(2, 8, 0), "WIA10400");
}
