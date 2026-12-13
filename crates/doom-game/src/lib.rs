//! Doom game simulation: thinker loop, MOBJ slab arena, player, monsters,
//! combat, sector specials, and rollback snapshots.
//!
//! # Architecture
//! - `GameState` owns `MobjSlab` + `PlayerState` + deterministic RNG.
//! - `tick(TicCmd)` is the single entry point for one simulation step.
//! - `save_snapshot` / `restore_snapshot` provide deep-copy rollback.
//!
//! # Invariants (Verus-verifiable)
//! - `player.health ≤ MAX_HEALTH` at all times.
//! - `player.ammo[i] ≤ MAX_AMMO[i]` for all i.
//! - Dead actors (`health ≤ 0`) never transition to attack states (batch 2).

#![cfg_attr(not(any(feature = "std", test)), no_std)]

// `alloc` is always linked; without `std` its macros come in by `macro_use`.
#[cfg_attr(not(any(feature = "std", test)), macro_use)]
extern crate alloc;

pub mod actions;
pub mod automap;
pub mod boss_brain;
pub mod cheats;
pub mod combat;
pub mod dehacked;
pub mod face;
pub mod finale;
pub mod geom;
pub mod intermission;
pub mod linedef_dispatch;
pub mod menu;
pub mod mobj;
pub mod mobjinfo;
pub mod monster_attacks;
pub mod movement;
pub mod mover_sound;
/// Mover structures and functions for things like doors, ceilings, and floors.
pub mod movers;
pub mod music;
pub mod phase;
pub mod pickups;
pub mod plane;
pub mod player;
pub mod player_view;
mod prelude;
pub mod projectile;
// Verus RNG proofs (only processed by verus, not rustc).
#[allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
mod proofs;
pub mod random;
pub mod savegame;
mod savegame_vanilla;
pub mod sight;
pub mod snapshot;
pub mod sound;
/// Sound propagation and audio request structs.
pub mod sound_prop;
pub mod spawn;
pub mod specials;
pub mod state;
pub mod states;
/// Level statistics tracking (kills, items, secrets, etc).
pub mod stats;
pub mod strings;
#[cfg(feature = "style_meter")]
pub mod style;
pub mod switch;
pub mod tables;
mod tantoangle;
#[cfg(feature = "telemetry")]
pub mod telemetry;
pub mod tic;
pub mod trace;
pub mod weapon_fire;
pub mod weapons;

/// Health-driven pacing director (opt-in `director` feature).
#[cfg(feature = "director")]
pub mod director;
#[cfg(feature = "director")]
pub use director::*;

pub use actions::{Action, dispatch_action, p_move, p_new_chase_dir};
pub use automap::{AmKey, AmResponse, AutomapState};
pub use cheats::{CheatEvent, CheatId, CheatState};
pub use combat::{MELEERANGE, MISSILERANGE, damage_mobj, p_line_attack, p_radius_attack};
pub use dehacked::{ApplyReport, DehError, DehOp, DehPatch};
pub use face::{FaceDir, FaceKind, FaceState, face_patch_name, health_tier};
pub use intermission::{IntermissionStats, par_time};
pub use linedef_dispatch::{
    LinedefEffect, TriggerType, check_cross_lines, classify_trigger, dispatch_linedef,
    linedef_effect,
};
pub use menu::{GameMenu, MenuAction, MenuItem, MenuPage, MenuResult, TitlePhase, TitleScreen};
pub use mobj::{Mobj, MobjHandle, MobjSlab, StateNum, flags};
pub use mobjinfo::{MOBJINFO, MobjInfo};
pub use movement::{MAX_STEP_HEIGHT, p_slide_move, p_try_move};
pub use movers::{
    CeilingMover, CeilingType, ConveyorBelt, CrushBehavior, DoorMover, FloorMover, FloorType,
    LiftMover, LiftStatus, LightEffectType, LightSpecial, LightThinkerKind, MoveDirection,
    PerpetualPlatform, PlatformStatus, ScrollingWall, SectorLightEffect, SectorMovers,
};
pub use phase::{GamePhase, GamePhaseController, MapId};
pub use pickups::{
    doomed_type_to_kind, kind_to_doomed_type, p_check_pickups, p_touch_special_thing,
};
pub use player::PlayerState;
pub use projectile::{ProjectileInfo, p_spawn_missile, p_spawn_player_missile, projectile_info};
pub use random::{DoomRng, RNG_TABLE};
#[cfg(feature = "std")]
pub use random::{RngTraceEntry, rng_trace_enable, rng_trace_set_leveltime, rng_trace_take};
pub use random::{p_damage_with_variance, p_missile_angle_spread, p_random_chance, randomize_tics};
pub use savegame::{
    MAX_SAVE_SLOTS, SAVE_MAGIC, SaveError, SaveFormat, SaveGame, SaveHeader, detect_save_format,
    load_game, save_game, save_game_with_format, save_slot_filename,
};
pub use savegame_vanilla::VanillaSaveHeader;
pub use sight::{
    p_aim_line_slope, p_check_sight, p_look_for_players, point_on_side, ray_crosses_linedef,
    sector_from_subsector,
};
pub use snapshot::Snapshot;
pub use sound::{
    ML_SOUNDBLOCK, adjacent_sectors, clear_sound_targets, get_sound_target, init_sound_state,
    monster_should_wake, p_noise_alert,
};
pub use sound_prop::{PickupClass, SectorId, SoundOrigin, SoundPropagation, SoundRequest};
pub use spawn::{GameMode, Skill, spawn_level_things};
pub use specials::{
    StairType, USE_RANGE, activate_linedef, ev_build_stairs, ev_ceiling_crush_and_raise,
    ev_ceiling_crush_raise_fast, ev_ceiling_crush_stop, ev_ceiling_lower_and_crush,
    ev_ceiling_lower_to_floor, ev_ceiling_raise_to_highest, ev_do_donut, ev_do_lift,
    ev_perpetual_platform, ev_teleport, highest_adjacent_ceiling, highest_adjacent_floor,
    init_conveyors, init_scrolling_walls, init_sector_lights, lowest_adjacent_ceiling,
    lowest_adjacent_floor, next_highest_floor, p_use_lines, player_sector_index, sector_linedefs,
    tick_ceilings, tick_conveyors, tick_floors, tick_lifts, tick_platforms, tick_scrollers,
    tick_sector_damage, tick_sector_lights, tick_sector_secrets, tick_sector_specials,
};
pub use state::{Edition, ExitRequest, GameState, LockedDoorColor};
pub use states::STATES;
pub use states::sprite_names;
pub use stats::LevelStats;
#[cfg(feature = "style_meter")]
pub use style::{StyleMeter, StyleRank};
pub use switch::{
    KeyType, SWITCH_PAIRS, clear_linedef_special, find_switch_opposite, player_has_key,
    toggle_switch_texture,
};
#[cfg(feature = "telemetry")]
pub use telemetry::{SessionTelemetry, TelemetryEvent, TelemetryKind};
pub use tic::{
    FRICTION, MAXMOVE, PLAYER_SPEED_SCALE, p_set_mobj_state, tick_all_mobjs, tick_player,
    tick_world,
};
pub use trace::{TraceHit, TraceResult, trace_ray};
pub use weapon_fire::{
    has_ammo, p_fire_bfg, p_fire_chaingun, p_fire_chainsaw, p_fire_fist, p_fire_pistol,
    p_fire_plasma, p_fire_rocket, p_fire_shotgun, p_fire_super_shotgun, select_next_weapon,
    shot_cost, weapon_ammo,
};
pub use weapons::{player_can_fire, setup_psprites, tick_psprites};
