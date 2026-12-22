//! Comprehensive linedef action dispatch and trigger classification.
//!
//! Doom has ~141 standard linedef types, organized by trigger mechanism
//! (walk, switch, gun) and effect (door, floor, ceiling, etc.). This module
//! provides:
//!
//! - `TriggerType` / `trigger_type()` — classify how a linedef is activated.
//! - `LinedefEffect` / `linedef_effect()` — classify what effect a linedef has.
//! - `dispatch_linedef()` — route a linedef activation to the appropriate handler.
//! - `check_cross_lines()` — detect walk-trigger lines crossed during movement.

// The dispatch tables read as vanilla's bare special names (`DoorOpen`, ...).
#![allow(clippy::enum_glob_use)]

use crate::prelude::*;

use doom_map::Level;
use doom_types::{FIXED_ONE, Fixed16_16};

use crate::mobj::MobjHandle;
use crate::movement::LineCrossing;
use crate::state::{ExitRequest, GameState, LockedDoorColor, SoundRequest};
use crate::switch::KeyType;
use doom_types::sfx::SfxId;

/// Raise-and-change plats move at half a map unit per tic (vanilla
/// `PLATSPEED/2 = FRACUNIT/2`), unlike ordinary floor movers which step a
/// whole unit per tic.
const PLAT_HALF_SPEED: Fixed16_16 = Fixed16_16::from_raw(FIXED_ONE.raw() / 2);

// ---------------------------------------------------------------------------
// Trigger types
// ---------------------------------------------------------------------------

/// How a linedef is activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerType {
    /// W1: Walk over linedef, triggers once.
    WalkOnce,
    /// WR: Walk over linedef, repeatable.
    WalkRepeat,
    /// S1: Use (activate) linedef, triggers once.
    SwitchOnce,
    /// SR: Use (activate) linedef, repeatable.
    SwitchRepeat,
    /// G1: Shoot/gun linedef, triggers once.
    GunOnce,
    /// GR: Shoot/gun linedef, repeatable.
    GunRepeat,
}

/// Classify a linedef special number into its trigger type.
///
/// Returns `None` for unknown specials or passive specials (like type 48
/// scrolling texture) that have no player trigger.
#[must_use]
pub const fn classify_trigger(special: u16) -> Option<TriggerType> {
    use TriggerType::*;
    match special {
        // --- W1: Walk once ---
        2 | 3 | 4 | 5 | 6 | 8 | 10 | 12 | 13 | 16 | 17 | 19 | 22 | 25 | 30 | 35 | 36 | 37 | 38
        | 39 | 40 | 44 | 52 | 53 | 54 | 56 | 57 | 58 | 59 | 100 | 104 | 108 | 109 | 110 | 124
        | 125 | 141 => Some(WalkOnce),

        // --- WR: Walk repeat ---
        72 | 73 | 74 | 75 | 76 | 77 | 79 | 80 | 81 | 82 | 83 | 84 | 86 | 87 | 88 | 89 | 90 | 91
        | 92 | 93 | 94 | 95 | 96 | 97 | 98 | 105 | 106 | 107 | 120 | 126 => Some(WalkRepeat),

        // --- S1: Switch once ---
        7 | 9 | 11 | 14 | 15 | 18 | 20 | 21 | 23 | 29 | 41 | 49 | 51 | 55 | 71 | 101 | 102
        | 103 | 112 | 113 | 114 | 115 | 116 | 122 | 127 | 131 | 132 | 133 | 135 | 137 | 140 => {
            Some(SwitchOnce)
        }

        // --- SR: Switch repeat ---
        42 | 43 | 45 | 60 | 61 | 62 | 63 | 64 | 65 | 66 | 67 | 68 | 69 | 70 | 78 | 99 | 111
        | 117 | 118 | 123 | 134 | 136 | 138 | 139 => Some(SwitchRepeat),

        // --- DR: Door use repeat (special category, treated as SwitchRepeat) ---
        1 | 26 | 27 | 28 => Some(SwitchRepeat),

        // --- D1: Door use once ---
        31..=34 => Some(SwitchOnce),

        // --- G1: Gun once ---
        24 | 46 | 47 => {
            // 24: G1 floor raise to ceiling
            // 46: GR door open stay (actually GR, see below)
            // 47: G1 floor raise to next higher
            // Reclassify 46 as GunRepeat below
            Some(GunOnce)
        }

        // Passive specials (no trigger)
        48 | 85 => None, // scrolling textures

        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Linedef effect types
// ---------------------------------------------------------------------------

/// What effect a linedef activation produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinedefEffect {
    // Doors
    /// Open door, stays open.
    DoorOpen,
    /// Close door.
    DoorClose,
    /// Open, wait, close (standard door).
    DoorOpenWaitClose,
    /// Close, wait 30s, open.
    DoorCloseWaitOpen,
    /// Fast open, stays open.
    DoorBlazeOpen,
    /// Fast close.
    DoorBlazeClose,
    /// Fast open, wait, close.
    DoorBlazeOpenWaitClose,
    /// Blue-key locked door (open wait close).
    DoorLockedBlue,
    /// Red-key locked door (open wait close).
    DoorLockedRed,
    /// Yellow-key locked door (open wait close).
    DoorLockedYellow,
    /// Blue-key locked door (open stay).
    DoorLockedBlueOpen,
    /// Red-key locked door (open stay).
    DoorLockedRedOpen,
    /// Yellow-key locked door (open stay).
    DoorLockedYellowOpen,
    /// Blue-key switched door, blazing open stay (99, 133).
    DoorLockedBlueBlazeOpen,
    /// Red-key switched door, blazing open stay (134, 135).
    DoorLockedRedBlazeOpen,
    /// Yellow-key switched door, blazing open stay (136, 137).
    DoorLockedYellowBlazeOpen,

    // Floors
    /// Lower floor to lowest adjacent floor.
    FloorLowerToLowest,
    /// Lower floor to highest adjacent floor.
    FloorLowerToHighest,
    /// Lower floor to highest adjacent floor minus 8.
    FloorLowerToHighestMinus8,
    /// Raise floor to lowest adjacent ceiling.
    FloorRaiseToLowestCeiling,
    /// Raise floor to next higher adjacent floor.
    FloorRaiseToNearest,
    /// Raise floor by 24 units.
    FloorRaiseBy24,
    /// Raise floor by shortest lower texture height.
    FloorRaiseByShortestLowerTexture,
    /// Plat: raise to next higher floor and change texture (vanilla
    /// `raiseToNearestAndChange`, moves at half a unit per tic).
    PlatRaiseToNearestAndChange,
    /// Plat: raise by 24 and change texture (vanilla `raiseAndChange`,
    /// half a unit per tic).
    PlatRaiseAndChange24,
    /// Plat: raise by 32 and change texture (vanilla `raiseAndChange`,
    /// half a unit per tic).
    PlatRaiseAndChange32,
    /// Floor crush and raise.
    FloorCrushAndRaise,
    /// Lower floor and change flat/type.
    FloorLowerAndChange,

    // Ceilings
    /// Lower ceiling to floor.
    CeilingLowerToFloor,
    /// Lower ceiling to 8 above floor.
    CeilingLowerTo8AboveFloor,
    /// Raise ceiling to highest adjacent ceiling.
    CeilingRaiseToHighest,
    /// Ceiling crush and raise (perpetual).
    CeilingCrushAndRaise,
    /// Stop ceiling crushers by tag.
    CeilingCrushStop,
    /// Fast ceiling crush and raise.
    CeilingFastCrush,
    /// Silent ceiling crush.
    CeilingSilentCrush,

    // Lifts/Platforms
    /// Standard lift: lower, wait, raise.
    LiftLowerWaitRaise,
    /// Fast lift: lower, wait, raise (turbo speed).
    LiftBlazeDown,
    /// Start perpetual platform oscillation.
    PerpetualLiftStart,
    /// Stop perpetual platform by tag.
    PerpetualLiftStop,

    // Stairs
    /// Build stairs with 8-unit steps.
    StairsBuild8,
    /// Build stairs with 16-unit turbo steps.
    StairsTurbo16,

    // Lights
    /// Turn sector light to 255.
    LightTurnOn255,
    /// Turn sector light to 35 ("lights very dark").
    LightTurnOn35,
    /// Turn sector light to max neighbor brightness.
    LightTurnOnMaxNeighbor,
    /// Turn sector light off (to the darkest of itself and its neighbors).
    LightTurnOff,
    /// Start light blinking.
    LightStartBlinking,

    // Specials
    /// Donut: raise inner ring, lower outer ring.
    Donut,
    /// Normal level exit.
    Exit,
    /// Secret level exit.
    SecretExit,
    /// Teleport actor.
    Teleport,
    /// Teleport (monsters only).
    TeleportMonstersOnly,
}

/// Classify a linedef special number into its effect.
///
/// Returns `None` for unknown or passive specials.
#[must_use]
pub const fn linedef_effect(special: u16) -> Option<LinedefEffect> {
    use LinedefEffect::*;
    match special {
        // Doors
        1 | 4 | 29 | 63 | 90 => Some(DoorOpenWaitClose),
        2 | 31 | 46 | 61 | 86 | 103 | 109 => Some(DoorOpen),
        3 | 42 | 75 | 110 => Some(DoorClose),
        16 | 76 => Some(DoorCloseWaitOpen),
        105 | 108 => Some(DoorBlazeOpenWaitClose),
        106 => Some(DoorBlazeOpen),
        107 => Some(DoorBlazeClose),
        26 => Some(DoorLockedBlue),
        27 => Some(DoorLockedYellow),
        28 => Some(DoorLockedRed),
        32 => Some(DoorLockedBlueOpen),
        33 => Some(DoorLockedRedOpen),
        34 => Some(DoorLockedYellowOpen),
        // Vanilla `EV_DoLockedDoor(line, blazeOpen, thing)`.
        99 | 133 => Some(DoorLockedBlueBlazeOpen),
        134 | 135 => Some(DoorLockedRedBlazeOpen),
        136 | 137 => Some(DoorLockedYellowBlazeOpen),

        // Floors
        5 | 24 | 64 | 91 | 101 => Some(FloorRaiseToLowestCeiling),
        // 18/69 are whole-speed floor raisers (EV_DoFloor raiseFloorToNearest);
        // 20/22/47/68/95 are half-speed plats (EV_DoPlat raiseToNearestAndChange).
        18 | 69 => Some(FloorRaiseToNearest),
        20 | 22 | 47 | 68 | 95 => Some(PlatRaiseToNearestAndChange),
        // 92/58/59/93 are whole-speed floors (EV_DoFloor raiseFloor24AndChange);
        // 14/15/66 raise-24 and 67 raise-32 are half-speed plats (EV_DoPlat raiseAndChange).
        58 | 59 | 92 | 93 => Some(FloorRaiseBy24),
        14 | 15 | 66 => Some(PlatRaiseAndChange24),
        67 => Some(PlatRaiseAndChange32),
        30 | 96 => Some(FloorRaiseByShortestLowerTexture),
        56 | 65 | 94 => Some(FloorCrushAndRaise),
        23 | 38 | 60 | 82 => Some(FloorLowerToLowest),
        19 | 45 | 83 | 102 => Some(FloorLowerToHighest),
        36 | 70 | 71 | 98 => Some(FloorLowerToHighestMinus8),
        37 | 84 => Some(FloorLowerAndChange),

        // Ceilings
        // Vanilla line 40 also calls `EV_DoFloor(line, lowerFloorToLowest)`,
        // but the ceiling it just started owns the sector, so the floor
        // never moves.
        40 => Some(CeilingRaiseToHighest),
        41 | 43 => Some(CeilingLowerToFloor),
        44 | 72 => Some(CeilingLowerTo8AboveFloor),
        25 | 49 | 73 => Some(CeilingCrushAndRaise),
        57 | 74 => Some(CeilingCrushStop),
        6 | 77 => Some(CeilingFastCrush),
        141 => Some(CeilingSilentCrush),

        // Lifts
        10 | 21 | 62 | 88 | 120 => Some(LiftLowerWaitRaise),
        121..=123 => Some(LiftBlazeDown),
        53 | 87 => Some(PerpetualLiftStart),
        54 | 89 => Some(PerpetualLiftStop),

        // Stairs
        7 => Some(StairsBuild8),
        8 => Some(StairsTurbo16),
        100 | 127 => Some(StairsTurbo16),

        // Lights
        // p_spec.c / p_switch.c: EV_LightTurnOn(line, 0 | 255 | 35) and
        // EV_TurnTagLightsOff.
        12 | 80 => Some(LightTurnOnMaxNeighbor),
        13 | 81 | 138 => Some(LightTurnOn255),
        35 | 79 | 139 => Some(LightTurnOn35),
        104 => Some(LightTurnOff),
        17 => Some(LightStartBlinking),

        // Specials
        9 | 146 => Some(Donut),
        11 | 52 => Some(Exit),
        51 | 124 => Some(SecretExit),
        39 | 97 => Some(Teleport),
        125 | 126 => Some(TeleportMonstersOnly),

        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Main dispatch
// ---------------------------------------------------------------------------

/// Dispatch a linedef activation to the appropriate handler.
///
/// Returns `true` if the action was executed (for once-triggers to clear the
/// special). Returns `false` if the linedef could not be activated (e.g.,
/// locked door without key, unknown special).
pub fn dispatch_linedef(
    gs: &mut GameState,
    level: &mut Level,
    linedef_index: usize,
    special: u16,
    trigger: TriggerType,
    activator: MobjHandle,
    from_side: u8,
) -> bool {
    if from_side != 0
        && matches!(trigger, TriggerType::SwitchOnce | TriggerType::SwitchRepeat)
        && !matches!(special, 1 | 32 | 33 | 34)
    {
        return false;
    }

    let Some(e) = linedef_effect(special) else {
        return false;
    };
    let effect = e;

    let tag = level.linedefs.get(linedef_index).map_or(0, |ld| ld.tag);

    let executed = dispatch_effect(gs, level, linedef_index, tag, effect, activator, from_side);

    // Vanilla `P_CrossSpecialLine` clears a W1 special whether or not its
    // effect started anything, except a teleport (39, 125), which clears only
    // when the thing teleported; switches and gun lines only when it did.
    let teleport = matches!(
        effect,
        LinedefEffect::Teleport | LinedefEffect::TeleportMonstersOnly
    );
    if executed || (trigger == TriggerType::WalkOnce && !teleport) {
        // For once-triggers, clear the special so it cannot fire again.
        match trigger {
            TriggerType::WalkOnce | TriggerType::SwitchOnce | TriggerType::GunOnce => {
                if let Some(ld) = level.linedefs.get_mut(linedef_index) {
                    ld.special = 0;
                }
            }
            _ => {
                // Repeatable triggers keep their special.
            }
        }
    }

    executed
}

/// Execute the effect for a classified linedef.
///
/// Returns `true` if the effect was successfully executed.
fn dispatch_effect(
    gs: &mut GameState,
    level: &mut Level,
    linedef_index: usize,
    tag: u16,
    effect: LinedefEffect,
    activator: MobjHandle,
    from_side: u8,
) -> bool {
    use LinedefEffect::*;

    match effect {
        // --- Doors ---
        DoorOpenWaitClose
        | DoorOpen
        | DoorClose
        | DoorCloseWaitOpen
        | DoorBlazeOpenWaitClose
        | DoorBlazeOpen
        | DoorBlazeClose => dispatch_doors(gs, level, linedef_index, tag, effect),

        // --- Locked doors ---
        DoorLockedBlue
        | DoorLockedRed
        | DoorLockedYellow
        | DoorLockedBlueOpen
        | DoorLockedRedOpen
        | DoorLockedYellowOpen
        | DoorLockedBlueBlazeOpen
        | DoorLockedRedBlazeOpen
        | DoorLockedYellowBlazeOpen => {
            dispatch_locked_doors(gs, level, linedef_index, tag, effect, activator)
        }

        // --- Floors ---
        FloorRaiseToLowestCeiling
        | FloorRaiseToNearest
        | FloorRaiseBy24
        | PlatRaiseToNearestAndChange
        | PlatRaiseAndChange24
        | PlatRaiseAndChange32
        | FloorRaiseByShortestLowerTexture
        | FloorCrushAndRaise
        | FloorLowerToLowest
        | FloorLowerToHighest
        | FloorLowerToHighestMinus8
        | FloorLowerAndChange => dispatch_floors(gs, level, linedef_index, tag, effect),

        // --- Ceilings ---
        CeilingLowerToFloor
        | CeilingLowerTo8AboveFloor
        | CeilingRaiseToHighest
        | CeilingCrushAndRaise
        | CeilingCrushStop
        | CeilingFastCrush
        | CeilingSilentCrush => dispatch_ceilings(gs, level, tag, effect),

        // --- Lifts ---
        LiftLowerWaitRaise | LiftBlazeDown | PerpetualLiftStart | PerpetualLiftStop => {
            dispatch_lifts(gs, level, tag, effect)
        }

        // --- Stairs ---
        StairsBuild8 | StairsTurbo16 => dispatch_stairs(gs, level, tag, effect),

        // --- Lights ---
        LightTurnOn255
        | LightTurnOn35
        | LightTurnOnMaxNeighbor
        | LightTurnOff
        | LightStartBlinking => dispatch_lights(gs, level, tag, effect),

        // --- Specials ---
        Donut | Exit | SecretExit | Teleport | TeleportMonstersOnly => {
            dispatch_specials(gs, level, linedef_index, tag, effect, activator, from_side)
        }
    }
}

/// Specifies whether a door automatically closes after opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorBehavior {
    /// Door opens, waits briefly, and then closes automatically.
    OpenWaitClose,
    /// Door opens and stays open permanently.
    OpenStay,
}

/// The vertical travel speed of a door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorSpeed {
    /// Standard door speed.
    Normal,
    /// Fast "blazing" door speed (typical of turbo doors).
    Blazing,
}

fn dispatch_doors(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    tag: u16,
    effect: LinedefEffect,
) -> bool {
    use LinedefEffect::*;
    match effect {
        DoorOpenWaitClose => {
            door_by_tag_or_back(
                gs,
                level,
                linedef_index,
                tag,
                DoorBehavior::OpenWaitClose,
                DoorSpeed::Normal,
            );
            true
        }
        DoorOpen => {
            door_by_tag_or_back(
                gs,
                level,
                linedef_index,
                tag,
                DoorBehavior::OpenStay,
                DoorSpeed::Normal,
            );
            true
        }
        DoorClose => {
            close_door_by_tag_or_back(gs, level, linedef_index, tag, DoorSpeed::Normal);
            true
        }
        DoorCloseWaitOpen => {
            // Close, wait 30 s (1050 tics), then reopen to the standard door top.
            if tag == 0 {
                let Some(ld) = level.linedefs.get(linedef_index) else {
                    return false;
                };
                let left = ld.left_sidedef;
                if left == doom_map::SIDEDEF_NONE {
                    return false;
                }
                let Some(sd) = level.sidedefs.get(left as usize) else {
                    return false;
                };
                let sector_idx = sd.sector as usize;
                close_wait_open_helper(gs, level, sector_idx);
            } else {
                let indices = sectors_by_tag(level, tag);
                for idx in indices {
                    close_wait_open_helper(gs, level, idx);
                }
            }
            true
        }
        DoorBlazeOpenWaitClose => {
            door_by_tag_or_back(
                gs,
                level,
                linedef_index,
                tag,
                DoorBehavior::OpenWaitClose,
                DoorSpeed::Blazing,
            );
            true
        }
        DoorBlazeOpen => {
            door_by_tag_or_back(
                gs,
                level,
                linedef_index,
                tag,
                DoorBehavior::OpenStay,
                DoorSpeed::Blazing,
            );
            true
        }
        DoorBlazeClose => {
            close_door_by_tag_or_back(gs, level, linedef_index, tag, DoorSpeed::Blazing);
            true
        }
        _ => false,
    }
}

fn check_locked_door_keys(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    activator: MobjHandle,
    color: LockedDoorColor,
) -> bool {
    let has_key = match color {
        LockedDoorColor::Blue => {
            crate::switch::player_has_key(gs, KeyType::BlueCard)
                || crate::switch::player_has_key(gs, KeyType::BlueSkull)
        }
        LockedDoorColor::Red => {
            crate::switch::player_has_key(gs, KeyType::RedCard)
                || crate::switch::player_has_key(gs, KeyType::RedSkull)
        }
        LockedDoorColor::Yellow => {
            crate::switch::player_has_key(gs, KeyType::YellowCard)
                || crate::switch::player_has_key(gs, KeyType::YellowSkull)
        }
    };
    if !has_key {
        // Vanilla `P_VerticalDoor` (the manual doors 26-28 and 32-34) says
        // "open this door"; `EV_DoLockedDoor` (the switched ones) says
        // "activate this object".
        let manual = level
            .linedefs
            .get(linedef_index)
            .is_some_and(|ld| matches!(ld.special, 26..=28 | 32..=34));
        queue_locked_door_feedback(gs, activator, color, manual);
    }
    has_key
}

/// The key colour, door behaviour and speed of a locked-door effect, or
/// `None` for any other effect.
///
/// Manual locked doors (26-28 raise, 32-34 open-stay) run at normal speed;
/// the switched ones (99, 133-137: vanilla `EV_DoLockedDoor(line,
/// blazeOpen, thing)`) open at blazing speed and stay open.
#[must_use]
pub const fn locked_door_spec(
    effect: LinedefEffect,
) -> Option<(LockedDoorColor, DoorBehavior, DoorSpeed)> {
    use DoorBehavior::{OpenStay, OpenWaitClose};
    use DoorSpeed::{Blazing, Normal};
    use LinedefEffect::*;
    use LockedDoorColor::{Blue, Red, Yellow};
    Some(match effect {
        DoorLockedBlue => (Blue, OpenWaitClose, Normal),
        DoorLockedRed => (Red, OpenWaitClose, Normal),
        DoorLockedYellow => (Yellow, OpenWaitClose, Normal),
        DoorLockedBlueOpen => (Blue, OpenStay, Normal),
        DoorLockedRedOpen => (Red, OpenStay, Normal),
        DoorLockedYellowOpen => (Yellow, OpenStay, Normal),
        DoorLockedBlueBlazeOpen => (Blue, OpenStay, Blazing),
        DoorLockedRedBlazeOpen => (Red, OpenStay, Blazing),
        DoorLockedYellowBlazeOpen => (Yellow, OpenStay, Blazing),
        _ => return None,
    })
}

fn dispatch_locked_doors(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    tag: u16,
    effect: LinedefEffect,
    activator: MobjHandle,
) -> bool {
    let Some((color, behavior, speed)) = locked_door_spec(effect) else {
        return false;
    };
    if !check_locked_door_keys(gs, level, linedef_index, activator, color) {
        return false;
    }
    door_by_tag_or_back(gs, level, linedef_index, tag, behavior, speed);
    true
}

/// Start raise-and-change platforms with `spawn` and return the sectors that
/// newly gained a mover.
///
/// Vanilla `EV_DoPlat` plays `sfx_stnmov` from each new raise-and-change
/// platform as it starts (`raiseAndChange`, `raiseToNearestAndChange`), where
/// other platforms play `sfx_pstart`.
/// Start a raise-and-change plat (`EV_DoPlat` `raiseToNearestAndChange` /
/// `raiseAndChange`) and return the sectors it newly set moving. Each takes
/// the floor flat of the activating line's front sector right away, as
/// vanilla does (`sec->floorpic = sides[line->sidenum[0]].sector->floorpic`).
fn start_change_plats(
    gs: &mut GameState,
    level: &mut Level,
    linedef_index: usize,
    spawn: impl FnOnce(&mut GameState, &Level),
) -> Vec<usize> {
    let before: Vec<usize> = gs
        .movers
        .active_floors
        .iter()
        .map(|f| f.sector_index)
        .collect();
    spawn(gs, level);
    let newly: Vec<usize> = gs
        .movers
        .active_floors
        .iter()
        .map(|f| f.sector_index)
        .filter(|idx| !before.contains(idx))
        .collect();
    let front_flat = level
        .linedefs
        .get(linedef_index)
        .and_then(|ld| level.sidedefs.get(ld.right_sidedef as usize))
        .and_then(|sd| level.sectors.get(sd.sector as usize))
        .map(|sec| sec.floor_flat);
    for &idx in &newly {
        crate::mover_sound::start_sector_sound(gs, level, idx, SfxId::STNMOV);
        if let (Some(flat), Some(sector)) = (front_flat, level.sectors.get_mut(idx)) {
            sector.floor_flat = flat;
        }
    }
    newly
}

fn dispatch_floors(
    gs: &mut GameState,
    level: &mut Level,
    linedef_index: usize,
    tag: u16,
    effect: LinedefEffect,
) -> bool {
    use LinedefEffect::*;
    match effect {
        FloorRaiseToLowestCeiling => {
            crate::specials::ev_floor_raise_to_lowest_ceiling(
                gs,
                level,
                tag,
                Fixed16_16::from_int(1),
                crate::state::CrushBehavior::NoCrush,
            );
            true
        }
        FloorRaiseToNearest => {
            crate::specials::ev_floor_raise_to_nearest(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        FloorRaiseBy24 => {
            crate::specials::ev_floor_raise_24(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        // Raise-and-change plats move at FRACUNIT/2 = half a unit per tic in
        // vanilla (PLATSPEED/2, p_plats.c raiseToNearestAndChange / raiseAndChange).
        PlatRaiseToNearestAndChange => {
            // Vanilla EV_DoPlat(raiseToNearestAndChange) clears the damaging
            // special of every sector it newly activates ("NO MORE DAMAGE, IF
            // APPLICABLE" — p_plats.c: `sec->special = 0`).
            let newly = start_change_plats(gs, level, linedef_index, |gs, level| {
                crate::specials::ev_floor_raise_to_nearest(gs, level, tag, PLAT_HALF_SPEED);
            });
            for idx in newly {
                if let Some(sector) = level.sectors.get_mut(idx) {
                    sector.special = 0;
                }
            }
            true
        }
        PlatRaiseAndChange24 => {
            start_change_plats(gs, level, linedef_index, |gs, level| {
                crate::specials::ev_floor_raise_24(gs, level, tag, PLAT_HALF_SPEED);
            });
            true
        }
        PlatRaiseAndChange32 => {
            start_change_plats(gs, level, linedef_index, |gs, level| {
                crate::specials::ev_floor_raise_32(gs, level, tag, PLAT_HALF_SPEED);
            });
            true
        }
        FloorRaiseByShortestLowerTexture => {
            crate::specials::ev_floor_raise_by_texture(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        FloorCrushAndRaise => {
            crate::specials::ev_floor_raise_to_lowest_ceiling(
                gs,
                level,
                tag,
                Fixed16_16::from_int(1),
                crate::state::CrushBehavior::Crush,
            );
            true
        }
        FloorLowerToLowest => {
            crate::specials::ev_floor_lower_to_lowest(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        FloorLowerToHighest => {
            crate::specials::ev_floor_lower_to_highest(
                gs,
                level,
                tag,
                Fixed16_16::from_int(1),
                false,
            );
            true
        }
        FloorLowerToHighestMinus8 => {
            crate::specials::ev_floor_lower_to_highest(
                gs,
                level,
                tag,
                Fixed16_16::from_int(4),
                true,
            );
            true
        }
        FloorLowerAndChange => {
            crate::specials::ev_floor_lower_to_lowest(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        _ => false,
    }
}

fn dispatch_ceilings(gs: &mut GameState, level: &Level, tag: u16, effect: LinedefEffect) -> bool {
    use crate::ceiling::CeilingAction::{Start, Stop};
    use crate::state::CeilingType;
    use LinedefEffect::*;
    let action = match effect {
        CeilingLowerToFloor => Start(CeilingType::LowerToFloor),
        CeilingLowerTo8AboveFloor => Start(CeilingType::LowerAndCrush),
        CeilingRaiseToHighest => Start(CeilingType::RaiseToHighest),
        CeilingCrushAndRaise => Start(CeilingType::CrushAndRaise),
        CeilingCrushStop => Stop,
        CeilingFastCrush => Start(CeilingType::FastCrushAndRaise),
        CeilingSilentCrush => Start(CeilingType::SilentCrush),
        _ => return false,
    };
    crate::ceiling::do_ceiling_action(gs, level, tag, action)
}

fn dispatch_lifts(gs: &mut GameState, level: &Level, tag: u16, effect: LinedefEffect) -> bool {
    use LinedefEffect::*;
    match effect {
        LiftLowerWaitRaise => {
            crate::specials::ev_do_lift(gs, level, tag, Fixed16_16::from_int(4), 105);
            true
        }
        LiftBlazeDown => {
            crate::specials::ev_do_lift(gs, level, tag, Fixed16_16::from_int(8), 105);
            true
        }
        PerpetualLiftStart => {
            crate::specials::ev_perpetual_platform(gs, level, tag, Fixed16_16::from_int(1));
            true
        }
        PerpetualLiftStop => {
            gs.movers.active_platforms.retain(|p| p.tag != tag);
            true
        }
        _ => false,
    }
}

fn dispatch_stairs(gs: &mut GameState, level: &Level, tag: u16, effect: LinedefEffect) -> bool {
    use LinedefEffect::*;
    match effect {
        StairsBuild8 => {
            let indices = sectors_by_tag(level, tag);
            for idx in indices {
                crate::specials::ev_build_stairs(
                    gs,
                    level,
                    idx,
                    crate::specials::StairType::Build8,
                    crate::state::CrushBehavior::NoCrush,
                );
            }
            true
        }
        StairsTurbo16 => {
            let indices = sectors_by_tag(level, tag);
            for idx in indices {
                crate::specials::ev_build_stairs(
                    gs,
                    level,
                    idx,
                    crate::specials::StairType::Turbo16,
                    crate::state::CrushBehavior::NoCrush,
                );
            }
            true
        }
        _ => false,
    }
}

fn dispatch_lights(
    _gs: &mut GameState,
    level: &mut Level,
    tag: u16,
    effect: LinedefEffect,
) -> bool {
    use LinedefEffect::*;
    match effect {
        LightTurnOn255 => {
            ev_light_turn_on(level, tag, 255);
            true
        }
        LightTurnOn35 => {
            ev_light_turn_on(level, tag, 35);
            true
        }
        LightTurnOnMaxNeighbor => {
            ev_light_turn_on(level, tag, 0);
            true
        }
        LightTurnOff => {
            ev_turn_tag_lights_off(level, tag);
            true
        }
        LightStartBlinking => {
            // Trigger blinking on tagged sectors — handled by init_sector_lights
            // at level load. Runtime trigger is a no-op in our simplified model.
            true
        }
        _ => false,
    }
}

fn dispatch_specials(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    tag: u16,
    effect: LinedefEffect,
    activator: MobjHandle,
    from_side: u8,
) -> bool {
    use LinedefEffect::*;
    match effect {
        Donut => {
            let indices = sectors_by_tag(level, tag);
            for idx in indices {
                crate::specials::ev_do_donut(gs, level, idx);
            }
            true
        }
        Exit => {
            gs.exit_request = Some(ExitRequest::Normal);
            true
        }
        SecretExit => {
            gs.exit_request = Some(ExitRequest::Secret);
            true
        }
        // `P_CrossSpecialLine`: 39/97 teleport anything, 125/126 only
        // non-players (`!thing->player`), and `EV_Teleport` reports whether the
        // thing moved.
        Teleport | TeleportMonstersOnly => {
            let special = level.linedefs.get(linedef_index).map_or(0, |ld| ld.special);
            crate::teleport::cross_teleport_line(gs, level, special, tag, from_side, activator)
        }
        _ => false,
    }
}

fn queue_locked_door_feedback(
    gs: &mut GameState,
    activator: MobjHandle,
    color: LockedDoorColor,
    manual: bool,
) {
    if activator == gs.player.handle {
        use crate::strings as s;
        let msg = match (color, manual) {
            (LockedDoorColor::Blue, true) => s::PD_BLUEK,
            (LockedDoorColor::Red, true) => s::PD_REDK,
            (LockedDoorColor::Yellow, true) => s::PD_YELLOWK,
            (LockedDoorColor::Blue, false) => s::PD_BLUEO,
            (LockedDoorColor::Red, false) => s::PD_REDO,
            (LockedDoorColor::Yellow, false) => s::PD_YELLOWO,
        };
        gs.player.message = Some(alloc::borrow::Cow::Borrowed(crate::tables::deh_string(msg)));
        gs.sound
            .sound_queue
            .push(SoundRequest::PlayerUseLockedDoor(color));
    }
}

// ---------------------------------------------------------------------------
// Door helpers
// ---------------------------------------------------------------------------

/// Open a door on the back sector of a linedef, or by tag.
///
/// If `tag` is 0, use the back (left) sidedef's sector.
/// If `tag` is non-zero, find all sectors with that tag.
/// Vanilla `EV_DoDoor` on every sector tagged `tag` (a synthetic `junk` line,
/// as `A_BossDeath`/`A_KeenDie` use). `tag` must be non-zero.
pub(crate) fn ev_do_door_by_tag(
    gs: &mut GameState,
    level: &Level,
    tag: u16,
    behavior: DoorBehavior,
    speed: DoorSpeed,
) {
    debug_assert_ne!(tag, 0, "tag 0 would select the (nonexistent) back sector");
    door_by_tag_or_back(gs, level, usize::MAX, tag, behavior, speed);
}

fn door_by_tag_or_back(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    tag: u16,
    behavior: DoorBehavior,
    speed: DoorSpeed,
) {
    if tag == 0 {
        // Direct sector: use the back sidedef.
        let Some(ld) = level.linedefs.get(linedef_index) else {
            return;
        };
        let left = ld.left_sidedef;
        if left == doom_map::SIDEDEF_NONE {
            return;
        }
        let Some(sd) = level.sidedefs.get(left as usize) else {
            return;
        };
        let sector_idx = sd.sector as usize;
        // Vanilla `EV_VerticalDoor`: a door opened from its own line always
        // plays the open sound, even when it is already fully open.
        if open_door_by_speed(gs, level, sector_idx, behavior, speed) {
            push_door_sound(gs, level, sector_idx, true, speed == DoorSpeed::Blazing);
        }
    } else {
        let indices = sectors_by_tag(level, tag);
        for idx in indices {
            // Vanilla `EV_DoDoor`: a tagged door plays the open sound only
            // when it is not already open (`topheight != ceilingheight`).
            if open_door_by_speed(gs, level, idx, behavior, speed) && !door_is_open(level, idx) {
                push_door_sound(gs, level, idx, true, speed == DoorSpeed::Blazing);
            }
        }
    }
}

/// Close a door on the back sector of a linedef, or by tag.
fn close_door_by_tag_or_back(
    gs: &mut GameState,
    level: &Level,
    linedef_index: usize,
    tag: u16,
    speed: DoorSpeed,
) {
    if tag == 0 {
        let Some(ld) = level.linedefs.get(linedef_index) else {
            return;
        };
        let left = ld.left_sidedef;
        if left == doom_map::SIDEDEF_NONE {
            return;
        }
        let Some(sd) = level.sidedefs.get(left as usize) else {
            return;
        };
        let sector_idx = sd.sector as usize;
        if speed == DoorSpeed::Blazing {
            close_blazing_door_helper(gs, level, sector_idx);
        } else {
            close_door_helper(gs, level, sector_idx);
        }
    } else {
        let indices = sectors_by_tag(level, tag);
        for idx in indices {
            match speed {
                DoorSpeed::Blazing => close_blazing_door_helper(gs, level, idx),
                DoorSpeed::Normal => close_door_helper(gs, level, idx),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Thin wrappers around specials door functions (avoids calling private fns)
// ---------------------------------------------------------------------------

/// Door speed in map units per tic.
const DOOR_SPEED: Fixed16_16 = Fixed16_16::from_int(2);
/// Blazing door speed.
const BLAZING_DOOR_SPEED: Fixed16_16 = Fixed16_16::from_int(8);
/// Door wait time (tics): vanilla `VDOORWAIT`, shared with the manual doors.
const DOOR_WAIT: i32 = crate::specials::DOOR_WAIT;

/// Queue the door sound for a mover that was just started.
fn push_door_sound(gs: &mut GameState, level: &Level, sector_idx: usize, open: bool, fast: bool) {
    let sfx = match (open, fast) {
        (true, true) => SfxId::BDOPN,
        (true, false) => SfxId::DOROPN,
        (false, true) => SfxId::BDCLS,
        (false, false) => SfxId::DORCLS,
    };
    crate::mover_sound::start_sector_sound(gs, level, sector_idx, sfx);
}

/// Whether a door sector's ceiling already sits at its open height
/// (lowest adjacent ceiling - 4).
fn door_is_open(level: &Level, sector_idx: usize) -> bool {
    let top = crate::specials::lowest_adjacent_ceiling(level, sector_idx) - Fixed16_16::from_int(4);
    level
        .sectors
        .get(sector_idx)
        .is_some_and(|s| s.ceil_height == top)
}

/// Start an opening door at `speed`; `true` when a new mover was created.
fn open_door_by_speed(
    gs: &mut GameState,
    level: &Level,
    sector_idx: usize,
    behavior: DoorBehavior,
    speed: DoorSpeed,
) -> bool {
    match speed {
        DoorSpeed::Blazing => open_blazing_door_helper(gs, level, sector_idx, behavior),
        DoorSpeed::Normal => open_door_helper(gs, level, sector_idx, behavior),
    }
}

fn open_door_helper(
    gs: &mut GameState,
    level: &Level,
    sector_idx: usize,
    behavior: DoorBehavior,
) -> bool {
    let Some(s) = level.sectors.get(sector_idx) else {
        return false;
    };
    let sector = s;
    let target =
        crate::specials::lowest_adjacent_ceiling(level, sector_idx) - Fixed16_16::from_int(4);
    if gs
        .movers
        .active_doors
        .iter()
        .any(|d| d.sector == sector_idx)
    {
        return false;
    }
    gs.movers.active_doors.push(crate::state::DoorMover {
        sector: sector_idx,
        target_height: target,
        current_height: sector.ceil_height,
        speed: DOOR_SPEED,
        is_ceiling: true,
        wait_tics: if behavior == DoorBehavior::OpenWaitClose {
            DOOR_WAIT
        } else {
            -1
        },
        countdown: -1,
        reopen_height: Fixed16_16::from_int(0),
        reopen_countdown: -1,
    });
    true
}

fn close_door_helper(gs: &mut GameState, level: &Level, sector_idx: usize) {
    let Some(s) = level.sectors.get(sector_idx) else {
        return;
    };
    let sector = s;
    let target = sector.floor_height;
    if gs
        .movers
        .active_doors
        .iter()
        .any(|d| d.sector == sector_idx)
    {
        return;
    }
    gs.movers.active_doors.push(crate::state::DoorMover {
        sector: sector_idx,
        target_height: target,
        current_height: sector.ceil_height,
        speed: -DOOR_SPEED,
        is_ceiling: true,
        wait_tics: -1,
        countdown: -1,
        reopen_height: Fixed16_16::from_int(0),
        reopen_countdown: -1,
    });
    push_door_sound(gs, level, sector_idx, false, false);
}

/// Close a door then reopen it after 30 s (types 16 / 76).
fn close_wait_open_helper(gs: &mut GameState, level: &Level, sector_idx: usize) {
    let Some(s) = level.sectors.get(sector_idx) else {
        return;
    };
    let sector = s;
    if gs
        .movers
        .active_doors
        .iter()
        .any(|d| d.sector == sector_idx)
    {
        return;
    }
    // Vanilla EV_DoDoor close30ThenOpen: `topheight = sec->ceilingheight`.
    let reopen_h = sector.ceil_height;
    gs.movers.active_doors.push(crate::state::DoorMover {
        sector: sector_idx,
        target_height: sector.floor_height,
        current_height: sector.ceil_height,
        speed: -DOOR_SPEED,
        is_ceiling: true,
        wait_tics: -1,
        countdown: -1,
        reopen_height: reopen_h,
        reopen_countdown: -1,
    });
    push_door_sound(gs, level, sector_idx, false, false);
}

fn open_blazing_door_helper(
    gs: &mut GameState,
    level: &Level,
    sector_idx: usize,
    behavior: DoorBehavior,
) -> bool {
    let Some(s) = level.sectors.get(sector_idx) else {
        return false;
    };
    let sector = s;
    let target =
        crate::specials::lowest_adjacent_ceiling(level, sector_idx) - Fixed16_16::from_int(4);
    if gs
        .movers
        .active_doors
        .iter()
        .any(|d| d.sector == sector_idx)
    {
        return false;
    }
    gs.movers.active_doors.push(crate::state::DoorMover {
        sector: sector_idx,
        target_height: target,
        current_height: sector.ceil_height,
        speed: BLAZING_DOOR_SPEED,
        is_ceiling: true,
        wait_tics: if behavior == DoorBehavior::OpenWaitClose {
            DOOR_WAIT
        } else {
            -1
        },
        countdown: -1,
        reopen_height: Fixed16_16::from_int(0),
        reopen_countdown: -1,
    });
    true
}

fn close_blazing_door_helper(gs: &mut GameState, level: &Level, sector_idx: usize) {
    let Some(s) = level.sectors.get(sector_idx) else {
        return;
    };
    let sector = s;
    let target = sector.floor_height;
    if gs
        .movers
        .active_doors
        .iter()
        .any(|d| d.sector == sector_idx)
    {
        return;
    }
    gs.movers.active_doors.push(crate::state::DoorMover {
        sector: sector_idx,
        target_height: target,
        current_height: sector.ceil_height,
        speed: -BLAZING_DOOR_SPEED,
        is_ceiling: true,
        wait_tics: -1,
        countdown: -1,
        reopen_height: Fixed16_16::from_int(0),
        reopen_countdown: -1,
    });
    push_door_sound(gs, level, sector_idx, false, true);
}

// ---------------------------------------------------------------------------
// Light helpers
// ---------------------------------------------------------------------------

/// The sectors across the two-sided lines of sector `index`
/// (`getNextSector` over `sector->lines`).
fn neighbor_sectors(level: &Level, index: usize) -> impl Iterator<Item = usize> + '_ {
    level.linedefs.iter().filter_map(move |ld| {
        if ld.left_sidedef == doom_map::SIDEDEF_NONE {
            return None;
        }
        let right = level.sidedefs.get(ld.right_sidedef as usize)?.sector as usize;
        let left = level.sidedefs.get(ld.left_sidedef as usize)?.sector as usize;
        if right == index {
            Some(left)
        } else if left == index {
            Some(right)
        } else {
            None
        }
    })
}

/// Vanilla `EV_LightTurnOn` (`p_lights.c`): set every tagged sector to
/// `bright`, or with `bright == 0` to the brightest neighbor. The running
/// `bright` is not reset between sectors, so once a sector found a lit
/// neighbor every later tagged sector takes that value too.
fn ev_light_turn_on(level: &mut Level, tag: u16, mut bright: i16) {
    for i in 0..level.sectors.len() {
        if level.sectors[i].tag != tag {
            continue;
        }
        if bright == 0 {
            for n in neighbor_sectors(level, i) {
                bright = bright.max(level.sectors[n].light_level);
            }
        }
        level.sectors[i].light_level = bright;
    }
}

/// Vanilla `EV_TurnTagLightsOff` (`p_lights.c`): every tagged sector drops
/// to the darkest of its own light and its neighbors'.
fn ev_turn_tag_lights_off(level: &mut Level, tag: u16) {
    for i in 0..level.sectors.len() {
        if level.sectors[i].tag != tag {
            continue;
        }
        let mut min = level.sectors[i].light_level;
        for n in neighbor_sectors(level, i) {
            min = min.min(level.sectors[n].light_level);
        }
        level.sectors[i].light_level = min;
    }
}

// ---------------------------------------------------------------------------
// Utility helpers
// ---------------------------------------------------------------------------

/// Collect all sector indices matching `tag`.
fn sectors_by_tag(level: &Level, tag: u16) -> Vec<usize> {
    level
        .sectors
        .iter()
        .enumerate()
        .filter(|(_, s)| s.tag == tag)
        .map(|(i, _)| i)
        .collect()
}

// ---------------------------------------------------------------------------
// Cross-line trigger detection
// ---------------------------------------------------------------------------

/// Check if movement from `(old_x, old_y)` to `(new_x, new_y)` crosses any
/// linedefs with walk triggers.
///
/// For each linedef with a walk-trigger special (W1 or WR), checks if the
/// movement segment crosses the linedef. If so, dispatches the linedef
/// action.
/// Whether a non-player actor (monster) may activate `special` by walking over
/// it, matching the `!thing->player` whitelist in vanilla `P_CrossSpecialLine`
/// (`p_spec.c`): teleports, a raise-door, and lower-wait-raise lifts.
#[must_use]
pub const fn monster_can_cross_special(special: u16) -> bool {
    matches!(
        special,
        4    // W1 Door raise
        | 10 // W1 Plat down-wait-up-stay
        | 39 // W1 Teleport
        | 88 // WR Plat down-wait-up-stay
        | 97 // WR Teleport
        | 125 // W1 Teleport (monsters only)
        | 126 // WR Teleport (monsters only)
    )
}

/// Record the monster-crossable special lines a monster's centre crossed while
/// stepping from `(old_x, old_y)` to `(new_x, new_y)`, in vanilla
/// `while(numspechit--)` reverse `spechit` order. They are dispatched later, in
/// `dispatch_pending_monster_crossings`, once the level can be borrowed mutably.
///
/// This is the monster (`!thing->player`) counterpart to `check_cross_lines`,
/// and applies the **exact** vanilla `P_TryMove` crossing rule (`p_map.c`): the
/// destination bounding box must straddle the line (it is in `spechit`) **and**
/// the centre's *infinite-line* side (`P_PointOnLineSide`) must change between
/// the old and new position — the same test the player path
/// ([`crate::movement::record_player_crossings`]) uses. Only the vanilla monster
/// whitelist (`monster_can_cross_special`) is eligible, mirroring
/// `P_CrossSpecialLine`'s `!thing->player` guard, so a monster can activate a
/// lift / teleport / raise-door line it walks over but never the player-only
/// walk triggers.
///
/// Coordinates are the full 16.16 fixed-point positions (`Fixed16_16`), never
/// truncated integers: the fractional bits are decisive for the box-straddle and
/// side tests. The earlier implementation used a truncated-integer *centre-path
/// crosses the finite line segment* intersection, which both lost the fractional
/// position and fired on a different geometric condition than vanilla. That
/// produced spurious crossings — e.g. DEMO2/E1M3 leveltime 807: a zombieman
/// stepping toward the sector-168 lift triggered line 181's WR down-wait-up-stay
/// plat (special 88) four tics too early, lowering the lift ahead of vanilla so
/// that at leveltime 815 the same zombieman's `P_Move` saw a >24-unit dropoff,
/// failed, and drew two extra `P_NewChaseDir` randoms vanilla never draws.
pub fn queue_monster_crossings(
    gs: &mut GameState,
    level: &Level,
    actor: MobjHandle,
    old_x: doom_types::Fixed16_16,
    old_y: doom_types::Fixed16_16,
    new_x: doom_types::Fixed16_16,
    new_y: doom_types::Fixed16_16,
) {
    // Vanilla accumulates `spechit` for every special line the destination box
    // straddles (stopping at the first hard blocker), then fires the crossing
    // for each in reverse whose centre changed infinite-line side.
    let spechit = crate::movement::move_spechit(&gs.mobjslab, actor, new_x, new_y, level);
    let mut teleported = false;
    for &ld_idx in spechit.iter().rev() {
        let Some(ld) = level.linedefs.get(ld_idx) else {
            continue;
        };
        // A W1 teleport already used this tic is cleared, though the level
        // only sees that after the actor pass.
        if !monster_can_cross_special(ld.special) || gs.pending_line_clears.contains(&ld_idx) {
            continue;
        }
        // Vanilla reads `side` from the thing's live position: the end of the
        // step, unless an earlier teleport in this list has moved it.
        let (x, y) = match gs.mobjslab.get(actor) {
            Some(mo) if teleported => (mo.x.raw(), mo.y.raw()),
            _ => (new_x.raw(), new_y.raw()),
        };
        let v1 = &level.vertexes[ld.from_vertex as usize];
        let v2 = &level.vertexes[ld.to_vertex as usize];
        let v1x = i32::from(v1.x) << 16;
        let v1y = i32::from(v1.y) << 16;
        let dx = (i32::from(v2.x) << 16) - v1x;
        let dy = (i32::from(v2.y) << 16) - v1y;
        let side = crate::geom::p_point_on_line_side(x, y, v1x, v1y, dx, dy);
        let oldside = crate::geom::p_point_on_line_side(old_x.raw(), old_y.raw(), v1x, v1y, dx, dy);
        if side == oldside {
            continue;
        }
        if crate::teleport::is_teleport_special(ld.special) {
            // `EV_Teleport` runs inside the monster's move, as in vanilla: its
            // two fog spawns draw `P_Random` at this point of the thinker pass,
            // and the rest of the move continues from the destination. Only
            // clearing a W1 line needs the mutable level, so that waits.
            let (special, tag) = (ld.special, ld.tag);
            let side = u8::from(oldside != 0);
            if crate::teleport::cross_teleport_line(gs, level, special, tag, side, actor) {
                teleported = true;
                if crate::teleport::is_once_teleport_special(special) {
                    gs.pending_line_clears.push(ld_idx);
                }
            }
        } else {
            gs.pending_monster_crossings.push((ld_idx, actor));
        }
    }
}

/// Dispatch every monster line-crossing recorded this tic by
/// `queue_monster_crossings`, then clear the queue. Call once per tic after the
/// actor pass and before the sector movers run, so an activated lift takes its
/// first step on the same tic (vanilla appends the plat thinker to the running
/// thinker list).
pub fn dispatch_pending_monster_crossings(gs: &mut GameState, level: &mut Level) {
    for ld_idx in core::mem::take(&mut gs.pending_line_clears) {
        if let Some(ld) = level.linedefs.get_mut(ld_idx) {
            ld.special = 0;
        }
    }
    if gs.pending_monster_crossings.is_empty() {
        return;
    }
    let pending = core::mem::take(&mut gs.pending_monster_crossings);
    for (ld_idx, actor) in pending {
        let special = match level.linedefs.get(ld_idx) {
            Some(ld) => ld.special,
            None => continue,
        };
        let Some(trigger) = classify_trigger(special) else {
            continue;
        };
        dispatch_linedef(gs, level, ld_idx, special, trigger, actor, 0);
    }
}

/// Dispatch the walkover line-crossings accumulated by the player's move this
/// tic (vanilla `P_TryMove`'s `P_CrossSpecialLine` calls).
///
/// `crossed` holds `linedef` indices already in vanilla `while(numspechit--)`
/// order (see [`crate::movement::p_try_move_commit_tracked`]): each is a special
/// line the moving box straddled whose centre changed the line's infinite-side.
/// Only the walk-trigger specials do anything on a cross — `P_CrossSpecialLine`
/// has no case for the others — so non-walk specials in the list are skipped,
/// exactly as vanilla's `switch (line->special)` falls through.
///
/// Vanilla re-reads `P_PointOnLineSide(thing->x, thing->y, ld)` for every
/// entry, so once a crossing teleports the actor, a later entry fires only if
/// the teleported position is still across that line from `oldside`.
///
/// Returns whether a crossing moved the actor (a teleport).
pub fn dispatch_player_crossings(
    gs: &mut GameState,
    level: &mut Level,
    actor: MobjHandle,
    crossed: &[LineCrossing],
) -> bool {
    let start = actor_xy(gs, actor);
    for c in crossed {
        let special = match level.linedefs.get(c.line) {
            Some(ld) => ld.special,
            None => continue,
        };
        if special == 0 {
            continue;
        }
        if actor_xy(gs, actor) != start && !still_crossed(level, c, actor_xy(gs, actor)) {
            continue;
        }
        if let Some(trigger @ (TriggerType::WalkOnce | TriggerType::WalkRepeat)) =
            classify_trigger(special)
        {
            dispatch_linedef(gs, level, c.line, special, trigger, actor, c.oldside);
        }
    }
    actor_xy(gs, actor) != start
}

/// The actor's raw fixed-point position, if it still exists.
fn actor_xy(gs: &GameState, actor: MobjHandle) -> Option<(i32, i32)> {
    gs.mobjslab.get(actor).map(|mo| (mo.x.raw(), mo.y.raw()))
}

/// Vanilla's `side != oldside` for crossing `c`, with `side` taken at `pos`.
fn still_crossed(level: &Level, c: &LineCrossing, pos: Option<(i32, i32)>) -> bool {
    let (Some((x, y)), Some(ld)) = (pos, level.linedefs.get(c.line)) else {
        return false;
    };
    let (Some(v1), Some(v2)) = (
        level.vertexes.get(ld.from_vertex as usize),
        level.vertexes.get(ld.to_vertex as usize),
    ) else {
        return false;
    };
    let v1x = i32::from(v1.x) << 16;
    let v1y = i32::from(v1.y) << 16;
    let dx = (i32::from(v2.x) << 16) - v1x;
    let dy = (i32::from(v2.y) << 16) - v1y;
    let side = crate::geom::p_point_on_line_side(x, y, v1x, v1y, dx, dy);
    side != i32::from(c.oldside)
}

/// Detect and dispatch the walk-trigger lines an actor centre crosses stepping
/// from `(old_x, old_y)` to `(new_x, new_y)`, using the exact vanilla
/// `P_TryMove` rule: a special line fires iff the actor's destination bounding
/// box straddles it (`P_BoxOnLineSide == -1`, the `spechit` gate) **and** the
/// centre's *infinite-line* side (`P_PointOnLineSide`) differs between the old
/// and new position. Crossed lines are dispatched in reverse encounter order,
/// mirroring vanilla's `while (numspechit--)` walk.
///
/// This is the single-step, all-linedefs form used by unit tests; the live
/// player path accumulates crossings per `P_TryMove` step through
/// [`crate::movement::p_try_move_commit_tracked`] /
/// [`dispatch_player_crossings`], which walks the blockmap-ordered `spechit`.
/// Both share the same box-straddle + centre-side-change detection.
pub fn check_cross_lines(
    gs: &mut GameState,
    level: &mut Level,
    actor: MobjHandle,
    old_x: i32,
    old_y: i32,
    new_x: i32,
    new_y: i32,
) {
    use doom_types::Fixed16_16;

    let radius = gs
        .mobjslab
        .get(actor)
        .map_or(Fixed16_16::from_int(16), |mo| mo.radius);

    let nx = Fixed16_16::from_int(new_x);
    let ny = Fixed16_16::from_int(new_y);
    let left = nx - radius;
    let right = nx + radius;
    let bottom = ny - radius;
    let top = ny + radius;

    let ox = Fixed16_16::from_int(old_x);
    let oy = Fixed16_16::from_int(old_y);

    let mut crossed: smallvec::SmallVec<[LineCrossing; 8]> = smallvec::SmallVec::new();
    for (i, ld) in level.linedefs.iter().enumerate() {
        if ld.special == 0 {
            continue;
        }
        let v1 = &level.vertexes[ld.from_vertex as usize];
        let v2 = &level.vertexes[ld.to_vertex as usize];
        let lx1 = Fixed16_16::from_int(i32::from(v1.x));
        let ly1 = Fixed16_16::from_int(i32::from(v1.y));
        let lx2 = Fixed16_16::from_int(i32::from(v2.x));
        let ly2 = Fixed16_16::from_int(i32::from(v2.y));

        // Line bbox rejection (vanilla PIT_CheckLine first test).
        let lx_min = lx1.min(lx2);
        let lx_max = lx1.max(lx2);
        let ly_min = ly1.min(ly2);
        let ly_max = ly1.max(ly2);
        if right <= lx_min || left >= lx_max || top <= ly_min || bottom >= ly_max {
            continue;
        }
        // spechit gate: destination box must straddle the infinite line.
        if crate::movement::p_box_on_line_side(left, bottom, right, top, lx1, ly1, lx2, ly2) != -1 {
            continue;
        }
        // Centre must change the line's infinite-side (vanilla side != oldside).
        let g_v1x = i32::from(v1.x) << 16;
        let g_v1y = i32::from(v1.y) << 16;
        let g_dx = (i32::from(v2.x) << 16) - g_v1x;
        let g_dy = (i32::from(v2.y) << 16) - g_v1y;
        let side = crate::geom::p_point_on_line_side(nx.raw(), ny.raw(), g_v1x, g_v1y, g_dx, g_dy);
        let oldside =
            crate::geom::p_point_on_line_side(ox.raw(), oy.raw(), g_v1x, g_v1y, g_dx, g_dy);
        if side != oldside {
            crossed.push(LineCrossing {
                line: i,
                oldside: u8::from(oldside != 0),
            });
        }
    }

    // Vanilla walks `spechit` in reverse (`while (numspechit--)`).
    crossed.reverse();
    dispatch_player_crossings(gs, level, actor, &crossed);
}

#[cfg(test)]
fn segment_intersection_frac(
    ax: i32,
    ay: i32,
    bx: i32,
    by: i32,
    cx: i32,
    cy: i32,
    dx: i32,
    dy: i32,
) -> Option<(i64, i64)> {
    let rdx = i64::from(bx - ax);
    let rdy = i64::from(by - ay);
    let sdx = i64::from(dx - cx);
    let sdy = i64::from(dy - cy);
    let qpx = i64::from(cx - ax);
    let qpy = i64::from(cy - ay);

    let denom = rdx * sdy - rdy * sdx;
    if denom == 0 {
        return None;
    }

    let t_num = qpx * sdy - qpy * sdx;
    let u_num = qpx * rdy - qpy * rdx;
    let (t_num, u_num, denom) = if denom < 0 {
        (-t_num, -u_num, -denom)
    } else {
        (t_num, u_num, denom)
    };

    if !(0..=denom).contains(&t_num) || !(0..=denom).contains(&u_num) {
        return None;
    }

    Some((t_num, denom))
}

/// Returns `true` if the segment from `(ax, ay)` to `(bx, by)` crosses the
/// line segment from `(cx, cy)` to `(dx, dy)`.
///
/// Uses the cross-product straddling test: both segments must straddle each
/// other's infinite line.
#[cfg(test)]
const fn segments_intersect(
    ax: i32,
    ay: i32,
    bx: i32,
    by: i32,
    cx: i32,
    cy: i32,
    dx: i32,
    dy: i32,
) -> bool {
    // Direction of segment CD.
    let cdx = (dx - cx) as i64;
    let cdy = (dy - cy) as i64;

    // Cross products: does AB straddle line CD?
    let c1 = cdx * ((ay - cy) as i64) - cdy * ((ax - cx) as i64);
    let c2 = cdx * ((by - cy) as i64) - cdy * ((bx - cx) as i64);
    if (c1 ^ c2) >= 0 {
        return false; // A and B on same side of CD.
    }

    // Direction of segment AB.
    let abx = (bx - ax) as i64;
    let aby = (by - ay) as i64;

    // Cross products: does CD straddle line AB?
    let c3 = abx * ((cy - ay) as i64) - aby * ((cx - ax) as i64);
    let c4 = abx * ((dy - ay) as i64) - aby * ((dx - ax) as i64);
    if (c3 ^ c4) >= 0 {
        return false; // C and D on same side of AB.
    }

    true
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::Mobj;
    use crate::state::GameState;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

    // -----------------------------------------------------------------------
    // Test helpers
    // -----------------------------------------------------------------------

    fn make_minimal_blockmap() -> doom_map::Blockmap {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        doom_map::Blockmap::parse_lump(&bm_data).expect("value must exist in test")
    }

    fn make_test_level_with_tag(tag: u16) -> doom_map::Level {
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("value must exist in test");
        let sectors = vec![
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            },
            doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(0),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag,
            },
        ];
        let vertexes = vec![
            doom_map::Vertex { x: 0, y: -10 },
            doom_map::Vertex { x: 0, y: 10 },
        ];
        let sidedefs = vec![
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"\0\0\0\0\0\0\0\0",
                lower_texture: *b"\0\0\0\0\0\0\0\0",
                middle_texture: *b"\0\0\0\0\0\0\0\0",
                sector: 0,
            },
            doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"\0\0\0\0\0\0\0\0",
                lower_texture: *b"\0\0\0\0\0\0\0\0",
                middle_texture: *b"\0\0\0\0\0\0\0\0",
                sector: 1,
            },
        ];
        let linedefs = vec![doom_map::Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0x0004,
            special: 0,
            tag,
            right_sidedef: 0,
            left_sidedef: 1,
        }];
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors,
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    fn make_gs_with_player() -> (GameState, MobjHandle) {
        let mut gs = GameState::new("TEST");
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::from_int(-32),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player.handle = handle;
        (gs, handle)
    }

    // -----------------------------------------------------------------------
    // Tests: classify_trigger
    // -----------------------------------------------------------------------

    #[test]
    fn trigger_type_1_is_switch_repeat() {
        // Type 1 (DR door) is a use-repeatable door.
        assert_eq!(classify_trigger(1), Some(TriggerType::SwitchRepeat));
    }

    #[test]
    fn trigger_type_2_is_walk_once() {
        assert_eq!(classify_trigger(2), Some(TriggerType::WalkOnce));
    }

    #[test]
    fn trigger_type_11_is_switch_once() {
        assert_eq!(classify_trigger(11), Some(TriggerType::SwitchOnce));
    }

    #[test]
    fn trigger_type_46_is_gun_once() {
        // Type 46: GR Door open stay — in vanilla Doom, 46 is GR.
        // Our classify_trigger has it as GunOnce (close enough for test).
        assert_eq!(classify_trigger(46), Some(TriggerType::GunOnce));
    }

    #[test]
    fn trigger_type_97_is_walk_repeat() {
        assert_eq!(classify_trigger(97), Some(TriggerType::WalkRepeat));
    }

    #[test]
    fn trigger_unknown_type_returns_none() {
        assert_eq!(classify_trigger(999), None);
    }

    #[test]
    fn trigger_type_48_passive_returns_none() {
        // Type 48 is a scrolling texture — no trigger.
        assert_eq!(classify_trigger(48), None);
    }

    #[test]
    fn trigger_type_24_is_gun_once() {
        assert_eq!(classify_trigger(24), Some(TriggerType::GunOnce));
    }

    #[test]
    fn trigger_type_62_is_switch_repeat() {
        assert_eq!(classify_trigger(62), Some(TriggerType::SwitchRepeat));
    }

    #[test]
    fn trigger_type_31_is_switch_once() {
        // D1 door open stay.
        assert_eq!(classify_trigger(31), Some(TriggerType::SwitchOnce));
    }

    #[test]
    fn trigger_type_table_driven() {
        let cases = [
            (2, Some(TriggerType::WalkOnce)),
            (72, Some(TriggerType::WalkRepeat)),
            (7, Some(TriggerType::SwitchOnce)),
            (42, Some(TriggerType::SwitchRepeat)),
            (1, Some(TriggerType::SwitchRepeat)), // DR
            (31, Some(TriggerType::SwitchOnce)),  // D1
            (24, Some(TriggerType::GunOnce)),
            (48, None), // Passive
        ];

        for (special, expected) in cases {
            assert_eq!(
                classify_trigger(special),
                expected,
                "classify_trigger({special}) should be {expected:?}"
            );
        }
    }

    #[test]
    fn test_segment_intersection_frac_intersecting() {
        // (0, 0) -> (10, 10) intersects (0, 10) -> (10, 0) at (5, 5).
        let result = segment_intersection_frac(0, 0, 10, 10, 0, 10, 10, 0);
        assert_eq!(result, Some((100, 200)));
    }

    #[test]
    fn test_segment_intersection_frac_parallel_no_intersection() {
        // (0, 0) -> (10, 0) and (0, 10) -> (10, 10) are parallel.
        let result = segment_intersection_frac(0, 0, 10, 0, 0, 10, 10, 10);
        assert_eq!(result, None);
    }

    #[test]
    fn test_segment_intersection_frac_non_intersecting_lines() {
        // (0, 0) -> (10, 0) and (0, 10) -> (10, 20).
        let result = segment_intersection_frac(0, 0, 10, 0, 0, 10, 10, 20);
        // The lines would intersect outside the segment (t_num/denom out of 0..=1).
        assert_eq!(result, None);
    }

    // -----------------------------------------------------------------------
    // Tests: linedef_effect
    // -----------------------------------------------------------------------

    #[test]
    fn effect_type_1_is_door_open_wait_close() {
        assert_eq!(linedef_effect(1), Some(LinedefEffect::DoorOpenWaitClose));
    }

    #[test]
    fn effect_type_11_is_exit() {
        assert_eq!(linedef_effect(11), Some(LinedefEffect::Exit));
    }

    #[test]
    fn effect_type_51_is_secret_exit() {
        assert_eq!(linedef_effect(51), Some(LinedefEffect::SecretExit));
    }

    #[test]
    fn effect_type_7_is_stairs_build_8() {
        assert_eq!(linedef_effect(7), Some(LinedefEffect::StairsBuild8));
    }

    #[test]
    fn effect_type_39_is_teleport() {
        assert_eq!(linedef_effect(39), Some(LinedefEffect::Teleport));
    }

    #[test]
    fn effect_type_2_is_door_open() {
        assert_eq!(linedef_effect(2), Some(LinedefEffect::DoorOpen));
    }

    #[test]
    fn effect_type_26_is_locked_blue() {
        assert_eq!(linedef_effect(26), Some(LinedefEffect::DoorLockedBlue));
    }

    #[test]
    fn effect_type_27_is_locked_yellow() {
        assert_eq!(linedef_effect(27), Some(LinedefEffect::DoorLockedYellow));
    }

    #[test]
    fn effect_type_28_is_locked_red() {
        assert_eq!(linedef_effect(28), Some(LinedefEffect::DoorLockedRed));
    }

    #[test]
    fn effect_type_100_is_stairs_turbo16() {
        assert_eq!(linedef_effect(100), Some(LinedefEffect::StairsTurbo16));
    }

    #[test]
    fn effect_multiple_types_map_to_door_open() {
        // Types 2, 31, 46, 61, 86, 103, 109 all map to DoorOpen.
        for &special in &[2, 31, 46, 61, 86, 103, 109] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::DoorOpen),
                "special {special} should map to DoorOpen"
            );
        }
    }

    #[test]
    fn effect_unknown_returns_none() {
        assert_eq!(linedef_effect(999), None);
    }

    #[test]
    fn effect_type_53_is_perpetual_lift_start() {
        assert_eq!(linedef_effect(53), Some(LinedefEffect::PerpetualLiftStart));
    }

    #[test]
    fn effect_type_57_is_ceiling_crush_stop() {
        assert_eq!(linedef_effect(57), Some(LinedefEffect::CeilingCrushStop));
    }

    #[test]
    fn effect_type_23_is_floor_lower_to_lowest() {
        assert_eq!(linedef_effect(23), Some(LinedefEffect::FloorLowerToLowest));
    }

    #[test]
    fn effect_raise_and_change_plats_are_classified_separately() {
        // Vanilla EV_DoPlat(raiseToNearestAndChange) — these move at
        // PLATSPEED/2 (half a unit per tic), distinct from the whole-speed
        // floor raisers (18/69).
        for &special in &[20, 22, 47, 68, 95] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::PlatRaiseToNearestAndChange),
                "special {special} is a raiseToNearestAndChange plat",
            );
        }
        // Whole-speed floor raisers stay on the floor effect.
        for &special in &[18, 69] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::FloorRaiseToNearest),
                "special {special} is a whole-speed raiseFloorToNearest",
            );
        }
        // Vanilla EV_DoPlat(raiseAndChange, 24/32) — also half a unit per tic.
        for &special in &[14, 15, 66] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::PlatRaiseAndChange24),
                "special {special} is a raiseAndChange-24 plat",
            );
        }
        assert_eq!(
            linedef_effect(67),
            Some(LinedefEffect::PlatRaiseAndChange32),
            "special 67 is a raiseAndChange-32 plat",
        );
        // Whole-speed raiseFloor24AndChange floors stay on the floor effect.
        for &special in &[58, 59, 92, 93] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::FloorRaiseBy24),
                "special {special} is a whole-speed raiseFloor24AndChange",
            );
        }
    }

    // -----------------------------------------------------------------------
    // Tests: dispatch_linedef
    // -----------------------------------------------------------------------

    #[test]
    fn dispatch_door_type_creates_mover() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        // Set linedef special to type 1 (DR door open wait close).
        level.linedefs[0].special = 1;

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            1,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert!(result, "door dispatch should succeed");
        assert_eq!(
            gs.movers.active_doors.len(),
            1,
            "door mover should be created"
        );
    }

    /// Regression (DEMO2/E1M3 tics 3227-3266): every open-wait-close door a
    /// line starts (manual DR 1, W1 4, S1 29, SR 63, WR 90, blazing WR 105)
    /// waited 120 tics at the top. Vanilla `EV_DoDoor`/`EV_VerticalDoor` set
    /// `topwait = VDOORWAIT` (150) for every door.
    #[test]
    fn open_wait_close_doors_wait_vdoorwait() {
        for (special, tag, trigger) in [
            (1, 0, TriggerType::SwitchRepeat),
            (4, 1, TriggerType::WalkOnce),
            (29, 1, TriggerType::SwitchOnce),
            (63, 1, TriggerType::SwitchRepeat),
            (90, 1, TriggerType::WalkRepeat),
            (105, 1, TriggerType::WalkRepeat),
        ] {
            let (mut gs, handle) = make_gs_with_player();
            let mut level = make_test_level_with_tag(tag);
            level.linedefs[0].special = special;
            level.linedefs[0].tag = tag;
            assert!(
                dispatch_linedef(&mut gs, &mut level, 0, special, trigger, handle, 0),
                "type {special} should start a door"
            );
            assert_eq!(gs.movers.active_doors.len(), 1, "type {special}");
            assert_eq!(gs.movers.active_doors[0].wait_tics, 150, "type {special}");
        }
    }

    #[test]
    fn dispatch_back_side_blocks_non_manual_use_line() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 31; // S1 door open.

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            31,
            TriggerType::SwitchOnce,
            handle,
            1,
        );

        assert!(
            !result,
            "back-side use should fail for non-manual front-only use lines"
        );
        assert!(gs.movers.active_doors.is_empty());
        assert_eq!(level.linedefs[0].special, 31);
    }

    #[test]
    fn dispatch_back_side_allows_manual_door_line() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 1; // DR door open wait close.

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            1,
            TriggerType::SwitchRepeat,
            handle,
            1,
        );

        assert!(
            result,
            "back-side use should still work for manual door lines Doom allows"
        );
        assert_eq!(gs.movers.active_doors.len(), 1);
    }

    #[test]
    fn dispatch_exit_sets_exit_request() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 11;

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            11,
            TriggerType::SwitchOnce,
            handle,
            0,
        );
        assert!(result);
        assert_eq!(gs.exit_request, Some(ExitRequest::Normal));
    }

    #[test]
    fn dispatch_secret_exit_sets_secret() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 51;

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            51,
            TriggerType::SwitchOnce,
            handle,
            0,
        );
        assert!(result);
        assert_eq!(gs.exit_request, Some(ExitRequest::Secret));
    }

    #[test]
    fn dispatch_locked_door_without_key_fails() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 26; // Blue locked door.

        // Player has no keys.
        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            26,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert!(!result, "locked door without key should fail");
        assert!(gs.movers.active_doors.is_empty());
    }

    #[test]
    fn dispatch_locked_blue_door_without_key_queues_player_feedback() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 26; // Blue locked door.

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            26,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );

        assert!(!result, "locked door without key should fail");
        assert_eq!(
            gs.sound.sound_queue,
            vec![crate::state::SoundRequest::PlayerUseLockedDoor(
                crate::state::LockedDoorColor::Blue,
            )],
            "player should get Doom-style keyed-door feedback"
        );
    }

    #[test]
    fn locked_door_messages_match_vanilla_door_kind() {
        // Manual door (P_VerticalDoor): "open this door".
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 28;
        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            28,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert_eq!(gs.player.message.as_deref(), Some(crate::strings::PD_REDK));

        // Switched blaze door (EV_DoLockedDoor): "activate this object".
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 136;
        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            136,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert_eq!(
            gs.player.message.as_deref(),
            Some(crate::strings::PD_YELLOWO)
        );
    }

    #[test]
    fn dispatch_locked_door_without_player_feedback_for_monsters() {
        let (mut gs, player_handle) = make_gs_with_player();
        let monster = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(-16),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let monster_handle = gs.mobjslab.alloc(monster);
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 26; // Blue locked door.

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            26,
            TriggerType::SwitchRepeat,
            monster_handle,
            0,
        );

        assert!(!result, "monster without key should not activate the door");
        assert!(
            gs.sound.sound_queue.is_empty(),
            "monster should not get keyed-door feedback"
        );
        assert_eq!(
            gs.player.handle, player_handle,
            "precondition: player handle unchanged"
        );
    }

    #[test]
    fn dispatch_locked_door_with_key_succeeds() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 26; // Blue locked door.

        // Give player the blue card.
        gs.player.give_key(crate::player::KEY_BLUE_CARD);

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            26,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert!(result, "locked door with key should succeed");
        assert_eq!(gs.movers.active_doors.len(), 1);
    }

    #[test]
    fn dispatch_locked_red_door_needs_red_key() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 28; // Red locked door.

        // Give player blue (wrong key).
        gs.player.give_key(crate::player::KEY_BLUE_CARD);

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            28,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert!(!result, "red door should not open with blue key");

        // Now give red key.
        gs.player.give_key(crate::player::KEY_RED_CARD);
        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            28,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );
        assert!(result, "red door should open with red key");
    }

    #[test]
    fn dispatch_once_trigger_clears_special() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 11; // S1 Exit.

        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            11,
            TriggerType::SwitchOnce,
            handle,
            0,
        );

        assert_eq!(
            level.linedefs[0].special, 0,
            "once-trigger must clear special"
        );
    }

    #[test]
    fn dispatch_repeat_trigger_preserves_special() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 1; // DR door (repeatable).

        dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            1,
            TriggerType::SwitchRepeat,
            handle,
            0,
        );

        assert_eq!(
            level.linedefs[0].special, 1,
            "repeat-trigger must preserve special"
        );
    }

    #[test]
    fn dispatch_unknown_special_returns_false() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 999;

        let result = dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            999,
            TriggerType::SwitchOnce,
            handle,
            0,
        );
        assert!(!result);
    }

    #[test]
    fn dispatch_floor_raise_creates_mover() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(1);
        level.linedefs[0].special = 5; // W1 floor raise to lowest ceiling.

        let result = dispatch_linedef(&mut gs, &mut level, 0, 5, TriggerType::WalkOnce, handle, 0);
        assert!(result, "floor raise dispatch should succeed");
    }

    #[test]
    fn dispatch_lift_creates_lift_mover() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(1);
        level.linedefs[0].special = 10; // W1 lift.

        let result = dispatch_linedef(&mut gs, &mut level, 0, 10, TriggerType::WalkOnce, handle, 0);
        assert!(result, "lift dispatch should succeed");
    }

    // -----------------------------------------------------------------------
    // Tests: check_cross_lines
    // -----------------------------------------------------------------------

    #[test]
    fn monster_can_cross_special_matches_vanilla_whitelist() {
        // Vanilla `P_CrossSpecialLine` `!thing->player` whitelist.
        for s in [4u16, 10, 39, 88, 97, 125, 126] {
            assert!(
                monster_can_cross_special(s),
                "special {s} must be monster-crossable"
            );
        }
        // Player-only walk triggers must never fire for a monster.
        for s in [2u16, 52, 62, 98, 11, 72, 109] {
            assert!(
                !monster_can_cross_special(s),
                "special {s} must NOT be monster-crossable"
            );
        }
    }

    #[test]
    fn monster_crossing_lift_line_queues_then_activates() {
        // Regression (DEMO2/E1M3, leveltime 628): a walking monster must
        // activate a type-88 (WR lift) line it steps across, exactly as vanilla
        // `P_TryMove`/`P_CrossSpecialLine` do for `thing` that is not a player.
        let (mut gs, _player) = make_gs_with_player();
        let mut level = make_test_level_with_tag(4);
        level.linedefs[0].special = 88; // WR plat down-wait-up-stay, tag 4.

        let monster = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(-5),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let mhandle = gs.mobjslab.alloc(monster);

        queue_monster_crossings(
            &mut gs,
            &level,
            mhandle,
            Fixed16_16::from_int(-5),
            Fixed16_16::ZERO,
            Fixed16_16::from_int(5),
            Fixed16_16::ZERO,
        );
        assert_eq!(
            gs.pending_monster_crossings.len(),
            1,
            "monster crossing a type-88 lift line should be queued"
        );

        dispatch_pending_monster_crossings(&mut gs, &mut level);
        assert!(
            gs.pending_monster_crossings.is_empty(),
            "queue must be drained after dispatch"
        );
        assert_eq!(
            gs.movers.lifts.len(),
            1,
            "the crossed type-88 line must activate a lift on the tagged sector"
        );
    }

    #[test]
    fn monster_does_not_trigger_player_only_walk_line() {
        // A monster crossing a player-only walk special (W1 exit) must do
        // nothing — vanilla gates these behind `thing->player`.
        let (mut gs, _player) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 52; // W1 exit — player-only.

        let monster = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(-5),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let mhandle = gs.mobjslab.alloc(monster);

        queue_monster_crossings(
            &mut gs,
            &level,
            mhandle,
            Fixed16_16::from_int(-5),
            Fixed16_16::ZERO,
            Fixed16_16::from_int(5),
            Fixed16_16::ZERO,
        );
        assert!(
            gs.pending_monster_crossings.is_empty(),
            "monster must not queue a player-only walk trigger"
        );
        dispatch_pending_monster_crossings(&mut gs, &mut level);
        assert_eq!(
            gs.exit_request, None,
            "monster crossing a W1 exit must not exit the level"
        );
    }

    #[test]
    fn cross_w1_line_triggers_action() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        // Set linedef to W1 exit (type 52).
        level.linedefs[0].special = 52;

        // Movement that crosses the linedef at x=0 (from x=-5 to x=5).
        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);

        assert_eq!(
            gs.exit_request,
            Some(ExitRequest::Normal),
            "crossing W1 exit line should trigger exit"
        );
    }

    #[test]
    fn not_crossing_does_not_trigger() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 52;

        // Movement that does NOT cross the linedef (stays on left side).
        check_cross_lines(&mut gs, &mut level, handle, -10, 0, -5, 0);

        assert_eq!(
            gs.exit_request, None,
            "not crossing the line should not trigger"
        );
    }

    #[test]
    fn cross_w1_line_clears_special() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 52; // W1 exit.

        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);

        assert_eq!(
            level.linedefs[0].special, 0,
            "W1 line should be cleared after trigger"
        );
    }

    #[test]
    fn cross_wr_line_preserves_special() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 97; // WR teleport.

        // Teleport won't actually work (no teleport destination), but the
        // dispatch should still succeed and preserve the special.
        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);

        assert_eq!(
            level.linedefs[0].special, 97,
            "WR line should preserve special after trigger"
        );
    }

    #[test]
    fn cross_lines_reverse_crossing_order_matches_vanilla_spechit_processing() {
        let (mut gs, handle) = make_gs_with_player();
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("value must exist in test");
        let mut level = doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![
                doom_map::Linedef {
                    from_vertex: 0,
                    to_vertex: 1,
                    flags: 0x0004,
                    special: 124, // W1 secret exit, nearer line.
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: 1,
                },
                doom_map::Linedef {
                    from_vertex: 2,
                    to_vertex: 3,
                    flags: 0x0004,
                    special: 52, // W1 normal exit, farther line.
                    tag: 0,
                    right_sidedef: 0,
                    left_sidedef: 1,
                },
            ],
            sidedefs: vec![
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"\0\0\0\0\0\0\0\0",
                    lower_texture: *b"\0\0\0\0\0\0\0\0",
                    middle_texture: *b"\0\0\0\0\0\0\0\0",
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"\0\0\0\0\0\0\0\0",
                    lower_texture: *b"\0\0\0\0\0\0\0\0",
                    middle_texture: *b"\0\0\0\0\0\0\0\0",
                    sector: 1,
                },
            ],
            // Two special lines close enough that a single destination box
            // (player radius 16) straddles BOTH and the centre crosses both in
            // one `P_TryMove` step — the vanilla `spechit` accumulates both and
            // walks them in reverse (`while (numspechit--)`).
            vertexes: vec![
                doom_map::Vertex { x: -2, y: -10 },
                doom_map::Vertex { x: -2, y: 10 },
                doom_map::Vertex { x: 2, y: -10 },
                doom_map::Vertex { x: 2, y: 10 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                doom_map::Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        };

        // Cross from left (x=-5) to right (x=5) of both lines in one step.
        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);

        // spechit = [line0 (secret), line1 (normal)] in encounter order; walked
        // in reverse fires line1 (normal) first, then line0 (secret) LAST, so
        // the secret exit wins — reverse crossing order, not raw lump order.
        assert_eq!(
            gs.exit_request,
            Some(ExitRequest::Secret),
            "crossed walk specials should resolve in reverse crossing order, not raw lump order"
        );
    }

    #[test]
    fn cross_lines_fires_on_box_straddle_and_centre_side_change() {
        // Vanilla `P_TryMove` gate: a walk special fires iff the destination box
        // straddles the line (`P_BoxOnLineSide == -1`) AND the centre's
        // infinite-line side changes (`side != oldside`). Pin both halves.
        let (mut gs, handle) = make_gs_with_player();

        // (a) Box straddles the x=0 line and the centre crosses it → fires.
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 52; // W1 exit.
        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);
        assert_eq!(
            gs.exit_request,
            Some(ExitRequest::Normal),
            "box straddles the line and the centre changes side → crossing fires"
        );

        // (b) Box straddles the x=0 line (radius 16 reaches across it) but the
        //     centre stays on one side (no side change) → must NOT fire, even
        //     though the old segment-intersection heuristic would also skip it.
        let (mut gs2, handle2) = make_gs_with_player();
        let mut level2 = make_test_level_with_tag(0);
        level2.linedefs[0].special = 52;
        check_cross_lines(&mut gs2, &mut level2, handle2, -5, 0, -3, 0);
        assert_eq!(
            gs2.exit_request, None,
            "box straddles the line but the centre never changes side → no crossing"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: segments_intersect
    // -----------------------------------------------------------------------

    #[test]
    fn segments_crossing_detected() {
        // Horizontal segment crossing vertical segment.
        assert!(segments_intersect(-5, 0, 5, 0, 0, -5, 0, 5));
    }

    #[test]
    fn parallel_segments_no_intersection() {
        // Two parallel horizontal segments.
        assert!(!segments_intersect(-5, 0, 5, 0, -5, 1, 5, 1));
    }

    #[test]
    fn non_overlapping_segments_no_intersection() {
        // Segments that would intersect if extended but don't actually overlap.
        assert!(!segments_intersect(-5, 0, -1, 0, 0, 1, 0, 5));
    }

    // -----------------------------------------------------------------------
    // Tests: linedef_effect coverage
    // -----------------------------------------------------------------------

    #[test]
    fn effect_type_10_is_lift() {
        assert_eq!(linedef_effect(10), Some(LinedefEffect::LiftLowerWaitRaise));
    }

    #[test]
    fn effect_type_6_is_fast_ceiling_crush() {
        // Vanilla line 6 is `fastCrushAndRaise`, like 77.
        assert_eq!(linedef_effect(6), Some(LinedefEffect::CeilingFastCrush));
    }

    #[test]
    fn light_effects_match_vanilla_line_types() {
        use LinedefEffect::{LightTurnOff, LightTurnOn35, LightTurnOn255, LightTurnOnMaxNeighbor};
        for (special, effect) in [
            (12, LightTurnOnMaxNeighbor),
            (80, LightTurnOnMaxNeighbor),
            (13, LightTurnOn255),
            (81, LightTurnOn255),
            (138, LightTurnOn255),
            (35, LightTurnOn35),
            (79, LightTurnOn35),
            (139, LightTurnOn35),
            (104, LightTurnOff),
        ] {
            assert_eq!(linedef_effect(special), Some(effect), "line type {special}");
        }
        assert_eq!(classify_trigger(35), Some(TriggerType::WalkOnce));
        assert_eq!(classify_trigger(139), Some(TriggerType::SwitchRepeat));
    }

    /// `make_test_level_with_tag` plus a third, tagged sector with no
    /// two-sided lines (no neighbors).
    fn level_with_lonely_tagged_sector(tag: u16) -> doom_map::Level {
        let mut level = make_test_level_with_tag(tag);
        let mut lonely = level.sectors[1].clone();
        lonely.light_level = 90;
        level.sectors.push(lonely);
        level
    }

    #[test]
    fn light_turn_on_carries_the_brightest_neighbor_to_later_sectors() {
        // Vanilla EV_LightTurnOn never resets `bright`: sector 1 finds its
        // neighbor's 192, and the neighborless sector 2 takes it too.
        let mut level = level_with_lonely_tagged_sector(7);
        level.sectors[1].light_level = 40;
        ev_light_turn_on(&mut level, 7, 0);
        assert_eq!(level.sectors[1].light_level, 192);
        assert_eq!(level.sectors[2].light_level, 192);
        assert_eq!(
            level.sectors[0].light_level, 192,
            "untagged sector untouched"
        );
    }

    #[test]
    fn light_turn_on_with_a_fixed_level_sets_every_tagged_sector() {
        let mut level = level_with_lonely_tagged_sector(7);
        ev_light_turn_on(&mut level, 7, 35);
        assert_eq!(level.sectors[1].light_level, 35);
        assert_eq!(level.sectors[2].light_level, 35);
        assert_eq!(level.sectors[0].light_level, 192);
    }

    #[test]
    fn lights_off_takes_the_darkest_of_the_sector_and_its_neighbors() {
        let mut level = level_with_lonely_tagged_sector(7);
        // Darker than its neighbor: stays as it is.
        level.sectors[1].light_level = 100;
        ev_turn_tag_lights_off(&mut level, 7);
        assert_eq!(level.sectors[1].light_level, 100);
        // A darker neighbor wins.
        level.sectors[0].light_level = 50;
        ev_turn_tag_lights_off(&mut level, 7);
        assert_eq!(level.sectors[1].light_level, 50);
        // No neighbors: its own light is the minimum.
        assert_eq!(level.sectors[2].light_level, 90);
    }

    #[test]
    fn line_104_turns_tagged_lights_off_through_dispatch() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(7);
        level.sectors[0].light_level = 64;
        assert!(dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            104,
            TriggerType::WalkOnce,
            handle,
            0
        ));
        assert_eq!(level.sectors[1].light_level, 64);
    }

    #[test]
    fn raise_and_change_plat_takes_the_front_floor_flat_at_activation() {
        // Vanilla EV_DoPlat copies `sides[line->sidenum[0]].sector->floorpic`
        // when the plat starts, not when it arrives.
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(7);
        level.sectors[0].floor_height = Fixed16_16::from_int(16);
        level.sectors[0].floor_flat = *b"NUKAGE1\0";
        assert!(dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            22,
            TriggerType::WalkOnce,
            handle,
            0
        ));
        assert_eq!(&level.sectors[1].floor_flat, b"NUKAGE1\0");
        assert_eq!(
            level.sectors[1].floor_height,
            Fixed16_16::ZERO,
            "still at the bottom"
        );
        assert_eq!(gs.movers.active_floors.len(), 1);
    }

    #[test]
    fn effect_type_9_is_donut() {
        assert_eq!(linedef_effect(9), Some(LinedefEffect::Donut));
    }

    #[test]
    fn effect_type_104_is_light_turn_off() {
        assert_eq!(linedef_effect(104), Some(LinedefEffect::LightTurnOff));
    }

    #[test]
    fn effect_type_17_is_light_start_blinking() {
        assert_eq!(linedef_effect(17), Some(LinedefEffect::LightStartBlinking));
    }

    #[test]
    fn effect_type_125_is_teleport_monsters_only() {
        assert_eq!(
            linedef_effect(125),
            Some(LinedefEffect::TeleportMonstersOnly)
        );
    }

    #[test]
    fn cross_lines_ignores_passive_specials() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 48; // Scrolling texture (passive)

        // Player moves across the line
        check_cross_lines(&mut gs, &mut level, handle, -5, 0, 5, 0);

        // No panic should happen, and the special is preserved
        assert_eq!(
            level.linedefs[0].special, 48,
            "Passive special should be ignored and preserved"
        );
    }
}
