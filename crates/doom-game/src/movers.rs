use crate::prelude::*;
use doom_types::Fixed16_16;

/// Vanilla `vldoor_e`: the kind of door.
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DoorKind {
    /// `vld_normal`: open, wait, close.
    Normal,
    /// `vld_close30ThenOpen`: close, wait 30 seconds, open.
    Close30ThenOpen,
    /// `vld_close`: close and stay closed.
    Close,
    /// `vld_open`: open and stay open.
    Open,
    /// `vld_raiseIn5Mins`: wait 5 minutes, then behave as `Normal`.
    RaiseIn5Mins,
    /// `vld_blazeRaise`: a fast `Normal`.
    BlazeRaise,
    /// `vld_blazeOpen`: a fast `Open`.
    BlazeOpen,
    /// `vld_blazeClose`: a fast `Close`.
    BlazeClose,
}

/// Vanilla `vldoor_t::direction`.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DoorDirection {
    /// `-1`: closing.
    Down,
    /// `0`: waiting at the top, or at the bottom for a close-30 door.
    Waiting,
    /// `1`: opening.
    Up,
    /// `2`: the first wait of a `RaiseIn5Mins` door.
    InitialWait,
}

/// Vanilla `vldoor_t`: an active door (`p_doors.c`), run by
/// [`crate::doors::t_vertical_door`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoorMover {
    /// Place in the thinker list (see [`crate::thinkers`]).
    pub thinker: u32,
    /// Index into `level.sectors`.
    pub sector_index: usize,
    /// Vanilla `type`.
    pub kind: DoorKind,
    /// Vanilla `topheight`: the open ceiling height.
    pub top_height: Fixed16_16,
    /// Vanilla `speed`, never negative.
    pub speed: Fixed16_16,
    /// Vanilla `direction`.
    pub direction: DoorDirection,
    /// Vanilla `topwait`: tics to wait at the top.
    pub top_wait: i32,
    /// Vanilla `topcountdown`: tics left in the current wait.
    pub top_countdown: i32,
}

// ---------------------------------------------------------------------------
// Ceiling / floor mover types
// ---------------------------------------------------------------------------

/// Direction a ceiling or floor is currently moving.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MoveDirection {
    /// Moving vertically upward.
    Up,
    /// Moving vertically downward.
    Down,
}

/// Vanilla `ceiling_e`: the kind of ceiling mover.
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CeilingType {
    /// `lowerToFloor` (lines 41, 43): lower to the floor and stop.
    LowerToFloor,
    /// `crushAndRaise` (lines 25, 49, 73): perpetual crusher at `CEILSPEED`
    /// between its start height and floor + 8, slowed to `CEILSPEED / 8`
    /// while crushing.
    CrushAndRaise,
    /// `lowerAndCrush` (lines 44, 72): lower to floor + 8 and stop. Does not
    /// crush: it stalls (and slows to `CEILSPEED / 8`) on a live thing.
    LowerAndCrush,
    /// `fastCrushAndRaise` (lines 6, 77): perpetual crusher at
    /// `2 * CEILSPEED` that never slows down.
    FastCrushAndRaise,
    /// `silentCrushAndRaise` (line 141): `CrushAndRaise` without `stnmov`,
    /// with `pstop` at each end of the stroke.
    SilentCrush,
    /// `raiseToHighest` (line 40): raise to the highest neighbouring ceiling
    /// and stop.
    RaiseToHighest,
}

/// Vanilla `ceiling_t`: an active ceiling mover (`p_ceilng.c`).
///
/// Created by [`crate::ceiling::ev_do_ceiling`], kept in
/// `GameState::movers.active_ceilings` (vanilla `activeceilings[]`) and moved
/// one step per tic by [`crate::ceiling::t_move_ceiling`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CeilingMover {
    /// Place in the thinker list (see [`crate::thinkers`]).
    pub thinker: u32,
    /// Index into `level.sectors`.
    pub sector_index: usize,
    /// Vanilla `type`: what the ceiling does at each end of its stroke.
    pub ceiling_type: CeilingType,
    /// Vanilla `topheight`: where a rising ceiling stops.
    pub top_height: Fixed16_16,
    /// Vanilla `bottomheight`: where a lowering ceiling stops.
    pub bottom_height: Fixed16_16,
    /// Vanilla `speed`. Crushers drop to `CEILSPEED / 8` while crushing and
    /// go back to `CEILSPEED` at the bottom of their stroke.
    pub speed: Fixed16_16,
    /// Vanilla `crush`: a lowering ceiling keeps moving into things that do
    /// not fit, damaging them, instead of stalling.
    pub crush: bool,
    /// The direction the ceiling moves, or will move again once it leaves
    /// stasis (vanilla `direction`, or `olddirection` while `direction == 0`).
    pub direction: MoveDirection,
    /// Vanilla `direction == 0`: stopped by `EV_CeilingCrushStop` (lines 57
    /// and 74) until a crusher line with the same tag restarts it.
    pub in_stasis: bool,
    /// Tag of the ceiling's sector (vanilla `tag`), matched by stop and
    /// restart lines.
    pub tag: u16,
}

/// What a plane does to a thing that no longer fits (vanilla's `crush`
/// argument of `T_MovePlane`).
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CrushBehavior {
    /// `false`: the plane goes back.
    NoCrush,
    /// `true`: the plane keeps moving and the thing takes damage.
    Crush,
    /// The value vanilla leaves uninitialised in the floors of a staircase:
    /// neither `false` nor equal to `true`. The thing takes damage *and* the
    /// plane goes back.
    CrushAndRevert,
}

/// Vanilla `floor_e`: the kind of moving floor.
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FloorType {
    /// `lowerFloor`: down to the highest neighbouring floor.
    LowerFloor,
    /// `lowerFloorToLowest`: down to the lowest neighbouring floor.
    LowerFloorToLowest,
    /// `turboLower`: fast, down to 8 above the highest neighbouring floor.
    TurboLower,
    /// `raiseFloor`: up to the lowest neighbouring ceiling, or its own.
    RaiseFloor,
    /// `raiseFloorToNearest`: up to the next higher neighbouring floor.
    RaiseFloorToNearest,
    /// `raiseToTexture`: up by the shortest lower texture around it.
    RaiseToTexture,
    /// `lowerAndChange`: `LowerFloorToLowest`, then take the flat and special
    /// of the neighbour at that height.
    LowerAndChange,
    /// `raiseFloor24`: up by 24.
    RaiseFloor24,
    /// `raiseFloor24AndChange`: up by 24, taking the flat and special of the
    /// line's front sector as it starts.
    RaiseFloor24AndChange,
    /// `raiseFloorCrush`: `RaiseFloor` less 8, crushing.
    RaiseFloorCrush,
    /// `raiseFloorTurbo`: a fast `RaiseFloorToNearest`.
    RaiseFloorTurbo,
    /// `donutRaise`: the ring of a donut, which changes flat and special when
    /// it arrives.
    DonutRaise,
    /// `raiseFloor512`: up by 512.
    RaiseFloor512,
}

/// Vanilla `floormove_t`: a moving floor (`p_floor.c`), run by
/// [`crate::floors::t_move_floor`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FloorMover {
    /// Place in the thinker list (see [`crate::thinkers`]).
    pub thinker: u32,
    /// Index into `level.sectors`.
    pub sector_index: usize,
    /// Vanilla `type`.
    pub floor_type: FloorType,
    /// Vanilla `crush`.
    pub crush: CrushBehavior,
    /// Vanilla `direction`.
    pub direction: MoveDirection,
    /// Vanilla `newspecial`: the special `LowerAndChange` and `DonutRaise`
    /// give the sector on arrival.
    pub new_special: u16,
    /// Vanilla `texture`: the floor flat they give it.
    pub texture: [u8; 8],
    /// Vanilla `floordestheight`.
    pub dest_height: Fixed16_16,
    /// Vanilla `speed`.
    pub speed: Fixed16_16,
}

/// Vanilla `plattype_e`: the kind of platform.
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PlatType {
    /// `perpetualRaise`: up and down until stopped.
    PerpetualRaise,
    /// `downWaitUpStay`: the lift.
    DownWaitUpStay,
    /// `raiseAndChange`: up by a given height, taking a new flat.
    RaiseAndChange,
    /// `raiseToNearestAndChange`: up to the next higher neighbouring floor,
    /// taking a new flat and losing its special.
    RaiseToNearestAndChange,
    /// `blazeDWUS`: the fast lift.
    BlazeDwus,
}

/// Vanilla `plat_e`: what a platform is doing.
///
/// The `repr(u8)` values are saved in savegames: do not reorder.
#[derive(strum_macros::FromRepr, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PlatStatus {
    /// Moving up.
    Up,
    /// Moving down.
    Down,
    /// Waiting at a stop.
    Waiting,
    /// Stopped by `EV_StopPlat` until restarted.
    InStasis,
}

/// Vanilla `plat_t`: a platform (`p_plats.c`), run by
/// [`crate::plats::t_plat_raise`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatMover {
    /// Place in the thinker list (see [`crate::thinkers`]).
    pub thinker: u32,
    /// Index into `level.sectors`.
    pub sector_index: usize,
    /// Vanilla `type`.
    pub plat_type: PlatType,
    /// Vanilla `speed`.
    pub speed: Fixed16_16,
    /// Vanilla `low`: the lower stop.
    pub low: Fixed16_16,
    /// Vanilla `high`: the upper stop.
    pub high: Fixed16_16,
    /// Vanilla `wait`: tics to wait at each stop.
    pub wait: i32,
    /// Vanilla `count`: tics left in the current wait.
    pub count: i32,
    /// Vanilla `status`.
    pub status: PlatStatus,
    /// Vanilla `oldstatus`: the status to go back to after stasis.
    pub old_status: PlatStatus,
    /// Tag of the line that started it, matched by stop and restart lines.
    pub tag: u16,
}

/// A flickering or blinking light special.
///
/// Added to `GameState::active_lights` by `specials::spawn_level_specials`.
/// Ticked each tic by `specials::tick_lights`.
#[derive(Clone, Debug)]
pub struct LightSpecial {
    /// Index into `level.sectors`.
    pub sector: usize,
    /// Timer counting down to next toggle.
    pub timer: i32,
    /// Timer period in tics (reset to this value after each toggle).
    pub period: i32,
    /// Light value when in the bright phase.
    pub bright: i16,
    /// Light value when in the dark phase.
    pub dark: i16,
    /// `true` if currently in the bright phase.
    pub is_bright: bool,
}

// ---------------------------------------------------------------------------
// Sector damage types
// ---------------------------------------------------------------------------

/// Type of periodic sector damage applied to a sector.
#[derive(strum_macros::FromRepr, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum SectorDamageType {
    /// Special 4: Nukage, blink 0.5s (-20% health randomly, ~5 damage per period)
    NukageBlink = 4,
    /// Special 5: Hellslime (-10% health, ~5 damage per period)
    Hellslime = 5,
    /// Special 7: Nukage, no blink (-5% health, ~2 damage per period)
    Nukage = 7,
    /// Special 11: God exit (-20% health + end level when health <= 10)
    GodExit = 11,
    /// Special 16: Super hellslime (-20% health, ~20 damage per period)
    SuperHellslime = 16,
}

// ---------------------------------------------------------------------------
// Sector light effect types (extended)
// ---------------------------------------------------------------------------

/// Type of light effect applied to a sector (legacy `active_lights` system).
///
/// Used by `specials::spawn_level_specials` / `specials::tick_lights`, which are
/// retained for the non-demo game path.  The demo-accurate light thinkers use
/// [`LightThinkerKind`] / [`SectorLightEffect`] instead.
#[derive(strum_macros::FromRepr, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum LightEffectType {
    /// Special 1: Light oscillates between base and dark at random intervals.
    BlinkRandom = 1,
    /// Special 2: Light blinks every ~17 tics.
    Blink05s = 2,
    /// Special 3: Light blinks every ~35 tics.
    Blink1s = 3,
    /// Special 8: Light smoothly oscillates.
    Oscillate = 8,
    /// Special 12: Synchronized blink every ~17 tics.
    BlinkSync05s = 12,
    /// Special 13: Synchronized blink every ~35 tics.
    BlinkSync1s = 13,
    /// Special 17: Random light variation (fire flicker).
    FireFlicker = 17,
}

/// Kind of vanilla light thinker attached to a sector special.
///
/// Mirrors the thinkers spawned by chocolate-doom `P_SpawnSpecials`
/// (`p_lights.c`): `T_LightFlash`, `T_StrobeFlash`, `T_FireFlicker`, `T_Glow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightThinkerKind {
    /// `T_LightFlash` — sector special 1 (randomly blinking light).
    LightFlash,
    /// `T_StrobeFlash` — sector specials 2, 3, 4, 12, 13.
    Strobe,
    /// `T_FireFlicker` — sector special 17.
    FireFlicker,
    /// `T_Glow` — sector special 8 (smoothly glowing light).
    Glow,
}

/// A vanilla sector light thinker.
///
/// Created by `specials::init_sector_lights` (a port of the light cases of
/// `P_SpawnSpecials`) and advanced each tic by `specials::tick_sector_lights`
/// (a port of `T_LightFlash` / `T_StrobeFlash` / `T_FireFlicker` / `T_Glow`).
/// Field layout follows the vanilla `lightflash_t` / `strobe_t` / `glow_t`
/// structs closely enough to reproduce the exact `P_Random` consumption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectorLightEffect {
    /// Index into `level.sectors`.
    pub sector_index: usize,
    /// Which vanilla thinker this is.
    pub kind: LightThinkerKind,
    /// Tics remaining until the next toggle (vanilla `count`).
    pub count: i32,
    /// Bright light level (vanilla `maxlight`).
    pub max_light: i16,
    /// Dark light level (vanilla `minlight`).
    pub min_light: i16,
    /// `LightFlash` `maxtime` (mask for the dark->bright reload).
    pub max_time: i32,
    /// `LightFlash` `mintime` (mask for the bright->dark reload).
    pub min_time: i32,
    /// Strobe `darktime`.
    pub dark_time: i32,
    /// Strobe `brighttime`.
    pub bright_time: i32,
    /// Glow direction (+1 brightening, -1 darkening).
    pub glow_dir: i32,
}

// ---------------------------------------------------------------------------
// Scrolling wall / conveyor belt types
// ---------------------------------------------------------------------------

/// A wall whose texture scrolls horizontally or vertically each tic.
///
/// Added to `GameState::scrolling_walls` during level setup by
/// `specials::init_scrolling_walls`. Ticked each tic by
/// `specials::tick_scrollers`.
///
/// Line type 48: scroll left (`speed_x` = 1, `speed_y` = 0).
/// Line type 85: scroll right (`speed_x` = -1, `speed_y` = 0).
#[derive(Clone, Debug)]
pub struct ScrollingWall {
    /// Index into `level.linedefs` for the scrolling linedef.
    pub linedef_index: usize,
    /// Horizontal scroll speed in texels per tic (positive = scroll left).
    pub speed_x: i16,
    /// Vertical scroll speed in texels per tic (positive = scroll down, 0 for most).
    pub speed_y: i16,
    /// Accumulated horizontal offset (grows each tic by `speed_x`).
    pub accumulated_x: i32,
    /// Accumulated vertical offset (grows each tic by `speed_y`).
    pub accumulated_y: i32,
}

/// A conveyor belt sector that pushes actors standing on it.
///
/// Added to `GameState::conveyors` during level setup by
/// `specials::init_conveyors`. Ticked each tic by
/// `specials::tick_conveyors`.
///
/// Line type 253: scroll floor + push things.
/// Line type 254: scroll floor + push things + scroll wall.
/// Line type 255: scroll wall using linedef offsets (generalized).
#[derive(Clone, Debug)]
pub struct ConveyorBelt {
    /// Index into `level.sectors` for the conveyor sector.
    pub sector_index: usize,
    /// Push force X component (fixed-point or map units per tic).
    pub push_x: i32,
    /// Push force Y component.
    pub push_y: i32,
    /// Direction angle in degrees (0-359, for reference).
    pub direction: i16,
    /// Push magnitude (speed of the conveyor).
    pub speed: i16,
}

// ---------------------------------------------------------------------------
// Doom's deterministic RNG
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// GameState
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// GameState Sub-structs
// ---------------------------------------------------------------------------

/// Active sector movers and environmental specials.
///
/// The doors, ceilings, floors and platforms run at their place in the
/// thinker list (see [`crate::thinkers`]).
#[derive(Clone, Debug, Default)]
pub struct SectorMovers {
    /// Active doors.
    pub active_doors: Vec<DoorMover>,
    /// Active light specials (ticked by `specials::tick_lights`).
    pub active_lights: Vec<LightSpecial>,
    /// Active ceilings and crushers.
    pub active_ceilings: Vec<CeilingMover>,
    /// Active floors.
    pub active_floors: Vec<FloorMover>,
    /// Active platforms and lifts.
    pub active_plats: Vec<PlatMover>,
    /// Extended sector light effects (ticked by `specials::tick_sector_lights`).
    pub sector_lights: Vec<SectorLightEffect>,
    /// Active scrolling wall textures (ticked by `specials::tick_scrollers`).
    pub scrolling_walls: Vec<ScrollingWall>,
    /// Active conveyor belt sectors (ticked by `specials::tick_conveyors`).
    pub conveyors: Vec<ConveyorBelt>,
    /// Vanilla `buttonlist`: the repeatable switches that are pressed in
    /// (ticked by [`crate::switch::tick_buttons`]). A free slot is `None`.
    /// Savegames leave them out, as vanilla does: a switch saved while
    /// pressed in stays so after the load.
    pub buttons: Vec<Option<crate::switch::Button>>,
}

impl SectorMovers {
    /// Vanilla `sec->specialdata != NULL`: whether a door, ceiling, floor or
    /// platform owns `sector_index`. No other mover starts there meanwhile.
    ///
    /// A ceiling or platform in stasis still owns its sector, as in vanilla.
    #[must_use]
    pub fn sector_has_mover(&self, sector_index: usize) -> bool {
        self.active_doors
            .iter()
            .map(|m| m.sector_index)
            .chain(self.active_ceilings.iter().map(|m| m.sector_index))
            .chain(self.active_floors.iter().map(|m| m.sector_index))
            .chain(self.active_plats.iter().map(|m| m.sector_index))
            .any(|owned| owned == sector_index)
    }
}
