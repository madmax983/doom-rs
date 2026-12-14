//! Tests for [`super`]: vanilla `EV_Teleport` / `P_TeleportMove`, and the
//! line crossings that fire them.

use super::*;
use crate::linedef_dispatch::{
    LinedefEffect, TriggerType, dispatch_linedef, dispatch_pending_monster_crossings,
    dispatch_player_crossings, queue_monster_crossings,
};
use crate::mobj::Mobj;
use crate::movement::LineCrossing;
use crate::player::PlayerState;
use doom_map::{Blockmap, Linedef, Node, NodeBBox, Reject, Sector, Seg, Sidedef, Ssector, Vertex};
use doom_types::{Bam, TicCmd};
use proptest::prelude::*;

/// Width of each sector column in [`column_level`].
const COLUMN: i32 = 256;
/// `NF_SUBSECTOR`: a node child that is a subsector.
const NF_SUBSECTOR: u16 = 0x8000;

fn fx(v: i32) -> Fixed16_16 {
    Fixed16_16::from_int(v)
}

/// One sector of a [`column_level`]: floor, ceiling and tag.
#[derive(Clone, Copy)]
struct Col {
    floor: i16,
    ceil: i16,
    tag: u16,
}

const fn col(floor: i16, ceil: i16, tag: u16) -> Col {
    Col { floor, ceil, tag }
}

/// A level of side-by-side sectors: sector `i` spans x `256*i .. 256*(i+1)`,
/// y `0 .. 256`, with a real BSP so `R_PointInSubsector` works. Each sector
/// has one one-sided wall line (its south edge) that only names the sector.
/// `extra` lines are appended after those and are the only lines in the
/// blockmap, so nothing else blocks movement.
fn column_level(cols: &[Col], extra: &[Linedef]) -> Level {
    let n = cols.len();
    assert!(n >= 2, "a column level needs at least two sectors");
    let mut vertexes = Vec::new();
    for i in 0..=n {
        vertexes.push(Vertex {
            x: (COLUMN * i as i32) as i16,
            y: 0,
        });
    }
    let sidedef = |sector: u16| Sidedef {
        x_offset: 0,
        y_offset: 0,
        upper_texture: *b"-\0\0\0\0\0\0\0",
        lower_texture: *b"-\0\0\0\0\0\0\0",
        middle_texture: *b"STARTAN3",
        sector,
    };
    let mut sidedefs: Vec<Sidedef> = (0..n as u16).map(sidedef).collect();
    let mut linedefs: Vec<Linedef> = (0..n as u16)
        .map(|i| Linedef {
            from_vertex: i,
            to_vertex: i + 1,
            flags: 1,
            special: 0,
            tag: 0,
            right_sidedef: i,
            left_sidedef: doom_map::SIDEDEF_NONE,
        })
        .collect();
    // Extra lines name sidedefs by sector; give each its own sidedefs.
    for ld in extra {
        let mut ld = ld.clone();
        let right = sidedefs.len() as u16;
        sidedefs.push(sidedef(ld.right_sidedef));
        ld.right_sidedef = right;
        if ld.left_sidedef != doom_map::SIDEDEF_NONE {
            let left = sidedefs.len() as u16;
            sidedefs.push(sidedef(ld.left_sidedef));
            ld.left_sidedef = left;
        }
        linedefs.push(ld);
    }
    let segs: Vec<Seg> = (0..n as u16)
        .map(|i| Seg {
            from_vertex: i,
            to_vertex: i + 1,
            angle: 0,
            linedef: i,
            direction: 0,
            offset: 0,
        })
        .collect();
    let ssectors: Vec<Ssector> = (0..n as u16)
        .map(|i| Ssector {
            seg_count: 1,
            first_seg: i,
        })
        .collect();
    // Split j (x = 256*(j+1)) sends x <= split left to subsector j and the
    // rest right to split j+1. The root, split 0, is the last node.
    let idx = |j: usize| (n - 2 - j) as u16;
    let mut nodes = vec![None; n - 1];
    for j in 0..n - 1 {
        let split = (COLUMN * (j as i32 + 1)) as i16;
        let right_child = if j < n - 2 {
            idx(j + 1)
        } else {
            NF_SUBSECTOR | (n as u16 - 1)
        };
        nodes[idx(j) as usize] = Some(Node {
            x: split,
            y: 0,
            dx: 0,
            dy: 1,
            right_bbox: NodeBBox {
                ymax: 256,
                ymin: 0,
                xmin: split,
                xmax: (COLUMN * n as i32) as i16,
            },
            left_bbox: NodeBBox {
                ymax: 256,
                ymin: 0,
                xmin: 0,
                xmax: split,
            },
            right_child,
            left_child: NF_SUBSECTOR | j as u16,
        });
    }
    let nodes: Vec<Node> = nodes.into_iter().map(|n| n.expect("node")).collect();
    let sectors = cols
        .iter()
        .map(|c| Sector {
            floor_height: fx(i32::from(c.floor)),
            ceil_height: fx(i32::from(c.ceil)),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: c.tag,
        })
        .collect();
    let blockmap = blockmap_for(&vertexes, &linedefs[n..], n, (2 * n) as u16);
    Level {
        name: "TELEPORT".to_string(),
        things: vec![],
        linedefs,
        sidedefs,
        vertexes,
        segs,
        ssectors,
        nodes,
        sectors,
        reject: Reject::parse_lump(&vec![0u8; (n * n).div_ceil(8)], n).expect("reject"),
        blockmap,
    }
}

/// A 128-unit blockmap over the columns, origin (0, 0), listing `lines`
/// (numbered from `first`) in every cell their bounding box touches.
fn blockmap_for(vertexes: &[Vertex], lines: &[Linedef], first: usize, cols: u16) -> Blockmap {
    let rows = 2u16;
    let cells = usize::from(cols) * usize::from(rows);
    let mut lists: Vec<Vec<u16>> = vec![Vec::new(); cells];
    for (k, ld) in lines.iter().enumerate() {
        let a = vertexes[ld.from_vertex as usize];
        let b = vertexes[ld.to_vertex as usize];
        let (x0, x1) = (i32::from(a.x.min(b.x)) / 128, i32::from(a.x.max(b.x)) / 128);
        let (y0, y1) = (i32::from(a.y.min(b.y)) / 128, i32::from(a.y.max(b.y)) / 128);
        for cy in y0.max(0)..=y1.min(i32::from(rows) - 1) {
            for cx in x0.max(0)..=x1.min(i32::from(cols) - 1) {
                lists[(cy * i32::from(cols) + cx) as usize].push((first + k) as u16);
            }
        }
    }
    let mut data = Vec::new();
    for v in [0i16, 0] {
        data.extend_from_slice(&v.to_le_bytes());
    }
    data.extend_from_slice(&cols.to_le_bytes());
    data.extend_from_slice(&rows.to_le_bytes());
    let mut offset = 4 + cells as u16;
    let mut body = Vec::new();
    for list in &lists {
        data.extend_from_slice(&offset.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        for l in list {
            body.extend_from_slice(&l.to_le_bytes());
        }
        body.extend_from_slice(&0xFFFFu16.to_le_bytes());
        offset += 2 + list.len() as u16;
    }
    data.extend_from_slice(&body);
    Blockmap::parse_lump(&data).expect("blockmap must parse")
}

/// A two-sided line inside sector `sector` from `(x0, y0)` to `(x1, y1)`.
/// Vertices are appended to `level` (so `level` must be built first).
fn add_line(level: &mut Level, a: (i16, i16), b: (i16, i16), special: u16, tag: u16) -> usize {
    let v = level.vertexes.len() as u16;
    level.vertexes.push(Vertex { x: a.0, y: a.1 });
    level.vertexes.push(Vertex { x: b.0, y: b.1 });
    let side = level.sidedefs.len() as u16;
    let sector = level
        .sector_index_at(i32::from(a.0), i32::from(i16::midpoint(a.1, b.1)))
        .expect("line inside a sector") as u16;
    for _ in 0..2 {
        level.sidedefs.push(Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"-\0\0\0\0\0\0\0",
            lower_texture: *b"-\0\0\0\0\0\0\0",
            middle_texture: *b"-\0\0\0\0\0\0\0",
            sector,
        });
    }
    level.linedefs.push(Linedef {
        from_vertex: v,
        to_vertex: v + 1,
        flags: doom_map::FLAG_TWO_SIDED,
        special,
        tag,
        right_sidedef: side,
        left_sidedef: side + 1,
    });
    let n = level.sectors.len();
    let lines: Vec<Linedef> = level.linedefs[n..].to_vec();
    level.blockmap = blockmap_for(&level.vertexes, &lines, n, (2 * n) as u16);
    level.linedefs.len() - 1
}

/// A fresh game whose thing blockmap matches `level`'s.
fn game(level: &Level, map: &str) -> GameState {
    Bam::init_trig_tables();
    let mut gs = GameState::new(map);
    let bm = &level.blockmap;
    gs.mobjslab
        .setup_blockmap(bm.x_origin, bm.y_origin, bm.x_count, bm.y_count);
    gs
}

/// Spawn a thing of `kind` at `(x, y)` on its floor, with its `mobjinfo`
/// defaults, linked into the blockmap.
fn thing(
    gs: &mut GameState,
    level: &Level,
    kind: MobjKind,
    x: i32,
    y: i32,
    angle: Bam,
) -> MobjHandle {
    let mut mo = Mobj::new(kind, fx(x), fx(y), angle);
    crate::spawn::apply_mobjinfo_defaults(&mut mo);
    crate::spawn::seed_floor_ceiling(level, &mut mo);
    mo.z = mo.floorz;
    if let Some(ss) = level.subsector_index_at(x, y) {
        mo.subsector = ss as u32;
    }
    // `alloc` links the thing into the blockmap (`P_SetThingPosition`).
    gs.mobjslab.alloc(mo)
}

/// The player at `(x, y)`, registered as `gs.player`.
fn player(gs: &mut GameState, level: &Level, x: i32, y: i32) -> MobjHandle {
    let h = thing(gs, level, MobjKind::Player, x, y, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(h) {
        mo.health = 100;
    }
    gs.player = PlayerState::pistol_start(h);
    h
}

fn dest(gs: &mut GameState, level: &Level, x: i32, y: i32, degrees: u32) -> MobjHandle {
    thing(
        gs,
        level,
        MobjKind::TeleportDest,
        x,
        y,
        Bam(degrees / 45 * 0x2000_0000),
    )
}

fn xy(gs: &GameState, h: MobjHandle) -> (i32, i32) {
    let mo = gs.mobjslab.get(h).expect("thing exists");
    (mo.x.to_int(), mo.y.to_int())
}

fn fogs(gs: &GameState) -> Vec<(i32, i32, i32)> {
    let mut v: Vec<_> = crate::tic::actors_by_generation(&gs.mobjslab)
        .into_iter()
        .filter_map(|h| gs.mobjslab.get(h))
        .filter(|m| m.kind == MobjKind::TeleportFog)
        .map(|m| (m.x.raw(), m.y.raw(), m.z.raw()))
        .collect();
    v.sort_unstable();
    v
}

fn teleport_sounds(gs: &GameState) -> usize {
    gs.sound
        .sound_queue
        .iter()
        .filter(|r| matches!(r, SoundRequest::Teleport(..)))
        .count()
}

/// Sector 0 start; sector 1 tag 1; sectors 2 and 3 tag 2 (sector 2 floor 32).
fn four_rooms() -> Level {
    column_level(
        &[
            col(0, 128, 0),
            col(0, 128, 1),
            col(32, 160, 2),
            col(0, 128, 2),
        ],
        &[],
    )
}

// ---------------------------------------------------------------------------
// select_teleport_dest
// ---------------------------------------------------------------------------

#[test]
fn select_prefers_the_lowest_tagged_sector_over_thinker_order() {
    // Destination 0 (first in thinker order) sits in sector 3, destination 1
    // in sector 2: both tagged 2, sector 2 wins.
    let tags = [0, 1, 2, 2];
    assert_eq!(select_teleport_dest(&tags, &[Some(3), Some(2)], 2), Some(1));
}

#[test]
fn select_takes_the_first_destination_in_the_chosen_sector() {
    let tags = [0, 2];
    assert_eq!(
        select_teleport_dest(&tags, &[Some(0), Some(1), Some(1)], 2),
        Some(1)
    );
}

#[test]
fn select_ignores_destinations_outside_tagged_sectors() {
    // Regression: the old code took the first destination in the map.
    let tags = [0, 1, 2];
    assert_eq!(
        select_teleport_dest(&tags, &[Some(1), None, Some(2)], 2),
        Some(2)
    );
    assert_eq!(select_teleport_dest(&tags, &[Some(1), None], 2), None);
    assert_eq!(select_teleport_dest(&tags, &[Some(2)], 7), None);
}

#[test]
fn select_skips_a_tagged_sector_with_no_destination() {
    let tags = [2, 0, 2];
    assert_eq!(select_teleport_dest(&tags, &[Some(2)], 2), Some(0));
}

/// The reference rule straight from `EV_Teleport`'s two nested loops.
fn reference(tags: &[u16], dests: &[Option<usize>], tag: u16) -> Option<usize> {
    for (i, &t) in tags.iter().enumerate() {
        if t != tag {
            continue;
        }
        for (j, &s) in dests.iter().enumerate() {
            if s == Some(i) {
                return Some(j);
            }
        }
    }
    None
}

proptest! {
    #[test]
    fn select_matches_the_vanilla_loops(
        tags in prop::collection::vec(0u16..4, 0..8),
        dests in prop::collection::vec(prop::option::of(0usize..10), 0..8),
        tag in 0u16..4,
    ) {
        let got = select_teleport_dest(&tags, &dests, tag);
        prop_assert_eq!(got, reference(&tags, &dests, tag));
        // Proven in Verus (`lemma_select_dest_sound`): the pick is in a
        // sector carrying the tag.
        if let Some(j) = got {
            let s = dests[j].expect("picked destination has a sector");
            prop_assert_eq!(tags[s], tag);
        }
    }
}

// ---------------------------------------------------------------------------
// ev_teleport
// ---------------------------------------------------------------------------

#[test]
fn teleport_goes_to_the_tagged_sector_not_the_first_destination_in_the_map() {
    // Regression for the doom-rs bug: the destination in sector 1 (tag 1)
    // comes first, but a tag 2 line must use sector 2's.
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 384, 128, 0);
    dest(&mut gs, &level, 896, 128, 0); // sector 3, before sector 2's
    dest(&mut gs, &level, 640, 64, 90);
    let p = player(&mut gs, &level, 64, 128);

    assert!(ev_teleport(&mut gs, &level, 2, 0, p));
    assert_eq!(xy(&gs, p), (640, 64));
}

#[test]
fn teleport_places_the_player_on_the_destination_floor() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 90);
    let p = player(&mut gs, &level, 64, 128);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.momx = fx(7);
        mo.momy = fx(-3);
        mo.momz = fx(2);
        mo.z = fx(20);
    }
    gs.player.viewheight = fx(41);

    assert!(ev_teleport(&mut gs, &level, 2, 0, p));
    let mo = gs.mobjslab.get(p).expect("player");
    assert_eq!(mo.z, fx(32), "z = destination sector floor");
    assert_eq!((mo.floorz, mo.ceilingz), (fx(32), fx(160)));
    assert_eq!((mo.momx, mo.momy, mo.momz), (fx(0), fx(0), fx(0)));
    assert_eq!(mo.angle, Bam(0x4000_0000), "faces the destination");
    assert_eq!(mo.reactiontime, TELEPORT_REACTIONTIME);
    assert_eq!(gs.player.viewz, fx(32 + 41));
    let ss = level.subsector_index_at(640, 64).expect("subsector") as u32;
    assert_eq!(mo.subsector, ss);
}

#[test]
fn teleport_spawns_two_fogs_and_draws_two_randoms() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 90);
    let p = player(&mut gs, &level, 64, 128);
    let before = gs.rng.index();

    assert!(ev_teleport(&mut gs, &level, 2, 0, p));
    // One `P_SpawnMobj` lastlook draw per fog.
    assert_eq!(gs.rng.index(), before.wrapping_add(2));
    // Source fog at the old spot (z 0); destination fog 20 units north of
    // the destination (facing 90 degrees), at the arrival z.
    let fine = (0x4000_0000u32 >> ANGLETOFINESHIFT) as usize;
    let want = vec![
        (64 << 16, 128 << 16, 0),
        (
            (640 << 16) + 20 * finecosine(fine),
            (64 << 16) + 20 * finesine(fine),
            32 << 16,
        ),
    ];
    let mut want = want;
    want.sort_unstable();
    assert_eq!(fogs(&gs), want);
    assert_eq!(teleport_sounds(&gs), 2);
}

#[test]
fn a_teleported_monster_is_not_frozen() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    player(&mut gs, &level, 900, 200);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 64, 128, Bam::ZERO);
    let rt = gs.mobjslab.get(imp).expect("imp").reactiontime;

    assert!(ev_teleport(&mut gs, &level, 2, 0, imp));
    assert_eq!(xy(&gs, imp), (640, 64));
    assert_eq!(gs.mobjslab.get(imp).expect("imp").reactiontime, rt);
}

#[test]
fn no_teleport_from_the_back_of_the_line_or_for_missiles() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    let p = player(&mut gs, &level, 64, 128);
    let before = gs.rng.index();

    assert!(!ev_teleport(&mut gs, &level, 2, 1, p), "back side");
    assert_eq!(xy(&gs, p), (64, 128));

    let ball = thing(&mut gs, &level, MobjKind::BaronBall, 100, 100, Bam::ZERO);
    assert!(!ev_teleport(&mut gs, &level, 2, 0, ball), "missile");
    assert_eq!(xy(&gs, ball), (100, 100));
    assert_eq!(gs.rng.index(), before, "no fog, no draw");
    assert_eq!(fogs(&gs), Vec::new());
}

#[test]
fn no_teleport_without_a_destination_in_a_tagged_sector() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 384, 128, 0); // sector 1, tag 1 only
    let p = player(&mut gs, &level, 64, 128);

    assert!(!ev_teleport(&mut gs, &level, 2, 0, p));
    assert!(!ev_teleport(&mut gs, &level, 9, 0, p));
    assert_eq!(xy(&gs, p), (64, 128));
    assert_eq!(fogs(&gs), Vec::new());
}

#[test]
fn a_monster_cannot_land_on_a_shootable_thing() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    player(&mut gs, &level, 900, 200);
    let blocker = thing(&mut gs, &level, MobjKind::Trooper, 650, 64, Bam::ZERO);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 64, 128, Bam::ZERO);
    let before = gs.rng.index();

    assert!(!ev_teleport(&mut gs, &level, 2, 0, imp));
    assert_eq!(xy(&gs, imp), (64, 128));
    assert!(gs.mobjslab.get(blocker).expect("zombie").health > 0);
    assert_eq!(gs.rng.index(), before);
}

#[test]
fn the_player_telefrags_whatever_stands_on_the_destination() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    let victim = thing(&mut gs, &level, MobjKind::Trooper, 650, 64, Bam::ZERO);
    let p = player(&mut gs, &level, 64, 128);

    assert!(ev_teleport(&mut gs, &level, 2, 0, p));
    assert_eq!(xy(&gs, p), (640, 64));
    assert!(gs.mobjslab.get(victim).expect("corpse").health <= 0);
}

#[test]
fn monsters_telefrag_on_map30() {
    let level = four_rooms();
    let mut gs = game(&level, "MAP30");
    dest(&mut gs, &level, 640, 64, 0);
    player(&mut gs, &level, 900, 200);
    let victim = thing(&mut gs, &level, MobjKind::Trooper, 650, 64, Bam::ZERO);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 64, 128, Bam::ZERO);

    assert!(ev_teleport(&mut gs, &level, 2, 0, imp));
    assert_eq!(xy(&gs, imp), (640, 64));
    assert!(gs.mobjslab.get(victim).expect("corpse").health <= 0);
}

#[test]
fn teleport_move_ignores_non_shootable_things_and_relinks() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    thing(&mut gs, &level, MobjKind::Clip, 640, 64, Bam::ZERO);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 64, 128, Bam::ZERO);

    assert!(p_teleport_move(&mut gs, &level, imp, fx(640), fx(64)));
    assert_eq!(xy(&gs, imp), (640, 64));
    // Linked in its new blockmap cell (640 / 128 = 5, 64 / 128 = 0).
    let mut h = gs.mobjslab.block_things_head(5, 0);
    let mut found = false;
    while h != MobjHandle::NULL {
        found |= h == imp;
        h = gs.mobjslab.get(h).expect("linked").bnext;
    }
    assert!(found);
}

#[test]
fn stomp_without_a_thing_is_refused() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    assert!(!stomp_things(&mut gs, MobjHandle::NULL, fx(0), fx(0)));
    assert!(!ev_teleport(&mut gs, &level, 2, 0, MobjHandle::NULL));
}

// ---------------------------------------------------------------------------
// Line specials
// ---------------------------------------------------------------------------

#[test]
fn teleport_specials_are_classified() {
    for s in [39, 97, 125, 126] {
        assert!(is_teleport_special(s));
    }
    assert!(!is_teleport_special(88));
    assert!(is_once_teleport_special(39));
    assert!(is_once_teleport_special(125));
    assert!(!is_once_teleport_special(97));
    assert!(!is_once_teleport_special(126));
}

#[test]
fn monster_only_teleports_ignore_the_player() {
    let level = four_rooms();
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    let p = player(&mut gs, &level, 64, 128);
    for special in [125, 126] {
        assert!(!cross_teleport_line(&mut gs, &level, special, 2, 0, p));
    }
    assert_eq!(xy(&gs, p), (64, 128));
    let imp = thing(&mut gs, &level, MobjKind::Imp, 64, 200, Bam::ZERO);
    assert!(cross_teleport_line(&mut gs, &level, 126, 2, 0, imp));
    assert_eq!(xy(&gs, imp), (640, 64));
    assert!(!cross_teleport_line(&mut gs, &level, 88, 2, 0, p));
}

#[test]
fn a_w1_teleport_stays_armed_until_it_teleports() {
    let mut level = four_rooms();
    let line = add_line(&mut level, (128, 256), (128, 0), 39, 2);
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);

    // No destination yet: nothing happens and the line stays W1 39.
    assert!(!dispatch_linedef(
        &mut gs,
        &mut level,
        line,
        39,
        TriggerType::WalkOnce,
        p,
        0
    ));
    assert_eq!(level.linedefs[line].special, 39);

    dest(&mut gs, &level, 640, 64, 0);
    assert!(dispatch_linedef(
        &mut gs,
        &mut level,
        line,
        39,
        TriggerType::WalkOnce,
        p,
        0
    ));
    assert_eq!(level.linedefs[line].special, 0);
    assert_eq!(xy(&gs, p), (640, 64));
}

#[test]
fn the_player_crossing_a_monster_w1_line_leaves_it_armed() {
    let mut level = four_rooms();
    let line = add_line(&mut level, (128, 256), (128, 0), 125, 2);
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    let p = player(&mut gs, &level, 64, 128);

    assert!(!dispatch_linedef(
        &mut gs,
        &mut level,
        line,
        125,
        TriggerType::WalkOnce,
        p,
        0
    ));
    assert_eq!(level.linedefs[line].special, 125);
    assert_eq!(
        crate::linedef_dispatch::linedef_effect(125),
        Some(LinedefEffect::TeleportMonstersOnly)
    );
}

#[test]
fn a_crossing_after_a_teleport_fires_only_if_still_crossed() {
    // One step crosses a WR 97 tag 5 line (x = 128) and a W1 39 tag 1 line
    // (x = 140), both from the front (west). The first sends the player back
    // west of both lines, to sector 0, so the second is no longer crossed
    // and must not fire (vanilla re-reads the side from `thing->x`).
    let mut level = column_level(&[col(0, 128, 5), col(0, 128, 1), col(0, 128, 2)], &[]);
    let tele = add_line(&mut level, (128, 256), (128, 0), 97, 5);
    let other = add_line(&mut level, (140, 256), (140, 0), 39, 1);
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 32, 200, 0);
    dest(&mut gs, &level, 384, 128, 0);
    let p = player(&mut gs, &level, 150, 128);
    let crossed = [tele, other].map(|line| LineCrossing { line, oldside: 0 });

    assert!(dispatch_player_crossings(&mut gs, &mut level, p, &crossed));
    assert_eq!(xy(&gs, p), (32, 200), "the second line did not fire");
    assert_eq!(level.linedefs[other].special, 39);

    // A teleport that lands across the second line still fires it.
    let mut level = four_rooms();
    let tele = add_line(&mut level, (128, 256), (128, 0), 97, 2);
    let other = add_line(&mut level, (140, 256), (140, 0), 39, 1);
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    dest(&mut gs, &level, 384, 128, 0);
    let p = player(&mut gs, &level, 150, 128);
    let crossed = [tele, other].map(|line| LineCrossing { line, oldside: 0 });

    assert!(dispatch_player_crossings(&mut gs, &mut level, p, &crossed));
    assert_eq!(xy(&gs, p), (384, 128), "both teleports fired");
    assert_eq!(level.linedefs[other].special, 0);
}

#[test]
fn a_monster_teleports_during_its_move_and_the_w1_line_clears_after() {
    let mut level = four_rooms();
    let line = add_line(&mut level, (128, 256), (128, 0), 39, 2);
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    player(&mut gs, &level, 900, 200);
    let imp = thing(&mut gs, &level, MobjKind::Imp, 120, 128, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(imp) {
        mo.x = fx(136);
    }

    queue_monster_crossings(&mut gs, &level, imp, fx(120), fx(128), fx(136), fx(128));
    assert_eq!(xy(&gs, imp), (640, 64), "teleported inside the move");
    assert_eq!(gs.pending_line_clears, vec![line]);
    assert_eq!(gs.pending_monster_crossings, Vec::new());
    assert_eq!(level.linedefs[line].special, 39);

    // A second monster crossing the spent line in the same tic stays put.
    let imp2 = thing(&mut gs, &level, MobjKind::Imp, 120, 200, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(imp2) {
        mo.x = fx(136);
    }
    queue_monster_crossings(&mut gs, &level, imp2, fx(120), fx(200), fx(136), fx(200));
    assert_eq!(xy(&gs, imp2), (136, 200));

    dispatch_pending_monster_crossings(&mut gs, &mut level);
    assert_eq!(level.linedefs[line].special, 0);
    assert_eq!(gs.pending_line_clears, Vec::<usize>::new());
}

// ---------------------------------------------------------------------------
// The player after a teleport
// ---------------------------------------------------------------------------

#[test]
fn a_teleported_player_cannot_move_or_turn_for_18_tics() {
    let mut level = four_rooms();
    let mut gs = game(&level, "E1M1");
    let p = player(&mut gs, &level, 64, 128);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.reactiontime = TELEPORT_REACTIONTIME;
    }
    let cmd = TicCmd {
        forward_move: 50,
        angle_turn: 0x100,
        ..TicCmd::default()
    };
    for left in (0..TELEPORT_REACTIONTIME).rev() {
        crate::tic::tick_player(&mut gs, cmd, Some(&mut level));
        let mo = gs.mobjslab.get(p).expect("player");
        assert_eq!(mo.reactiontime, left);
        assert_eq!((mo.x, mo.angle), (fx(64), Bam::ZERO), "frozen");
    }
    crate::tic::tick_player(&mut gs, cmd, Some(&mut level));
    let mo = gs.mobjslab.get(p).expect("player");
    assert!(mo.x > fx(64), "moves once reactiontime runs out");
    assert_ne!(mo.angle, Bam::ZERO);
}

#[test]
fn a_player_teleported_onto_an_item_does_not_pick_it_up_on_arrival() {
    let mut level = four_rooms();
    add_line(&mut level, (128, 256), (128, 0), 97, 2);
    let mut gs = game(&level, "E1M1");
    dest(&mut gs, &level, 640, 64, 0);
    let clip = thing(&mut gs, &level, MobjKind::Clip, 640, 64, Bam::ZERO);
    let p = player(&mut gs, &level, 120, 128);
    if let Some(mo) = gs.mobjslab.get_mut(p) {
        mo.momx = fx(10);
    }

    crate::tic::tick_player(&mut gs, TicCmd::default(), Some(&mut level));
    assert_eq!(xy(&gs, p), (640, 64));
    assert!(gs.mobjslab.get(clip).is_some(), "still there after arrival");
}
