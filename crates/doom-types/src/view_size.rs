//! The 3D view window: vanilla `R_SetViewSize` / `R_ExecuteSetViewSize`.
//!
//! Vanilla Doom renders the player view into a window inside the 320×200
//! screen. Its size comes from two settings:
//!
//! - `screenblocks` (3–11): the Options "Screen Size" slider. Blocks 3–10
//!   give a window `blocks * 32` pixels wide above the 32-row status bar;
//!   blocks 11 fills the whole 320×200 screen with no status bar.
//! - `detailLevel` (0 = high, 1 = low): low detail renders every other
//!   column (`detailshift = 1`) and doubles each column on screen.
//!
//! [`ViewWindow::new`] reproduces `R_ExecuteSetViewSize`'s integer math
//! exactly. Invariants (window fits the screen, stays above the status bar,
//! rows a multiple of 8, low-detail width halves exactly) are proven in
//! `proofs.rs` (`lemma_view_window_*`) and pinned on every input by the unit
//! tests below.

/// Vanilla `SCREENWIDTH`.
pub const SCREEN_WIDTH: u32 = 320;
/// Vanilla `SCREENHEIGHT`.
pub const SCREEN_HEIGHT: u32 = 200;
/// Vanilla `SBARHEIGHT`: rows taken by the status bar at the screen bottom.
pub const STATUS_BAR_HEIGHT: u32 = 32;
/// Smallest `screenblocks` (`M_SizeDisplay` lower bound).
pub const MIN_SCREENBLOCKS: u8 = 3;
/// Largest `screenblocks`: full screen, no status bar.
pub const MAX_SCREENBLOCKS: u8 = 11;

/// Graphic detail (`detailLevel`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Detail {
    /// Every column rendered (`detailLevel 0`).
    #[default]
    High,
    /// Every other column rendered and doubled (`detailLevel 1`).
    Low,
}

impl Detail {
    /// Vanilla `detailshift`: 0 for high detail, 1 for low.
    #[must_use]
    pub const fn shift(self) -> u32 {
        match self {
            Self::High => 0,
            Self::Low => 1,
        }
    }

    /// `Low` when `low` is true.
    #[must_use]
    pub const fn from_low(low: bool) -> Self {
        if low { Self::Low } else { Self::High }
    }
}

/// The view window for one `(screenblocks, detail)` setting.
///
/// Columns are in *rendered* units: in low detail the renderer draws
/// [`width`](Self::width) columns and each covers two screen pixels, so the
/// window is [`scaled_width`](Self::scaled_width) pixels wide on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewWindow {
    /// `screenblocks`, clamped to 3–11.
    pub blocks: u8,
    /// Graphic detail.
    pub detail: Detail,
    /// `scaledviewwidth`: on-screen width in pixels.
    pub scaled_width: u32,
    /// `viewwidth`: rendered columns (`scaled_width >> detailshift`).
    pub width: u32,
    /// `viewheight`: rendered rows.
    pub height: u32,
    /// `viewwindowx`: left edge on screen.
    pub window_x: u32,
    /// `viewwindowy`: top edge on screen.
    pub window_y: u32,
}

impl ViewWindow {
    /// Full screen, high detail: 320×200 at (0, 0). Every renderer entry
    /// point that takes no window uses this one.
    pub const FULL: Self = Self::new(MAX_SCREENBLOCKS, Detail::High);

    /// `R_ExecuteSetViewSize` for `blocks` (clamped to 3–11) and `detail`.
    ///
    /// Verified in `proofs.rs::lemma_view_window_fits` and
    /// `lemma_view_window_low_detail_halves`.
    #[must_use]
    pub const fn new(blocks: u8, detail: Detail) -> Self {
        let blocks = if blocks < MIN_SCREENBLOCKS {
            MIN_SCREENBLOCKS
        } else if blocks > MAX_SCREENBLOCKS {
            MAX_SCREENBLOCKS
        } else {
            blocks
        };
        let b = blocks as u32;
        let (scaled_width, height) = if b == 11 {
            (SCREEN_WIDTH, SCREEN_HEIGHT)
        } else {
            (b * 32, (b * 168 / 10) & !7)
        };
        let width = scaled_width >> detail.shift();
        let window_x = (SCREEN_WIDTH - scaled_width) / 2;
        let window_y = if scaled_width == SCREEN_WIDTH {
            0
        } else {
            (SCREEN_HEIGHT - STATUS_BAR_HEIGHT - height) / 2
        };
        Self {
            blocks,
            detail,
            scaled_width,
            width,
            height,
            window_x,
            window_y,
        }
    }

    /// `centerx`: the column of the view's centre line.
    #[must_use]
    pub const fn center_x(&self) -> i32 {
        (self.width / 2) as i32
    }

    /// `centery`: the row of the horizon.
    #[must_use]
    pub const fn center_y(&self) -> i32 {
        (self.height / 2) as i32
    }

    /// Horizontal projection (`projection = centerxfrac`), in rendered
    /// columns per unit of `lateral / depth`. Equal to [`center_x`](Self::center_x),
    /// which keeps the field of view at 90 degrees.
    #[must_use]
    pub const fn x_focal(&self) -> i32 {
        self.center_x()
    }

    /// Vertical projection: `projection << detailshift`, i.e. half the
    /// on-screen width. Vanilla scales wall and sprite heights by this, so
    /// low detail keeps the same aspect and a smaller window shrinks
    /// uniformly.
    #[must_use]
    pub const fn y_focal(&self) -> i32 {
        (self.scaled_width / 2) as i32
    }

    /// Rendered columns as a `usize`.
    #[must_use]
    pub const fn width_usize(&self) -> usize {
        self.width as usize
    }

    /// Rendered rows as a `usize`.
    #[must_use]
    pub const fn height_usize(&self) -> usize {
        self.height as usize
    }

    /// True when the status bar is drawn under the view (`blocks` 3–10).
    #[must_use]
    pub const fn has_status_bar(&self) -> bool {
        self.blocks < MAX_SCREENBLOCKS
    }

    /// True when a border frames the window (`scaledviewwidth != 320`).
    #[must_use]
    pub const fn has_border(&self) -> bool {
        self.scaled_width != SCREEN_WIDTH
    }
}

impl Default for ViewWindow {
    fn default() -> Self {
        Self::FULL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(blocks, scaledviewwidth, viewheight, viewwindowx, viewwindowy)`
    /// worked out by hand from `R_ExecuteSetViewSize` and `R_InitBuffer`.
    const VANILLA: [(u8, u32, u32, u32, u32); 9] = [
        (3, 96, 48, 112, 60),
        (4, 128, 64, 96, 52),
        (5, 160, 80, 80, 44),
        (6, 192, 96, 64, 36),
        (7, 224, 112, 48, 28),
        (8, 256, 128, 32, 20),
        (9, 288, 144, 16, 12),
        (10, 320, 168, 0, 0),
        (11, 320, 200, 0, 0),
    ];

    #[test]
    fn matches_vanilla_table_in_both_details() {
        for (blocks, sw, h, x, y) in VANILLA {
            for detail in [Detail::High, Detail::Low] {
                let v = ViewWindow::new(blocks, detail);
                assert_eq!(
                    (v.scaled_width, v.height, v.window_x, v.window_y),
                    (sw, h, x, y),
                    "blocks {blocks}"
                );
                assert_eq!(v.width, sw >> detail.shift());
                assert_eq!(v.center_x(), (v.width / 2) as i32);
                assert_eq!(v.center_y(), (h / 2) as i32);
                assert_eq!(v.y_focal(), (sw / 2) as i32);
            }
        }
    }

    #[test]
    fn status_bar_view_puts_horizon_at_84() {
        let v = ViewWindow::new(10, Detail::High);
        assert_eq!((v.center_x(), v.center_y()), (160, 84));
        assert!(v.has_status_bar());
        assert!(!v.has_border());
    }

    #[test]
    fn full_is_blocks_11_high_detail() {
        let v = ViewWindow::FULL;
        assert_eq!(
            (v.width, v.height, v.window_x, v.window_y),
            (320, 200, 0, 0)
        );
        assert_eq!(
            (v.center_x(), v.center_y(), v.x_focal(), v.y_focal()),
            (160, 100, 160, 160)
        );
        assert!(!v.has_status_bar());
        assert_eq!(ViewWindow::default(), v);
    }

    #[test]
    fn low_detail_halves_columns_but_not_vertical_scale() {
        let hi = ViewWindow::new(10, Detail::High);
        let lo = ViewWindow::new(10, Detail::Low);
        assert_eq!(lo.width * 2, hi.width);
        assert_eq!(lo.x_focal() * 2, hi.x_focal());
        assert_eq!(lo.y_focal(), hi.y_focal());
        assert_eq!(lo.height, hi.height);
    }

    #[test]
    fn out_of_range_blocks_clamp() {
        assert_eq!(
            ViewWindow::new(0, Detail::High),
            ViewWindow::new(3, Detail::High)
        );
        assert_eq!(
            ViewWindow::new(200, Detail::Low),
            ViewWindow::new(11, Detail::Low)
        );
    }

    /// Every input: the window fits the screen, sits above the status bar
    /// when one is drawn, is centred, and has a row count divisible by 8
    /// (the invariants `proofs.rs` states).
    #[test]
    fn every_setting_keeps_the_window_invariants() {
        for blocks in 0..=u8::MAX {
            for detail in [Detail::High, Detail::Low] {
                let v = ViewWindow::new(blocks, detail);
                assert!(v.window_x + v.scaled_width <= SCREEN_WIDTH);
                assert!(v.window_y + v.height <= SCREEN_HEIGHT);
                assert_eq!(v.window_x * 2 + v.scaled_width, SCREEN_WIDTH);
                if v.has_status_bar() {
                    assert!(v.window_y + v.height <= SCREEN_HEIGHT - STATUS_BAR_HEIGHT);
                    assert_eq!(v.height % 8, 0);
                }
                assert_eq!(v.width << detail.shift(), v.scaled_width);
                assert!(v.width >= 48 && v.height >= 48);
            }
        }
    }

    #[test]
    fn bigger_blocks_never_shrink_the_window() {
        for b in MIN_SCREENBLOCKS..MAX_SCREENBLOCKS {
            let a = ViewWindow::new(b, Detail::High);
            let n = ViewWindow::new(b + 1, Detail::High);
            assert!(n.scaled_width >= a.scaled_width && n.height >= a.height);
        }
    }

    #[test]
    fn detail_shift_and_from_low() {
        assert_eq!(Detail::from_low(true), Detail::Low);
        assert_eq!(Detail::from_low(false), Detail::High);
        assert_eq!(Detail::default().shift(), 0);
        assert_eq!(Detail::Low.shift(), 1);
    }
}
