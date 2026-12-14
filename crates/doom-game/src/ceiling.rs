//! Ceiling movers and crushers: a port of vanilla `p_ceilng.c`.
//!
//! - [`ev_do_ceiling`] (`EV_DoCeiling`) starts a ceiling on every free sector
//!   with the line's tag. The three crusher kinds first restart any ceiling
//!   with that tag that a stop line put in stasis
//!   ([`activate_in_stasis_ceiling`], `P_ActivateInStasisCeiling`).
//! - [`ev_ceiling_crush_stop`] (`EV_CeilingCrushStop`, lines 57 and 74) puts
//!   every moving ceiling with the tag in stasis. The ceiling keeps its
//!   sector, so nothing else can start there.
//! - [`t_move_ceiling`] (`T_MoveCeiling`) moves a ceiling one step through
//!   [`crate::plane::t_move_plane`]. A crushing ceiling keeps lowering into a
//!   live thing that does not fit, and `P_ChangeSector` deals 10 damage every
//!   4 tics, gibs corpses and removes dropped items. `crushAndRaise`,
//!   `silentCrushAndRaise` and `lowerAndCrush` slow to `CEILSPEED / 8` from
//!   the first tic something does not fit until the bottom of the stroke;
//!   `fastCrushAndRaise` never slows down. `lowerAndCrush` does not crush at
//!   all: it stalls on a live thing.
//! - Sounds: every ceiling except the silent crusher plays `sfx_stnmov` every
//!   8 tics while it moves; only the silent crusher plays `sfx_pstop`, at
//!   each end of its stroke.
//!
//! Vanilla's `activeceilings[MAXCEILINGS]` cap of 30 is not modelled: in
//! vanilla a 31st ceiling still moves but can never be stopped or removed.

use crate::plane::{PlaneResult, Surface, t_move_plane};
use crate::state::{CeilingMover, CeilingType, GameState, MoveDirection};
use doom_map::Level;
use doom_types::sfx::SfxId;
use doom_types::{FIXED_ONE, Fixed16_16};

/// Vanilla `CEILSPEED`: one map unit per tic.
pub const CEILSPEED: Fixed16_16 = FIXED_ONE;

/// Vanilla `CEILSPEED / 8`: the speed of a crusher that is crushing.
pub const CEILSPEED_CRUSHING: Fixed16_16 = Fixed16_16::from_raw(CEILSPEED.raw() / 8);

/// Whether `kind` restarts ceilings in stasis when triggered (vanilla's
/// `P_ActivateInStasisCeiling` call in `EV_DoCeiling`).
#[must_use]
pub const fn restarts_stasis(kind: CeilingType) -> bool {
    matches!(
        kind,
        CeilingType::FastCrushAndRaise | CeilingType::SilentCrush | CeilingType::CrushAndRaise
    )
}

/// Whether a `crushed` step slows `kind` to [`CEILSPEED_CRUSHING`].
#[must_use]
pub const fn slows_when_crushing(kind: CeilingType) -> bool {
    matches!(
        kind,
        CeilingType::SilentCrush | CeilingType::CrushAndRaise | CeilingType::LowerAndCrush
    )
}

/// Vanilla `P_FindHighestCeilingSurrounding`: the highest ceiling of the
/// sectors next to `sector_index`, but never below 0 (vanilla starts its
/// search at height 0).
#[must_use]
pub fn highest_ceiling_surrounding(level: &Level, sector_index: usize) -> Fixed16_16 {
    let mut height = Fixed16_16::ZERO;
    for line in &level.linedefs {
        let side_sector = |side: u16| {
            (side != doom_map::SIDEDEF_NONE)
                .then(|| level.sidedefs.get(usize::from(side)))
                .flatten()
                .map(|sd| usize::from(sd.sector))
        };
        let (front, back) = (
            side_sector(line.right_sidedef),
            side_sector(line.left_sidedef),
        );
        let other = match (front, back) {
            (Some(f), Some(b)) if f == sector_index => b,
            (Some(f), Some(b)) if b == sector_index => f,
            _ => continue,
        };
        if let Some(s) = level.sectors.get(other) {
            height = height.max(s.ceil_height);
        }
    }
    height
}

/// The mover vanilla `EV_DoCeiling` builds for `kind` on `sector_index`.
///
/// # Panics
///
/// Never: callers pass an index from `level.sectors`.
fn new_ceiling(level: &Level, sector_index: usize, kind: CeilingType) -> CeilingMover {
    let sec = &level.sectors[sector_index];
    let mut c = CeilingMover {
        sector_index,
        ceiling_type: kind,
        top_height: sec.ceil_height,
        bottom_height: sec.floor_height + Fixed16_16::from_int(8),
        speed: CEILSPEED,
        crush: false,
        direction: MoveDirection::Down,
        in_stasis: false,
        tag: sec.tag,
    };
    match kind {
        CeilingType::FastCrushAndRaise => {
            c.crush = true;
            c.speed = CEILSPEED + CEILSPEED;
        }
        CeilingType::SilentCrush | CeilingType::CrushAndRaise => c.crush = true,
        CeilingType::LowerAndCrush => {}
        CeilingType::LowerToFloor => c.bottom_height = sec.floor_height,
        CeilingType::RaiseToHighest => {
            c.top_height = highest_ceiling_surrounding(level, sector_index);
            c.direction = MoveDirection::Up;
        }
    }
    c
}

/// Vanilla `EV_DoCeiling`: start a `kind` ceiling on every sector tagged
/// `tag` that has no mover yet. Returns whether one was started (vanilla
/// `rtn`), which decides whether a switch changes its texture.
///
/// The crusher kinds first restart every ceiling with this tag that is in
/// stasis; that alone does not count as starting one.
pub fn ev_do_ceiling(gs: &mut GameState, level: &Level, tag: u16, kind: CeilingType) -> bool {
    if restarts_stasis(kind) {
        activate_in_stasis_ceiling(gs, tag);
    }
    let mut started = false;
    for sector_index in 0..level.sectors.len() {
        if level.sectors[sector_index].tag != tag || gs.movers.sector_has_mover(sector_index) {
            continue;
        }
        started = true;
        let ceiling = new_ceiling(level, sector_index, kind);
        gs.movers.active_ceilings.push(ceiling);
    }
    started
}

/// Vanilla `P_ActivateInStasisCeiling`: restart every ceiling tagged `tag`
/// that is in stasis, in the direction it was moving when stopped.
pub fn activate_in_stasis_ceiling(gs: &mut GameState, tag: u16) {
    for c in &mut gs.movers.active_ceilings {
        if c.tag == tag && c.in_stasis {
            c.in_stasis = false;
        }
    }
}

/// What a ceiling line special does in vanilla `P_CrossSpecialLine` /
/// `P_UseSpecialLine`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CeilingAction {
    /// `EV_DoCeiling(line, kind)`.
    Start(CeilingType),
    /// `EV_CeilingCrushStop(line)`.
    Stop,
}

/// The ceiling action of a vanilla line special, if it is a ceiling line.
///
/// Line 40 also lowers the floor (`EV_DoFloor(line, lowerFloorToLowest)`);
/// only its ceiling half is returned here.
///
/// ```
/// use doom_game::ceiling::{CeilingAction, ceiling_action};
/// use doom_game::state::CeilingType;
///
/// assert_eq!(ceiling_action(6), Some(CeilingAction::Start(CeilingType::FastCrushAndRaise)));
/// assert_eq!(ceiling_action(74), Some(CeilingAction::Stop));
/// assert_eq!(ceiling_action(1), None);
/// ```
#[must_use]
pub const fn ceiling_action(special: u16) -> Option<CeilingAction> {
    use CeilingAction::{Start, Stop};
    Some(match special {
        6 | 77 => Start(CeilingType::FastCrushAndRaise),
        25 | 49 | 73 => Start(CeilingType::CrushAndRaise),
        40 => Start(CeilingType::RaiseToHighest),
        41 | 43 => Start(CeilingType::LowerToFloor),
        44 | 72 => Start(CeilingType::LowerAndCrush),
        141 => Start(CeilingType::SilentCrush),
        57 | 74 => Stop,
        _ => return None,
    })
}

/// Run a [`CeilingAction`] for a line tagged `tag`. Returns vanilla `rtn`.
pub fn do_ceiling_action(
    gs: &mut GameState,
    level: &Level,
    tag: u16,
    action: CeilingAction,
) -> bool {
    match action {
        CeilingAction::Start(kind) => ev_do_ceiling(gs, level, tag, kind),
        CeilingAction::Stop => ev_ceiling_crush_stop(gs, tag),
    }
}

/// Vanilla `EV_CeilingCrushStop` (lines 57, 74): put every moving ceiling
/// tagged `tag` in stasis. Returns whether any was stopped.
///
/// A ceiling already in stasis is left alone, so it still remembers the
/// direction it will restart in.
pub fn ev_ceiling_crush_stop(gs: &mut GameState, tag: u16) -> bool {
    let mut stopped = false;
    for c in &mut gs.movers.active_ceilings {
        if c.tag == tag && !c.in_stasis {
            c.in_stasis = true;
            stopped = true;
        }
    }
    stopped
}

/// Vanilla `T_MoveCeiling`: move `ceiling` one step. Returns `false` when
/// the ceiling is done and must be removed (`P_RemoveActiveCeiling`).
pub fn t_move_ceiling(gs: &mut GameState, level: &mut Level, ceiling: &mut CeilingMover) -> bool {
    if ceiling.in_stasis {
        return true;
    }
    let sector = ceiling.sector_index;
    if sector >= level.sectors.len() {
        return false;
    }
    let kind = ceiling.ceiling_type;
    let silent = crate::mover_sound::ceiling_is_silent(kind);
    let up = ceiling.direction == MoveDirection::Up;
    let (dest, crush) = if up {
        (ceiling.top_height, false)
    } else {
        (ceiling.bottom_height, ceiling.crush)
    };
    let res = t_move_plane(
        gs,
        level,
        sector,
        ceiling.speed,
        dest,
        crush,
        Surface::Ceiling,
        up,
    );
    if !silent {
        crate::mover_sound::plane_move_sound(gs, level, sector);
    }

    match (res, up) {
        (PlaneResult::PastDest, true) => match kind {
            CeilingType::RaiseToHighest => return false,
            CeilingType::SilentCrush => {
                crate::mover_sound::start_sector_sound(gs, level, sector, SfxId::PSTOP);
                ceiling.direction = MoveDirection::Down;
            }
            CeilingType::FastCrushAndRaise | CeilingType::CrushAndRaise => {
                ceiling.direction = MoveDirection::Down;
            }
            CeilingType::LowerToFloor | CeilingType::LowerAndCrush => {}
        },
        (PlaneResult::PastDest, false) => match kind {
            CeilingType::SilentCrush => {
                crate::mover_sound::start_sector_sound(gs, level, sector, SfxId::PSTOP);
                ceiling.speed = CEILSPEED;
                ceiling.direction = MoveDirection::Up;
            }
            CeilingType::CrushAndRaise => {
                ceiling.speed = CEILSPEED;
                ceiling.direction = MoveDirection::Up;
            }
            CeilingType::FastCrushAndRaise => ceiling.direction = MoveDirection::Up,
            CeilingType::LowerAndCrush | CeilingType::LowerToFloor => return false,
            CeilingType::RaiseToHighest => {}
        },
        (PlaneResult::Crushed, false) if slows_when_crushing(kind) => {
            ceiling.speed = CEILSPEED_CRUSHING;
        }
        _ => {}
    }
    true
}

/// Run [`t_move_ceiling`] on every active ceiling, in creation order, and
/// drop the ones that finished.
pub fn tick_ceilings(gs: &mut GameState, level: &mut Level) {
    let mut ceilings = core::mem::take(&mut gs.movers.active_ceilings);
    ceilings.retain_mut(|c| t_move_ceiling(gs, level, c));
    // Keep anything started while the ceilings moved (after the old ones).
    ceilings.append(&mut gs.movers.active_ceilings);
    gs.movers.active_ceilings = ceilings;
}

#[cfg(test)]
#[path = "ceiling_tests.rs"]
mod tests;
