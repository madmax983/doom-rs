//! Draws the single-player intermission: the tally, and the episode map with
//! "you are here" (`WI_Drawer` and below, `wi_stuff.c`).
//!
//! The state is [`doom_game::Intermission`]; nothing here changes it.

use crate::framebuffer::Framebuffer;
use crate::patch_cache::PatchCache;
use crate::prelude::*;
use doom_game::intermission::{Intermission, IntermissionStage, map_anims};
use doom_types::limits::{FB_HEIGHT, FB_WIDTH};
use doom_wad::WadStack;

const SCREEN_WIDTH: i32 = FB_WIDTH as i32;
const SCREEN_HEIGHT: i32 = FB_HEIGHT as i32;

/// `WI_TITLEY`.
const TITLE_Y: i32 = 2;
/// `SP_STATSX`, `SP_STATSY`.
const STATS: (i32, i32) = (50, 50);
/// `SP_TIMEX`, `SP_TIMEY`.
const TIME: (i32, i32) = (16, SCREEN_HEIGHT - 32);
/// Past this many seconds the time reads "sucks".
const LONGEST_TIME: u32 = 61 * 59;

/// `lnodes`: where each map lies on its episode's map.
const LEVEL_NODES: [[(i32, i32); 9]; 3] = [
    [
        (185, 164),
        (148, 143),
        (69, 122),
        (209, 102),
        (116, 89),
        (166, 55),
        (71, 56),
        (135, 29),
        (71, 24),
    ],
    [
        (254, 25),
        (97, 50),
        (188, 64),
        (128, 78),
        (214, 92),
        (133, 130),
        (208, 136),
        (148, 140),
        (235, 158),
    ],
    [
        (156, 168),
        (48, 154),
        (174, 95),
        (265, 75),
        (130, 48),
        (279, 23),
        (198, 48),
        (140, 25),
        (281, 136),
    ],
];

const DIGITS: [&str; 10] = [
    "WINUM0", "WINUM1", "WINUM2", "WINUM3", "WINUM4", "WINUM5", "WINUM6", "WINUM7", "WINUM8",
    "WINUM9",
];

/// Draw the intermission (`WI_Drawer`).
pub fn draw_intermission(
    fb: &mut Framebuffer,
    cache: &mut PatchCache,
    wad: &WadStack,
    wi: &Intermission,
) {
    let mut screen = Screen { fb, cache, wad };
    screen.background(wi);
    match wi.stage() {
        IntermissionStage::Tally => {
            screen.finished_title(wi);
            screen.tally(wi);
        }
        IntermissionStage::NextLocation | IntermissionStage::Leaving => screen.next_location(wi),
    }
}

/// The level name patch of `map` (0-based) in `episode` (1-based, 0 for
/// Doom II).
fn level_name(episode: u8, map: u8) -> String {
    if episode == 0 {
        format!("CWILV{map:02}")
    } else {
        format!("WILV{}{map}", episode - 1)
    }
}

/// The patch of frame `frame` of animation `anim` on `episode`'s map.
fn anim_patch(episode: u8, anim: usize, frame: u8) -> String {
    // "HACK ALERT!": the last animation of episode 2 borrows the fifth's.
    let anim = if (episode, anim) == (2, 8) { 4 } else { anim };
    format!("WIA{}{anim:02}{frame:02}", episode.saturating_sub(1))
}

struct Screen<'a> {
    fb: &'a mut Framebuffer,
    cache: &'a mut PatchCache,
    wad: &'a WadStack,
}

impl Screen<'_> {
    /// `V_DrawPatch`. A patch the WAD lacks is skipped.
    fn patch(&mut self, x: i32, y: i32, name: &str) {
        if let Some(patch) = self.cache.get(name, self.wad) {
            self.fb.draw_patch_vanilla(x, y, patch);
        }
    }

    /// Width and height of a patch, 0 if the WAD lacks it.
    fn size(&mut self, name: &str) -> (i32, i32) {
        self.cache
            .get(name, self.wad)
            .map_or((0, 0), |p| (i32::from(p.width), i32::from(p.height)))
    }

    /// Draw a patch centered at row `y`.
    fn centered(&mut self, y: i32, name: &str) {
        let (width, _) = self.size(name);
        self.patch((SCREEN_WIDTH - width) / 2, y, name);
    }

    /// `WI_slamBackground` and `WI_drawAnimatedBack`.
    fn background(&mut self, wi: &Intermission) {
        let episode = wi.episode();
        self.fb.clear(0);
        if (1..=3).contains(&episode) {
            self.patch(0, 0, &format!("WIMAP{}", episode - 1));
        } else {
            self.patch(0, 0, "INTERPIC");
        }
        for (i, (anim, frame)) in map_anims(episode).iter().zip(wi.anim_frames()).enumerate() {
            if let Some(frame) = frame {
                self.patch(anim.x, anim.y, &anim_patch(episode, i, frame));
            }
        }
    }

    /// `WI_drawLF`: "<level> Finished!".
    fn finished_title(&mut self, wi: &Intermission) {
        let name = level_name(wi.episode(), wi.left().map - 1);
        self.centered(TITLE_Y, &name);
        let (_, height) = self.size(&name);
        self.centered(TITLE_Y + 5 * height / 4, "WIF");
    }

    /// `WI_drawEL`: "Entering <level>".
    fn entering_title(&mut self, wi: &Intermission) {
        self.centered(TITLE_Y, "WIENTER");
        let name = level_name(wi.episode(), wi.next().map - 1);
        let (_, height) = self.size(&name);
        self.centered(TITLE_Y + 5 * height / 4, &name);
    }

    /// `WI_drawStats`, less the title.
    fn tally(&mut self, wi: &Intermission) {
        let line_height = 3 * self.size("WINUM0").1 / 2;
        let labels = ["WIOSTK", "WIOSTI", "WISCRT2"];
        let mut y = STATS.1;
        for (label, percent) in labels.into_iter().zip(wi.percentages()) {
            self.patch(STATS.0, y, label);
            if let Some(percent) = percent {
                let x = SCREEN_WIDTH - STATS.0;
                self.patch(x, y, "WIPCNT");
                self.number(x, y, percent, 1);
            }
            y += line_height;
        }

        self.patch(TIME.0, TIME.1, "WITIME");
        if let Some(time) = wi.time() {
            self.time(SCREEN_WIDTH / 2 - TIME.0, TIME.1, time);
        }
        // Episode 4 has no par times.
        if wi.episode() < 4 {
            self.patch(SCREEN_WIDTH / 2 + TIME.0, TIME.1, "WIPAR");
            if let Some(par) = wi.par() {
                self.time(SCREEN_WIDTH - TIME.0, TIME.1, par);
            }
        }
    }

    /// `WI_drawNum`: `n`, right-aligned at `x`, with at least `digits`
    /// digits. Returns its left edge.
    fn number(&mut self, mut x: i32, y: i32, mut n: u32, mut digits: u32) -> i32 {
        let (width, _) = self.size("WINUM0");
        while digits > 0 || n > 0 {
            x -= width;
            self.patch(x, y, DIGITS[(n % 10) as usize]);
            n /= 10;
            digits = digits.saturating_sub(1);
        }
        x
    }

    /// `WI_drawTime`: `[h:]m:ss`, right-aligned at `x`. Minutes under an
    /// hour have two digits, and a time under a minute reads ":ss".
    fn time(&mut self, mut x: i32, y: i32, seconds: u32) {
        if seconds > LONGEST_TIME {
            let (width, _) = self.size("WISUCKS");
            self.patch(x - width, y, "WISUCKS");
            return;
        }
        let (colon, _) = self.size("WICOLON");
        let mut div = 1;
        loop {
            x = self.number(x, y, seconds / div % 60, 2) - colon;
            div *= 60;
            if div == 60 || seconds / div != 0 {
                self.patch(x, y, "WICOLON");
            }
            if seconds / div == 0 {
                return;
            }
        }
    }

    /// `WI_drawShowNextLoc`, less the background.
    fn next_location(&mut self, wi: &Intermission) {
        let episode = wi.episode();
        if let Some(nodes) = usize::from(episode)
            .checked_sub(1)
            .and_then(|e| LEVEL_NODES.get(e))
        {
            // Every map up to the one just left, or up to the way back from
            // the secret level, which itself is marked once finished.
            let last = if wi.left().map == 9 {
                wi.next().map - 1
            } else {
                wi.left().map
            };
            for &node in nodes.iter().take(usize::from(last)) {
                self.on_level_node(node, &["WISPLAT"]);
            }
            if wi.did_secret() {
                self.on_level_node(nodes[8], &["WISPLAT"]);
            }
            if wi.pointer_on() {
                self.on_level_node(nodes[usize::from(wi.next().map - 1)], &["WIURH0", "WIURH1"]);
            }
        }
        // MAP31 and the end of Doom II go without a title.
        if episode != 0 || wi.next().map != 31 && wi.next() != wi.left() {
            self.entering_title(wi);
        }
    }

    /// `WI_drawOnLnode`: the first of `patches` that fits on the screen.
    fn on_level_node(&mut self, (x, y): (i32, i32), patches: &[&str]) {
        for name in patches {
            let Some(p) = self.cache.get(name, self.wad) else {
                continue;
            };
            let left = x - i32::from(p.left_offset);
            let top = y - i32::from(p.top_offset);
            if left >= 0
                && left + i32::from(p.width) < SCREEN_WIDTH
                && top >= 0
                && top + i32::from(p.height) < SCREEN_HEIGHT
            {
                self.fb.draw_patch_vanilla(x, y, p);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
