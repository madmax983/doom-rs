//! The player's eye height: vanilla `P_CalcHeight`, the hard-landing squat
//! from `P_ZMovement`, and the death view from `P_DeathThink`.
//!
//! Vanilla keeps three numbers on `player_t`:
//!
//! - `viewheight`: eye height above the player's feet, normally
//!   [`VIEWHEIGHT`] (41 units). A hard landing or a step up pushes it down.
//! - `deltaviewheight`: how fast `viewheight` moves back. It grows by a
//!   quarter unit every tic until the view is back at [`VIEWHEIGHT`].
//! - `viewz`: the absolute eye height the renderer draws from,
//!   `mo->z + viewheight + bob`, clamped 4 units under the ceiling.
//!
//! None of these feed back into the playsim (shots start from `mo->z`), so
//! they never touch demo sync.

use crate::state::GameState;
use doom_types::Fixed16_16;
use doom_types::sfx::SfxId;

/// One map unit in 16.16 fixed point (`FRACUNIT`).
const FRACUNIT: i32 = 1 << 16;

/// Shift from a fine-angle index (0..8191) to a 32-bit BAM angle.
const FINE_TO_BAM_SHIFT: u32 = 19;

/// Vanilla `VIEWHEIGHT`: a standing player's eye height above the floor.
pub const VIEWHEIGHT: Fixed16_16 = Fixed16_16::from_int(41);

/// Lowest `viewheight` a living player squats to (`VIEWHEIGHT/2`).
pub const MIN_VIEWHEIGHT: Fixed16_16 = Fixed16_16::from_raw(VIEWHEIGHT.raw() / 2);

/// `viewheight` a dead player's view sinks to (`P_DeathThink`: `6*FRACUNIT`).
pub const DEAD_VIEWHEIGHT: Fixed16_16 = Fixed16_16::from_int(6);

/// Vanilla `MAXBOB`: the largest bob amplitude (16 units).
pub const MAXBOB: i32 = 0x0010_0000;

/// A fall faster than this (`GRAVITY*8`, 8 units per tic) squats the view and
/// makes the player grunt.
pub const HARD_LANDING_SPEED: Fixed16_16 = Fixed16_16::from_int(8);

/// Vanilla `player->bob`: `(momx² + momy²) / 4`, capped at [`MAXBOB`].
#[must_use]
pub fn bob_amplitude(momx: Fixed16_16, momy: Fixed16_16) -> i32 {
    let (x, y) = (momx.raw(), momy.raw());
    let bob = crate::geom::fixed_mul(x, x).wrapping_add(crate::geom::fixed_mul(y, y)) >> 2;
    bob.min(MAXBOB)
}

/// One tic of a living player's `viewheight` recovery (vanilla `P_CalcHeight`,
/// `PST_LIVE` branch), on raw 16.16 values. Returns the new
/// `(viewheight, deltaviewheight)`.
///
/// The view moves by `delta`, is held between [`MIN_VIEWHEIGHT`] and
/// [`VIEWHEIGHT`], and `delta` grows by a quarter unit per tic, so a squat
/// always springs back. The Verus lemmas `lemma_viewheight_bounded` and
/// `lemma_viewheight_delta_rises` prove both.
///
/// ```
/// use doom_game::player_view::{VIEWHEIGHT, move_viewheight};
///
/// // A standing view with no delta stays put.
/// assert_eq!(move_viewheight(VIEWHEIGHT.raw(), 0), (VIEWHEIGHT.raw(), 0));
/// ```
#[must_use]
pub const fn move_viewheight(viewheight: i32, delta: i32) -> (i32, i32) {
    let mut vh = viewheight.saturating_add(delta);
    let mut d = delta;
    if vh > VIEWHEIGHT.raw() {
        vh = VIEWHEIGHT.raw();
        d = 0;
    }
    if vh < MIN_VIEWHEIGHT.raw() {
        vh = MIN_VIEWHEIGHT.raw();
        if d <= 0 {
            d = 1;
        }
    }
    if d != 0 {
        d = d.saturating_add(FRACUNIT / 4);
        if d == 0 {
            d = 1;
        }
    }
    (vh, d)
}

/// The view squat for landing at `momz` (vanilla `P_ZMovement`): a fall
/// faster than [`HARD_LANDING_SPEED`] sets `deltaviewheight = momz >> 3`.
///
/// ```
/// use doom_game::player_view::landing_squat;
/// use doom_types::Fixed16_16;
///
/// assert_eq!(landing_squat(Fixed16_16::from_int(-8)), None);
/// assert_eq!(
///     landing_squat(Fixed16_16::from_int(-16)),
///     Some(Fixed16_16::from_int(-2))
/// );
/// ```
#[must_use]
pub const fn landing_squat(momz: Fixed16_16) -> Option<Fixed16_16> {
    if momz.raw() < -HARD_LANDING_SPEED.raw() {
        Some(Fixed16_16::from_raw(momz.raw() >> 3))
    } else {
        None
    }
}

/// One tic of a dead player's view sinking to [`DEAD_VIEWHEIGHT`]
/// (vanilla `P_DeathThink`): one unit per tic.
#[must_use]
pub fn sink_dead_viewheight(viewheight: Fixed16_16) -> Fixed16_16 {
    let vh = if viewheight > DEAD_VIEWHEIGHT {
        viewheight - Fixed16_16::from_int(1)
    } else {
        viewheight
    };
    vh.max(DEAD_VIEWHEIGHT)
}

/// Reset the view for a freshly spawned player standing at `z` (vanilla
/// `P_SpawnPlayer`: `viewheight = VIEWHEIGHT`).
pub fn reset_view(gs: &mut GameState, z: Fixed16_16) {
    let dead = gs.player.is_dead();
    let p = &mut gs.player;
    p.viewheight = if dead { DEAD_VIEWHEIGHT } else { VIEWHEIGHT };
    p.deltaviewheight = Fixed16_16::ZERO;
    p.viewz = z + p.viewheight;
}

/// Vanilla `P_CalcHeight`: recompute `player->bob` and the eye height
/// `viewz` for this tic.
///
/// Reads [`PlayerState::onground`](crate::player::PlayerState::onground),
/// which is stale while a teleport freezes the player; `ceilingz` is the
/// ceiling over the player (`None` without a level). A living player's `viewheight` recovers from a squat; a dead
/// player's is left to [`sink_dead_viewheight`].
pub fn calc_height(gs: &mut GameState, ceilingz: Option<Fixed16_16>) {
    let Some(mo) = gs.mobjslab.get(gs.player.handle) else {
        return;
    };
    let (z, momx, momy) = (mo.z, mo.momx, mo.momy);
    gs.player.bob = bob_amplitude(momx, momy);

    if !gs.player.onground {
        // Vanilla computes a clamped `z + VIEWHEIGHT` here and then
        // overwrites it: an airborne view is just `z + viewheight`.
        gs.player.viewz = z + gs.player.viewheight;
        return;
    }

    // angle = (FINEANGLES/20 * leveltime) & FINEMASK, as a fine-angle index.
    let fine = 409u32.wrapping_mul(gs.stats.level_time) & 8191;
    let bob = crate::geom::fixed_mul(
        gs.player.bob / 2,
        crate::geom::fine_sine(fine << FINE_TO_BAM_SHIFT),
    );

    if !gs.player.is_dead() {
        let (vh, d) = move_viewheight(gs.player.viewheight.raw(), gs.player.deltaviewheight.raw());
        gs.player.viewheight = Fixed16_16::from_raw(vh);
        gs.player.deltaviewheight = Fixed16_16::from_raw(d);
    }

    let mut viewz = z + gs.player.viewheight + Fixed16_16::from_raw(bob);
    if let Some(ceil) = ceilingz {
        viewz = viewz.min(ceil - Fixed16_16::from_int(4));
    }
    gs.player.viewz = viewz;
}

/// Vanilla `P_ZMovement`'s smooth step-up: a player whose feet are below the
/// floor they just stepped onto lowers `viewheight` by the step and eases
/// back up over the next tics.
pub fn step_up(gs: &mut GameState, z: Fixed16_16, floorz: Fixed16_16) {
    if z >= floorz {
        return;
    }
    let p = &mut gs.player;
    p.viewheight -= floorz - z;
    p.deltaviewheight = Fixed16_16::from_raw((VIEWHEIGHT - p.viewheight).raw() >> 3);
}

/// Vanilla `P_ZMovement` landing: a player hitting the floor at `momz`
/// faster than [`HARD_LANDING_SPEED`] squats and grunts (`sfx_oof`).
pub fn land(gs: &mut GameState, momz: Fixed16_16) {
    if let Some(delta) = landing_squat(momz) {
        gs.player.deltaviewheight = delta;
        crate::sound_prop::start_sound(gs, gs.player.handle, SfxId::OOF);
    }
}

#[cfg(test)]
#[path = "player_view_tests.rs"]
mod tests;
