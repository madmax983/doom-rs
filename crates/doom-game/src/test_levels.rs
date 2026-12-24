//! Test fixtures shared by the movement, teleport and player-thinker tests:
//! small levels with a real BSP and blockmap, and things spawned on them the
//! way `P_SpawnMapThing` does.

use crate::mobj::{Mobj, MobjHandle};
use crate::player::PlayerState;
use crate::state::GameState;
use doom_map::{
    Blockmap, Level, Linedef, Node, NodeBBox, Reject, Sector, Seg, Sidedef, Ssector, Vertex,
};
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, Fixed16_16};

/// Width of each sector column in [`column_level`].
pub const COLUMN: i32 = 256;
/// `NF_SUBSECTOR`: a node child that is a subsector.
pub const NF_SUBSECTOR: u16 = 0x8000;

pub fn fx(v: i32) -> Fixed16_16 {
    Fixed16_16::from_int(v)
}

/// One sector of a [`column_level`]: floor, ceiling and tag.
#[derive(Clone, Copy)]
pub struct Col {
    floor: i16,
    ceil: i16,
    tag: u16,
}

pub const fn col(floor: i16, ceil: i16, tag: u16) -> Col {
    Col { floor, ceil, tag }
}

/// A level of side-by-side sectors: sector `i` spans x `256*i .. 256*(i+1)`,
/// y `0 .. 256`, with a real BSP so `R_PointInSubsector` works. Each sector
/// has one one-sided wall line (its south edge) that only names the sector.
/// `extra` lines are appended after those and are the only lines in the
/// blockmap, so nothing else blocks movement.
pub fn column_level(cols: &[Col], extra: &[Linedef]) -> Level {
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
pub fn blockmap_for(vertexes: &[Vertex], lines: &[Linedef], first: usize, cols: u16) -> Blockmap {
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
pub fn add_line(level: &mut Level, a: (i16, i16), b: (i16, i16), special: u16, tag: u16) -> usize {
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
pub fn game(level: &Level, map: &str) -> GameState {
    Bam::init_trig_tables();
    let mut gs = GameState::new(map);
    let bm = &level.blockmap;
    gs.mobjslab
        .setup_blockmap(bm.x_origin, bm.y_origin, bm.x_count, bm.y_count);
    gs
}

/// Spawn a thing of `kind` at `(x, y)` on its floor, with its `mobjinfo`
/// defaults, linked into the blockmap.
pub fn thing(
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
pub fn player(gs: &mut GameState, level: &Level, x: i32, y: i32) -> MobjHandle {
    let h = thing(gs, level, MobjKind::Player, x, y, Bam::ZERO);
    if let Some(mo) = gs.mobjslab.get_mut(h) {
        mo.health = 100;
    }
    gs.player = PlayerState::pistol_start(h);
    h
}

/// A teleport destination at `(x, y)` facing `degrees` (a multiple of 45).
pub fn dest(gs: &mut GameState, level: &Level, x: i32, y: i32, degrees: u32) -> MobjHandle {
    thing(
        gs,
        level,
        MobjKind::TeleportDest,
        x,
        y,
        Bam(degrees / 45 * 0x2000_0000),
    )
}

pub fn xy(gs: &GameState, h: MobjHandle) -> (i32, i32) {
    let mo = gs.mobjslab.get(h).expect("thing exists");
    (mo.x.to_int(), mo.y.to_int())
}

/// Sector 0 start; sector 1 tag 1; sectors 2 and 3 tag 2 (sector 2 floor 32).
pub fn four_rooms() -> Level {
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

/// A [`column_level`] whose neighbouring columns are joined: line `i` is the
/// two-sided line between column `i` (its front) and column `i + 1`. The wall
/// lines follow. Every join is in the blockmap.
pub fn joined_columns(cols: &[Col]) -> Level {
    let mut level = column_level(cols, &[]);
    let walls = core::mem::take(&mut level.linedefs);
    let joins = cols.len() - 1;
    for i in 0..joins {
        let v = level.vertexes.len() as u16;
        let x = (COLUMN * (i as i32 + 1)) as i16;
        level.vertexes.push(Vertex { x, y: 256 });
        level.vertexes.push(Vertex { x, y: 0 });
        let side = level.sidedefs.len() as u16;
        for sector in [i, i + 1] {
            level.sidedefs.push(Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"-\0\0\0\0\0\0\0",
                lower_texture: *b"-\0\0\0\0\0\0\0",
                middle_texture: *b"-\0\0\0\0\0\0\0",
                sector: sector as u16,
            });
        }
        level.linedefs.push(Linedef {
            from_vertex: v,
            to_vertex: v + 1,
            flags: doom_map::FLAG_TWO_SIDED,
            special: 0,
            tag: 0,
            right_sidedef: side,
            left_sidedef: side + 1,
        });
    }
    level.blockmap = blockmap_for(&level.vertexes, &level.linedefs, 0, (2 * cols.len()) as u16);
    level.linedefs.extend(walls);
    for seg in &mut level.segs {
        seg.linedef += joins as u16;
    }
    level
}

/// Turn line `line` round: its front becomes its back.
pub fn flip(level: &mut Level, line: usize) {
    let ld = &mut level.linedefs[line];
    core::mem::swap(&mut ld.right_sidedef, &mut ld.left_sidedef);
    core::mem::swap(&mut ld.from_vertex, &mut ld.to_vertex);
}

/// One tic of every sector mover, without the actors.
pub fn mover_tic(gs: &mut GameState, level: &mut Level) {
    crate::thinkers::tick_movers(gs, level);
    gs.stats.level_time += 1;
}

/// The queued sector sounds, emptying the queue.
pub fn take_sector_sounds(gs: &mut GameState) -> Vec<doom_types::sfx::SfxId> {
    core::mem::take(&mut gs.sound.sound_queue)
        .iter()
        .filter(|r| matches!(r, crate::sound_prop::SoundRequest::SectorSfx(..)))
        .map(crate::sound_prop::SoundRequest::sfx)
        .collect()
}
