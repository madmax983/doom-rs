//! The vanilla automap (`am_map.c`).
//!
//! [`AutomapState`] is `am_map.c`'s static state: the window onto the map in
//! fixed-point map units (`m_x`, `m_y`, `m_w`, `m_h`), the map-to-screen
//! scale, follow mode, the grid, the `iddt` level (`cheating`) and the ten
//! map marks. [`AutomapState::start`], [`AutomapState::stop`],
//! [`AutomapState::ticker`] and [`AutomapState::responder`] are
//! `AM_Start`, `AM_Stop`, `AM_Ticker` and `AM_Responder`, and
//! [`AutomapState::draw`] is `AM_Drawer`, writing palette indices into the
//! top 168 rows of a 320-wide frame.
//!
//! Lines appear once the 3D view has drawn them (`ML_MAPPED`, kept per
//! linedef in [`crate::GameState::mapped_lines`]), with the computer map
//! (`pw_allmap`) showing the rest in gray, and `iddt` showing every line,
//! then every thing as well.
//!
//! All the arithmetic is vanilla's: `FixedMul`/`FixedDiv` scales,
//! `AM_clipMline`'s Cohen-Sutherland clip and `AM_drawFline`'s line
//! stepping, so the picture matches pixel for pixel.

use crate::prelude::*;

mod draw;
mod title;

#[cfg(test)]
mod tests;

use alloc::borrow::Cow;

use doom_map::Level;
use doom_types::Fixed16_16;

use crate::strings;
use crate::tables::deh_string;

pub use draw::{
    BACKGROUND, CDWALLCOLORS, FDWALLCOLORS, GRAYS, GREENS, GRIDCOLORS, REDS, THINGCOLORS,
    TSWALLCOLORS, WALLCOLORS, WHITE, XHAIRCOLORS,
};
pub use title::level_title;

/// `FRACUNIT`.
const FRACUNIT: i32 = 1 << 16;
/// `FRACBITS`.
const FRACBITS: u32 = 16;
/// `PLAYERRADIUS`.
const PLAYERRADIUS: i32 = 16 * FRACUNIT;

/// `f_w`: the automap's width in pixels (`SCREENWIDTH`).
pub const AM_WIDTH: i32 = 320;
/// `f_h`: the automap's height in pixels, the screen above the 32-row
/// status bar (`SCREENHEIGHT - ST_HEIGHT`).
pub const AM_HEIGHT: i32 = 168;

/// `AM_NUMMARKPOINTS`.
pub const NUM_MARKS: usize = 10;
/// `F_PANINC`: pixels panned per tic.
const F_PANINC: i32 = 4;
/// `M_ZOOMIN`: `(int)(1.02 * FRACUNIT)`.
const M_ZOOMIN: i32 = 66_846;
/// `M_ZOOMOUT`: `(int)(FRACUNIT / 1.02)`.
const M_ZOOMOUT: i32 = 64_250;
/// `(int)(0.7 * FRACUNIT)`: the entry scale is the fit-the-map scale over 0.7.
const INIT_SCALE_DIV: i32 = 45_875;

/// `FixedMul`.
const fn fixed_mul(a: i32, b: i32) -> i32 {
    Fixed16_16(a).fixed_mul(Fixed16_16(b)).0
}

/// `FixedDiv`.
const fn fixed_div(a: i32, b: i32) -> i32 {
    Fixed16_16(a).fixed_div(Fixed16_16(b)).0
}

/// An automap key (`key_map_*` in `AM_Responder`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmKey {
    /// `key_map_toggle` (Tab).
    Toggle,
    /// `key_map_east` (right arrow): pan right.
    PanEast,
    /// `key_map_west` (left arrow): pan left.
    PanWest,
    /// `key_map_north` (up arrow): pan up.
    PanNorth,
    /// `key_map_south` (down arrow): pan down.
    PanSouth,
    /// `key_map_zoomout` (`-`).
    ZoomOut,
    /// `key_map_zoomin` (`=`).
    ZoomIn,
    /// `key_map_maxzoom` (`0`): show the whole map, or go back.
    MaxZoom,
    /// `key_map_follow` (`f`).
    Follow,
    /// `key_map_grid` (`g`).
    Grid,
    /// `key_map_mark` (`m`).
    Mark,
    /// `key_map_clearmark` (`c`).
    ClearMarks,
}

impl AmKey {
    /// The default binding for a typed character: `-`, `=`, `0`, `f`, `g`,
    /// `m` and `c` (either case). Tab and the arrows are not characters.
    #[must_use]
    pub const fn from_char(ch: u8) -> Option<Self> {
        match ch.to_ascii_lowercase() {
            b'-' => Some(Self::ZoomOut),
            b'=' => Some(Self::ZoomIn),
            b'0' => Some(Self::MaxZoom),
            b'f' => Some(Self::Follow),
            b'g' => Some(Self::Grid),
            b'm' => Some(Self::Mark),
            b'c' => Some(Self::ClearMarks),
            _ => None,
        }
    }
}

/// What [`AutomapState::responder`] did with a key.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AmResponse {
    /// `AM_Responder`'s return value: the key is used up and the game must
    /// not see it (pan keys pass through in follow mode).
    pub eaten: bool,
    /// The message for `plr->message`, if the key set one.
    pub message: Option<Cow<'static, str>>,
}

/// The automap's state (`am_map.c`'s statics).
///
/// Map-space values are fixed point (`fixed_t`); see the module docs.
#[derive(Debug, Clone)]
pub struct AutomapState {
    /// `automapactive`.
    pub active: bool,
    /// `cheating`: the `iddt` level, 0 (off), 1 (all lines) or 2 (all
    /// lines and things).
    pub cheating: u8,
    /// `grid`.
    pub grid: bool,
    /// `followplayer`.
    pub follow: bool,
    /// `markpoints[]` in map units; `None` is vanilla's `x == -1`.
    marks: [Option<(i32, i32)>; NUM_MARKS],
    /// `markpointnum`: the slot the next mark goes in.
    mark_num: usize,
    /// `AM_Responder`'s `bigstate`: zoomed out to the whole map by `0`.
    big_state: bool,
    /// The level `AM_LevelInit` last ran for (`lastlevel`/`lastepisode`).
    level: Option<String>,
    /// `m_x`, `m_y`: bottom-left of the window, map units.
    m_x: i32,
    m_y: i32,
    /// `m_w`, `m_h`: window size, map units.
    m_w: i32,
    m_h: i32,
    /// `m_x2`, `m_y2`: top-right of the window.
    m_x2: i32,
    m_y2: i32,
    /// `old_m_*`: the window saved by `0`.
    old_m_x: i32,
    old_m_y: i32,
    old_m_w: i32,
    old_m_h: i32,
    /// `min_x`..`max_y`: the map's vertex bounds.
    min_x: i32,
    min_y: i32,
    max_x: i32,
    max_y: i32,
    /// `min_scale_mtof`: the scale that fits the whole map.
    min_scale_mtof: i32,
    /// `max_scale_mtof`: the scale where the window is 32 units tall.
    max_scale_mtof: i32,
    /// `scale_mtof`: pixels per map unit, fixed point.
    scale_mtof: i32,
    /// `scale_ftom`: `1 / scale_mtof`.
    scale_ftom: i32,
    /// `m_paninc`: map units to pan this tic.
    pan: (i32, i32),
    /// `mtof_zoommul`, `ftom_zoommul`.
    mtof_zoommul: i32,
    ftom_zoommul: i32,
    /// `f_oldloc`: where follow mode last centred (`None` is `INT_MAX`).
    f_oldloc: Option<(i32, i32)>,
}

impl Default for AutomapState {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomapState {
    /// The state before the automap has ever opened: follow on, grid off,
    /// no cheat, no marks.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: false,
            cheating: 0,
            grid: false,
            follow: true,
            marks: [None; NUM_MARKS],
            mark_num: 0,
            big_state: false,
            level: None,
            m_x: 0,
            m_y: 0,
            m_w: 0,
            m_h: 0,
            m_x2: 0,
            m_y2: 0,
            old_m_x: 0,
            old_m_y: 0,
            old_m_w: 0,
            old_m_h: 0,
            min_x: 0,
            min_y: 0,
            max_x: 0,
            max_y: 0,
            min_scale_mtof: FRACUNIT,
            max_scale_mtof: FRACUNIT,
            scale_mtof: FRACUNIT / 5,
            scale_ftom: 5 * FRACUNIT,
            pan: (0, 0),
            mtof_zoommul: FRACUNIT,
            ftom_zoommul: FRACUNIT,
            f_oldloc: None,
        }
    }

    /// `iddt` in `AM_Responder`: `cheating = (cheating + 1) % 3`.
    pub const fn cycle_cheat(&mut self) {
        self.cheating = (self.cheating + 1) % 3;
    }

    /// The map marks in slot order, `None` for an empty slot.
    #[must_use]
    pub const fn marks(&self) -> &[Option<(i32, i32)>; NUM_MARKS] {
        &self.marks
    }

    /// `scale_mtof`: pixels per map unit, fixed point.
    #[must_use]
    pub const fn scale(&self) -> i32 {
        self.scale_mtof
    }

    /// The centre of the window in map units (fixed point).
    #[must_use]
    pub const fn center(&self) -> (i32, i32) {
        (
            self.m_x.wrapping_add(self.m_w / 2),
            self.m_y.wrapping_add(self.m_h / 2),
        )
    }

    // -- coordinate transforms (am_map.c macros) ---------------------------

    /// `FTOM`: pixels to map units.
    const fn ftom(&self, x: i32) -> i32 {
        fixed_mul(x << FRACBITS, self.scale_ftom)
    }

    /// `MTOF`: map units to pixels.
    const fn mtof(&self, x: i32) -> i32 {
        fixed_mul(x, self.scale_mtof) >> FRACBITS
    }

    /// `CXMTOF`.
    const fn cxmtof(&self, x: i32) -> i32 {
        self.mtof(x.wrapping_sub(self.m_x))
    }

    /// `CYMTOF`.
    const fn cymtof(&self, y: i32) -> i32 {
        AM_HEIGHT - self.mtof(y.wrapping_sub(self.m_y))
    }

    // -- level and window setup --------------------------------------------

    /// `AM_findMinMaxBoundaries`, with vanilla's `else if` (a vertex that
    /// lowers the minimum is not checked against the maximum).
    fn find_min_max_boundaries(&mut self, level: &Level) {
        let (mut min_x, mut min_y) = (i32::MAX, i32::MAX);
        let (mut max_x, mut max_y) = (-i32::MAX, -i32::MAX);
        for v in &level.vertexes {
            let (x, y) = (i32::from(v.x) << FRACBITS, i32::from(v.y) << FRACBITS);
            if x < min_x {
                min_x = x;
            } else if x > max_x {
                max_x = x;
            }
            if y < min_y {
                min_y = y;
            } else if y > max_y {
                max_y = y;
            }
        }
        self.min_x = min_x;
        self.min_y = min_y;
        self.max_x = max_x;
        self.max_y = max_y;
        let max_w = max_x.wrapping_sub(min_x);
        let max_h = max_y.wrapping_sub(min_y);
        let a = fixed_div(AM_WIDTH << FRACBITS, max_w);
        let b = fixed_div(AM_HEIGHT << FRACBITS, max_h);
        self.min_scale_mtof = a.min(b);
        self.max_scale_mtof = fixed_div(AM_HEIGHT << FRACBITS, 2 * PLAYERRADIUS);
    }

    /// `AM_clearMarks`.
    pub const fn clear_marks(&mut self) {
        self.marks = [None; NUM_MARKS];
        self.mark_num = 0;
    }

    /// `AM_LevelInit`: clear the marks and pick the entry scale for `level`.
    fn level_init(&mut self, level: &Level) {
        self.clear_marks();
        self.find_min_max_boundaries(level);
        self.scale_mtof = fixed_div(self.min_scale_mtof, INIT_SCALE_DIV);
        if self.scale_mtof > self.max_scale_mtof {
            self.scale_mtof = self.min_scale_mtof;
        }
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
    }

    /// `AM_Start`: open the automap on `level_name`, centred on the player
    /// at `player` (map units, fixed point). The first open on a new level
    /// runs `AM_LevelInit`.
    pub fn start(&mut self, level_name: &str, level: &Level, player: (i32, i32)) {
        if self.level.as_deref() != Some(level_name) {
            self.level_init(level);
            self.level = Some(level_name.to_owned());
        }
        self.init_variables(player);
    }

    /// `AM_Stop`.
    pub const fn stop(&mut self) {
        self.active = false;
    }

    /// `AM_initVariables`.
    const fn init_variables(&mut self, player: (i32, i32)) {
        self.active = true;
        self.f_oldloc = None;
        self.pan = (0, 0);
        self.ftom_zoommul = FRACUNIT;
        self.mtof_zoommul = FRACUNIT;
        self.m_w = self.ftom(AM_WIDTH);
        self.m_h = self.ftom(AM_HEIGHT);
        self.m_x = player.0.wrapping_sub(self.m_w / 2);
        self.m_y = player.1.wrapping_sub(self.m_h / 2);
        self.change_window_loc();
        self.old_m_x = self.m_x;
        self.old_m_y = self.m_y;
        self.old_m_w = self.m_w;
        self.old_m_h = self.m_h;
    }

    /// `AM_activateNewScale`.
    const fn activate_new_scale(&mut self) {
        self.m_x = self.m_x.wrapping_add(self.m_w / 2);
        self.m_y = self.m_y.wrapping_add(self.m_h / 2);
        self.m_w = self.ftom(AM_WIDTH);
        self.m_h = self.ftom(AM_HEIGHT);
        self.m_x = self.m_x.wrapping_sub(self.m_w / 2);
        self.m_y = self.m_y.wrapping_sub(self.m_h / 2);
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
    }

    /// `AM_saveScaleAndLoc`.
    const fn save_scale_and_loc(&mut self) {
        self.old_m_x = self.m_x;
        self.old_m_y = self.m_y;
        self.old_m_w = self.m_w;
        self.old_m_h = self.m_h;
    }

    /// `AM_restoreScaleAndLoc`.
    const fn restore_scale_and_loc(&mut self, player: (i32, i32)) {
        self.m_w = self.old_m_w;
        self.m_h = self.old_m_h;
        if self.follow {
            self.m_x = player.0.wrapping_sub(self.m_w / 2);
            self.m_y = player.1.wrapping_sub(self.m_h / 2);
        } else {
            self.m_x = self.old_m_x;
            self.m_y = self.old_m_y;
        }
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
        self.scale_mtof = fixed_div(AM_WIDTH << FRACBITS, self.m_w);
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
    }

    /// `AM_minOutWindowScale`.
    const fn min_out_window_scale(&mut self) {
        self.scale_mtof = self.min_scale_mtof;
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        self.activate_new_scale();
    }

    /// `AM_maxOutWindowScale`.
    const fn max_out_window_scale(&mut self) {
        self.scale_mtof = self.max_scale_mtof;
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        self.activate_new_scale();
    }

    /// `AM_changeWindowScale`.
    const fn change_window_scale(&mut self) {
        self.scale_mtof = fixed_mul(self.scale_mtof, self.mtof_zoommul);
        self.scale_ftom = fixed_div(FRACUNIT, self.scale_mtof);
        if self.scale_mtof < self.min_scale_mtof {
            self.min_out_window_scale();
        } else if self.scale_mtof > self.max_scale_mtof {
            self.max_out_window_scale();
        } else {
            self.activate_new_scale();
        }
    }

    /// `AM_changeWindowLoc`: apply the pan and keep the window's centre
    /// inside the map.
    const fn change_window_loc(&mut self) {
        if self.pan.0 != 0 || self.pan.1 != 0 {
            self.follow = false;
            self.f_oldloc = None;
        }
        self.m_x = self.m_x.wrapping_add(self.pan.0);
        self.m_y = self.m_y.wrapping_add(self.pan.1);
        if self.m_x.wrapping_add(self.m_w / 2) > self.max_x {
            self.m_x = self.max_x.wrapping_sub(self.m_w / 2);
        } else if self.m_x.wrapping_add(self.m_w / 2) < self.min_x {
            self.m_x = self.min_x.wrapping_sub(self.m_w / 2);
        }
        if self.m_y.wrapping_add(self.m_h / 2) > self.max_y {
            self.m_y = self.max_y.wrapping_sub(self.m_h / 2);
        } else if self.m_y.wrapping_add(self.m_h / 2) < self.min_y {
            self.m_y = self.min_y.wrapping_sub(self.m_h / 2);
        }
        self.m_x2 = self.m_x.wrapping_add(self.m_w);
        self.m_y2 = self.m_y.wrapping_add(self.m_h);
    }

    /// `AM_doFollowPlayer`: centre on the player, snapped to whole pixels.
    const fn do_follow_player(&mut self, player: (i32, i32)) {
        let moved = match self.f_oldloc {
            Some((x, y)) => x != player.0 || y != player.1,
            None => true,
        };
        if moved {
            self.m_x = self.ftom(self.mtof(player.0)).wrapping_sub(self.m_w / 2);
            self.m_y = self.ftom(self.mtof(player.1)).wrapping_sub(self.m_h / 2);
            self.m_x2 = self.m_x.wrapping_add(self.m_w);
            self.m_y2 = self.m_y.wrapping_add(self.m_h);
            self.f_oldloc = Some(player);
        }
    }

    /// `AM_Ticker`: follow the player at `player` (map units, fixed point),
    /// then zoom and pan.
    ///
    /// Vanilla zooms and pans every tic while the key is held, stopping on
    /// key-up. The terminal front end sends no key-ups, so each press (or
    /// auto-repeat) of a zoom or pan key counts as one held tic: the
    /// multiplier and pan step are cleared after this tic applies them.
    pub const fn ticker(&mut self, player: (i32, i32)) {
        if !self.active {
            return;
        }
        if self.follow {
            self.do_follow_player(player);
        }
        if self.ftom_zoommul != FRACUNIT {
            self.change_window_scale();
        }
        if self.pan.0 != 0 || self.pan.1 != 0 {
            self.change_window_loc();
        }
        self.mtof_zoommul = FRACUNIT;
        self.ftom_zoommul = FRACUNIT;
        self.pan = (0, 0);
    }

    /// `AM_addMark`: mark the window's centre.
    const fn add_mark(&mut self) {
        self.marks[self.mark_num] = Some(self.center());
        self.mark_num = (self.mark_num + 1) % NUM_MARKS;
    }

    /// `AM_Responder` for a key press while the automap is up, with the
    /// player at `player` (map units, fixed point). Opening the automap is
    /// [`Self::start`]; the `iddt` cheat is [`Self::cycle_cheat`].
    pub fn responder(&mut self, key: AmKey, player: (i32, i32)) -> AmResponse {
        if !self.active {
            return AmResponse::default();
        }
        let mut message = None;
        let pan_step = self.ftom(F_PANINC);
        let eaten = match key {
            AmKey::PanEast | AmKey::PanWest | AmKey::PanNorth | AmKey::PanSouth if self.follow => {
                false
            }
            AmKey::PanEast => {
                self.pan.0 = pan_step;
                true
            }
            AmKey::PanWest => {
                self.pan.0 = -pan_step;
                true
            }
            AmKey::PanNorth => {
                self.pan.1 = pan_step;
                true
            }
            AmKey::PanSouth => {
                self.pan.1 = -pan_step;
                true
            }
            AmKey::ZoomOut => {
                self.mtof_zoommul = M_ZOOMOUT;
                self.ftom_zoommul = M_ZOOMIN;
                true
            }
            AmKey::ZoomIn => {
                self.mtof_zoommul = M_ZOOMIN;
                self.ftom_zoommul = M_ZOOMOUT;
                true
            }
            AmKey::Toggle => {
                self.big_state = false;
                self.stop();
                true
            }
            AmKey::MaxZoom => {
                self.big_state = !self.big_state;
                if self.big_state {
                    self.save_scale_and_loc();
                    self.min_out_window_scale();
                } else {
                    self.restore_scale_and_loc(player);
                }
                true
            }
            AmKey::Follow => {
                self.follow = !self.follow;
                self.f_oldloc = None;
                let text = if self.follow {
                    strings::AMSTR_FOLLOWON
                } else {
                    strings::AMSTR_FOLLOWOFF
                };
                message = Some(Cow::Borrowed(deh_string(text)));
                true
            }
            AmKey::Grid => {
                self.grid = !self.grid;
                let text = if self.grid {
                    strings::AMSTR_GRIDON
                } else {
                    strings::AMSTR_GRIDOFF
                };
                message = Some(Cow::Borrowed(deh_string(text)));
                true
            }
            AmKey::Mark => {
                message = Some(Cow::Owned(format!(
                    "{} {}",
                    deh_string(strings::AMSTR_MARKEDSPOT),
                    self.mark_num
                )));
                self.add_mark();
                true
            }
            AmKey::ClearMarks => {
                self.clear_marks();
                message = Some(Cow::Borrowed(deh_string(strings::AMSTR_MARKSCLEARED)));
                true
            }
        };
        AmResponse { eaten, message }
    }

    /// Where `AM_drawMarks` puts each mark's `AMMNUM<i>` patch: `(slot, x,
    /// y)` for the marks whose 5x6 box fits inside the automap.
    #[must_use]
    pub fn mark_positions(&self) -> Vec<(usize, i32, i32)> {
        const W: i32 = 5;
        const H: i32 = 6;
        self.marks
            .iter()
            .enumerate()
            .filter_map(|(i, mark)| {
                let (x, y) = (*mark)?;
                let (fx, fy) = (self.cxmtof(x), self.cymtof(y));
                ((0..=AM_WIDTH - W).contains(&fx) && (0..=AM_HEIGHT - H).contains(&fy))
                    .then_some((i, fx, fy))
            })
            .collect()
    }
}
