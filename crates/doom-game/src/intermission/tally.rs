//! The single-player tally and "entering" map (`wi_stuff.c`).
//!
//! The state machine draws the same `M_Random` bytes at the same tics as
//! vanilla: one per map animation when a screen starts, and one for the
//! pitch of each sound. The status bar face of the next level depends on it.

use crate::prelude::*;
use crate::sound_prop::start_global_sound;
use crate::state::GameState;
use doom_types::bt::{BT_ATTACK, BT_USE};
use doom_types::sfx::SfxId;

use super::{DOOM2_PAR_SECS, IntermissionStats};
use crate::phase::MapId;

/// `TICRATE`.
const TICRATE: u32 = 35;
/// `SHOWNEXTLOCDELAY`, in tics.
const SHOW_NEXT_TICS: u32 = 4 * TICRATE;
/// Tics between leaving the last screen and `G_WorldDone` (`WI_initNoState`).
const NO_STATE_TICS: u32 = 10;

/// An animation on an episode's map (`anim_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapAnim {
    /// Where its patches go.
    pub x: i32,
    /// Where its patches go.
    pub y: i32,
    /// Number of frames.
    pub frames: u8,
    /// Tics per frame.
    period: u32,
    /// `ANIM_LEVEL`: runs only when this map (0-based) comes next.
    /// `None` is `ANIM_ALWAYS`.
    next_map: Option<u8>,
}

const fn always(x: i32, y: i32, period: u32) -> MapAnim {
    MapAnim {
        x,
        y,
        frames: 3,
        period,
        next_map: None,
    }
}

const fn level(x: i32, y: i32, frames: u8, next_map: u8) -> MapAnim {
    MapAnim {
        x,
        y,
        frames,
        period: TICRATE / 3,
        next_map: Some(next_map),
    }
}

/// `epsd0animinfo`.
const EPISODE_1: [MapAnim; 10] = [
    always(224, 104, TICRATE / 3),
    always(184, 160, TICRATE / 3),
    always(112, 136, TICRATE / 3),
    always(72, 112, TICRATE / 3),
    always(88, 96, TICRATE / 3),
    always(64, 48, TICRATE / 3),
    always(192, 40, TICRATE / 3),
    always(136, 16, TICRATE / 3),
    always(80, 16, TICRATE / 3),
    always(64, 24, TICRATE / 3),
];

/// `epsd1animinfo`.
const EPISODE_2: [MapAnim; 9] = [
    level(128, 136, 1, 1),
    level(128, 136, 1, 2),
    level(128, 136, 1, 3),
    level(128, 136, 1, 4),
    level(128, 136, 1, 5),
    level(128, 136, 1, 6),
    level(128, 136, 1, 7),
    level(192, 144, 3, 8),
    level(128, 136, 1, 8),
];

/// `epsd2animinfo`.
const EPISODE_3: [MapAnim; 6] = [
    always(104, 168, TICRATE / 3),
    always(40, 136, TICRATE / 3),
    always(160, 96, TICRATE / 3),
    always(104, 80, TICRATE / 3),
    always(120, 32, TICRATE / 3),
    always(40, 0, TICRATE / 4),
];

/// The tower of episode 2's map, which waits for the "entering" screen.
const EPISODE_2_TOWER: usize = 7;

/// The animations on the map of `episode` (1-based). Doom II (episode 0)
/// and episode 4 have none.
#[must_use]
pub const fn map_anims(episode: u8) -> &'static [MapAnim] {
    match episode {
        1 => &EPISODE_1,
        2 => &EPISODE_2,
        3 => &EPISODE_3,
        _ => &[],
    }
}

/// Which screen is up (`stateenum_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntermissionStage {
    /// `StatCount`: the tally.
    Tally,
    /// `ShowNextLoc`: the map with "you are here" (Doom 1 only).
    NextLocation,
    /// `NoState`: the last ten tics before the next level.
    Leaving,
}

/// What `anim_t` keeps at run time.
#[derive(Debug, Clone, Copy, Default)]
struct AnimState {
    next_tic: u32,
    /// `ctr`, `None` before the first frame.
    frame: Option<u8>,
}

/// The state of the intermission between two levels.
#[derive(Debug, Clone)]
pub struct Intermission {
    stats: IntermissionStats,
    left: MapId,
    next: MapId,
    did_secret: bool,
    stage: IntermissionStage,
    /// `acceleratestage`: a button was pressed this tic.
    accelerate: bool,
    /// `cnt`.
    countdown: u32,
    /// `bcnt`.
    tics: u32,
    /// `sp_state`: odd while pausing, even while counting.
    step: u8,
    /// `cnt_pause`.
    pause: u32,
    kills: Option<u32>,
    items: Option<u32>,
    secrets: Option<u32>,
    time: Option<u32>,
    par: Option<u32>,
    /// `snl_pointeron`.
    pointer_on: bool,
    anims: Vec<AnimState>,
}

/// `(count * 100) / max`, where a map without any counts as having one.
fn percent(count: u32, total: u32) -> u32 {
    count.saturating_mul(100) / total.max(1)
}

/// Count `shown` up by `by` to at most `target`. Whether it is there.
fn count_up(shown: &mut Option<u32>, by: u32, target: u32) -> bool {
    // Vanilla starts every counter at -1.
    let next = shown.map_or(by - 1, |n| n.saturating_add(by));
    *shown = Some(next.min(target));
    next >= target
}

impl Intermission {
    /// `WI_Start`, after leaving map `left` for map `next`.
    ///
    /// `did_secret`: the player has finished a secret level.
    #[must_use]
    pub fn new(
        mut stats: IntermissionStats,
        left: MapId,
        next: MapId,
        did_secret: bool,
        gs: &mut GameState,
    ) -> Self {
        if !left.is_doom2() && left.episode == 4 {
            // Episode 4 has no par times. Vanilla never shows the number it
            // reads past the end of `pars[]`, but does count up to it.
            stats.par_time_tics = DOOM2_PAR_SECS
                .get(usize::from(left.map))
                .map_or(0, |secs| secs * TICRATE);
        }
        let mut wi = Self {
            stats,
            left,
            next,
            did_secret,
            stage: IntermissionStage::Tally,
            accelerate: false,
            countdown: 0,
            tics: 0,
            step: 1,
            pause: TICRATE,
            kills: None,
            items: None,
            secrets: None,
            time: None,
            par: None,
            pointer_on: false,
            anims: Vec::new(),
        };
        wi.start_anims(gs);
        wi
    }

    /// The episode whose map is shown, 0 for Doom II.
    #[must_use]
    pub const fn episode(&self) -> u8 {
        if self.left.is_doom2() {
            0
        } else {
            self.left.episode
        }
    }

    /// The map just finished.
    #[must_use]
    pub const fn left(&self) -> MapId {
        self.left
    }

    /// The map that comes next.
    #[must_use]
    pub const fn next(&self) -> MapId {
        self.next
    }

    /// Whether the secret level is marked as finished.
    #[must_use]
    pub const fn did_secret(&self) -> bool {
        self.did_secret
    }

    /// The screen that is up.
    #[must_use]
    pub const fn stage(&self) -> IntermissionStage {
        self.stage
    }

    /// Kill, item and secret percentages as counted so far, `None` before
    /// they start.
    #[must_use]
    pub const fn percentages(&self) -> [Option<u32>; 3] {
        [self.kills, self.items, self.secrets]
    }

    /// Level time in seconds as counted so far.
    #[must_use]
    pub const fn time(&self) -> Option<u32> {
        self.time
    }

    /// Par time in seconds as counted so far.
    #[must_use]
    pub const fn par(&self) -> Option<u32> {
        self.par
    }

    /// Start with "you are here" on, as vanilla does after the first
    /// intermission of a run: its `snl_pointeron` is a static that nothing
    /// clears, and the map's first frame is drawn before it is worked out.
    pub(crate) const fn set_pointer(&mut self, on: bool) {
        self.pointer_on = on;
    }

    /// Whether the blinking "you are here" shows this tic.
    #[must_use]
    pub fn pointer_on(&self) -> bool {
        self.stage == IntermissionStage::Leaving || self.pointer_on
    }

    /// The frame each of [`map_anims`] shows, `None` for those not started.
    pub fn anim_frames(&self) -> impl Iterator<Item = Option<u8>> + '_ {
        self.anims.iter().map(|a| a.frame)
    }

    /// `WI_Ticker`, with this tic's `cmd.buttons`. Returns whether it called
    /// `G_WorldDone`: time for the next level.
    pub fn ticker(&mut self, buttons: u8, gs: &mut GameState) -> bool {
        self.tics += 1;
        self.check_accelerate(buttons, gs);
        self.update_anims();
        match self.stage {
            IntermissionStage::Tally => self.update_tally(gs),
            IntermissionStage::NextLocation => {
                self.countdown -= 1;
                if self.countdown == 0 || self.accelerate {
                    self.leave();
                } else {
                    self.pointer_on = self.countdown & 31 < 20;
                }
            }
            IntermissionStage::Leaving => {
                self.countdown = self.countdown.saturating_sub(1);
                return self.countdown == 0;
            }
        }
        false
    }

    /// `WI_checkForAccelerate`: a button counts when it goes down, so fire
    /// held since the level does nothing until it is released.
    const fn check_accelerate(&mut self, buttons: u8, gs: &mut GameState) {
        let attack = buttons & BT_ATTACK != 0;
        let used = buttons & BT_USE != 0;
        if attack && !gs.player.attack_down || used && !gs.player.use_down {
            self.accelerate = true;
        }
        gs.player.attack_down = attack;
        gs.player.use_down = used;
    }

    /// `WI_initNoState`.
    const fn leave(&mut self) {
        self.stage = IntermissionStage::Leaving;
        self.accelerate = false;
        self.countdown = NO_STATE_TICS;
    }

    /// `WI_updateStats`.
    fn update_tally(&mut self, gs: &mut GameState) {
        let kills = percent(self.stats.kills, self.stats.total_kills);
        let items = percent(self.stats.items, self.stats.total_items);
        let secrets = percent(self.stats.secrets, self.stats.total_secrets);
        let time = self.stats.time_tics / TICRATE;
        let par = self.stats.par_time_tics / TICRATE;

        if self.accelerate && self.step != 10 {
            self.accelerate = false;
            self.kills = Some(kills);
            self.items = Some(items);
            self.secrets = Some(secrets);
            self.time = Some(time);
            self.par = Some(par);
            start_global_sound(gs, SfxId::BAREXP);
            self.step = 10;
        }

        match self.step {
            2 | 4 | 6 | 8 => {
                // The kill count goes up before its first shot, the rest
                // after; nothing can tell the difference.
                if self.tics.is_multiple_of(4) {
                    start_global_sound(gs, SfxId::PISTOL);
                }
                let done = match self.step {
                    2 => count_up(&mut self.kills, 2, kills),
                    4 => count_up(&mut self.items, 2, items),
                    6 => count_up(&mut self.secrets, 2, secrets),
                    _ => {
                        let time_done = count_up(&mut self.time, 3, time);
                        count_up(&mut self.par, 3, par) && time_done
                    }
                };
                if done {
                    start_global_sound(gs, SfxId::BAREXP);
                    self.step += 1;
                }
            }
            10 => {
                if self.accelerate {
                    start_global_sound(gs, SfxId::SGCOCK);
                    if self.left.is_doom2() {
                        self.leave();
                    } else {
                        self.stage = IntermissionStage::NextLocation;
                        self.accelerate = false;
                        self.countdown = SHOW_NEXT_TICS;
                        self.start_anims(gs);
                    }
                }
            }
            _ => {
                self.pause -= 1;
                if self.pause == 0 {
                    self.step += 1;
                    self.pause = TICRATE;
                }
            }
        }
    }

    /// `WI_initAnimatedBack`.
    fn start_anims(&mut self, gs: &mut GameState) {
        let tics = self.tics;
        self.anims = map_anims(self.episode())
            .iter()
            .map(|anim| AnimState {
                next_tic: match anim.next_map {
                    Some(_) => tics + 1,
                    None => tics + 1 + u32::from(gs.m_random.next_byte()) % anim.period,
                },
                frame: None,
            })
            .collect();
    }

    /// `WI_updateAnimatedBack`.
    fn update_anims(&mut self) {
        let next = self.next.map - 1;
        let tally = self.stage == IntermissionStage::Tally;
        let anims = map_anims(self.episode());
        for (i, (anim, state)) in anims.iter().zip(&mut self.anims).enumerate() {
            if state.next_tic != self.tics {
                continue;
            }
            let frame = state.frame.map_or(0, |f| f + 1);
            state.frame = Some(match anim.next_map {
                None => frame % anim.frames,
                Some(map) if map == next && !(tally && i == EPISODE_2_TOWER) => {
                    frame.min(anim.frames - 1)
                }
                Some(_) => continue,
            });
            state.next_tic = self.tics + anim.period;
        }
    }
}

#[cfg(test)]
mod tests;
