//! `AM_Drawer` and its helpers: walls, grid, player arrow, things,
//! crosshair, with vanilla's clip and line stepping.

use doom_map::Level;
use doom_types::Bam;

use super::{AM_HEIGHT, AM_WIDTH, AutomapState, FRACBITS, FRACUNIT, PLAYERRADIUS, fixed_mul};
use crate::GameState;
use crate::mobj::flags::MF_NOSECTOR;
use crate::player::powers::PW_ALLMAP;

/// `REDS`.
pub const REDS: u8 = 176; // 256 - 5*16
/// `REDRANGE`.
const REDRANGE: u8 = 16;
/// `GREENS`.
pub const GREENS: u8 = 7 * 16;
/// `GRAYS`.
pub const GRAYS: u8 = 6 * 16;
/// `GRAYSRANGE`.
const GRAYSRANGE: u8 = 16;
/// `BROWNS`.
const BROWNS: u8 = 4 * 16;
/// `YELLOWS`.
const YELLOWS: u8 = 231; // 256 - 32 + 7
/// `WHITE`: the player arrow.
pub const WHITE: u8 = 209; // 256 - 47
/// `BACKGROUND` (`BLACK`).
pub const BACKGROUND: u8 = 0;
/// `WALLCOLORS`: one-sided lines (and secret doors, which look like walls).
pub const WALLCOLORS: u8 = REDS;
/// `TSWALLCOLORS`: two-sided lines with no height change, `iddt` only.
pub const TSWALLCOLORS: u8 = GRAYS;
/// `FDWALLCOLORS`: floor height changes.
pub const FDWALLCOLORS: u8 = BROWNS;
/// `CDWALLCOLORS`: ceiling height changes.
pub const CDWALLCOLORS: u8 = YELLOWS;
/// `THINGCOLORS`: every thing, `iddt` level 2.
pub const THINGCOLORS: u8 = GREENS;
/// `GRIDCOLORS`.
pub const GRIDCOLORS: u8 = GRAYS + GRAYSRANGE / 2;
/// `XHAIRCOLORS`: the single crosshair dot.
pub const XHAIRCOLORS: u8 = GRAYS;
/// Teleporter lines (special 39): `WALLCOLORS + WALLRANGE / 2`.
const TELEPORTER_COLOR: u8 = WALLCOLORS + REDRANGE / 2;
/// Unmapped lines on the computer map: `GRAYS + 3`.
const ALLMAP_COLOR: u8 = GRAYS + 3;

/// `ML_SECRET`.
const ML_SECRET: u16 = 0x0020;
/// `ML_DONTDRAW` (`LINE_NEVERSEE`).
const ML_DONTDRAW: u16 = 0x0080;
/// `MAPBLOCKUNITS`.
const MAPBLOCKUNITS: i32 = 128;

/// A line in map units (`mline_t`).
type MLine = ((i32, i32), (i32, i32));

/// `R` for the player arrows: `(8 * PLAYERRADIUS) / 7`.
const AR: i32 = (8 * PLAYERRADIUS) / 7;

/// `player_arrow`.
const PLAYER_ARROW: [MLine; 7] = [
    ((-AR + AR / 8, 0), (AR, 0)),
    ((AR, 0), (AR - AR / 2, AR / 4)),
    ((AR, 0), (AR - AR / 2, -AR / 4)),
    ((-AR + AR / 8, 0), (-AR - AR / 8, AR / 4)),
    ((-AR + AR / 8, 0), (-AR - AR / 8, -AR / 4)),
    ((-AR + 3 * AR / 8, 0), (-AR + AR / 8, AR / 4)),
    ((-AR + 3 * AR / 8, 0), (-AR + AR / 8, -AR / 4)),
];

/// `cheat_player_arrow`: the arrow spelling "ddt" while `iddt` is on.
const CHEAT_PLAYER_ARROW: [MLine; 16] = [
    ((-AR + AR / 8, 0), (AR, 0)),
    ((AR, 0), (AR - AR / 2, AR / 6)),
    ((AR, 0), (AR - AR / 2, -AR / 6)),
    ((-AR + AR / 8, 0), (-AR - AR / 8, AR / 6)),
    ((-AR + AR / 8, 0), (-AR - AR / 8, -AR / 6)),
    ((-AR + 3 * AR / 8, 0), (-AR + AR / 8, AR / 6)),
    ((-AR + 3 * AR / 8, 0), (-AR + AR / 8, -AR / 6)),
    ((-AR / 2, 0), (-AR / 2, -AR / 6)),
    ((-AR / 2, -AR / 6), (-AR / 2 + AR / 6, -AR / 6)),
    ((-AR / 2 + AR / 6, -AR / 6), (-AR / 2 + AR / 6, AR / 4)),
    ((-AR / 6, 0), (-AR / 6, -AR / 6)),
    ((-AR / 6, -AR / 6), (0, -AR / 6)),
    ((0, -AR / 6), (0, AR / 4)),
    ((AR / 6, AR / 4), (AR / 6, -AR / 7)),
    ((AR / 6, -AR / 7), (AR / 6 + AR / 32, -AR / 7 - AR / 32)),
    (
        (AR / 6 + AR / 32, -AR / 7 - AR / 32),
        (AR / 6 + AR / 10, -AR / 7),
    ),
];

/// `thintriangle_guy`, `R = FRACUNIT`: `(fixed_t)(-.5*R)` is `-32768`,
/// `(fixed_t)(.7*R)` is `45875`.
const THINTRIANGLE_GUY: [MLine; 3] = [
    ((-32_768, -45_875), (FRACUNIT, 0)),
    ((FRACUNIT, 0), (-32_768, 45_875)),
    ((-32_768, 45_875), (-32_768, -45_875)),
];

/// `AM_rotate`.
fn rotate(x: i32, y: i32, angle: Bam) -> (i32, i32) {
    let (cos, sin) = (angle.cos().0, angle.sin().0);
    let rx = fixed_mul(x, cos).wrapping_sub(fixed_mul(y, sin));
    let ry = fixed_mul(x, sin).wrapping_add(fixed_mul(y, cos));
    (rx, ry)
}

/// Outcode bits of `AM_clipMline`.
const LEFT: u8 = 1;
const RIGHT: u8 = 2;
const BOTTOM: u8 = 4;
const TOP: u8 = 8;

/// `DOOUTCODE`.
const fn outcode(x: i32, y: i32) -> u8 {
    let mut oc = 0;
    if y < 0 {
        oc |= TOP;
    } else if y >= AM_HEIGHT {
        oc |= BOTTOM;
    }
    if x < 0 {
        oc |= LEFT;
    } else if x >= AM_WIDTH {
        oc |= RIGHT;
    }
    oc
}

/// The automap's frame: the top [`AM_HEIGHT`] rows of a 320-wide screen.
struct Frame<'a> {
    fb: &'a mut [u8],
}

impl Frame<'_> {
    /// `PUTDOT`.
    fn put(&mut self, x: i32, y: i32, color: u8) {
        let index = usize::try_from(y * AM_WIDTH + x).ok();
        if let Some(px) = index.and_then(|i| self.fb.get_mut(i)) {
            *px = color;
        }
    }

    /// `AM_drawFline`: vanilla's line stepping (not plain Bresenham: it
    /// starts the error at `ay - ax/2`). Lines off the frame are dropped,
    /// as vanilla's "fuck" check does.
    fn draw_fline(&mut self, a: (i32, i32), b: (i32, i32), color: u8) {
        let inside = |(x, y): (i32, i32)| (0..AM_WIDTH).contains(&x) && (0..AM_HEIGHT).contains(&y);
        if !inside(a) || !inside(b) {
            return;
        }
        let dx = b.0 - a.0;
        let ax = 2 * dx.abs();
        let sx = if dx < 0 { -1 } else { 1 };
        let dy = b.1 - a.1;
        let ay = 2 * dy.abs();
        let sy = if dy < 0 { -1 } else { 1 };
        let (mut x, mut y) = a;
        if ax > ay {
            let mut d = ay - ax / 2;
            loop {
                self.put(x, y, color);
                if x == b.0 {
                    return;
                }
                if d >= 0 {
                    y += sy;
                    d -= ax;
                }
                x += sx;
                d += ay;
            }
        } else {
            let mut d = ax - ay / 2;
            loop {
                self.put(x, y, color);
                if y == b.1 {
                    return;
                }
                if d >= 0 {
                    x += sx;
                    d -= ay;
                }
                y += sy;
                d += ax;
            }
        }
    }
}

impl AutomapState {
    /// `AM_clipMline`: trivially reject against the window in map units,
    /// then transform and clip to the frame. `None` when nothing is left.
    pub(super) fn clip_mline(&self, ml: MLine) -> Option<((i32, i32), (i32, i32))> {
        let ((ax, ay), (bx, by)) = ml;
        let mut oc1 = 0u8;
        let mut oc2 = 0u8;
        if ay > self.m_y2 {
            oc1 = TOP;
        } else if ay < self.m_y {
            oc1 = BOTTOM;
        }
        if by > self.m_y2 {
            oc2 = TOP;
        } else if by < self.m_y {
            oc2 = BOTTOM;
        }
        if oc1 & oc2 != 0 {
            return None;
        }
        if ax < self.m_x {
            oc1 |= LEFT;
        } else if ax > self.m_x2 {
            oc1 |= RIGHT;
        }
        if bx < self.m_x {
            oc2 |= LEFT;
        } else if bx > self.m_x2 {
            oc2 |= RIGHT;
        }
        if oc1 & oc2 != 0 {
            return None;
        }

        let mut a = (self.cxmtof(ax), self.cymtof(ay));
        let mut b = (self.cxmtof(bx), self.cymtof(by));
        oc1 = outcode(a.0, a.1);
        oc2 = outcode(b.0, b.1);
        if oc1 & oc2 != 0 {
            return None;
        }
        while oc1 | oc2 != 0 {
            let outside = if oc1 != 0 { oc1 } else { oc2 };
            // C `int` arithmetic: wrap like the 32-bit original, and give up
            // where it would have divided by zero.
            let tmp = if outside & TOP != 0 {
                let dy = a.1 - b.1;
                let dx = b.0 - a.0;
                (a.0.wrapping_add(dx.wrapping_mul(a.1).checked_div(dy)?), 0)
            } else if outside & BOTTOM != 0 {
                let dy = a.1 - b.1;
                let dx = b.0 - a.0;
                (
                    a.0.wrapping_add(dx.wrapping_mul(a.1 - AM_HEIGHT).checked_div(dy)?),
                    AM_HEIGHT - 1,
                )
            } else if outside & RIGHT != 0 {
                let dy = b.1 - a.1;
                let dx = b.0 - a.0;
                (
                    AM_WIDTH - 1,
                    a.1.wrapping_add(dy.wrapping_mul(AM_WIDTH - 1 - a.0).checked_div(dx)?),
                )
            } else {
                let dy = b.1 - a.1;
                let dx = b.0 - a.0;
                (0, a.1.wrapping_add(dy.wrapping_mul(-a.0).checked_div(dx)?))
            };
            if outside == oc1 {
                a = tmp;
                oc1 = outcode(a.0, a.1);
            } else {
                b = tmp;
                oc2 = outcode(b.0, b.1);
            }
            if oc1 & oc2 != 0 {
                return None;
            }
        }
        Some((a, b))
    }

    /// `AM_drawMline`.
    fn draw_mline(&self, frame: &mut Frame<'_>, ml: MLine, color: u8) {
        if let Some((a, b)) = self.clip_mline(ml) {
            frame.draw_fline(a, b, color);
        }
    }

    /// `AM_drawGrid`: 128-unit blocks aligned to the blockmap origin.
    fn draw_grid(&self, frame: &mut Frame<'_>, level: &Level) {
        let step = MAPBLOCKUNITS << FRACBITS;
        let org_x = i32::from(level.blockmap.x_origin) << FRACBITS;
        let org_y = i32::from(level.blockmap.y_origin) << FRACBITS;

        // C `int` loops: wrap like the original, and stop rather than wrap
        // around past `i32::MAX`.
        let mut start = self.m_x;
        let rem = start.wrapping_sub(org_x) % step;
        if rem != 0 {
            start = start.wrapping_add(step - rem);
        }
        let end = self.m_x.wrapping_add(self.m_w);
        let mut x = start;
        while x < end {
            let ml = ((x, self.m_y), (x, self.m_y.wrapping_add(self.m_h)));
            self.draw_mline(frame, ml, GRIDCOLORS);
            let Some(next) = x.checked_add(step) else {
                break;
            };
            x = next;
        }

        let mut start = self.m_y;
        let rem = start.wrapping_sub(org_y) % step;
        if rem != 0 {
            start = start.wrapping_add(step - rem);
        }
        let end = self.m_y.wrapping_add(self.m_h);
        let mut y = start;
        while y < end {
            let ml = ((self.m_x, y), (self.m_x.wrapping_add(self.m_w), y));
            self.draw_mline(frame, ml, GRIDCOLORS);
            let Some(next) = y.checked_add(step) else {
                break;
            };
            y = next;
        }
    }

    /// `AM_drawWalls`.
    fn draw_walls(&self, frame: &mut Frame<'_>, level: &Level, mapped: &[bool], allmap: bool) {
        let cheating = self.cheating != 0;
        let sector_of = |side: u16| {
            level
                .sidedefs
                .get(usize::from(side))
                .and_then(|sd| level.sectors.get(usize::from(sd.sector)))
        };
        for (i, line) in level.linedefs.iter().enumerate() {
            let (Some(v1), Some(v2)) = (
                level.vertexes.get(usize::from(line.from_vertex)),
                level.vertexes.get(usize::from(line.to_vertex)),
            ) else {
                continue;
            };
            let ml = (
                (i32::from(v1.x) << FRACBITS, i32::from(v1.y) << FRACBITS),
                (i32::from(v2.x) << FRACBITS, i32::from(v2.y) << FRACBITS),
            );
            let never_see = line.flags & ML_DONTDRAW != 0;
            if cheating || mapped.get(i).copied().unwrap_or(false) {
                if never_see && !cheating {
                    continue;
                }
                // `backsector` is set from the second sidedef, not the
                // two-sided flag.
                let back = (line.left_sidedef != 0xFFFF)
                    .then(|| sector_of(line.left_sidedef))
                    .flatten();
                let Some(back) = back else {
                    self.draw_mline(frame, ml, WALLCOLORS);
                    continue;
                };
                let front = sector_of(line.right_sidedef);
                let color = if line.special == 39 {
                    Some(TELEPORTER_COLOR)
                } else if line.flags & ML_SECRET != 0 {
                    // SECRETWALLCOLORS is WALLCOLORS: secret doors stay hidden.
                    Some(WALLCOLORS)
                } else if front.is_some_and(|f| back.floor_height != f.floor_height) {
                    Some(FDWALLCOLORS)
                } else if front.is_some_and(|f| back.ceil_height != f.ceil_height) {
                    Some(CDWALLCOLORS)
                } else if cheating {
                    Some(TSWALLCOLORS)
                } else {
                    None
                };
                if let Some(color) = color {
                    self.draw_mline(frame, ml, color);
                }
            } else if allmap && !never_see {
                self.draw_mline(frame, ml, ALLMAP_COLOR);
            }
        }
    }

    /// `AM_drawLineCharacter`.
    fn draw_line_character(
        &self,
        frame: &mut Frame<'_>,
        lines: &[MLine],
        scale: i32,
        angle: Bam,
        color: u8,
        (x, y): (i32, i32),
    ) {
        let place = |(px, py): (i32, i32)| {
            let (mut px, mut py) = (px, py);
            if scale != 0 {
                px = fixed_mul(scale, px);
                py = fixed_mul(scale, py);
            }
            if angle.0 != 0 {
                (px, py) = rotate(px, py, angle);
            }
            (px.wrapping_add(x), py.wrapping_add(y))
        };
        for &(a, b) in lines {
            self.draw_mline(frame, (place(a), place(b)), color);
        }
    }

    /// `AM_Drawer`: draw the automap into the top [`AM_HEIGHT`] rows of
    /// `fb` (320 pixels wide) for the console player of `gs` on `level`.
    ///
    /// The map marks are patches (`AMMNUM0`-`9`), so the renderer draws
    /// them afterwards at [`Self::mark_positions`].
    pub fn draw(&self, fb: &mut [u8], level: &Level, gs: &GameState) {
        if !self.active {
            return;
        }
        let rows = (AM_WIDTH * AM_HEIGHT) as usize;
        let len = fb.len().min(rows);
        let mut frame = Frame { fb: &mut fb[..len] };
        frame.fb.fill(BACKGROUND);
        if self.grid {
            self.draw_grid(&mut frame, level);
        }
        let allmap = gs.player.powers.get(PW_ALLMAP).is_some_and(|&t| t != 0);
        self.draw_walls(&mut frame, level, &gs.mapped_lines, allmap);

        // AM_drawPlayers (single player): the console player's arrow.
        if let Some(mo) = gs.mobjslab.get(gs.player.handle) {
            let arrow: &[MLine] = if self.cheating != 0 {
                &CHEAT_PLAYER_ARROW
            } else {
                &PLAYER_ARROW
            };
            self.draw_line_character(&mut frame, arrow, 0, mo.angle, WHITE, (mo.x.0, mo.y.0));
        }

        // AM_drawThings: every thing linked into a sector.
        if self.cheating == 2 {
            for mo in gs
                .mobjslab
                .iter_handles()
                .filter_map(|h| gs.mobjslab.get(h))
                .filter(|mo| mo.flags & MF_NOSECTOR == 0)
            {
                self.draw_line_character(
                    &mut frame,
                    &THINTRIANGLE_GUY,
                    16 << FRACBITS,
                    mo.angle,
                    THINGCOLORS,
                    (mo.x.0, mo.y.0),
                );
            }
        }

        // AM_drawCrosshair: `fb[(f_w * (f_h + 1)) / 2]`.
        let dot = (AM_WIDTH * (AM_HEIGHT + 1)) / 2;
        frame.put(dot % AM_WIDTH, dot / AM_WIDTH, XHAIRCOLORS);
    }
}
