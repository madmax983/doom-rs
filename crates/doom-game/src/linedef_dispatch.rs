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

use doom_map::Level;

use crate::ceiling::{CeilingAction, ceiling_action, do_ceiling_action};
use crate::doors::{ev_do_door, ev_vertical_door};
use crate::floors::{StairType, ev_build_stairs, ev_do_donut, ev_do_floor_line};
use crate::mobj::MobjHandle;
use crate::movement::LineCrossing;
use crate::plats::{ev_do_plat, ev_stop_plat};
use crate::state::{
    DoorKind, ExitRequest, FloorType, GameState, LockedDoorColor, PlatType, SoundRequest,
};
use crate::switch::KeyType;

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
    Some(match special {
        // P_CrossSpecialLine, "TRIGGERS" (the special is cleared).
        2..=6
        | 8
        | 10
        | 12
        | 13
        | 16
        | 17
        | 19
        | 22
        | 25
        | 30
        | 35..=40
        | 44
        | 52..=54
        | 56..=59
        | 100
        | 104
        | 108..=110
        | 119
        | 121
        | 124
        | 125
        | 130
        | 141 => WalkOnce,

        // P_CrossSpecialLine, "RETRIGGERS".
        72..=77 | 79..=84 | 86..=98 | 105..=107 | 120 | 126 | 128 | 129 => WalkRepeat,

        // P_UseSpecialLine: the manual doors that EV_VerticalDoor clears, then
        // the switches with `P_ChangeSwitchTexture(line, 0)`.
        31..=34
        | 118
        | 7
        | 9
        | 11
        | 14
        | 15
        | 18
        | 20
        | 21
        | 23
        | 29
        | 41
        | 49
        | 50
        | 51
        | 55
        | 71
        | 101..=103
        | 111..=113
        | 122
        | 127
        | 131
        | 133
        | 135
        | 137
        | 140 => SwitchOnce,

        // P_UseSpecialLine: the raise doors, then the buttons
        // (`P_ChangeSwitchTexture(line, 1)`).
        1
        | 26..=28
        | 117
        | 42
        | 43
        | 45
        | 60..=70
        | 99
        | 114..=116
        | 123
        | 132
        | 134
        | 136
        | 138
        | 139 => SwitchRepeat,

        // P_ShootSpecialLine.
        24 | 47 => GunOnce,
        46 => GunRepeat,

        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Linedef effect types
// ---------------------------------------------------------------------------

/// What effect a linedef activation produces: the vanilla `EV_*` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinedefEffect {
    /// `EV_DoDoor(line, kind)` on the tagged sectors.
    Door(DoorKind),
    /// `EV_VerticalDoor(line, thing)`: the door behind the line, used by
    /// hand, and the key it needs.
    ManualDoor(Option<LockedDoorColor>),
    /// `EV_DoLockedDoor(line, blazeOpen, thing)`: a switch that needs a key.
    LockedDoor(LockedDoorColor),
    /// `EV_DoFloor(line, kind)`.
    Floor(FloorType),
    /// `EV_DoPlat(line, kind, amount)`.
    Plat(PlatType, i32),
    /// `EV_StopPlat(line)`.
    PlatStop,
    /// `EV_DoCeiling` or `EV_CeilingCrushStop`.
    Ceiling(CeilingAction),
    /// `EV_BuildStairs(line, kind)`.
    Stairs(StairType),
    /// `EV_DoDonut(line)`.
    Donut,

    // Lights
    /// Turn sector light to 255.
    LightTurnOn255,
    /// Turn sector light to 35 ("lights very dark").
    LightTurnOn35,
    /// Turn sector light to max neighbor brightness.
    LightTurnOnMaxNeighbor,
    /// Turn sector light off (to the darkest of itself and its neighbors).
    LightTurnOff,
    /// `EV_StartLightStrobing`: start light blinking.
    LightStartBlinking,

    // Specials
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
    use LockedDoorColor::{Blue, Red, Yellow};
    // Vanilla line 40 also calls `EV_DoFloor(line, lowerFloorToLowest)`, but
    // the ceiling it just started owns the sector, so the floor never moves.
    if let Some(action) = ceiling_action(special) {
        return Some(Ceiling(action));
    }
    Some(match special {
        // Doors
        4 | 29 | 63 | 90 => Door(DoorKind::Normal),
        2 | 46 | 61 | 86 | 103 => Door(DoorKind::Open),
        3 | 42 | 50 | 75 => Door(DoorKind::Close),
        16 | 76 => Door(DoorKind::Close30ThenOpen),
        105 | 108 | 111 | 114 => Door(DoorKind::BlazeRaise),
        106 | 109 | 112 | 115 => Door(DoorKind::BlazeOpen),
        107 | 110 | 113 | 116 => Door(DoorKind::BlazeClose),
        1 | 31 | 117 | 118 => ManualDoor(None),
        26 | 32 => ManualDoor(Some(Blue)),
        27 | 34 => ManualDoor(Some(Yellow)),
        28 | 33 => ManualDoor(Some(Red)),
        99 | 133 => LockedDoor(Blue),
        134 | 135 => LockedDoor(Red),
        136 | 137 => LockedDoor(Yellow),

        // Floors
        19 | 45 | 83 | 102 => Floor(FloorType::LowerFloor),
        23 | 38 | 60 | 82 => Floor(FloorType::LowerFloorToLowest),
        36 | 70 | 71 | 98 => Floor(FloorType::TurboLower),
        37 | 84 => Floor(FloorType::LowerAndChange),
        5 | 24 | 64 | 91 | 101 => Floor(FloorType::RaiseFloor),
        55 | 56 | 65 | 94 => Floor(FloorType::RaiseFloorCrush),
        18 | 69 | 119 | 128 => Floor(FloorType::RaiseFloorToNearest),
        129..=132 => Floor(FloorType::RaiseFloorTurbo),
        58 | 92 => Floor(FloorType::RaiseFloor24),
        59 | 93 => Floor(FloorType::RaiseFloor24AndChange),
        30 | 96 => Floor(FloorType::RaiseToTexture),
        140 => Floor(FloorType::RaiseFloor512),

        // Platforms
        10 | 21 | 62 | 88 => Plat(PlatType::DownWaitUpStay, 0),
        120..=123 => Plat(PlatType::BlazeDwus, 0),
        20 | 22 | 47 | 68 | 95 => Plat(PlatType::RaiseToNearestAndChange, 0),
        15 | 66 => Plat(PlatType::RaiseAndChange, 24),
        14 | 67 => Plat(PlatType::RaiseAndChange, 32),
        53 | 87 => Plat(PlatType::PerpetualRaise, 0),
        54 | 89 => PlatStop,

        // Stairs and donut
        7 | 8 => Stairs(StairType::Build8),
        100 | 127 => Stairs(StairType::Turbo16),
        9 => Donut,

        // Lights
        // p_spec.c / p_switch.c: EV_LightTurnOn(line, 0 | 255 | 35) and
        // EV_TurnTagLightsOff.
        12 | 80 => LightTurnOnMaxNeighbor,
        13 | 81 | 138 => LightTurnOn255,
        35 | 79 | 139 => LightTurnOn35,
        104 => LightTurnOff,
        17 => LightStartBlinking,

        // Specials
        11 | 52 => Exit,
        51 | 124 => SecretExit,
        39 | 97 => Teleport,
        125 | 126 => TeleportMonstersOnly,

        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Main dispatch
// ---------------------------------------------------------------------------

/// Dispatch a linedef activation to the appropriate handler.
///
/// Returns `true` if the action was executed (for once-triggers to clear the
/// special). Returns `false` if the linedef could not be activated (e.g.,
/// locked door without key, unknown special) or if every sector it moves
/// already has a mover (vanilla `rtn == 0`: a switch then stays as it is).
pub fn dispatch_linedef(
    gs: &mut GameState,
    level: &mut Level,
    linedef_index: usize,
    special: u16,
    trigger: TriggerType,
    activator: MobjHandle,
    from_side: u8,
) -> bool {
    // `P_UseSpecialLine`: only the front sides of lines are usable.
    if from_side != 0 && matches!(trigger, TriggerType::SwitchOnce | TriggerType::SwitchRepeat) {
        return false;
    }

    let Some(effect) = linedef_effect(special) else {
        return false;
    };

    let executed = dispatch_effect(gs, level, linedef_index, effect, activator, from_side);

    // Vanilla `P_CrossSpecialLine` clears a W1 special whether or not its
    // effect started anything, except a teleport (39, 125), which clears only
    // when the thing teleported. A gun line changes its texture (and so
    // clears a G1 special) regardless too; a switch only when it started
    // something.
    let teleport = matches!(
        effect,
        LinedefEffect::Teleport | LinedefEffect::TeleportMonstersOnly
    );
    let clears = match trigger {
        TriggerType::WalkOnce => executed || !teleport,
        TriggerType::GunOnce => true,
        TriggerType::SwitchOnce => executed,
        TriggerType::WalkRepeat | TriggerType::SwitchRepeat | TriggerType::GunRepeat => false,
    };
    if clears && let Some(ld) = level.linedefs.get_mut(linedef_index) {
        ld.special = 0;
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
    effect: LinedefEffect,
    activator: MobjHandle,
    from_side: u8,
) -> bool {
    use LinedefEffect::*;

    let (tag, special) = level
        .linedefs
        .get(linedef_index)
        .map_or((0, 0), |ld| (ld.tag, ld.special));
    match effect {
        Door(kind) => return ev_do_door(gs, level, tag, kind),
        ManualDoor(lock) => {
            return lock.is_none_or(|color| has_key(gs, activator, color, true))
                && ev_vertical_door(gs, level, linedef_index, activator);
        }
        LockedDoor(color) => {
            return has_key(gs, activator, color, false)
                && ev_do_door(gs, level, tag, DoorKind::BlazeOpen);
        }
        Floor(kind) => return ev_do_floor_line(gs, level, linedef_index, kind),
        Plat(kind, amount) => return ev_do_plat(gs, level, linedef_index, kind, amount),
        PlatStop => ev_stop_plat(gs, tag),
        Ceiling(action) => return do_ceiling_action(gs, level, tag, action),
        Stairs(kind) => return ev_build_stairs(gs, level, tag, kind),
        Donut => return ev_do_donut(gs, level, tag),
        LightTurnOn255 => ev_light_turn_on(level, tag, 255),
        LightTurnOn35 => ev_light_turn_on(level, tag, 35),
        LightTurnOnMaxNeighbor => ev_light_turn_on(level, tag, 0),
        LightTurnOff => ev_turn_tag_lights_off(level, tag),
        LightStartBlinking => crate::specials::ev_start_light_strobing(gs, level, tag),
        Exit => gs.exit_request = Some(ExitRequest::Normal),
        SecretExit => gs.exit_request = Some(ExitRequest::Secret),
        // `P_CrossSpecialLine`: 39/97 teleport anything, 125/126 only
        // non-players (`!thing->player`), and `EV_Teleport` reports whether the
        // thing moved.
        Teleport | TeleportMonstersOnly => {
            return crate::teleport::cross_teleport_line(
                gs, level, special, tag, from_side, activator,
            );
        }
    }
    true
}

/// Whether `activator` is the player and has a card or skull of `color`.
///
/// A player without one is told so. The manual doors (`EV_VerticalDoor`) say
/// "open this door", the switched ones (`EV_DoLockedDoor`) "activate this
/// object". A monster never opens a locked door, whatever the player holds.
fn has_key(
    gs: &mut GameState,
    activator: MobjHandle,
    color: LockedDoorColor,
    manual: bool,
) -> bool {
    if activator == MobjHandle::NULL || activator != gs.player.handle {
        return false;
    }
    let keys = match color {
        LockedDoorColor::Blue => [KeyType::BlueCard, KeyType::BlueSkull],
        LockedDoorColor::Red => [KeyType::RedCard, KeyType::RedSkull],
        LockedDoorColor::Yellow => [KeyType::YellowCard, KeyType::YellowSkull],
    };
    if keys
        .into_iter()
        .any(|key| crate::switch::player_has_key(gs, key))
    {
        return true;
    }
    queue_locked_door_feedback(gs, activator, color, manual);
    false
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
        crate::sound_prop::queue_sound(gs, SoundRequest::PlayerUseLockedDoor(color));
    }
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
        // only sees that after its thinker.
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
/// `queue_monster_crossings`, then clear the queue. The thinker loop calls it
/// right after the monster that crossed them, so a lift it starts is next in
/// creation order and takes its first step on the same tic.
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

/// Vanilla `P_ShootSpecialLine` for every line this thinker's shots hit or
/// passed through, in order.
///
/// `PTR_ShootTraverse` calls it in the middle of the shot; the attack code
/// only borrows the level, so the lines wait in
/// [`GameState::pending_shot_lines`] until the shooter is done. Each entry
/// reads the line's special again, so the second pellet that hits a G1 line
/// does nothing.
pub fn dispatch_pending_shot_lines(gs: &mut GameState, level: &mut Level) {
    for (line, shooter) in core::mem::take(&mut gs.pending_shot_lines) {
        shoot_special_line(gs, level, line, shooter);
    }
}

/// Vanilla `P_ShootSpecialLine`: lines 24 and 47 work once and only for the
/// player, line 46 opens its door for anyone, every time.
///
/// The switch texture flips whether or not a sector started to move.
fn shoot_special_line(gs: &mut GameState, level: &mut Level, line: usize, shooter: MobjHandle) {
    let Some(special) = level.linedefs.get(line).map(|ld| ld.special) else {
        return;
    };
    let Some(trigger @ (TriggerType::GunOnce | TriggerType::GunRepeat)) = classify_trigger(special)
    else {
        return;
    };
    if shooter != gs.player.handle && trigger == TriggerType::GunOnce {
        return;
    }
    dispatch_linedef(gs, level, line, special, trigger, shooter, 0);
    crate::switch::change_switch_texture(gs, level, line, trigger == TriggerType::GunRepeat);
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
    use crate::state::{CeilingType, GameState};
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
    fn trigger_type_46_is_gun_repeat() {
        assert_eq!(classify_trigger(46), Some(TriggerType::GunRepeat));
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
    fn effect_type_1_is_a_manual_door() {
        assert_eq!(linedef_effect(1), Some(LinedefEffect::ManualDoor(None)));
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
        assert_eq!(
            linedef_effect(7),
            Some(LinedefEffect::Stairs(StairType::Build8))
        );
    }

    #[test]
    fn effect_type_39_is_teleport() {
        assert_eq!(linedef_effect(39), Some(LinedefEffect::Teleport));
    }

    #[test]
    fn effect_type_2_is_door_open() {
        assert_eq!(linedef_effect(2), Some(LinedefEffect::Door(DoorKind::Open)));
    }

    #[test]
    fn effect_type_26_is_locked_blue() {
        assert_eq!(
            linedef_effect(26),
            Some(LinedefEffect::ManualDoor(Some(LockedDoorColor::Blue)))
        );
    }

    #[test]
    fn effect_type_27_is_locked_yellow() {
        assert_eq!(
            linedef_effect(27),
            Some(LinedefEffect::ManualDoor(Some(LockedDoorColor::Yellow)))
        );
    }

    #[test]
    fn effect_type_28_is_locked_red() {
        assert_eq!(
            linedef_effect(28),
            Some(LinedefEffect::ManualDoor(Some(LockedDoorColor::Red)))
        );
    }

    #[test]
    fn effect_type_100_is_stairs_turbo16() {
        assert_eq!(
            linedef_effect(100),
            Some(LinedefEffect::Stairs(StairType::Turbo16))
        );
    }

    #[test]
    fn effect_multiple_types_map_to_door_open() {
        for &special in &[2, 46, 61, 86, 103] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::Door(DoorKind::Open)),
                "special {special} should map to DoorOpen"
            );
        }
    }

    /// Every line that has a trigger does something, and the other way round
    /// (`P_CrossSpecialLine`, `P_UseSpecialLine`, `P_ShootSpecialLine`).
    #[test]
    fn triggers_and_effects_cover_the_same_lines() {
        for special in 0..=300 {
            assert_eq!(
                classify_trigger(special).is_some(),
                linedef_effect(special).is_some(),
                "line {special}"
            );
        }
        // 48 scrolls, 78 and 85 are not in vanilla; 141 is the last line.
        let missing: Vec<u16> = (1..=141)
            .filter(|&special| classify_trigger(special).is_none())
            .collect();
        assert_eq!(missing, vec![48, 78, 85]);
    }

    /// Lines whose trigger or effect used to differ from vanilla.
    #[test]
    fn corrected_lines_match_vanilla() {
        use LinedefEffect::{Door, Floor, Stairs};
        use TriggerType::{GunRepeat, SwitchOnce, SwitchRepeat, WalkOnce, WalkRepeat};
        for (special, trigger, effect) in [
            (8, WalkOnce, Stairs(StairType::Build8)),
            (46, GunRepeat, Door(DoorKind::Open)),
            (50, SwitchOnce, Door(DoorKind::Close)),
            (55, SwitchOnce, Floor(FloorType::RaiseFloorCrush)),
            (111, SwitchOnce, Door(DoorKind::BlazeRaise)),
            (112, SwitchOnce, Door(DoorKind::BlazeOpen)),
            (113, SwitchOnce, Door(DoorKind::BlazeClose)),
            (114, SwitchRepeat, Door(DoorKind::BlazeRaise)),
            (115, SwitchRepeat, Door(DoorKind::BlazeOpen)),
            (116, SwitchRepeat, Door(DoorKind::BlazeClose)),
            (117, SwitchRepeat, LinedefEffect::ManualDoor(None)),
            (118, SwitchOnce, LinedefEffect::ManualDoor(None)),
            (119, WalkOnce, Floor(FloorType::RaiseFloorToNearest)),
            (128, WalkRepeat, Floor(FloorType::RaiseFloorToNearest)),
            (129, WalkRepeat, Floor(FloorType::RaiseFloorTurbo)),
            (130, WalkOnce, Floor(FloorType::RaiseFloorTurbo)),
            (131, SwitchOnce, Floor(FloorType::RaiseFloorTurbo)),
            (132, SwitchRepeat, Floor(FloorType::RaiseFloorTurbo)),
            (140, SwitchOnce, Floor(FloorType::RaiseFloor512)),
        ] {
            assert_eq!(classify_trigger(special), Some(trigger), "line {special}");
            assert_eq!(linedef_effect(special), Some(effect), "line {special}");
        }
    }

    /// Every line starts a mover of its own kind on the tagged sector.
    #[test]
    fn every_mover_line_dispatches() {
        for special in 1..=141 {
            let Some(effect) = linedef_effect(special) else {
                continue;
            };
            let (mut gs, handle) = make_gs_with_player();
            gs.player.keys = 0x3f;
            let mut level = make_test_level_with_tag(7);
            level.linedefs[0].special = special;
            let trigger = classify_trigger(special).expect("trigger");
            let started = dispatch_linedef(&mut gs, &mut level, 0, special, trigger, handle, 0);
            let m = &gs.movers;
            let counts = [
                m.active_doors.len(),
                m.active_floors.len(),
                m.active_plats.len(),
                m.active_ceilings.len(),
            ];
            let want = match effect {
                LinedefEffect::Door(_)
                | LinedefEffect::ManualDoor(_)
                | LinedefEffect::LockedDoor(_) => [1, 0, 0, 0],
                LinedefEffect::Floor(_) | LinedefEffect::Stairs(_) => [0, 1, 0, 0],
                LinedefEffect::Plat(..) => [0, 0, 1, 0],
                LinedefEffect::Ceiling(CeilingAction::Start(_)) => [0, 0, 0, 1],
                // The ring is sector 0; its only line backs onto the pillar,
                // so the donut has no model and nothing moves.
                _ => [0, 0, 0, 0],
            };
            assert_eq!(counts, want, "line {special}");
            if want != [0, 0, 0, 0] {
                assert!(started, "line {special}");
            }
        }
    }

    #[test]
    fn effect_unknown_returns_none() {
        assert_eq!(linedef_effect(999), None);
    }

    #[test]
    fn effect_type_53_is_perpetual_lift_start() {
        assert_eq!(
            linedef_effect(53),
            Some(LinedefEffect::Plat(PlatType::PerpetualRaise, 0))
        );
    }

    #[test]
    fn effect_type_57_is_ceiling_crush_stop() {
        assert_eq!(
            linedef_effect(57),
            Some(LinedefEffect::Ceiling(CeilingAction::Stop))
        );
    }

    #[test]
    fn effect_type_23_is_floor_lower_to_lowest() {
        assert_eq!(
            linedef_effect(23),
            Some(LinedefEffect::Floor(FloorType::LowerFloorToLowest))
        );
    }

    #[test]
    fn effect_raise_and_change_plats_are_classified_separately() {
        // Vanilla EV_DoPlat(raiseToNearestAndChange) — these move at
        // PLATSPEED/2 (half a unit per tic), distinct from the whole-speed
        // floor raisers (18/69).
        for &special in &[20, 22, 47, 68, 95] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::Plat(PlatType::RaiseToNearestAndChange, 0)),
                "special {special} is a raiseToNearestAndChange plat",
            );
        }
        // Whole-speed floor raisers stay on the floor effect.
        for &special in &[18, 69] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::Floor(FloorType::RaiseFloorToNearest)),
                "special {special} is a whole-speed raiseFloorToNearest",
            );
        }
        // Vanilla EV_DoPlat(raiseAndChange, 24/32) — also half a unit per tic.
        for &special in &[15, 66] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::Plat(PlatType::RaiseAndChange, 24)),
                "special {special} is a raiseAndChange-24 plat",
            );
        }
        assert_eq!(
            linedef_effect(14),
            Some(LinedefEffect::Plat(PlatType::RaiseAndChange, 32)),
            "special 14 is a raiseAndChange-32 plat",
        );
        assert_eq!(
            linedef_effect(67),
            Some(LinedefEffect::Plat(PlatType::RaiseAndChange, 32)),
            "special 67 is a raiseAndChange-32 plat",
        );
        // Whole-speed raise-by-24 floors stay on the floor effect.
        for (special, kind) in [
            (58, FloorType::RaiseFloor24),
            (59, FloorType::RaiseFloor24AndChange),
            (92, FloorType::RaiseFloor24),
            (93, FloorType::RaiseFloor24AndChange),
        ] {
            assert_eq!(
                linedef_effect(special),
                Some(LinedefEffect::Floor(kind)),
                "special {special}",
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
            assert_eq!(gs.movers.active_doors[0].top_wait, 150, "type {special}");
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
        assert_eq!(gs.movers.active_doors, Vec::new());
        assert_eq!(level.linedefs[0].special, 31);
    }

    /// `P_UseSpecialLine` returns at once for the back of a line ("only front
    /// sides"), manual doors included.
    #[test]
    fn dispatch_back_side_never_works_a_manual_door() {
        let (mut gs, handle) = make_gs_with_player();
        let mut level = make_test_level_with_tag(0);
        level.linedefs[0].special = 1;
        assert!(!dispatch_linedef(
            &mut gs,
            &mut level,
            0,
            1,
            TriggerType::SwitchRepeat,
            handle,
            1,
        ));
        assert_eq!(gs.movers.active_doors, Vec::new());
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
        assert_eq!(gs.movers.active_doors, Vec::new());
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
            gs.movers.active_plats.len(),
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
        assert_eq!(
            linedef_effect(10),
            Some(LinedefEffect::Plat(PlatType::DownWaitUpStay, 0))
        );
    }

    #[test]
    fn effect_type_6_is_fast_ceiling_crush() {
        // Vanilla line 6 is `fastCrushAndRaise`, like 77.
        assert_eq!(
            linedef_effect(6),
            Some(LinedefEffect::Ceiling(CeilingAction::Start(
                CeilingType::FastCrushAndRaise
            )))
        );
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
        assert_eq!(gs.movers.active_plats.len(), 1);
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

#[cfg(test)]
#[path = "gun_lines_tests.rs"]
mod gun_lines_tests;
