//! Sounds of moving sectors: doors, lifts, platforms, floors and ceilings.
//!
//! Vanilla plays these from the sector's sound origin (`sec->soundorg`):
//!
//! - `T_MoveFloor` and `T_MoveCeiling` play `sfx_stnmov` on every tic where
//!   `leveltime & 7 == 0` while the plane moves, and a floor plays `sfx_pstop`
//!   when it arrives. A ceiling is silent when it arrives, except the silent
//!   crusher (line 141), which never plays `stnmov` but plays `pstop` at each
//!   end of its stroke.
//! - `T_PlatRaise` plays `sfx_pstart` when a platform starts moving (also after
//!   each wait) and `sfx_pstop` when it stops. Raise-and-change platforms play
//!   `sfx_stnmov` instead: once when triggered and every 8 tics on the way up.
//! - `T_VerticalDoor` plays the open/close sounds when a door changes
//!   direction, and a blazing door plays `sfx_bdcls` again when it shuts.
//!
//! Each sector owns at most one sound channel
//! ([`crate::sound_prop::SoundOrigin::Sector`]), so the `stnmov` loop restarts
//! rather than stacking and `pstop` cuts off the last `stnmov`.

use crate::sound_prop::{SectorId, SoundRequest};
use crate::state::{CeilingType, GameState};
use doom_map::Level;
use doom_types::sfx::SfxId;

/// Vanilla `!(leveltime & 7)`: whether a moving plane plays `sfx_stnmov` on
/// the tic that runs at `level_time`.
///
/// `level_time` is the count of tics already run on the level; movers tick
/// before it is incremented, as in vanilla `P_Ticker`. The Verus lemma
/// `lemma_stnmov_every_eighth_tic` proves the multiple-of-8 test equal to
/// vanilla's bit test.
///
/// ```
/// use doom_game::mover_sound::stnmov_due;
///
/// assert!(stnmov_due(0));
/// assert!(!stnmov_due(7));
/// assert!(stnmov_due(8));
/// ```
#[must_use]
pub const fn stnmov_due(level_time: u32) -> bool {
    level_time.is_multiple_of(8)
}

/// Whether a ceiling of this type plays no `sfx_stnmov` while it moves.
///
/// Only vanilla `silentCrushAndRaise` (line 141) is silent.
#[must_use]
pub const fn ceiling_is_silent(ceiling_type: CeilingType) -> bool {
    matches!(ceiling_type, CeilingType::SilentCrush)
}

/// The sound a ceiling plays when it reaches either end of its stroke, if any.
///
/// Vanilla `T_MoveCeiling` plays `sfx_pstop` there only for the silent
/// crusher; every other ceiling arrives without a sound.
#[must_use]
pub const fn ceiling_stop_sfx(ceiling_type: CeilingType) -> Option<SfxId> {
    if ceiling_is_silent(ceiling_type) {
        Some(SfxId::PSTOP)
    } else {
        None
    }
}

/// Vanilla `S_StartSound(&sec->soundorg, sfx)`: queue `sfx` from the sound
/// origin of `level.sectors[sector_idx]`.
pub fn start_sector_sound(gs: &mut GameState, level: &Level, sector_idx: usize, sfx: SfxId) {
    if sfx == SfxId::NONE {
        return;
    }
    let (x, y) = crate::specials::sector_sound_origin(level, sector_idx);
    gs.sound.sound_queue.push(SoundRequest::SectorSfx(
        sfx,
        SectorId::from_index(sector_idx),
        x,
        y,
    ));
}

/// Queue `sfx_stnmov` from a moving plane when the tic is due.
pub fn plane_move_sound(gs: &mut GameState, level: &Level, sector_idx: usize) {
    if stnmov_due(gs.stats.level_time) {
        start_sector_sound(gs, level, sector_idx, SfxId::STNMOV);
    }
}

#[cfg(test)]
#[path = "mover_sound_tests.rs"]
mod tests;
