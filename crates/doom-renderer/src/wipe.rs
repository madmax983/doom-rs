//! The screen melt between a level, the intermission, the finale and the
//! title screen: `wipe_Melt` from `f_wipe.c`.
//!
//! The old screen slides down in two-pixel columns, each starting a little
//! before or after its neighbor, and uncovers the new one.

use crate::framebuffer::Framebuffer;
use doom_game::MRandom;
use doom_types::limits::{FB_HEIGHT, FB_WIDTH};

/// Vanilla melts pairs of pixels (`width/2` columns of `dpixel_t`).
const COLUMNS: usize = FB_WIDTH / 2;
/// Screen height as a column offset.
const HEIGHT: i32 = FB_HEIGHT as i32;

/// A melt in progress.
#[derive(Clone)]
pub struct ScreenWipe {
    /// How far each column has slid (`y`); below zero, how many tics until it
    /// starts.
    y: [i32; COLUMNS],
    start: Framebuffer,
    end: Framebuffer,
    done: bool,
}

impl ScreenWipe {
    /// `wipe_initMelt`: melt from `start` to `end`.
    ///
    /// Draws one `M_Random` byte for each of the 320 pixel columns, though
    /// only the first 160 offsets are ever used.
    #[must_use]
    pub fn new(start: Framebuffer, end: Framebuffer, random: &mut MRandom) -> Self {
        let mut y = [0; COLUMNS];
        let mut offset = -i32::from(random.next_byte() % 16);
        y[0] = offset;
        for x in 1..FB_WIDTH {
            offset = next_offset(offset, random.next_byte());
            if let Some(column) = y.get_mut(x) {
                *column = offset;
            }
        }
        Self {
            y,
            start,
            end,
            done: false,
        }
    }

    /// `wipe_doMelt` for one tic. Returns whether the melt is over, which
    /// vanilla notices in the first tic that moves nothing.
    pub fn tick(&mut self) -> bool {
        let mut done = true;
        for y in &mut self.y {
            if *y < HEIGHT {
                *y = slide(*y);
                done = false;
            }
        }
        self.done = done;
        done
    }

    /// Whether [`Self::tick`] has reported the end.
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    /// Draw the screen as it is: the new one down to each column's offset,
    /// the old one pushed down below it.
    pub fn render(&self, fb: &mut Framebuffer) {
        for (row, line) in fb.data.chunks_exact_mut(FB_WIDTH).enumerate() {
            for (x, pixels) in line.chunks_exact_mut(2).enumerate() {
                let y = usize::try_from(self.y[x]).unwrap_or(0);
                let (screen, from) = if row < y {
                    (&self.end, row)
                } else {
                    (&self.start, row - y)
                };
                let at = from * FB_WIDTH + x * 2;
                pixels.copy_from_slice(&screen.data[at..at + 2]);
            }
        }
    }
}

/// The next column's start: within one tic of its neighbor's, and never more
/// than 15 tics late. Verified in doom-game's `proofs.rs` (`lemma_melt_*`).
fn next_offset(offset: i32, random: u8) -> i32 {
    (offset + i32::from(random % 3) - 1).clamp(-15, 0)
}

/// One tic of one column: wait, speed up over the first 16 rows, then fall
/// eight rows a tic.
fn slide(y: i32) -> i32 {
    if y < 0 {
        y + 1
    } else {
        let dy = if y < 16 { y + 1 } else { 8 };
        (y + dy).min(HEIGHT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(fill: impl Fn(usize, usize) -> u8) -> Framebuffer {
        let mut fb = Framebuffer::new();
        for y in 0..FB_HEIGHT {
            for x in 0..FB_WIDTH {
                fb.data[y * FB_WIDTH + x] = fill(x, y);
            }
        }
        fb
    }

    fn melt() -> ScreenWipe {
        let start = screen(|_, y| y as u8);
        let end = screen(|x, _| 200 + (x % 50) as u8);
        ScreenWipe::new(start, end, &mut MRandom::default())
    }

    #[test]
    fn offsets_come_from_m_random() {
        let mut random = MRandom::default();
        let blank = Framebuffer::new();
        let wipe = ScreenWipe::new(blank.clone(), blank, &mut random);
        assert_eq!(random.index(), 64, "320 draws");
        // rndtable[1..]: 8, 109, 220, 222, 241, 149, 107
        assert_eq!(wipe.y[..7], [-8, -8, -8, -9, -9, -8, -7]);
        assert!(wipe.y.iter().all(|y| (-15..=0).contains(y)));
        assert!(wipe.y.windows(2).all(|w| (w[0] - w[1]).abs() <= 1));
    }

    #[test]
    fn a_column_speeds_up_then_falls_eight_rows_a_tic() {
        let mut y = -2;
        let mut path = Vec::new();
        while y < HEIGHT {
            y = slide(y);
            path.push(y);
        }
        assert_eq!(path[..9], [-1, 0, 1, 3, 7, 15, 31, 39, 47]);
        assert_eq!(path[path.len() - 2..], [199, 200]);
    }

    #[test]
    fn the_old_screen_slides_down_over_the_new_one() {
        let mut wipe = melt();
        let mut fb = Framebuffer::new();
        wipe.render(&mut fb);
        assert_eq!(fb.data, wipe.start.data, "nothing moves at first");
        for _ in 0..14 {
            assert!(!wipe.tick());
        }
        wipe.render(&mut fb);
        for x in 0..FB_WIDTH {
            let y = usize::try_from(wipe.y[x / 2]).expect("falling");
            assert!(y > 0);
            assert_eq!(fb.get_pixel(x, y - 1), wipe.end.get_pixel(x, y - 1));
            assert_eq!(fb.get_pixel(x, y), Some(0), "the old top row");
            assert_eq!(fb.get_pixel(x, 199), Some((199 - y) as u8));
        }
    }

    #[test]
    fn it_ends_on_the_new_screen_one_tic_after_the_last_move() {
        let mut wipe = melt();
        let mut fb = Framebuffer::new();
        let mut tics = 0;
        while !wipe.tick() {
            tics += 1;
            assert!(tics < 100, "must end");
        }
        assert!(wipe.is_done());
        wipe.render(&mut fb);
        assert_eq!(fb.data, wipe.end.data);
        // The latest column waits up to 15 tics and takes 27 to fall.
        let mut again = melt();
        let latest = again.y.iter().min().copied().expect("columns");
        assert_eq!(tics, -latest + 27);
        assert!(!again.tick());
        assert!(!again.is_done());
    }
}
