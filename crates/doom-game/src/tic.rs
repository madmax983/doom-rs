//! Core simulation tick — `GameState::tick()`.
//!
//! Called exactly once per tic (35x/sec by the event loop).
//! Applies player input via `P_MovePlayer`, then runs the thinker loop
//! to advance all actor state machines by one step.
//!
//! # Unified thinker/ticker loop
//!
//! `tick_world` is the master per-tic function that processes all game objects:
//! 1. `tick_all_mobjs` — advance every actor's state machine
//! 2. Sector movers (doors, ceilings, floors, lifts, platforms)
//! 3. Light effects, scrollers, conveyors
//! 4. Projectile movement
//!
//! `p_set_mobj_state` is the canonical state transition function: it sets the
//! new state, loads tics from the STATES table, and fires the entry action.
//!
//! # Player movement (`P_MovePlayer` / `P_Thrust`)
//!
//! The original Doom movement math:
//! ```text
//! mo->angle += cmd->angleturn << 16;          // 16-bit -> 32-bit BAM
//! if (cmd->forwardmove)
//!     P_Thrust(player, mo->angle, cmd->forwardmove * 2048);
//! if (cmd->sidemove)
//!     P_Thrust(player, mo->angle - ANG90, cmd->sidemove * 2048);
//! // P_Thrust:
//!     mo->momx += FixedMul(move, finecosine[angle >> ANGLETOFINESHIFT]);
//!     mo->momy += FixedMul(move, finesine[angle >> ANGLETOFINESHIFT]);
//! ```

use crate::prelude::*;
use doom_map::Level;
use doom_types::mobj_kind::MobjKind;
use doom_types::{ANG90, Bam, Fixed16_16, TicCmd, bt};

use crate::mobj::{MobjHandle, StateNum, flags};
use crate::state::GameState;

// ---------------------------------------------------------------------------
// Movement constants
// ---------------------------------------------------------------------------

/// Speed multiplier applied to `TicCmd::forward_move` and `side_move`.
///
/// Doom original: `cmd->forwardmove * 2048` (in fixed-point).
pub const PLAYER_SPEED_SCALE: i32 = 2048;

/// Ground friction coefficient (approx 0.90625 in fixed-point: 59392/65536).
///
/// Doom original: `0xE800` stored as a fixed-point fraction.
pub const FRICTION: Fixed16_16 = Fixed16_16(0x0000_E800);

/// Maximum horizontal velocity per axis (30 map units).
///
/// Doom original: `p_local.h` `MAXMOVE (30*FRACUNIT)`.
pub const MAXMOVE: Fixed16_16 = Fixed16_16(30 << 16);

/// Downward acceleration applied per tic to airborne, gravity-affected actors.
///
/// Doom original: `p_local.h` `GRAVITY (FRACUNIT)`.
pub const GRAVITY: Fixed16_16 = Fixed16_16(1 << 16);

// ---------------------------------------------------------------------------
// p_set_mobj_state — canonical state transition (port of P_SetMobjState)
// ---------------------------------------------------------------------------

/// Transition an actor to a new state.
///
/// Port of Doom's `P_SetMobjState`:
/// - Sets `mobj.state = new_state`
/// - Sets `mobj.tics` from `STATES[new_state].tics`
/// - Fires the action function on state *entry* (if `action != Action::NoAction`)
/// - Returns `false` if `new_state` is `S_NULL` (mobj should be removed)
///
/// The caller is responsible for removing the mobj from the slab when this
/// returns `false`.
pub fn p_set_mobj_state(
    gs: &mut GameState,
    handle: MobjHandle,
    new_state: StateNum,
    level: Option<&Level>,
) -> bool {
    // Port of vanilla `P_SetMobjState`'s `do { ... } while (!mobj->tics)` loop:
    // a state with `tics == 0` chains immediately to its `next_state` within the
    // same call, firing every intermediate action (and consuming their RNG).
    //
    // `guard` mirrors nothing in vanilla 1.9 (which has no cycle limit) but
    // protects against a malformed all-zero-tic state cycle hanging the sim.
    let mut state = new_state;
    let mut guard = 0u32;
    loop {
        // S_NULL means the actor is done — caller should remove it.
        if state == StateNum::NULL {
            return false;
        }

        let entry = match crate::tables::states().get(state.0 as usize) {
            Some(entry) => *entry,
            None => return false,
        };

        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.state = state;
            mo.tics = entry.tics;
        }

        // Fire action on state entry (needs &mut self — borrow released above).
        if entry.action != crate::actions::Action::NoAction as u8 {
            crate::actions::dispatch_action(gs, handle, entry.action, level);
        }

        // Re-read tics: the action may have changed state/tics (e.g. via a
        // nested transition). Vanilla loops while the current tics are 0.
        let tics = match gs.mobjslab.get(handle) {
            Some(mo) => mo.tics,
            // Mobj vanished during the action — nothing more to chain.
            None => return true,
        };
        if tics != 0 {
            break;
        }

        state = entry.next_state;
        guard += 1;
        if guard > 1024 {
            break;
        }
    }

    true
}

// ---------------------------------------------------------------------------
// tick_mobj — process one actor for one tic
// ---------------------------------------------------------------------------

/// Result of processing one actor for one tic.
enum TickMobjResult {
    /// Actor is still alive and active.
    Alive,
    /// Actor should be removed from the slab (transitioned to `S_NULL`).
    Remove,
}

/// Process one actor for one tic.
///
/// - Decrements `tics` by 1.
/// - If `tics` reaches 0: transitions to `STATES[state].next_state` via
///   `p_set_mobj_state`. If the next state is `S_NULL`, returns `Remove`.
/// - Handles `MF_MISSILE` flag: projectile momentum-based position update.
/// - Skips dead `MF_COUNTKILL` actors (corpses don't need AI processing,
///   but still need state machine advancement for death animations).
fn tick_mobj(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) -> TickMobjResult {
    // --- Phase 1: momentum movement (vanilla `P_MobjThinker`) ---
    // Every thinker runs `P_XYMovement` while it has horizontal momentum (or
    // is a charging lost soul), then `P_ZMovement` while it is off its floor
    // or moving vertically, BEFORE its state machine advances. Missiles step
    // through the swept missile branch (`PIT_CheckThing` damage, explode on a
    // blocked step); the player moves in `p_move_player` and never gets here.
    let Some((momx, momy, mo_flags)) = gs.mobjslab.get(handle).map(|m| (m.momx, m.momy, m.flags))
    else {
        return TickMobjResult::Remove;
    };
    if momx != Fixed16_16::ZERO || momy != Fixed16_16::ZERO || mo_flags & flags::MF_SKULLFLY != 0 {
        if mo_flags & flags::MF_MISSILE != 0 {
            p_xy_movement_missile(gs, handle, level);
        } else {
            p_xy_movement_mobj(gs, handle, level);
        }
    }
    let Some(needs_z) = gs
        .mobjslab
        .get(handle)
        .map(|m| m.z != m.floorz || m.momz != Fixed16_16::ZERO)
    else {
        return TickMobjResult::Remove;
    };
    if needs_z {
        p_z_movement(gs, handle, level);
    }

    // --- Phase 2: State machine countdown ---
    let cur_state = {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return TickMobjResult::Remove;
        };

        // Infinite-duration states (tics < 0) hold until externally changed.
        if mo.tics < 0 {
            return TickMobjResult::Alive;
        }

        mo.tics -= 1;
        if mo.tics > 0 {
            return TickMobjResult::Alive;
        }

        // tics reached 0 -- time to transition.
        mo.state // Copy: StateNum is Copy
    };

    // --- Phase 3: State transition ---
    // Look up next_state from the STATES table.
    let next_sn = crate::tables::states()
        .get(cur_state.0 as usize)
        .map_or(StateNum::NULL, |e| e.next_state);

    // Transition to next state via p_set_mobj_state.
    if !p_set_mobj_state(gs, handle, next_sn, level) {
        // S_NULL -- actor is done, remove it.
        return TickMobjResult::Remove;
    }

    TickMobjResult::Alive
}

// ---------------------------------------------------------------------------
// tick_all_mobjs — iterate all active mobjs
// ---------------------------------------------------------------------------

/// Iterate all active mobjs and advance their state machines by one tic.
///
/// Collects all valid handles first to avoid borrow conflicts during
/// iteration. Skips and gracefully handles removed/freed mobjs.
/// Actors that transition to `S_NULL` are removed from the slab.
///
/// The player mobj is skipped (its state machine is managed separately
/// by `tick_player`).
/// Snapshot every live actor handle ordered by ascending `generation`.
///
/// Vanilla `P_RunThinkers` walks the thinker list in INSERTION (creation)
/// order — `P_AddThinker` appends each new thinker to the tail. Our slab's
/// monotonic `generation` counter reproduces that order exactly: an actor's
/// generation is its global creation index. Iterating by raw slot index
/// instead would tick actors in free-list-reuse order, so a missile that
/// occupies a recycled low slot would think BEFORE the monsters it was created
/// after — shifting which `P_Random` byte its damage roll consumes (e.g. an imp
/// fireball rolling a different `(P_Random()%8+1)*3`) and desyncing from vanilla
/// even though the total per-tic draw count matches.
pub(crate) fn actors_by_generation(slab: &crate::mobj::MobjSlab) -> Vec<MobjHandle> {
    let mut handles: Vec<MobjHandle> = (0..slab.slot_count())
        .filter_map(|i| slab.handle_at(i))
        .collect();
    // Generations are globally unique, so the ordering is total and stable.
    handles.sort_unstable_by_key(|h| h.generation);
    handles
}

/// Run one tic of every map object's thinker, in vanilla creation order.
pub fn tick_all_mobjs(gs: &mut GameState, level: Option<&Level>) {
    // Process every actor that existed at the start of the tic, then the
    // this-tic-spawned missiles, all in creation (generation) order.
    let initial_generation = gs.mobjslab.next_generation();
    tick_existing_mobjs_in_gen_range(gs, level, 0, initial_generation, initial_generation);
    tick_same_tic_missiles(gs, level, initial_generation);
}

/// Tick every actor that existed at tic start (`generation < initial_generation`)
/// whose `generation` falls in `[gen_lo, gen_hi)`, in ascending generation order.
///
/// Splitting the tic-start actors by generation lets `tick_world` interleave the
/// sector-light pass at the vanilla thinker-list position (after setup monsters,
/// before gameplay-spawned actors). `[0, initial_generation)` ticks them all.
fn tick_existing_mobjs_in_gen_range(
    gs: &mut GameState,
    level: Option<&Level>,
    gen_lo: u32,
    gen_hi: u32,
    initial_generation: u32,
) {
    let player_handle = gs.player.handle;
    let is_nightmare = gs.skill == crate::spawn::Skill::Nightmare;

    // Snapshot the tic-start actors and tick them in creation (generation)
    // order to match vanilla thinker order (see `actors_by_generation`).
    let tick_order: Vec<MobjHandle> = actors_by_generation(&gs.mobjslab)
        .into_iter()
        // Only actors that existed at tic start; skip the player (tick_player).
        .filter(|h| {
            h.generation < initial_generation
                && h.generation >= gen_lo
                && h.generation < gen_hi
                && *h != player_handle
        })
        .collect();

    for handle in tick_order {
        // Skip freed mobjs (may have been removed by an earlier iteration).
        if gs.mobjslab.get(handle).is_none() {
            continue;
        }

        // --- Nightmare respawn check ---
        // On Nightmare, dead monsters (MF_COUNTKILL corpses) use movecount
        // as a respawn timer.  After 420 tics (12 seconds) the corpse is
        // replaced by a fresh monster at the original spawn point.
        if is_nightmare {
            let is_dead_monster = gs.mobjslab.get(handle).is_some_and(|mo| {
                mo.health <= 0 && mo.flags & flags::MF_COUNTKILL != 0 && mo.spawn_type != 0
            });

            if is_dead_monster {
                // p_nightmare_respawn handles timer increment and respawn.
                // If it returns true, the corpse has been freed — skip to next.
                if crate::spawn::p_nightmare_respawn(gs, level, handle) {
                    continue;
                }
            }
        }

        let result = tick_mobj(gs, handle, level);
        if matches!(result, TickMobjResult::Remove) {
            gs.mobjslab.free(handle);
        }
    }
}

fn tick_same_tic_missiles(gs: &mut GameState, level: Option<&Level>, initial_generation: u32) {
    let player_handle = gs.player.handle;
    // --- Same-tic spawn step (vanilla P_RunThinkers ordering) ---
    // Vanilla appends a newly spawned thinker to the END of the list, and
    // `P_RunThinkers` walks the list until it reaches the end, so everything
    // spawned DURING the thinker pass also thinks on the SAME tic: a missile a
    // monster launches takes its first `P_XYMovement` step at once, and a
    // puff or blood splat from a monster's hitscan rises and counts down its
    // first tic straight away. The pass above only visited actors that
    // existed at tic start (`generation < initial_generation`); visit the rest
    // now, in generation (creation) order, and keep going while those spawn
    // more (vanilla reaches them too). Player spawns happen in `tick_player`,
    // before `initial_generation` is taken, so they already thought above.
    let mut lo = initial_generation;
    loop {
        let hi = gs.mobjslab.next_generation();
        if lo >= hi {
            break;
        }
        // Spawns made without a level (item drops from `P_DamageMobj`)
        // need their spawn floor before they first think.
        resolve_pending_spawns(gs, level);
        let order: Vec<MobjHandle> = actors_by_generation(&gs.mobjslab)
            .into_iter()
            .filter(|h| h.generation >= lo && h.generation < hi && *h != player_handle)
            .collect();
        for handle in order {
            if gs.mobjslab.get(handle).is_none() {
                continue;
            }
            let result = tick_mobj(gs, handle, level);
            if matches!(result, TickMobjResult::Remove) {
                gs.mobjslab.free(handle);
            }
        }
        lo = hi;
    }
}

// ---------------------------------------------------------------------------
// tick_world — the master per-tic function
// ---------------------------------------------------------------------------

/// The master per-tic world simulation function.
///
/// Processes all game objects in the correct order, matching Doom's
/// `P_Ticker` / `P_RunThinkers`:
///
/// 1. `tick_all_mobjs` — process all actor state machines
/// 2. `tick_doors` — door movement
/// 3. `tick_ceilings` — crusher/ceiling movement
/// 4. `tick_floors` — floor movement
/// 5. `tick_lifts` — lift movement
/// 6. `tick_platforms` — perpetual platforms
/// 7. `tick_lights` + `tick_sector_lights` — sector light effects
/// 8. `tick_scrollers` — scrolling wall textures
/// 9. `tick_conveyors` — conveyor belt forces
/// 10. (Missiles are advanced per-actor inside `tick_all_mobjs`, step 1.)
/// 11. Increment `gs.stats.level_time`
///
/// This does NOT process player input — call `tick_player` before this.
pub fn tick_world(gs: &mut GameState, mut level: Option<&mut Level>) {
    // Actors spawned without a level since the last tic (the player's kills
    // drop items from inside `P_DamageMobj`) get their spawn floor first.
    resolve_pending_spawns(gs, level.as_deref());
    let initial_generation = gs.mobjslab.next_generation();

    // Vanilla's single thinker list runs in creation order:
    //   [setup map things]  [setup sector specials]  [gameplay spawns]
    // Sector-light thinkers (which draw P_Random) were created during
    // P_SpawnSpecials — after every map monster but before any actor spawned
    // during play. When the setup boundary has been frozen we reproduce that
    // ordering: tick setup monsters, then the sector-light pass, then
    // gameplay-spawned actors. Otherwise fall back to the legacy "all mobjs,
    // then lights" order (unit tests and callers that never freeze it).
    let boundary = gs.thinker_setup_boundary;
    if boundary == u32::MAX {
        // 1. Advance all actor state machines.
        tick_all_mobjs(gs, level.as_deref());

        resolve_pending_spawns(gs, level.as_deref());

        // 1d. Walkover specials monsters crossed during the actor pass.
        if let Some(lv) = level.as_deref_mut() {
            crate::linedef_dispatch::dispatch_pending_monster_crossings(gs, lv);
        }

        // 2-6. Sector movers (doors, ceilings, floors, lifts, platforms).
        if let Some(lv) = level.as_deref_mut() {
            crate::specials::tick_doors(gs, lv);
            crate::ceiling::tick_ceilings(gs, lv);
            crate::specials::tick_floors(gs, lv);
            crate::specials::tick_lifts(gs, lv);
            crate::specials::tick_platforms(gs, lv);

            // 7. Light effects.
            crate::specials::tick_lights(gs, lv);
            crate::specials::tick_sector_lights(gs, lv);
        }
    } else {
        // 1a. Setup-era actors (created by P_SetupLevel).
        tick_existing_mobjs_in_gen_range(gs, level.as_deref(), 0, boundary, initial_generation);

        // 1b. Setup-time sector-light thinkers tick here, at their vanilla
        //     thinker-list position (before any gameplay-spawned actor).
        if let Some(lv) = level.as_deref_mut() {
            crate::specials::tick_lights(gs, lv);
            crate::specials::tick_sector_lights(gs, lv);
        }

        // 1c. Gameplay-era actors (missiles, etc.) and this-tic-spawned
        //     missiles, all after the setup-time lights.
        tick_existing_mobjs_in_gen_range(
            gs,
            level.as_deref(),
            boundary,
            initial_generation,
            initial_generation,
        );
        tick_same_tic_missiles(gs, level.as_deref(), initial_generation);
        resolve_pending_spawns(gs, level.as_deref());

        // 1d. Walkover specials monsters crossed during the actor pass (vanilla
        //     `P_CrossSpecialLine`), dispatched before the sector movers so an
        //     activated lift steps on the same tic.
        if let Some(lv) = level.as_deref_mut() {
            crate::linedef_dispatch::dispatch_pending_monster_crossings(gs, lv);
        }

        // 2-6. Sector movers (doors, ceilings, floors, lifts, platforms).
        //      RNG-neutral; kept after the actor passes as before.
        if let Some(lv) = level.as_deref_mut() {
            crate::specials::tick_doors(gs, lv);
            crate::ceiling::tick_ceilings(gs, lv);
            crate::specials::tick_floors(gs, lv);
            crate::specials::tick_lifts(gs, lv);
            crate::specials::tick_platforms(gs, lv);
        }
    }

    // 8. Scrolling walls (no level mutation needed).
    crate::specials::tick_scrollers(gs);

    // 9. Conveyor belts: push actors standing in conveyor sectors.
    crate::specials::tick_conveyors(gs, level.as_deref());

    // 10. Missiles are advanced inside `tick_all_mobjs` (vanilla `P_MobjThinker`
    //     runs `P_XYMovement`/`P_ZMovement` per missile in thinker order), so
    //     there is no longer a separate projectile-stepping pass here.

    // Items dropped by things the movers crushed this tic.
    resolve_pending_spawns(gs, level.as_deref());

    // 11. Increment level time.
    gs.stats.level_time = gs.stats.level_time.wrapping_add(1);
}

/// [`crate::spawn::resolve_pending_spawns`] when there is a level; without
/// one (unit tests) the queue is simply dropped.
fn resolve_pending_spawns(gs: &mut GameState, level: Option<&Level>) {
    match level {
        Some(lv) => crate::spawn::resolve_pending_spawns(gs, lv),
        None => gs.pending_spawns.clear(),
    }
}

// ---------------------------------------------------------------------------
// tick_player — process player input for one tic
// ---------------------------------------------------------------------------

/// Process player input for one tic.
///
/// Applies the `TicCmd` to the player's mobj:
/// - Applies `angle_turn` to player angle
/// - Applies `forward_move` and `side_move` as thrust
/// - Processes position update with collision
/// - Applies friction and velocity clamping
/// - Processes buttons: `BT_ATTACK` (fire weapon), `BT_USE` (activate
///   linedef), `BT_CHANGE` (weapon switch)
/// - Checks for item pickups
/// - Checks for secret sector discovery
pub fn tick_player(gs: &mut GameState, cmd: TicCmd, mut level: Option<&mut Level>) {
    // Vanilla `P_PlayerThink` opens by mirroring the `CF_NOCLIP` cheat flag
    // onto the player mobj, dead or alive.
    let noclip = gs.player.noclip;
    if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
        if noclip {
            mo.flags |= crate::mobj::flags::MF_NOCLIP;
        } else {
            mo.flags &= !crate::mobj::flags::MF_NOCLIP;
        }
    }

    if gs.player.is_dead() {
        gs.player.attack_down = false;
        gs.player.use_down = false;
        // `P_DeathThink` opens with `P_MovePsprites`: the weapon keeps
        // lowering and a flash in progress (with its `extralight`) runs out.
        crate::weapons::tick_psprites(gs, cmd, level.as_deref());
        p_death_think(gs, cmd, level.as_deref_mut());
        tick_player_mobj_state(gs, level.as_deref());
        return;
    }

    // Sector specials — vanilla `P_PlayerThink` runs `P_PlayerInSpecialSector`
    // BEFORE the player mobj's position/z is integrated for this tic (position
    // integration happens later in `P_MobjThinker`, after `P_PlayerThink`).
    // In doom-rs `p_move_player` integrates the player's z inline, so the check
    // must run FIRST — sampling the position/z left over from the previous tic,
    // exactly as vanilla does. Sampling after `p_move_player` would see the z
    // one tic early (e.g. reaching a nukage floor mid-descent) and apply
    // spurious floor damage vanilla does not. `leveltime` is unchanged by this
    // ordering (it is incremented later, in `tick_world`).
    if let Some(lv) = level.as_deref_mut() {
        crate::specials::p_player_in_special_sector(gs, lv);
    }

    // Capture the player's position BEFORE this tic's movement is integrated.
    //
    // Vanilla `P_MovePlayer` only sets the player's momentum (`P_Thrust`); the
    // position itself is integrated later in `P_XYMovement`, which runs in
    // `P_RunThinkers` — AFTER `P_MovePsprites`. doom-rs instead integrates the
    // player's position inline here in `p_move_player`. So when the weapon
    // psprite action functions run (`A_FirePistol` etc., in `tick_psprites`
    // below), vanilla samples the player origin from the END of the PREVIOUS
    // tic (this tic's angle is already applied, but the position is not yet
    // integrated), whereas a naive doom-rs would sample this tic's post-move
    // position — one movement step ahead. That one-tic-late origin skews every
    // hitscan's `P_LineAttack` / knockback `R_PointToAngle2(player, target)`.
    //
    // Preserve vanilla timing by running `tick_psprites` against the pre-move
    // position (with this tic's freshly-applied angle) and restoring the real
    // post-move position afterward. See the `tick_psprites` call below.
    let pre_move_pos = gs
        .mobjslab
        .get(gs.player.handle)
        .map(|mo| (mo.x, mo.y, mo.z, mo.subsector));

    // `P_PlayerThink`: a teleport's `reactiontime` holds the player still,
    // counting down instead of running `P_MovePlayer` (no turn, no thrust).
    let handle = gs.player.handle;
    let can_move = gs.mobjslab.get_mut(handle).is_none_or(|mo| {
        if mo.reactiontime == 0 {
            true
        } else {
            mo.reactiontime -= 1;
            false
        }
    });

    // Movement + attack (immutable level borrow).
    let xy_moved = p_move_player(gs, cmd, can_move, level.as_deref_mut());

    // P_MovePlayer: a moving player standing in S_PLAY starts the run cycle.
    if can_move
        && (cmd.forward_move != 0 || cmd.side_move != 0)
        && gs
            .mobjslab
            .get(handle)
            .is_some_and(|mo| mo.state == StateNum(crate::states::ids::S_PLAY))
    {
        p_set_mobj_state(gs, handle, StateNum(crate::states::ids::S_PLAY_RUN1), None);
    }

    // BT_USE: activate linedef ahead of player on the leading edge only.
    let use_held = cmd.buttons & bt::BT_USE != 0;
    if use_held && !gs.player.use_down {
        if let Some(lv) = level.as_deref_mut() {
            let handle = gs.player.handle;
            crate::specials::p_use_lines(gs, lv, handle);
        }
    }
    gs.player.use_down = use_held;

    #[cfg(feature = "telemetry")]
    {
        if let Some(mo) = gs.mobjslab.get(gs.player.handle) {
            gs.telemetry.record(
                gs.tic_num,
                mo.x.to_int(),
                mo.y.to_int(),
                crate::telemetry::TelemetryKind::Position,
            );
        }
    }

    // Weapon psprites (vanilla `P_MovePsprites`). Vanilla runs this against the
    // player's pre-integration position (see `pre_move_pos` above), so restore
    // that position for the duration of the psprite tick — keeping this tic's
    // already-applied angle and momentum — then put the real post-move position
    // back so `tick_world` and the per-tic snapshot observe the current origin.
    let post_move_pos = gs
        .mobjslab
        .get(gs.player.handle)
        .map(|mo| (mo.x, mo.y, mo.z, mo.subsector));
    if let Some((x, y, z, subsector)) = pre_move_pos
        && let Some(mo) = gs.mobjslab.get_mut(gs.player.handle)
    {
        mo.x = x;
        mo.y = y;
        mo.z = z;
        mo.subsector = subsector;
    }

    crate::weapons::tick_psprites(gs, cmd, level.as_deref());
    tick_player_counters(gs);

    if let Some((x, y, z, subsector)) = post_move_pos
        && let Some(mo) = gs.mobjslab.get_mut(gs.player.handle)
    {
        mo.x = x;
        mo.y = y;
        mo.z = z;
        mo.subsector = subsector;
    }

    // Pickup check: scan MF_SPECIAL actors.
    //
    // This runs after the psprites and the end-of-think counters, as in
    // vanilla, where the player's `P_MobjThinker` (in `P_RunThinkers`) only
    // runs once `P_PlayerThink` is done: a weapon picked up this tic is
    // switched to by next tic's `A_WeaponReady`, and a bonus flash starts at
    // full strength. Vanilla collects items in `P_TouchSpecialThing`, called from
    // `PIT_CheckThing` during `P_XYMovement` — i.e. AFTER this tic's XY move
    // reaches its destination, but BEFORE `P_ZMovement` integrates the player's
    // z. `P_TouchSpecialThing`'s opening Z-reach gate therefore samples the
    // player's START-of-tic z (`toucher->z`), not the post-`P_ZMovement` z.
    // doom-rs integrates z inline in `p_move_player`, so restore the pre-move z
    // (keeping the post-move x,y that the AABB overlap uses) for the pickup scan,
    // then put the real post-move z back. Without this, a player descending
    // stairs onto a low item reaches Z-reach one tic early (DEMO3/E1M7 health
    // bonus at z=24 collected at leveltime 530, matching vanilla, not 529).
    //
    // A player at rest runs no `P_XYMovement`, so it touches nothing: one
    // teleported onto an item, or standing where a corpse drops one, picks it
    // up only once it moves.
    if !gs.player.is_dead() && xy_moved {
        let restore_z = pre_move_pos.and_then(|(_, _, pre_z, _)| {
            gs.mobjslab.get_mut(gs.player.handle).map(|mo| {
                let post_z = mo.z;
                mo.z = pre_z;
                post_z
            })
        });
        crate::pickups::p_check_pickups(gs);
        if let Some(post_z) = restore_z
            && let Some(mo) = gs.mobjslab.get_mut(gs.player.handle)
        {
            mo.z = post_z;
        }
    }

    tick_player_mobj_state(gs, level.as_deref());
}

/// The counters at the end of vanilla `P_PlayerThink`: berserk counts up
/// (fading its red tint), the timed powers count down, and the invisibility
/// sphere's `MF_SHADOW` drops off the player when it runs out. The damage and
/// bonus palette flashes fade one step per tic. Not run while dead.
pub fn tick_player_counters(gs: &mut GameState) {
    use crate::player::powers;

    let p = &mut gs.player;
    if p.powers[powers::PW_STRENGTH] != 0 {
        p.powers[powers::PW_STRENGTH] = p.powers[powers::PW_STRENGTH].saturating_add(1);
    }
    for power in [
        powers::PW_INVULNERABILITY,
        powers::PW_INFRARED,
        powers::PW_IRONFEET,
    ] {
        p.powers[power] = p.powers[power].saturating_sub(1);
    }
    if p.powers[powers::PW_INVISIBILITY] != 0 {
        p.powers[powers::PW_INVISIBILITY] -= 1;
        if p.powers[powers::PW_INVISIBILITY] == 0
            && let Some(mo) = gs.mobjslab.get_mut(gs.player.handle)
        {
            mo.flags &= !crate::mobj::flags::MF_SHADOW;
        }
    }
    let p = &mut gs.player;
    p.damage_count = p.damage_count.saturating_sub(1);
    p.bonus_count = p.bonus_count.saturating_sub(1);
}

/// The state countdown of the player's own `P_MobjThinker`: run, attack,
/// pain and death frames advance like any actor's, firing `A_Pain`,
/// `A_PlayerScream`, `A_Fall` and `A_XScream`. None of these draw
/// `P_Random`, so where this runs in the tic does not affect demo sync. The
/// player never reaches `S_NULL` (its chains end on `-1` states), so it is
/// never removed here.
fn tick_player_mobj_state(gs: &mut GameState, level: Option<&Level>) {
    let handle = gs.player.handle;
    let cur_state = {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return;
        };
        if mo.tics < 0 {
            return;
        }
        mo.tics -= 1;
        if mo.tics > 0 {
            return;
        }
        mo.state
    };
    let next_sn = crate::tables::states()
        .get(usize::from(cur_state.0))
        .map_or(StateNum::NULL, |e| e.next_state);
    if next_sn != StateNum::NULL {
        p_set_mobj_state(gs, handle, next_sn, level);
    }
}

// ---------------------------------------------------------------------------
// GameState::tick (backward-compatible entry point)
// ---------------------------------------------------------------------------

impl GameState {
    /// Advance the simulation by one tic.
    ///
    /// 1. Increment `tic_num`.
    /// 2. Apply `cmd` to the player Mobj (`tick_player`), including weapon
    ///    firing (`BT_ATTACK`) and use-key activation (`BT_USE`).
    /// 3. Run the world simulation (`tick_world`): sector specials,
    ///    thinker loop, movers, projectiles.
    ///
    /// `level` is `None` in unit tests (skips blockmap collision, `BT_USE`,
    /// and sector specials) and `Some(&mut level)` in real gameplay.
    pub fn tick(&mut self, cmd: TicCmd, mut level: Option<&mut Level>) {
        self.tic_num = self.tic_num.wrapping_add(1);

        // Clear transient per-tic state.
        self.exit_request = None;
        self.sound.sound_queue.clear();

        // Player input processing.
        tick_player(self, cmd, level.as_deref_mut());

        // World simulation: mobjs, movers, projectiles, level_time.
        tick_world(self, level);
        #[cfg(feature = "style_meter")]
        self.style.tick(self.tic_num);
    }

    // -----------------------------------------------------------------------
    // Legacy thinker loop — kept for backward compatibility
    // -----------------------------------------------------------------------

    /// Run the legacy thinker loop (advance all actor state machines).
    ///
    /// Prefer `tick_all_mobjs` for new code. This method is retained for
    /// backward compatibility with existing call sites.
    #[doc(hidden)]
    pub fn run_thinkers(&mut self, level: Option<&Level>) {
        // Collect iteration boundaries to avoid borrow conflicts and guarantee determinism.
        let initial_slot_count = self.mobjslab.slot_count();
        let initial_generation = self.mobjslab.next_generation();

        for i in 0..initial_slot_count {
            if let Some(handle) = self.mobjslab.handle_at(i) {
                // Skip mobjs spawned during this iteration.
                if handle.generation >= initial_generation {
                    continue;
                }
                self.advance_mobj_state(handle, level);
            }
        }
    }

    /// Advance `handle`'s state machine by one tic (legacy implementation).
    ///
    /// When `tics` reaches zero the actor transitions to `next_state` and the
    /// new state's action function fires immediately (matching Doom's
    /// `P_SetMobjState` behaviour).
    ///
    /// Prefer `tick_mobj` + `p_set_mobj_state` for new code.
    fn advance_mobj_state(&mut self, handle: MobjHandle, level: Option<&Level>) {
        // Step 1: countdown.  Copy out the current StateNum on transition,
        // then release the borrow so dispatch_action can take &mut self.
        let cur_state: StateNum = {
            let Some(mo) = self.mobjslab.get_mut(handle) else {
                return;
            };
            // Infinite-duration states (tics < 0) hold until externally changed.
            if mo.tics < 0 {
                return;
            }
            mo.tics -= 1;
            if mo.tics > 0 {
                return;
            }
            mo.state // Copy: StateNum is Copy
        };

        // Step 2: look up next_state.
        let next_sn = crate::tables::states()
            .get(cur_state.0 as usize)
            .map_or(StateNum::NULL, |e| e.next_state);

        if next_sn == StateNum::NULL {
            // Terminal state: hold forever.
            if let Some(mo) = self.mobjslab.get_mut(handle) {
                mo.tics = -1;
            }
            return;
        }

        // Step 3: transition via p_set_mobj_state.
        p_set_mobj_state(self, handle, next_sn, level);
    }
}

// ---------------------------------------------------------------------------
// P_MovePlayer — port of Doom's p_user.c: P_MovePlayer
// ---------------------------------------------------------------------------

/// Apply player movement from `cmd` to the player's mobj.
///
/// Port of Doom's `P_MovePlayer`:
/// 1. Apply `angle_turn` to mobj angle
/// 2. Apply `forward_move` thrust
/// 3. Apply `side_move` thrust (perpendicular)
/// 4. Collision check via `P_TryMove`
/// 5. Apply friction and velocity clamping
///
/// Steps 1-3 are skipped when `can_move` is false (`P_PlayerThink` while a
/// teleport's `reactiontime` runs down). Returns whether the player's
/// `P_XYMovement` ran a `P_TryMove` at its final position, the only way
/// vanilla's player touches items (`PIT_CheckThing`): false at rest, and
/// false when the last step teleported.
fn p_move_player(
    gs: &mut GameState,
    cmd: TicCmd,
    can_move: bool,
    mut level: Option<&mut Level>,
) -> bool {
    let handle = gs.player.handle;

    // Vanilla `onground` (P_MovePlayer): the player may only accelerate while
    // resting on the floor. Computed from the floor under the *current*
    // position (the previous tic's `floorz`), before any movement this tic.
    // With no level (unit tests) we treat the player as grounded, preserving
    // the historical always-thrust behaviour those tests assert.
    let onground = match level.as_deref() {
        Some(lv) => gs
            .mobjslab
            .get(handle)
            .and_then(|mo| {
                let (z, x, y) = (mo.z, mo.x, mo.y);
                crate::movement::support_state_at(&gs.mobjslab, handle, x, y, lv)
                    .map(|(floorz, _)| z <= floorz)
            })
            .unwrap_or(true),
        None => true,
    };

    // Thrust block: apply turn + acceleration, then release borrow.
    if can_move {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return false;
        };

        // 1. Turn: cmd.angle_turn is 16-bit BAM; shift to 32-bit BAM space.
        mo.angle = mo.angle + Bam((i32::from(cmd.angle_turn) as u32).wrapping_shl(16));

        // 2. Forward / backward thrust — only while on the ground.
        if cmd.forward_move != 0 && onground {
            let angle = mo.angle;
            p_thrust(mo, angle, cmd.forward_move);
        }

        // 3. Strafe: thrust perpendicular (90 degrees left of facing direction).
        if cmd.side_move != 0 && onground {
            let strafe_angle = mo.angle - ANG90;
            p_thrust(mo, strafe_angle, cmd.side_move);
        }
    }

    // Vanilla `P_CalcHeight` (called from `P_PlayerThink` immediately after
    // `P_MovePlayer`, before `P_MovePsprites`): recompute `player->bob` from the
    // post-thrust, pre-friction, pre-clamp momentum. `A_WeaponReady` reads this
    // to sway the weapon psprite; the resting `sy` it leaves behind sets the
    // exact lower/raise tic count and therefore the fire cadence. Vanilla uses
    // the momentum here — before `P_XYMovement`'s MAXMOVE clamp and friction —
    // so it must be sampled at this point, matching that ordering. The same
    // call moves the eye height (`viewheight`, `viewz`) from the start-of-tic
    // `z`, before this tic's `P_ZMovement`.
    if gs.mobjslab.get(handle).is_none() {
        return false;
    }
    let ceilingz = player_ceilingz(gs, level.as_deref());
    crate::player_view::calc_height(gs, onground, ceilingz);

    // 4. P_XYMovement: clamp momentum to MAXMOVE, then step-and-collide.
    if gs.mobjslab.get(handle).is_none() {
        return false;
    }

    {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return false;
        };
        mo.momx = mo.momx.clamp(-MAXMOVE, MAXMOVE);
        mo.momy = mo.momy.clamp(-MAXMOVE, MAXMOVE);
    }

    // Vanilla `P_MobjThinker` only runs the player's `P_XYMovement` (and so
    // its stop-moving check below) while it has horizontal momentum.
    let had_momentum = gs
        .mobjslab
        .get(handle)
        .is_some_and(|mo| mo.momx != Fixed16_16::ZERO || mo.momy != Fixed16_16::ZERO);

    // Walkover line-crossings of one `P_XYMovement` step, in vanilla
    // `while(numspechit--)` order, fired before the next step as vanilla's
    // `P_TryMove` does: a teleport mid-move sends the rest of the move on from
    // the destination.
    let mut player_crossings: Vec<crate::movement::LineCrossing> = Vec::new();
    // A teleport ends the step's `P_TryMove`; items at the destination are
    // only touched by a later step of the same move.
    let (mut teleported, mut stepped_after_teleport) = (false, false);

    // Vanilla P_XYMovement move-stepping: split moves whose magnitude exceeds
    // MAXMOVE/2 into halves (P_TryMove per step), sliding along walls on a
    // blocked step. With no level (unit tests) apply the momentum directly.
    match level.as_deref_mut() {
        Some(lv) => {
            let (mut xmove, mut ymove) = {
                let mo = gs.mobjslab.get(handle).expect("player exists");
                (mo.momx.raw(), mo.momy.raw())
            };
            let half = (MAXMOVE.raw()) / 2;
            loop {
                let (ptryx, ptryy);
                // Vanilla checks only the positive overflow bound here.
                let mo = gs.mobjslab.get(handle).expect("player exists");
                if xmove > half || ymove > half {
                    ptryx = mo.x + Fixed16_16::from_raw(xmove / 2);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove / 2);
                    xmove >>= 1;
                    ymove >>= 1;
                } else {
                    let mo = gs.mobjslab.get(handle).expect("player exists");
                    ptryx = mo.x + Fixed16_16::from_raw(xmove);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove);
                    xmove = 0;
                    ymove = 0;
                }

                // Vanilla `P_TryMove` fires `P_CrossSpecialLine` for every special
                // line the box straddled whose *infinite-line* side the centre
                // crossed on this step (see `record_player_crossings`); the
                // split-move halves and each `P_SlideMove` sub-step accumulate
                // their crossings in vanilla order for dispatch below.
                if !crate::movement::p_try_move_commit_tracked(
                    &mut gs.mobjslab,
                    handle,
                    ptryx,
                    ptryy,
                    lv,
                    &mut player_crossings,
                ) {
                    // Blocked: player slides along the wall.
                    crate::movement::p_slide_move_vanilla(
                        &mut gs.mobjslab,
                        handle,
                        lv,
                        &mut player_crossings,
                    );
                }

                // Vanilla `P_TryMove` fires the step's crossings before it
                // returns (`P_CrossSpecialLine`).
                if crate::linedef_dispatch::dispatch_player_crossings(
                    gs,
                    lv,
                    handle,
                    &player_crossings,
                ) {
                    teleported = true;
                    stepped_after_teleport = false;
                } else if teleported {
                    stepped_after_teleport = true;
                }
                player_crossings.clear();

                if xmove == 0 && ymove == 0 {
                    break;
                }
            }
        }
        None => {
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.x += mo.momx;
                mo.y += mo.momy;
            }
        }
    }

    let (final_x, final_y) = {
        let mo = gs.mobjslab.get(handle).expect("player exists");
        (mo.x, mo.y)
    };

    // Floor height under the (new) position, needed both for vanilla's
    // "no friction while airborne" rule and for P_ZMovement below.
    let support = level.as_deref().and_then(|lv| {
        crate::movement::support_state_at(&gs.mobjslab, handle, final_x, final_y, lv)
    });

    // 5. Friction (P_XYMovement) + clamp. Momentum is already the post-slide
    //    velocity (P_SlideMove updated it); do NOT recompute it from the net
    //    displacement, which would discard the tangential slide component.
    let mut stopped = false;
    {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return false;
        };

        // Vanilla P_XYMovement applies friction only when the actor is resting
        // on the floor (`mo->z <= mo->floorz`); an airborne actor keeps its full
        // horizontal momentum. `mo.z` here is still this tic's starting z (the
        // Z step runs afterwards), matching the p_mobj.c ordering. When we have
        // no level (unit tests) fall back to the historical always-friction path.
        let on_ground = match support {
            Some((floorz, _)) => mo.z <= floorz,
            None => true,
        };
        if on_ground {
            // STOPSPEED zeroing: with no player input and sub-STOPSPEED speed,
            // vanilla snaps momentum to zero instead of applying friction.
            let stopspeed = Fixed16_16(0x1000);
            let below_stop = mo.momx > -stopspeed
                && mo.momx < stopspeed
                && mo.momy > -stopspeed
                && mo.momy < stopspeed;
            if below_stop && cmd.forward_move == 0 && cmd.side_move == 0 {
                mo.momx = Fixed16_16::ZERO;
                mo.momy = Fixed16_16::ZERO;
                stopped = had_momentum;
            } else {
                mo.momx = mo.momx.fixed_mul(FRICTION);
                mo.momy = mo.momy.fixed_mul(FRICTION);
            }
        }
        mo.momx = mo.momx.clamp(-MAXMOVE, MAXMOVE);
        mo.momy = mo.momy.clamp(-MAXMOVE, MAXMOVE);
    }

    // "if in a walking frame, stop moving": a player that comes to rest in
    // one of the four run states drops back to `S_PLAY`.
    if stopped
        && gs
            .mobjslab
            .get(handle)
            .is_some_and(|mo| mo.state.0.wrapping_sub(crate::states::ids::S_PLAY_RUN1) < 4)
    {
        p_set_mobj_state(
            gs,
            handle,
            StateNum(crate::states::ids::S_PLAY),
            level.as_deref(),
        );
    }

    if let Some((support_floor, subsector)) = support
        && let Some(z0) = gs.mobjslab.get(handle).map(|mo| mo.z)
    {
        // Vanilla P_ZMovement opens with the smooth step-up: feet below the
        // floor just stepped onto lower the view by the step height.
        crate::player_view::step_up(gs, z0, support_floor);

        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return false;
        };
        if let Some(subsector) = subsector {
            mo.subsector = subsector as u32;
        }
        // Vanilla P_ZMovement (floor half): advance z by momz, then either land
        // on the floor (clamp + kill downward momentum) or, when airborne,
        // accelerate downward under gravity. The first tic of a fall uses
        // `-2*GRAVITY` (`momz == 0` case) exactly as in p_mobj.c, so stepping
        // off a ledge descends gradually instead of snapping to the low floor.
        mo.z += mo.momz;
        let mut landed_at = None;
        if mo.z <= support_floor {
            if mo.momz < Fixed16_16::ZERO {
                landed_at = Some(mo.momz);
                mo.momz = Fixed16_16::ZERO;
            }
            mo.z = support_floor;
        } else if mo.momz == Fixed16_16::ZERO {
            mo.momz = -(GRAVITY + GRAVITY);
        } else {
            mo.momz -= GRAVITY;
        }
        // A hard landing squats the view and makes the player grunt.
        if let Some(momz) = landed_at {
            crate::player_view::land(gs, momz);
        }
    }

    had_momentum && (!teleported || stepped_after_teleport)
}

/// Vanilla `mo->z <= mo->floorz` for the player at its current position
/// (`true` without a level).
fn player_onground(gs: &GameState, level: Option<&Level>) -> bool {
    let handle = gs.player.handle;
    let Some(lv) = level else {
        return true;
    };
    gs.mobjslab
        .get(handle)
        .and_then(|mo| {
            crate::movement::support_state_at(&gs.mobjslab, handle, mo.x, mo.y, lv)
                .map(|(floorz, _)| mo.z <= floorz)
        })
        .unwrap_or(true)
}

/// Vanilla `mo->ceilingz` for the player: the cached ceiling its last move or
/// height clip stored (`None` without a level).
fn player_ceilingz(gs: &GameState, level: Option<&Level>) -> Option<Fixed16_16> {
    level?;
    gs.mobjslab.get(gs.player.handle).map(|mo| mo.ceilingz)
}

// ---------------------------------------------------------------------------
// P_DeathThink — port of Doom's p_user.c: P_DeathThink
// ---------------------------------------------------------------------------

/// Port of Doom's `P_DeathThink` (the parts observable in a demo): rotate the
/// dead player's view angle toward its killer by `ANG5` per tic, then slide the
/// corpse under its residual momentum + friction.
///
/// In vanilla the player mobj is an ordinary thinker, so `P_MobjThinker` runs
/// `P_XYMovement` on the corpse every tic (sliding it under the death-blow
/// thrust `P_DamageMobj` applied, decaying by friction). doom-rs skips the
/// player in the thinker loop and integrates its physics inline in
/// `p_move_player`; that path is bypassed once the player is dead, so the
/// corpse slide must be driven here instead — otherwise the corpse freezes in
/// place, its view angle never turns toward the killer, and any monster that
/// reads the (stuck) player position aims/moves differently, desyncing the
/// end-of-demo RNG stream (DEMO3/E1M7: the player dies at leveltime 2079, and
/// the frozen corpse cost a monster kill at 2084).
///
/// Order matches vanilla: the angle rotation (in `P_PlayerThink` →
/// `P_DeathThink`) uses the start-of-tic player/attacker positions, and runs
/// BEFORE the corpse slide (`P_XYMovement`, in `P_RunThinkers`).
fn p_death_think(gs: &mut GameState, cmd: TicCmd, mut level: Option<&mut Level>) {
    // ANG5 = ANG90 / 18 (p_user.c). Rotate the view angle toward the attacker.
    const ANG5: u32 = ANG90.0 / 18;
    const ANG180: u32 = 0x8000_0000;

    let handle = gs.player.handle;

    // Vanilla `P_DeathThink`: the view sinks one unit per tic to 6 units
    // above the floor, then `P_CalcHeight` places the eye.
    gs.player.viewheight = crate::player_view::sink_dead_viewheight(gs.player.viewheight);
    gs.player.deltaviewheight = Fixed16_16::ZERO;
    let onground = player_onground(gs, level.as_deref());
    let ceilingz = player_ceilingz(gs, level.as_deref());
    crate::player_view::calc_height(gs, onground, ceilingz);

    let attacker = gs.player.attacker;
    if attacker != MobjHandle::NULL && attacker != handle {
        let player_pos = gs
            .mobjslab
            .get(handle)
            .map(|mo| (mo.x.raw(), mo.y.raw(), mo.angle.0));
        let attacker_pos = gs.mobjslab.get(attacker).map(|mo| (mo.x.raw(), mo.y.raw()));
        if let (Some((px, py, cur_ang)), Some((ax, ay))) = (player_pos, attacker_pos) {
            let target_ang = crate::geom::r_point_to_angle2(px, py, ax, ay);
            let delta = target_ang.wrapping_sub(cur_ang);
            let new_ang = if delta < ANG5 || delta > 0u32.wrapping_sub(ANG5) {
                // Looking at killer (within ANG5): snap exactly onto it.
                target_ang
            } else if delta < ANG180 {
                cur_ang.wrapping_add(ANG5)
            } else {
                cur_ang.wrapping_sub(ANG5)
            };
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.angle = Bam(new_ang);
            }
        }
    }

    // Corpse slide — vanilla `P_XYMovement` for the player mobj. This is NOT the
    // generic non-player `p_xy_movement_mobj`: on a blocked step vanilla checks
    // `if (mo->player) P_SlideMove(mo)` — the player flag, NOT aliveness — so a
    // dead player's corpse still slides ALONG walls (and along a solid monster
    // standing in its path), preserving the tangential momentum, whereas a
    // monster corpse would stop dead (`momx = momy = 0`). Getting this wrong
    // froze the corpse against an obstacle one tic in, and the resulting stuck
    // player position desynced a monster's approach and cost the lt2084 kill.
    //
    // No input thrust/turn is applied (vanilla runs `P_DeathThink`, never
    // `P_MovePlayer`, for a dead player). However the STOPSPEED zeroing is NOT
    // unconditional: vanilla `P_XYMovement` gates it on `!player ||
    // (cmd.forwardmove == 0 && cmd.sidemove == 0)` — and a *dead* player's
    // ticcmd still carries the demo-recorded movement, which `P_DeathThink`
    // never zeroes. So a corpse whose death-tic cmd held movement keeps sliding
    // (friction) one or more extra tics instead of snapping to rest. The MF_CORPSE
    // "don't stop sliding halfway off a step" clause is honoured too.
    let (momx0, momy0) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return;
        };
        (mo.momx, mo.momy)
    };
    if momx0 == Fixed16_16::ZERO && momy0 == Fixed16_16::ZERO {
        return;
    }

    // Clamp momentum to MAXMOVE.
    {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return;
        };
        mo.momx = mo.momx.clamp(-MAXMOVE, MAXMOVE);
        mo.momy = mo.momy.clamp(-MAXMOVE, MAXMOVE);
    }

    let mut player_crossings: Vec<crate::movement::LineCrossing> = Vec::new();
    match level.as_deref_mut() {
        Some(lv) => {
            let (mut xmove, mut ymove) = {
                let mo = gs.mobjslab.get(handle).expect("player corpse exists");
                (mo.momx.raw(), mo.momy.raw())
            };
            let half = MAXMOVE.raw() / 2;
            loop {
                let (ptryx, ptryy);
                let mo = gs.mobjslab.get(handle).expect("player corpse exists");
                if xmove > half || ymove > half {
                    ptryx = mo.x + Fixed16_16::from_raw(xmove / 2);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove / 2);
                    xmove >>= 1;
                    ymove >>= 1;
                } else {
                    let mo = gs.mobjslab.get(handle).expect("player corpse exists");
                    ptryx = mo.x + Fixed16_16::from_raw(xmove);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove);
                    xmove = 0;
                    ymove = 0;
                }

                if !crate::movement::p_try_move_commit_tracked(
                    &mut gs.mobjslab,
                    handle,
                    ptryx,
                    ptryy,
                    lv,
                    &mut player_crossings,
                ) {
                    // Player corpse: slide along the blocking wall/thing.
                    crate::movement::p_slide_move_vanilla(
                        &mut gs.mobjslab,
                        handle,
                        lv,
                        &mut player_crossings,
                    );
                }

                // Vanilla `P_TryMove` fires the step's crossings before it
                // returns (`P_CrossSpecialLine`).
                crate::linedef_dispatch::dispatch_player_crossings(
                    gs,
                    lv,
                    handle,
                    &player_crossings,
                );
                player_crossings.clear();

                if xmove == 0 && ymove == 0 {
                    break;
                }
            }
        }
        None => {
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.x += mo.momx;
                mo.y += mo.momy;
            }
        }
    }

    // Friction (P_XYMovement). No friction while airborne; the MF_CORPSE clause
    // keeps a fast-sliding corpse moving when halfway off a step; otherwise
    // STOPSPEED zeroing (unconditional — a dead player has no input) or FRICTION.
    let (final_x, final_y, flags1, mz) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return;
        };
        (mo.x, mo.y, mo.flags, mo.z)
    };
    let on_ground = match level.as_deref() {
        Some(lv) => {
            match crate::movement::support_state_at(&gs.mobjslab, handle, final_x, final_y, lv) {
                Some((floorz, _)) => {
                    if mz > floorz {
                        false
                    } else {
                        let (momx, momy) = {
                            let mo = gs.mobjslab.get(handle).expect("player corpse exists");
                            (mo.momx, mo.momy)
                        };
                        // Fixed-point center lookup (matching
                        // `mo->subsector->sector->floorheight`); see the sibling
                        // note in `p_xy_movement_mobj`. A truncated center would
                        // apply corpse friction a tic early at a step edge.
                        let center_floor = lv
                            .floor_at_fixed(final_x.raw(), final_y.raw())
                            .unwrap_or(floorz);
                        !corpse_skips_friction(flags1, momx, momy, floorz, center_floor)
                    }
                }
                None => true,
            }
        }
        None => true,
    };
    if on_ground && let Some(mo) = gs.mobjslab.get_mut(handle) {
        let stopspeed = Fixed16_16(0x1000);
        let below_stop = mo.momx > -stopspeed
            && mo.momx < stopspeed
            && mo.momy > -stopspeed
            && mo.momy < stopspeed;
        // Vanilla gates the player-corpse stop on a zero movement command; a
        // dead player's demo-recorded cmd is not cleared, so nonzero movement
        // keeps the corpse sliding (friction) rather than snapping to rest.
        if below_stop && cmd.forward_move == 0 && cmd.side_move == 0 {
            mo.momx = Fixed16_16::ZERO;
            mo.momy = Fixed16_16::ZERO;
        } else {
            mo.momx = mo.momx.fixed_mul(FRICTION);
            mo.momy = mo.momy.fixed_mul(FRICTION);
        }
    }
}

// ---------------------------------------------------------------------------
// P_Thrust helper
// ---------------------------------------------------------------------------

/// Apply a thrust of `move_units` map-units/tic in direction `angle`.
///
/// Port of Doom's `P_Thrust`:
/// ```c
/// mo->momx += FixedMul(move, finecosine[angle >> ANGLETOFINESHIFT]);
/// mo->momy += FixedMul(move, finesine  [angle >> ANGLETOFINESHIFT]);
/// ```
///
/// Requires `Bam::init_trig_tables()` to have been called.
/// Returns zero thrust if tables have not been initialized
/// (safe startup behavior -- trig returns 0 before init).
fn p_thrust(mo: &mut crate::mobj::Mobj, angle: Bam, move_units: i8) {
    let thrust = Fixed16_16::from_raw(i32::from(move_units) * PLAYER_SPEED_SCALE);
    mo.momx += angle.cos().fixed_mul(thrust);
    mo.momy += angle.sin().fixed_mul(thrust);
}

// ---------------------------------------------------------------------------
// P_XYMovement — non-player mobj momentum integration
// ---------------------------------------------------------------------------

/// Vanilla `P_XYMovement` `MF_CORPSE` friction clause (`p_mobj.c`).
///
/// A corpse that is still sliding with some momentum (`|momx| > FRACUNIT/4` or
/// `|momy| > FRACUNIT/4`) and is "halfway off a step" — its bbox-support floor
/// (`mo->floorz`) differs from its center-point sector floor
/// (`mo->subsector->sector->floorheight`) — must NOT have friction applied that
/// tic ("do not stop sliding"). Returns `true` when friction should be skipped.
///
/// Getting this wrong makes a shot corpse decelerate one tic too early, leaving
/// it a couple of map units short of its vanilla resting position — enough to
/// flip a razor-thin `PIT_CheckThing` overlap and stall a passing player (the
/// DEMO3/E1M7 leveltime-409 one-tic `py` stall this pins).
fn corpse_skips_friction(
    mo_flags: u32,
    momx: Fixed16_16,
    momy: Fixed16_16,
    support_floor: Fixed16_16,
    center_floor: Fixed16_16,
) -> bool {
    if mo_flags & flags::MF_CORPSE == 0 {
        return false;
    }
    let quarter = Fixed16_16(0x4000); // FRACUNIT/4
    let has_momentum = momx > quarter || momx < -quarter || momy > quarter || momy < -quarter;
    has_momentum && support_floor != center_floor
}

/// Vanilla `P_ZMovement` (`p_mobj.c`) for every thinker but the player:
/// gravity, floating toward the target, and the floor and ceiling clips
/// against the actor's cached `floorz` / `ceilingz`.
///
/// The player runs its own copy (with the smooth step-up and the landing
/// squat) inline in `p_move_player`. Without a level (unit tests) only the
/// `z += momz` step runs: there is no floor or ceiling to clip to.
fn p_z_movement(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let Some(mo) = gs.mobjslab.get(handle) else {
        return;
    };
    let mut zm = ZMove {
        z: mo.z,
        momz: mo.momz,
        flags: mo.flags,
        floorz: mo.floorz,
        ceilingz: mo.ceilingz,
        height: mo.height,
    };
    let (x, y, target) = (mo.x, mo.y, mo.target);
    if level.is_none() {
        if let Some(mo) = gs.mobjslab.get_mut(handle) {
            mo.z += mo.momz;
        }
        return;
    }
    // `if (mo->flags & MF_FLOAT && mo->target)`: the target's position, for
    // floating toward it.
    let float_target = gs
        .mobjslab
        .get(target)
        .map(|t| (t.x, t.y, t.z))
        .filter(|_| zm.flags & flags::MF_FLOAT != 0);
    let outcome = z_movement_step(
        &mut zm,
        float_target.map(|(tx, ty, tz)| FloatTarget {
            dist: Fixed16_16::from_raw(crate::geom::p_aprox_distance(
                (x - tx).raw(),
                (y - ty).raw(),
            )),
            z: tz,
        }),
        gs.ultimate_boss_rules,
    );
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.z = zm.z;
        mo.momz = zm.momz;
    }
    if outcome == ZOutcome::Explode {
        p_explode_missile(gs, handle, level);
    }
}

/// The part of an actor `P_ZMovement` reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ZMove {
    /// `mo->z`.
    pub z: Fixed16_16,
    /// `mo->momz`.
    pub momz: Fixed16_16,
    /// `mo->flags`.
    pub flags: u32,
    /// `mo->floorz`.
    pub floorz: Fixed16_16,
    /// `mo->ceilingz`.
    pub ceilingz: Fixed16_16,
    /// `mo->height`.
    pub height: Fixed16_16,
}

/// A floating actor's target, as `P_ZMovement` sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FloatTarget {
    /// `P_AproxDistance` from the actor to the target in the xy plane.
    pub dist: Fixed16_16,
    /// `mo->target->z`.
    pub z: Fixed16_16,
}

/// What `P_ZMovement` asks of its caller after moving the actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZOutcome {
    /// Nothing more to do.
    Done,
    /// A missile hit the floor or ceiling: `P_ExplodeMissile` it.
    Explode,
}

/// The arithmetic of vanilla `P_ZMovement` for a non-player actor.
///
/// `target` is `Some` only for an `MF_FLOAT` actor with a target.
/// `correct_lost_soul_bounce` is Chocolate's `gameversion >= exe_ultimate`:
/// the Ultimate and Final Doom executables bounce a charging lost soul off
/// the floor, while Doom 1.9 and Doom II zero its vertical momentum first.
///
/// Postconditions (see `proofs::zmove` for the Verus model): unless the
/// opening is shorter than the actor, `floorz <= z` and
/// `z + height <= ceilingz` afterwards; an actor resting on its floor with no
/// vertical momentum and no float adjustment is left unchanged.
pub(crate) fn z_movement_step(
    m: &mut ZMove,
    target: Option<FloatTarget>,
    correct_lost_soul_bounce: bool,
) -> ZOutcome {
    let skullfly = m.flags & flags::MF_SKULLFLY != 0;
    let explodes = m.flags & flags::MF_MISSILE != 0 && m.flags & flags::MF_NOCLIP == 0;

    // adjust height
    m.z += m.momz;

    // float down towards target if too close
    if let Some(t) = target
        && !skullfly
        && m.flags & flags::MF_INFLOAT == 0
    {
        let delta = (t.z.raw().wrapping_add(m.height.raw() >> 1)).wrapping_sub(m.z.raw());
        let dist = t.dist.raw();
        if delta < 0 && dist < delta.wrapping_mul(3).wrapping_neg() {
            m.z -= crate::actions::FLOATSPEED;
        } else if delta > 0 && dist < delta.wrapping_mul(3) {
            m.z += crate::actions::FLOATSPEED;
        }
    }

    // clip movement
    if m.z <= m.floorz {
        // hit the floor
        if correct_lost_soul_bounce && skullfly {
            // the skull slammed into something
            m.momz = -m.momz;
        }
        if m.momz < Fixed16_16::ZERO {
            m.momz = Fixed16_16::ZERO;
        }
        m.z = m.floorz;
        if !correct_lost_soul_bounce && skullfly {
            m.momz = -m.momz;
        }
        if explodes {
            return ZOutcome::Explode;
        }
    } else if m.flags & flags::MF_NOGRAVITY == 0 {
        if m.momz == Fixed16_16::ZERO {
            m.momz = -(GRAVITY + GRAVITY);
        } else {
            m.momz -= GRAVITY;
        }
    }

    if m.z + m.height > m.ceilingz {
        // hit the ceiling
        if m.momz > Fixed16_16::ZERO {
            m.momz = Fixed16_16::ZERO;
        }
        m.z = m.ceilingz - m.height;
        if skullfly {
            // the skull slammed into something
            m.momz = -m.momz;
        }
        if explodes {
            return ZOutcome::Explode;
        }
    }
    ZOutcome::Done
}

/// Port of vanilla `P_XYMovement` (`p_mobj.c`) for NON-PLAYER, NON-MISSILE
/// mobjs — monsters and any thing carrying momentum.
///
/// The player runs its own inline copy in `p_move_player` (which additionally
/// wall-slides and gates the STOPSPEED zeroing on player input); missiles run
/// `p_xy_movement_missile`. This handles the remaining actors: it
/// integrates `momx/momy` into position (with `P_TryMove` collision, zeroing
/// momentum on a blocked step exactly as vanilla does for non-player,
/// non-missile things) and then applies STOPSPEED zeroing / `FRICTION` decay.
///
/// Crucially, `P_Move` never creates walk momentum, so a monster only reaches
/// the friction path here when it holds residual thrust momentum (set by
/// `P_DamageMobj`) or a Lost Soul skull-fly charge — reproducing vanilla's
/// per-tic drift-and-decay of a shot monster.
fn p_xy_movement_mobj(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let (momx0, momy0, flags0) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return;
        };
        (mo.momx, mo.momy, mo.flags)
    };

    // Vanilla: with no momentum, only MF_SKULLFLY does anything — the skull
    // slammed into something, so drop the flag and return to its spawn state.
    if momx0 == Fixed16_16::ZERO && momy0 == Fixed16_16::ZERO {
        if flags0 & flags::MF_SKULLFLY != 0 {
            let spawn_state = {
                let mo = gs.mobjslab.get(handle).expect("mobj exists");
                crate::tables::mobjinfo()[mo.kind as usize].spawn_state
            };
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.flags &= !flags::MF_SKULLFLY;
                mo.momx = Fixed16_16::ZERO;
                mo.momy = Fixed16_16::ZERO;
                mo.momz = Fixed16_16::ZERO;
            }
            p_set_mobj_state(gs, handle, spawn_state, level);
        }
        return;
    }

    // Clamp momentum to MAXMOVE.
    {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return;
        };
        mo.momx = mo.momx.clamp(-MAXMOVE, MAXMOVE);
        mo.momy = mo.momy.clamp(-MAXMOVE, MAXMOVE);
    }

    // Step-and-move loop (splits steps larger than MAXMOVE/2, as vanilla does).
    match level {
        Some(lv) => {
            let (mut xmove, mut ymove) = {
                let mo = gs.mobjslab.get(handle).expect("mobj exists");
                (mo.momx.raw(), mo.momy.raw())
            };
            let half = MAXMOVE.raw() / 2;
            loop {
                let (ptryx, ptryy, old_x, old_y);
                {
                    let mo = gs.mobjslab.get(handle).expect("mobj exists");
                    old_x = mo.x;
                    old_y = mo.y;
                    if xmove > half || ymove > half {
                        ptryx = mo.x + Fixed16_16::from_raw(xmove / 2);
                        ptryy = mo.y + Fixed16_16::from_raw(ymove / 2);
                        xmove >>= 1;
                        ymove >>= 1;
                    } else {
                        ptryx = mo.x + Fixed16_16::from_raw(xmove);
                        ptryy = mo.y + Fixed16_16::from_raw(ymove);
                        xmove = 0;
                        ymove = 0;
                    }
                }

                if crate::movement::p_try_move_commit(&mut gs.mobjslab, handle, ptryx, ptryy, lv) {
                    // Vanilla `P_TryMove` walks the `spechit` list after a
                    // successful move and fires `P_CrossSpecialLine` for every
                    // special line whose side the (non-player) thing's centre
                    // crossed — for a monster sliding under residual thrust
                    // momentum through `P_XYMovement`, exactly as for an
                    // `A_Chase` walk step (see `p_move` in actions.rs). Without
                    // this a monster knocked across a lift/teleport/raise-door
                    // trigger line never activates it (DEMO1/E1M5: an imp thrust
                    // north across the type-88 WR plat line 479 must lower the
                    // tag-3 lift, so the player falling onto it lands on the
                    // already-descended floor rather than 5 tics early). Recorded
                    // here and dispatched by `dispatch_pending_monster_crossings`
                    // after the actor pass, before the sector movers — same tic.
                    crate::linedef_dispatch::queue_monster_crossings(
                        gs, lv, handle, old_x, old_y, ptryx, ptryy,
                    );
                } else {
                    // Vanilla: a non-player, non-missile blocked move stops dead
                    // (`mo->momx = mo->momy = 0`). Missiles never reach here.
                    if let Some(mo) = gs.mobjslab.get_mut(handle) {
                        mo.momx = Fixed16_16::ZERO;
                        mo.momy = Fixed16_16::ZERO;
                    }
                }

                if xmove == 0 && ymove == 0 {
                    break;
                }
            }
        }
        None => {
            // No level (unit tests): integrate momentum directly.
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                mo.x += mo.momx;
                mo.y += mo.momy;
            }
        }
    }

    // Friction / STOPSPEED. Missiles and skull-fly charges never get friction.
    let (flags1, mz) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return;
        };
        (mo.flags, mo.z)
    };
    if flags1 & (flags::MF_MISSILE | flags::MF_SKULLFLY) != 0 {
        return;
    }

    // No friction while airborne (`mo->z > mo->floorz`, the cached floor the
    // last `P_TryMove` stored). A thing that just slid onto a higher step is
    // below its new `floorz` and gets friction; `P_ZMovement` lifts it after.
    // With no level we fall back to the always-friction path (matching the
    // unit-test convention).
    if let Some(lv) = level {
        let (x, y, momx, momy, floorz) = {
            let mo = gs.mobjslab.get(handle).expect("mobj exists");
            (mo.x, mo.y, mo.momx, mo.momy, mo.floorz)
        };
        {
            if mz > floorz {
                return;
            }

            // Vanilla `P_XYMovement` MF_CORPSE clause: a corpse that is still
            // sliding with some momentum (|mom| > FRACUNIT/4) and is halfway
            // off a step — `mo->floorz != mo->subsector->sector->floorheight`,
            // i.e. the bbox-support floor differs from the center-point sector
            // floor — skips friction entirely this tic ("do not stop sliding").
            // Vanilla compares `mo->floorz` against
            // `mo->subsector->sector->floorheight`, both resolved from the
            // fixed-point position. Truncating the center to integer map units
            // (`floor_at`) lands a corpse whose center sits a fraction of a unit
            // past a step edge in the wrong sector, making the center floor
            // spuriously equal the bbox-support floor and applying friction one
            // tic early. Use the fixed-point subsector lookup to match vanilla.
            let center_floor = lv.floor_at_fixed(x.raw(), y.raw()).unwrap_or(floorz);
            if corpse_skips_friction(flags1, momx, momy, floorz, center_floor) {
                return;
            }
        }
    }

    // STOPSPEED zeroing / FRICTION decay. For a non-player thing the vanilla
    // player-input clause is vacuously satisfied, so sub-STOPSPEED momentum
    // snaps to zero and everything else is multiplied by FRICTION (0xE800).
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        let stopspeed = Fixed16_16(0x1000);
        let below_stop = mo.momx > -stopspeed
            && mo.momx < stopspeed
            && mo.momy > -stopspeed
            && mo.momy < stopspeed;
        if below_stop {
            mo.momx = Fixed16_16::ZERO;
            mo.momy = Fixed16_16::ZERO;
        } else {
            mo.momx = mo.momx.fixed_mul(FRICTION);
            mo.momy = mo.momy.fixed_mul(FRICTION);
        }
    }
}

// ---------------------------------------------------------------------------
// Missile movement — vanilla P_XYMovement / P_ZMovement missile branches
// ---------------------------------------------------------------------------

/// Vanilla `P_XYMovement` for an `MF_MISSILE` actor: clamp momentum to
/// `MAXMOVE`, then step-and-collide through `P_TryMove` in the same halving
/// loop the player and monsters use. On a blocked step the missile is exploded
/// (`P_ExplodeMissile`) instead of stopping/sliding. Missiles never get
/// friction, so there is no post-loop decay.
fn p_xy_movement_missile(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    // Clamp momentum to MAXMOVE (vanilla `if (momx > MAXMOVE) momx = MAXMOVE;`).
    {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return;
        };
        mo.momx = mo.momx.clamp(-MAXMOVE, MAXMOVE);
        mo.momy = mo.momy.clamp(-MAXMOVE, MAXMOVE);
    }

    match level {
        Some(lv) => {
            let (mut xmove, mut ymove) = {
                let mo = gs.mobjslab.get(handle).expect("missile exists");
                (mo.momx.raw(), mo.momy.raw())
            };
            let half = MAXMOVE.raw() / 2;
            loop {
                let (ptryx, ptryy);
                // Vanilla checks only the positive overflow bound here.
                let mo = gs.mobjslab.get(handle).expect("missile exists");
                if xmove > half || ymove > half {
                    ptryx = mo.x + Fixed16_16::from_raw(xmove / 2);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove / 2);
                    xmove >>= 1;
                    ymove >>= 1;
                } else {
                    let mo = gs.mobjslab.get(handle).expect("missile exists");
                    ptryx = mo.x + Fixed16_16::from_raw(xmove);
                    ptryy = mo.y + Fixed16_16::from_raw(ymove);
                    xmove = 0;
                    ymove = 0;
                }

                if !p_try_move_missile(gs, handle, ptryx, ptryy, lv) {
                    // Blocked by a thing or a wall: explode the missile.
                    p_explode_missile(gs, handle, level);
                    return;
                }

                if xmove == 0 && ymove == 0 {
                    break;
                }
            }
        }
        None => {
            // No level (unit tests): integrate momentum directly, no collision.
            if let Some(mo) = gs.mobjslab.get_mut(handle) {
                let (mx, my) = (mo.momx, mo.momy);
                mo.x += mx;
                mo.y += my;
            }
        }
    }
}

/// Vanilla `P_TryMove` for a missile step: run the `PIT_CheckThing` missile
/// pass (things are checked BEFORE lines in `P_CheckPosition`), then the
/// line/geometry pass, committing the new position only when both succeed.
/// Returns `false` when the step is blocked (by a thing or a wall) — the caller
/// then calls `P_ExplodeMissile`.
fn p_try_move_missile(
    gs: &mut GameState,
    handle: MobjHandle,
    x: Fixed16_16,
    y: Fixed16_16,
    level: &Level,
) -> bool {
    // Things first (may deal damage as a side effect and block the step).
    if !missile_check_things(gs, handle, x, y) {
        return false;
    }
    // Then lines. `p_try_move` skips its own thing pass for MF_MISSILE, so this
    // is purely the wall/opening/step geometry check.
    if !crate::movement::p_try_move(&gs.mobjslab, handle, x, y, level) {
        return false;
    }
    // Commit the new position (vanilla P_TryMove sets mo->x/mo->y on success).
    // Unlink/relink around the coordinate change as vanilla `P_TryMove` does;
    // missiles are `MF_NOBLOCKMAP`, so this is a no-op in practice, but keeps
    // the position-commit path uniform with the actor movers.
    gs.mobjslab.unset_thing_position(handle);
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.x = x;
        mo.y = y;
    }
    gs.mobjslab.set_thing_position(handle);
    crate::movement::store_tm_heights(&mut gs.mobjslab, handle, level);
    true
}

/// Vanilla `PIT_CheckThing` restricted to the `MF_MISSILE` branch, evaluated at
/// the proposed step position `(x, y)`. Returns `false` if the missile is
/// blocked by a thing — after dealing `(P_Random()%8+1)*damage` to a shootable
/// victim, or harmlessly against a same-species monster / a solid non-shootable
/// obstacle. Iterates in slot order as an O(n²) stand-in for the blockmap
/// `P_BlockThingsIterator`.
fn missile_check_things(
    gs: &mut GameState,
    handle: MobjHandle,
    x: Fixed16_16,
    y: Fixed16_16,
) -> bool {
    let (m_radius, m_z, m_height, m_target, m_kind) = {
        let Some(mo) = gs.mobjslab.get(handle) else {
            return true;
        };
        (mo.radius, mo.z, mo.height, mo.target, mo.kind)
    };
    let base_damage = crate::projectile::projectile_info(m_kind).map_or(0, |pi| pi.damage);
    let target_kind = gs.mobjslab.get(m_target).map(|mt| mt.kind);

    let initial_slot_count = gs.mobjslab.slot_count();
    let initial_generation = gs.mobjslab.next_generation();

    for i in 0..initial_slot_count {
        let Some(other) = gs.mobjslab.handle_at(i) else {
            continue;
        };
        if other == handle || other.generation >= initial_generation {
            continue;
        }
        let Some(t) = gs.mobjslab.get(other) else {
            continue;
        };
        // Vanilla gate: only SOLID / SPECIAL / SHOOTABLE things are considered.
        if t.flags & (flags::MF_SOLID | flags::MF_SPECIAL | flags::MF_SHOOTABLE) == 0 {
            continue;
        }
        let (tx, ty, tz, t_height, t_flags, t_kind) = (t.x, t.y, t.z, t.height, t.flags, t.kind);

        // blockdist = thing->radius + tmthing->radius; reject if bbox misses.
        let blockdist = (t.radius + m_radius).raw();
        if (tx.raw() - x.raw()).abs() >= blockdist || (ty.raw() - y.raw()).abs() >= blockdist {
            continue;
        }

        // See if it went over / under.
        if m_z.raw() > tz.raw() + t_height.raw() {
            continue; // overhead
        }
        if m_z.raw() + m_height.raw() < tz.raw() {
            continue; // underneath
        }

        // Don't hit same species as the originator (covers the shooter itself).
        if let Some(tk) = target_kind {
            let same_species = tk == t_kind
                || (tk == MobjKind::HellKnight && t_kind == MobjKind::BaronOfHell)
                || (tk == MobjKind::BaronOfHell && t_kind == MobjKind::HellKnight);
            if same_species {
                if other == m_target {
                    continue; // never hit the actor that fired it
                }
                // `DeHackEd` `Monsters Infight = 202` (Chocolate Doom's
                // `deh_species_infighting`) lets kin hurt each other.
                if t_kind != MobjKind::Player && !crate::tables::misc().species_infighting {
                    // Explode, but do no damage (monsters don't hurt kin).
                    return false;
                }
            }
        }

        if t_flags & flags::MF_SHOOTABLE == 0 {
            // Didn't do any damage: block only if the obstacle is solid.
            return t_flags & flags::MF_SOLID == 0;
        }

        // Damage / explode. `(P_Random()%8+1)*damage` on the playsim stream.
        let damage = (i32::from(gs.p_random() % 8) + 1) * base_damage;
        crate::combat::damage_mobj_source(gs, other, handle, m_target, damage);
        return false; // don't traverse any more
    }

    true
}

/// Vanilla `P_ExplodeMissile` (`p_mobj.c`): stop the missile, switch it to its
/// death animation (which fires the death-state action, e.g. `A_Explode` for a
/// rocket), randomize the first death frame's duration by `P_Random()&3`,
/// clear `MF_MISSILE` so it is no longer treated as a projectile, and play the
/// missile's live `deathsound` (`sfx_barexp`, `sfx_firxpl`, `sfx_rxplod`).
fn p_explode_missile(gs: &mut GameState, handle: MobjHandle, level: Option<&Level>) {
    let death_state = {
        let Some(mo) = gs.mobjslab.get_mut(handle) else {
            return;
        };
        mo.momx = Fixed16_16::ZERO;
        mo.momy = Fixed16_16::ZERO;
        mo.momz = Fixed16_16::ZERO;
        crate::tables::mobjinfo()[mo.kind as usize].death_state
    };

    // P_SetMobjState(deathstate) fires the death-state action (rocket ->
    // A_Explode -> radius attack) before the RNG draw below, matching vanilla.
    p_set_mobj_state(gs, handle, death_state, level);

    // th->tics -= P_Random()&3; if (th->tics < 1) th->tics = 1;
    let r = i16::from(gs.p_random() & 3);
    if let Some(mo) = gs.mobjslab.get_mut(handle) {
        mo.tics -= r;
        if mo.tics < 1 {
            mo.tics = 1;
        }
        mo.flags &= !flags::MF_MISSILE;
    }

    // if (mo->info->deathsound) S_StartSound (mo, mo->info->deathsound);
    if let Some(kind) = gs.mobjslab.get(handle).map(|mo| mo.kind) {
        let sfx = crate::tables::mobjinfo()[kind as usize].death_sound;
        crate::sound_prop::start_sound(gs, handle, sfx);
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::{Mobj, flags};
    use crate::player::PlayerState;
    use crate::states::ids;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::weapons::AmmoType;
    use doom_types::weapons::WeaponType;
    use doom_types::{Bam, Fixed16_16, TicCmd, bt};

    /// Construct a game state with a live player Mobj at the origin.
    fn make_game_state() -> GameState {
        let mut gs = GameState::new("test");
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        ready_player_psprites(&mut gs);
        for _ in 0..24 {
            crate::weapons::tick_psprites(&mut gs, TicCmd::default(), None);
        }
        gs
    }

    fn ready_player_psprites(gs: &mut GameState) {
        crate::weapons::setup_psprites(&mut gs.player);
        for _ in 0..24 {
            crate::weapons::tick_psprites(gs, TicCmd::default(), None);
        }
    }

    #[test]
    fn a_player_at_rest_does_not_touch_items() {
        // Vanilla touches items only from `P_TryMove` (`PIT_CheckThing`),
        // which a player with no momentum never runs.
        let mut gs = make_game_state();
        let shotgun = crate::spawn::p_spawn_mobj(
            &mut gs,
            None,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            MobjKind::Shotgun,
        );
        tick_player(&mut gs, TicCmd::default(), None);
        assert!(gs.mobjslab.get(shotgun).is_some(), "still there");
    }

    #[test]
    fn a_weapon_picked_up_this_tic_is_switched_to_next_tic() {
        // Vanilla touches items in the player's P_MobjThinker, after
        // P_PlayerThink has already run A_WeaponReady for this tic.
        let mut gs = make_game_state();
        let shotgun = crate::spawn::p_spawn_mobj(
            &mut gs,
            None,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            MobjKind::Shotgun,
        );
        // Touching needs a `P_XYMovement` step: nudge the player.
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.momx = Fixed16_16::from_int(1);
        }
        let ready = crate::tables::weaponinfo()[WeaponType::Pistol as usize].readystate;
        let down = crate::tables::weaponinfo()[WeaponType::Pistol as usize].downstate;
        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            ready
        );

        tick_player(&mut gs, TicCmd::default(), None);
        assert!(gs.mobjslab.get(shotgun).is_none(), "picked up");
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Shotgun));
        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            ready
        );

        tick_player(&mut gs, TicCmd::default(), None);
        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            down
        );
    }

    /// A dead player's corpse only snaps its (sub-STOPSPEED) momentum to zero
    /// when the current ticcmd has zero movement — vanilla `P_XYMovement` gates
    /// the stop on `cmd.forwardmove == 0 && cmd.sidemove == 0` even for a player
    /// corpse, and `P_DeathThink` never clears the demo-recorded cmd.
    #[test]
    fn dead_player_corpse_keeps_sliding_when_cmd_has_movement() {
        // Sub-STOPSPEED (0x1000) momentum so `below_stop` is true.
        let mom = Fixed16_16::from_raw(0x800);

        // Zero movement cmd -> corpse snaps to rest.
        let mut gs = make_game_state();
        gs.player.apply_damage(200); // health 0 -> dead
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.momx = mom;
            mo.momy = Fixed16_16::ZERO;
        }
        p_death_think(&mut gs, TicCmd::default(), None);
        let mx = gs.mobjslab.get(gs.player.handle).unwrap().momx;
        assert_eq!(mx, Fixed16_16::ZERO, "zero-movement cmd stops the corpse");

        // Nonzero forward movement in the (dead) cmd -> friction, not a stop.
        let mut gs = make_game_state();
        gs.player.apply_damage(200);
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.momx = mom;
            mo.momy = Fixed16_16::ZERO;
        }
        let cmd = TicCmd {
            forward_move: 25,
            ..TicCmd::default()
        };
        p_death_think(&mut gs, cmd, None);
        let mx = gs.mobjslab.get(gs.player.handle).unwrap().momx;
        assert_eq!(
            mx,
            mom.fixed_mul(FRICTION),
            "movement cmd keeps the corpse sliding (friction), not stopped"
        );
        assert_ne!(mx, Fixed16_16::ZERO);
    }

    fn count_mobjs_of_kind(gs: &GameState, kind: MobjKind) -> usize {
        gs.mobjslab
            .iter_handles()
            .filter_map(|handle| gs.mobjslab.get(handle))
            .filter(|mo| mo.kind == kind)
            .count()
    }

    /// Construct a non-player mobj (trooper) in a specific state with given tics.
    ///
    /// Placed at (5000, 5000), well outside `A_Look`'s 4096 Manhattan distance
    /// from the player at origin. This ensures `A_Look` action fires but does
    /// NOT transition the trooper to `see_state` during pure state machine tests.
    fn make_trooper(state: StateNum, tics: i16) -> Mobj {
        let mut mo = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(5000),
            Fixed16_16::from_int(5000),
            Bam::ZERO,
        );
        mo.health = 30;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        mo.state = state;
        mo.tics = tics;
        mo
    }

    /// Construct a missile mobj with momentum.
    fn make_missile(momx: i32, momy: i32, momz: i32) -> Mobj {
        let mut mo = Mobj::new(
            MobjKind::Rocket,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOBLOCKMAP;
        mo.momx = Fixed16_16::from_int(momx);
        mo.momy = Fixed16_16::from_int(momy);
        mo.momz = Fixed16_16::from_int(momz);
        // Give it a state that will tick down.
        mo.state = StateNum(ids::S_POSS_STND); // reuse trooper idle (10 tics, loops)
        mo.tics = 5;
        mo.health = 1;
        mo
    }

    // =======================================================================
    // Tests: missile movement / collision (vanilla P_XYMovement / PIT_CheckThing
    // / P_ExplodeMissile)
    // =======================================================================

    /// Regression for the retired double-move: a missile must advance by its
    /// momentum EXACTLY ONCE per tic. The old engine integrated missiles once in
    /// `tick_mobj` AND again in a separate `p_move_projectiles` pass, doubling
    /// their speed (a fireball reached its target ~twice as fast). With one
    /// unified `P_XYMovement` path, one `tick_mobj` call = one momentum step.
    #[test]
    fn missile_moves_once_per_tic_not_twice() {
        let mut gs = make_game_state();
        let missile = make_missile(7, -4, 0);
        let handle = gs.mobjslab.alloc(missile);

        let _ = tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("missile exists");
        assert_eq!(
            mo.x,
            Fixed16_16::from_int(7),
            "x advances by momx exactly once"
        );
        assert_eq!(
            mo.y,
            Fixed16_16::from_int(-4),
            "y advances by momy exactly once"
        );
    }

    /// Regression pinning `P_ExplodeMissile`: switch the missile to its death
    /// state, zero its momentum, clear `MF_MISSILE`, and draw exactly one
    /// `P_Random()&3` (adjusting the death frame's tics, clamped to >= 1). The
    /// imp fireball death state carries no action, so the only RNG draw here is
    /// that single `&3`.
    #[test]
    fn p_explode_missile_enters_deathstate_clears_flag_and_draws_one_rng() {
        let mut gs = make_game_state();
        let mut mo = Mobj::new(
            MobjKind::ImpFireball,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOBLOCKMAP;
        mo.momx = Fixed16_16::from_int(9);
        mo.momy = Fixed16_16::from_int(-2);
        mo.momz = Fixed16_16::from_int(1);
        mo.health = 1000;
        let handle = gs.mobjslab.alloc(mo);

        let death_state = crate::tables::mobjinfo()[MobjKind::ImpFireball as usize].death_state;
        let before = gs.rng.index();
        p_explode_missile(&mut gs, handle, None);
        assert_eq!(
            (gs.rng.index().wrapping_sub(before)) & 255,
            1,
            "P_ExplodeMissile must draw exactly one P_Random()&3"
        );

        let mo = gs.mobjslab.get(handle).expect("exploding missile exists");
        assert_eq!(mo.state, death_state, "missile enters its death state");
        assert_eq!(
            mo.flags & flags::MF_MISSILE,
            0,
            "MF_MISSILE must be cleared"
        );
        assert_eq!(mo.momx, Fixed16_16::ZERO);
        assert_eq!(mo.momy, Fixed16_16::ZERO);
        assert_eq!(mo.momz, Fixed16_16::ZERO);
        let base = crate::tables::states()[death_state.0 as usize].tics;
        assert!(
            mo.tics >= 1 && mo.tics <= base,
            "tics {} in [1,{base}]",
            mo.tics
        );
    }

    #[test]
    fn p_explode_missile_plays_the_missile_death_sound() {
        let mut gs = make_game_state();
        let mut mo = Mobj::new(
            MobjKind::Rocket,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY;
        mo.health = 1000;
        let handle = gs.mobjslab.alloc(mo);
        gs.sound.sound_queue.clear();
        p_explode_missile(&mut gs, handle, None);
        assert!(gs.sound.sound_queue.iter().any(|r| matches!(
            r,
            crate::sound_prop::SoundRequest::Sfx(doom_types::sfx::SfxId::BAREXP, h, ..)
                if *h == handle
        )));
    }

    /// Regression pinning the `PIT_CheckThing` missile branch: a missile
    /// overlapping a shootable actor deals `(P_Random()%8 + 1) * damage` to it
    /// (drawing that `P_Random`), attributes the hit, and reports the step as
    /// blocked (so the caller explodes the missile). The imp fireball's base
    /// damage is 3, so the victim loses between 3 and 24 health.
    #[test]
    fn missile_check_things_damages_shootable_with_scaled_random_draw() {
        let mut gs = make_game_state();
        // A missile co-located with a shootable imp; fired by the player so the
        // player is skipped as the shooter.
        let mut proj = Mobj::new(
            MobjKind::ImpFireball,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        proj.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOBLOCKMAP;
        proj.radius = Fixed16_16::from_int(6);
        proj.height = Fixed16_16::from_int(8);
        proj.health = 1000;
        proj.target = gs.player.handle;
        let missile = gs.mobjslab.alloc(proj);

        let mut victim = Mobj::new(MobjKind::Imp, Fixed16_16::ZERO, Fixed16_16::ZERO, Bam::ZERO);
        victim.health = 60;
        victim.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        victim.radius = Fixed16_16::from_int(20);
        victim.height = Fixed16_16::from_int(56);
        let victim_h = gs.mobjslab.alloc(victim);

        let before = gs.rng.index();
        let blocked = !missile_check_things(&mut gs, missile, Fixed16_16::ZERO, Fixed16_16::ZERO);
        assert!(
            blocked,
            "overlapping a shootable must block the step (explode)"
        );
        assert!(
            (gs.rng.index().wrapping_sub(before)) & 255 >= 1,
            "the (P_Random()%8+1) damage draw must advance the RNG"
        );

        let victim = gs.mobjslab.get(victim_h).expect("victim exists");
        let dealt = 60 - victim.health;
        assert!(
            (3..=24).contains(&dealt),
            "imp fireball deals 3..=24 (=(1..=8)*3), dealt {dealt}"
        );
    }

    /// The missile must skip its own shooter (`mo.target`): a fireball flying
    /// over the imp that launched it passes straight through, dealing no damage
    /// and drawing no RNG.
    #[test]
    fn missile_check_things_skips_its_shooter() {
        let mut gs = make_game_state();
        // Place the shooter + missile well away from the origin player so only
        // the shooter is a collision candidate at the tested position.
        let px = Fixed16_16::from_int(500);
        let py = Fixed16_16::from_int(500);
        let mut shooter = Mobj::new(MobjKind::Imp, px, py, Bam::ZERO);
        shooter.health = 60;
        shooter.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        shooter.radius = Fixed16_16::from_int(20);
        shooter.height = Fixed16_16::from_int(56);
        let shooter_h = gs.mobjslab.alloc(shooter);

        let mut proj = Mobj::new(MobjKind::ImpFireball, px, py, Bam::ZERO);
        proj.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOBLOCKMAP;
        proj.radius = Fixed16_16::from_int(6);
        proj.height = Fixed16_16::from_int(8);
        proj.health = 1000;
        proj.target = shooter_h; // fired BY this imp
        let missile = gs.mobjslab.alloc(proj);

        let before = gs.rng.index();
        let passed = missile_check_things(&mut gs, missile, px, py);
        assert!(passed, "missile must pass through its own shooter");
        assert_eq!(
            gs.rng.index(),
            before,
            "no RNG draw when skipping the shooter"
        );
        let shooter = gs.mobjslab.get(shooter_h).expect("shooter exists");
        assert_eq!(
            shooter.health, 60,
            "shooter takes no damage from its own missile"
        );
    }

    // =======================================================================
    // Tests: monster momentum (vanilla P_XYMovement)
    // =======================================================================

    #[test]
    fn walking_monster_gains_no_momentum_but_thrust_decays_by_friction() {
        // Regression for the vanilla demo-sync bug: `P_Move` used to inject the
        // walk step as momentum. Vanilla `P_Move` never does — a monster's
        // momentum comes only from thrust and is decayed each tic by
        // `P_XYMovement`'s FRICTION (0xE800). Here we give a trooper explicit
        // thrust momentum (as `P_DamageMobj` would) and tick it; its position
        // must advance by that momentum and the momentum must scale by FRICTION.
        let mut gs = make_game_state();
        let mut mo = make_trooper(StateNum(ids::S_POSS_STND), 100);
        // Above STOPSPEED (0x1000) so friction multiplies rather than zeroing.
        let momx = Fixed16_16::from_raw(0x30000); // 3.0 units/tic
        let momy = Fixed16_16::from_raw(-0x18000); // -1.5 units/tic
        mo.momx = momx;
        mo.momy = momy;
        let (x0, y0) = (mo.x, mo.y);
        let handle = gs.mobjslab.alloc(mo);

        let _ = tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper exists");
        // Position advanced by the pre-friction momentum (integration).
        assert_eq!(mo.x, x0 + momx, "x should advance by momx");
        assert_eq!(mo.y, y0 + momy, "y should advance by momy");
        // Momentum decayed by FRICTION exactly.
        assert_eq!(
            mo.momx,
            momx.fixed_mul(FRICTION),
            "momx must decay by FRICTION"
        );
        assert_eq!(
            mo.momy,
            momy.fixed_mul(FRICTION),
            "momy must decay by FRICTION"
        );
    }

    #[test]
    fn sub_stopspeed_monster_momentum_snaps_to_zero() {
        // Vanilla P_XYMovement snaps a resting thing's sub-STOPSPEED momentum to
        // zero (the player-input clause is vacuous for a monster).
        let mut gs = make_game_state();
        let mut mo = make_trooper(StateNum(ids::S_POSS_STND), 100);
        mo.momx = Fixed16_16::from_raw(0x800); // below STOPSPEED (0x1000)
        mo.momy = Fixed16_16::from_raw(-0x800);
        let handle = gs.mobjslab.alloc(mo);

        let _ = tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper exists");
        assert_eq!(mo.momx, Fixed16_16::ZERO, "sub-STOPSPEED momx snaps to 0");
        assert_eq!(mo.momy, Fixed16_16::ZERO, "sub-STOPSPEED momy snaps to 0");
    }

    // =======================================================================
    // Tests: p_set_mobj_state
    // =======================================================================

    #[test]
    fn p_set_mobj_state_sets_state_and_tics() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum::NULL, -1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = p_set_mobj_state(&mut gs, handle, StateNum(ids::S_POSS_STND), None);
        assert!(result, "p_set_mobj_state must return true for valid state");

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_STND));
        assert_eq!(mo.tics, 10, "POSS_STND has 10 tics");
    }

    #[test]
    fn p_set_mobj_state_returns_false_for_s_null() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let handle = gs.mobjslab.alloc(trooper);

        let result = p_set_mobj_state(&mut gs, handle, StateNum::NULL, None);
        assert!(!result, "p_set_mobj_state must return false for S_NULL");
    }

    #[test]
    fn p_set_mobj_state_fires_action_on_entry() {
        let mut gs = make_game_state();
        let mut trooper = make_trooper(StateNum::NULL, -1);
        // Set up target so A_Look can find something (won't crash without it).
        trooper.target = gs.player.handle;
        let handle = gs.mobjslab.alloc(trooper);

        // S_POSS_STND has ACTION_LOOK — this should not crash.
        let result = p_set_mobj_state(&mut gs, handle, StateNum(ids::S_POSS_STND), None);
        assert!(result);
    }

    #[test]
    fn p_set_mobj_state_no_action_for_none_action() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum::NULL, -1);
        let handle = gs.mobjslab.alloc(trooper);

        // S_POSS_DIE1 has Action::NoAction — should just set state.
        let result = p_set_mobj_state(&mut gs, handle, StateNum(ids::S_POSS_DIE1), None);
        assert!(result);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_DIE1));
        assert_eq!(mo.tics, 5, "POSS_DIE1 has 5 tics (vanilla)");
    }

    #[test]
    fn p_set_mobj_state_handles_freed_handle() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum::NULL, -1);
        let handle = gs.mobjslab.alloc(trooper);
        gs.mobjslab.free(handle);

        // Should not crash — the handle is stale.
        let result = p_set_mobj_state(&mut gs, handle, StateNum(ids::S_POSS_STND), None);
        // Returns true because the state lookup succeeds but the mobj mutation
        // is a no-op (get_mut returns None for freed handle).
        assert!(result);
    }

    #[test]
    fn p_set_mobj_state_out_of_bounds_state() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum::NULL, -1);
        let handle = gs.mobjslab.alloc(trooper);

        // State index 9999 is out of bounds.
        let result = p_set_mobj_state(&mut gs, handle, StateNum(9999), None);
        assert!(!result, "out-of-bounds state must return false");
    }

    // =======================================================================
    // Tests: tick_mobj
    // =======================================================================

    #[test]
    fn tick_mobj_decrements_tics() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let handle = gs.mobjslab.alloc(trooper);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.tics, 4, "tics should decrement from 5 to 4");
    }

    #[test]
    fn tick_mobj_transitions_at_zero() {
        let mut gs = make_game_state();
        // S_POSS_STND now alternates between idle frames A and B.
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_STND2));
        assert_eq!(
            mo.tics, 10,
            "should have reloaded tics from crate::tables::states() table"
        );
    }

    #[test]
    fn tick_mobj_holds_negative_tics() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_DIE2), -1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.tics, -1, "negative tics should hold indefinitely");
        assert_eq!(
            mo.state,
            StateNum(ids::S_POSS_DIE2),
            "state should not change"
        );
    }

    #[test]
    fn tick_mobj_chain_through_die1_to_die2() {
        let mut gs = make_game_state();
        // S_POSS_DIE1: 5 tics (vanilla), next = S_POSS_DIE2
        let trooper = make_trooper(StateNum(ids::S_POSS_DIE1), 1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_DIE2));
        assert_eq!(mo.tics, 5, "DIE2 runs for 5 tics before DIE3");
    }

    #[test]
    fn tick_mobj_missile_updates_position_every_tic() {
        let mut gs = make_game_state();
        let missile = make_missile(5, 3, 1);
        let handle = gs.mobjslab.alloc(missile);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        // Missiles advance by momentum every tic (matching P_MobjThinker).
        assert_eq!(
            mo.x,
            Fixed16_16::from_int(5),
            "missile x should advance by momx"
        );
        assert_eq!(
            mo.y,
            Fixed16_16::from_int(3),
            "missile y should advance by momy"
        );
        assert_eq!(
            mo.z,
            Fixed16_16::from_int(1),
            "missile z should advance by momz"
        );
    }

    #[test]
    fn tick_mobj_missile_position_updates_even_without_state_transition() {
        let mut gs = make_game_state();
        // Set tics high so it doesn't transition this tic.
        let mut missile = make_missile(5, 3, 1);
        missile.tics = 10;
        let handle = gs.mobjslab.alloc(missile);

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        // Missile position updates happen EVERY tic, not just on transition.
        assert_eq!(mo.tics, 9, "tics should have decremented");
        assert_eq!(mo.x, Fixed16_16::from_int(5), "missile x should advance");
        assert_eq!(mo.y, Fixed16_16::from_int(3), "missile y should advance");
        assert_eq!(mo.z, Fixed16_16::from_int(1), "missile z should advance");
    }

    #[test]
    fn tick_mobj_freed_handle_returns_remove() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let handle = gs.mobjslab.alloc(trooper);
        gs.mobjslab.free(handle);

        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Remove));
    }

    // =======================================================================
    // Tests: tick_all_mobjs
    // =======================================================================

    #[test]
    fn tick_all_mobjs_processes_all_actors() {
        let mut gs = make_game_state();
        let t1 = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let t2 = make_trooper(StateNum(ids::S_POSS_STND), 3);
        let h1 = gs.mobjslab.alloc(t1);
        let h2 = gs.mobjslab.alloc(t2);

        tick_all_mobjs(&mut gs, None);

        let mo1 = gs.mobjslab.get(h1).expect("mo1 should exist");
        assert_eq!(mo1.tics, 4, "first trooper tics should decrement");
        let mo2 = gs.mobjslab.get(h2).expect("mo2 should exist");
        assert_eq!(mo2.tics, 2, "second trooper tics should decrement");
    }

    #[test]
    fn tick_all_mobjs_skips_player() {
        let mut gs = make_game_state();
        // Set player mobj to a specific state with known tics.
        let player_handle = gs.player.handle;
        if let Some(mo) = gs.mobjslab.get_mut(player_handle) {
            mo.state = StateNum(ids::S_POSS_STND);
            mo.tics = 5;
        }

        tick_all_mobjs(&mut gs, None);

        let mo = gs.mobjslab.get(player_handle).expect("player should exist");
        assert_eq!(
            mo.tics, 5,
            "player mobj should not be ticked by tick_all_mobjs"
        );
    }

    #[test]
    fn actors_by_generation_orders_by_creation_not_slot() {
        // Reproduce the free-list slot-reuse that desyncs missile-vs-monster
        // thinker order from vanilla: after a low slot is recycled by a
        // later-created actor, iteration MUST still be in creation
        // (generation) order — the actor in the recycled low slot ticks LAST.
        let mut gs = make_game_state();
        let a = gs
            .mobjslab
            .alloc(make_trooper(StateNum(ids::S_POSS_STND), 5));
        let b = gs
            .mobjslab
            .alloc(make_trooper(StateNum(ids::S_POSS_STND), 5));
        // Free `a` (its low slot enters the free list) then allocate `c`, which
        // reuses `a`'s slot but carries a higher generation than `b`.
        gs.mobjslab.free(a);
        let c = gs.mobjslab.alloc(make_missile(1, 0, 0));

        assert!(
            c.index < b.index,
            "test precondition: `c` must reuse the lower recycled slot"
        );
        assert!(
            c.generation > b.generation,
            "test precondition: `c` is created after `b`"
        );

        let order = actors_by_generation(&gs.mobjslab);
        // Player (gen 1) first, then b, then c — creation order, not slot order.
        assert_eq!(
            order.last().copied(),
            Some(c),
            "recycled-slot actor `c` must tick last (highest generation)"
        );
        let bi = order.iter().position(|&h| h == b).unwrap();
        let ci = order.iter().position(|&h| h == c).unwrap();
        assert!(bi < ci, "`b` (older) must tick before `c` (newer)");
    }

    #[test]
    fn tick_world_interleaved_light_pass_matches_legacy_when_no_gameplay_actors() {
        use crate::movers::{LightThinkerKind, SectorLightEffect};

        // A pending LightFlash that fires (draws P_Random) on the next tic.
        fn pending_light() -> SectorLightEffect {
            SectorLightEffect {
                sector_index: 0,
                kind: LightThinkerKind::LightFlash,
                count: 1, // `--count == 0` this tic -> toggles and draws
                max_light: 200,
                min_light: 100,
                max_time: 64,
                min_time: 7,
                dark_time: 0,
                bright_time: 0,
                glow_dir: 0,
            }
        }

        // Legacy path (boundary unset): light pass runs after the mobj pass.
        let mut legacy = make_game_state();
        let mut lv_legacy = make_secret_level(0);
        legacy.movers.sector_lights.push(pending_light());
        assert_eq!(legacy.thinker_setup_boundary, u32::MAX);
        let idx_before = legacy.rng.index();
        tick_world(&mut legacy, Some(&mut lv_legacy));
        let legacy_light = lv_legacy.sectors[0].light_level;
        let legacy_draws = legacy.rng.index().wrapping_sub(idx_before);

        // Interleaved path (boundary frozen): the sector-light pass moves to the
        // vanilla thinker-list position. With no gameplay-spawned actors present
        // it must still tick the light exactly once, identically to legacy.
        let mut interleaved = make_game_state();
        let mut lv_inter = make_secret_level(0);
        interleaved.movers.sector_lights.push(pending_light());
        interleaved.freeze_thinker_setup_boundary();
        assert_ne!(interleaved.thinker_setup_boundary, u32::MAX);
        let idx_before = interleaved.rng.index();
        tick_world(&mut interleaved, Some(&mut lv_inter));
        let inter_light = lv_inter.sectors[0].light_level;
        let inter_draws = interleaved.rng.index().wrapping_sub(idx_before);

        assert_eq!(
            legacy_draws, inter_draws,
            "interleaved light pass must draw the same P_Random count as legacy"
        );
        assert_eq!(
            legacy_light, inter_light,
            "interleaved light pass must produce the same light level as legacy"
        );
        assert!(
            inter_draws >= 1,
            "the pending LightFlash must draw this tic"
        );
    }

    #[test]
    fn tick_all_mobjs_handles_empty_slab() {
        let mut gs = GameState::new("test");
        // No panic expected with empty slab.
        tick_all_mobjs(&mut gs, None);
    }

    #[test]
    fn tick_all_mobjs_skips_freed_mobjs() {
        let mut gs = make_game_state();
        let t1 = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let t2 = make_trooper(StateNum(ids::S_POSS_STND), 3);
        let h1 = gs.mobjslab.alloc(t1);
        let _h2 = gs.mobjslab.alloc(t2);
        gs.mobjslab.free(h1);

        // Should not panic.
        tick_all_mobjs(&mut gs, None);
    }

    // =======================================================================
    // Tests: tick_world
    // =======================================================================

    #[test]
    fn tick_world_increments_level_time() {
        let mut gs = make_game_state();
        assert_eq!(gs.stats.level_time, 0);
        tick_world(&mut gs, None);
        assert_eq!(gs.stats.level_time, 1);
        tick_world(&mut gs, None);
        assert_eq!(gs.stats.level_time, 2);
    }

    #[test]
    fn tick_world_advances_actor_states() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let handle = gs.mobjslab.alloc(trooper);

        tick_world(&mut gs, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.tics, 4, "tick_world should advance actor state machines");
    }

    #[test]
    fn tick_world_processes_scrolling_walls() {
        let mut gs = make_game_state();
        gs.movers.scrolling_walls.push(crate::state::ScrollingWall {
            linedef_index: 0,
            speed_x: 1,
            speed_y: 0,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_world(&mut gs, None);

        assert_eq!(
            gs.movers.scrolling_walls[0].accumulated_x, 1,
            "tick_world must advance scrolling walls"
        );
    }

    #[test]
    fn tick_world_level_time_wraps() {
        let mut gs = make_game_state();
        gs.stats.level_time = u32::MAX;
        tick_world(&mut gs, None);
        assert_eq!(gs.stats.level_time, 0, "level_time must wrap at u32::MAX");
    }

    // =======================================================================
    // Tests: tick_player
    // =======================================================================

    #[test]
    fn player_counters_run_powers_down_and_drop_the_shadow() {
        use crate::player::powers;
        let mut gs = make_game_state();
        gs.player.powers[powers::PW_INVULNERABILITY] = 2;
        gs.player.powers[powers::PW_INVISIBILITY] = 1;
        gs.player.powers[powers::PW_STRENGTH] = 1;
        gs.player.powers[powers::PW_ALLMAP] = 1;
        gs.player.bonus_count = 1;
        gs.player.damage_count = 2;
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.flags |= flags::MF_SHADOW;
        }
        tick_player_counters(&mut gs);
        assert_eq!(gs.player.powers[powers::PW_INVULNERABILITY], 1);
        assert_eq!(gs.player.powers[powers::PW_INVISIBILITY], 0);
        assert_eq!(
            gs.player.powers[powers::PW_STRENGTH],
            2,
            "berserk counts up"
        );
        assert_eq!(
            gs.player.powers[powers::PW_ALLMAP],
            1,
            "the map is permanent"
        );
        assert_eq!((gs.player.bonus_count, gs.player.damage_count), (0, 1));
        let shadow = gs
            .mobjslab
            .get(gs.player.handle)
            .is_some_and(|mo| mo.flags & flags::MF_SHADOW != 0);
        assert!(!shadow);
    }

    #[test]
    fn tick_player_applies_angle_turn() {
        let mut gs = make_game_state();
        let cmd = TicCmd {
            angle_turn: 640,
            ..Default::default()
        };
        tick_player(&mut gs, cmd, None);

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        let expected = Bam((640i32 as u32).wrapping_shl(16));
        assert_eq!(mo.angle, expected);
    }

    #[test]
    fn tick_player_applies_friction() {
        let mut gs = make_game_state();
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(4);

        tick_player(&mut gs, TicCmd::default(), None);

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        assert!(
            mo.momx < Fixed16_16::from_int(4),
            "friction must reduce momx"
        );
        assert!(
            mo.momx > Fixed16_16::ZERO,
            "friction must not zero momx in one step"
        );
    }

    #[test]
    fn tick_player_first_pistol_shot_is_accurate() {
        // SAFETY: trig tables are process-global and internally guarded.
        doom_types::Bam::init_trig_tables();

        let mut gs = make_game_state();
        let mut trooper = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(512),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        trooper.health = 20;
        trooper.radius = Fixed16_16::from_int(8);
        trooper.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        let trooper_handle = gs.mobjslab.alloc(trooper);
        gs.rng.set_index(16);
        gs.player.attack_down = false;

        // Vanilla A_FirePistol is on PISTOL2, so the shot lands 4 tics into the
        // fire animation (fifth tick_player call).
        for _ in 0..5 {
            tick_player(
                &mut gs,
                TicCmd {
                    buttons: bt::BT_ATTACK,
                    ..Default::default()
                },
                None,
            );
        }

        assert!(
            gs.mobjslab
                .get(trooper_handle)
                .expect("item must exist in tests")
                .health
                < 20,
            "first pistol shot through tick_player should be accurate"
        );
    }

    #[test]
    fn weapon_fire_samples_pre_move_player_position() {
        // Regression: the weapon action functions (`A_FirePistol` etc.) must
        // sample the player origin vanilla samples. In vanilla `P_MovePlayer`
        // only sets momentum; the position is integrated later in
        // `P_XYMovement` (during `P_RunThinkers`), which runs AFTER
        // `P_MovePsprites`. So the hitscan fires from the pre-integration
        // position (this tic's angle, the previous tic's position). doom-rs
        // integrates the player position inline in `p_move_player`, so
        // `tick_player` must restore the pre-move position for the psprite tick.
        //
        // Here the player moves +y perpendicular to its +x aim. A shot from the
        // pre-move position (y=0) hits a trooper on the x-axis; a shot from the
        // post-move position (y=30, one MAXMOVE step north) would sail 30 units
        // over the 16-unit-radius trooper and miss.
        //
        doom_types::Bam::init_trig_tables();

        let mut gs = make_game_state();

        // Trooper straddling the x-axis, 512 units east of the player.
        let mut trooper = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(512),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        trooper.health = 20;
        trooper.radius = Fixed16_16::from_int(16);
        trooper.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        let trooper_handle = gs.mobjslab.alloc(trooper);
        gs.rng.set_index(16);

        // Give the player northward momentum (clamped to MAXMOVE = 30) and force
        // the pistol into the frame just before `A_FirePistol` fires, so the shot
        // resolves on this single `tick_player` call.
        {
            let mo = gs
                .mobjslab
                .get_mut(gs.player.handle)
                .expect("player must exist");
            mo.momy = Fixed16_16::from_int(40);
        }
        gs.player.psprites[crate::player::psprite_slots::WEAPON] = crate::player::PspriteState {
            state: StateNum(ids::S_PISTOL1),
            tics: 1,
            sx: 0,
            sy: 0,
        };

        tick_player(
            &mut gs,
            TicCmd {
                buttons: bt::BT_ATTACK,
                ..Default::default()
            },
            None,
        );

        // The fire sampled the pre-move (y=0) origin, so the trooper is hit.
        assert!(
            gs.mobjslab
                .get(trooper_handle)
                .expect("trooper must exist")
                .health
                < 20,
            "weapon fire must sample the pre-move player position (vanilla \
             P_MovePsprites runs before player position integration)"
        );

        // The player mobj still ends the tic at its real post-move position: the
        // pre-move restore is only in effect for the psprite tick.
        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player must exist");
        assert_eq!(
            mo.y,
            Fixed16_16::from_int(30),
            "player must end the tic at the integrated post-move position"
        );
    }

    #[test]
    fn dead_player_ignores_input_and_clears_held_buttons() {
        // SAFETY: trig tables are process-global and internally guarded.
        doom_types::Bam::init_trig_tables();

        let mut gs = make_game_state();
        gs.player.apply_damage(200);
        gs.player.attack_down = true;
        gs.player.use_down = true;
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .health = 0;
        let start_ammo = gs.player.ammo(AmmoType::Bullets as usize);

        tick_player(
            &mut gs,
            TicCmd {
                forward_move: 50,
                angle_turn: 640,
                buttons: bt::BT_ATTACK | bt::BT_USE,
                ..Default::default()
            },
            None,
        );

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        assert_eq!(mo.x, Fixed16_16::ZERO, "dead player must not move");
        assert_eq!(mo.y, Fixed16_16::ZERO, "dead player must not move");
        assert_eq!(mo.angle, Bam::ZERO, "dead player must not turn");
        assert_eq!(
            gs.player.ammo(AmmoType::Bullets as usize),
            start_ammo,
            "dead player must not fire"
        );
        assert!(!gs.player.attack_down, "dead player must clear held attack");
        assert!(!gs.player.use_down, "dead player must clear held use");
    }

    #[test]
    fn held_pistol_refires_when_the_attack_chain_reenters_ready() {
        let mut gs = make_game_state();
        let cmd = TicCmd {
            buttons: bt::BT_ATTACK,
            ..Default::default()
        };

        // Vanilla pistol: A_FirePistol is on PISTOL2, so the first shot lands
        // 4 tics into the fire animation.
        for _ in 0..5 {
            tick_player(&mut gs, cmd, None);
        }
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 49);

        // The vanilla fire cycle is 14 tics (PISTOL1..PISTOL3 before A_ReFire),
        // so the next shot is not until tic 18.
        for _ in 0..13 {
            tick_player(&mut gs, cmd, None);
        }
        assert_eq!(
            gs.player.ammo(AmmoType::Bullets as usize),
            49,
            "held pistol should not refire before its psprite chain reenters the ready state"
        );

        tick_player(&mut gs, cmd, None);
        assert_eq!(
            gs.player.ammo(AmmoType::Bullets as usize),
            48,
            "held pistol should refire once the vanilla 14-tic cycle completes"
        );
    }

    #[test]
    fn held_shotgun_refires_when_the_attack_chain_reenters_ready() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.weapon = WeaponType::Shotgun;
        gs.player.give_ammo(AmmoType::Shells as usize, 4);
        ready_player_psprites(&mut gs);
        let cmd = TicCmd {
            buttons: bt::BT_ATTACK,
            ..Default::default()
        };

        // Vanilla shotgun: A_FireShotgun is on SGUN2, so the first shot lands
        // 3 tics into the fire animation.
        for _ in 0..4 {
            tick_player(&mut gs, cmd, None);
        }
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), 3);

        // Vanilla shotgun fire cycle is 37 tics (SGUN1..SGUN8 before A_ReFire),
        // so the next shot is not until tic 40.
        for _ in 0..36 {
            tick_player(&mut gs, cmd, None);
        }
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            3,
            "held shotgun should not refire before its psprite chain reenters ready"
        );

        tick_player(&mut gs, cmd, None);
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            2,
            "held shotgun should refire once the vanilla 37-tic cycle completes"
        );
    }

    #[test]
    fn rocket_launcher_has_a_windup_and_auto_refires_when_held() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::RocketLauncher as usize] = true;
        gs.player.weapon = WeaponType::RocketLauncher;
        gs.player.give_ammo(AmmoType::Rockets as usize, 3);
        ready_player_psprites(&mut gs);
        let rockets_before = count_mobjs_of_kind(&gs, MobjKind::Rocket);
        let cmd = TicCmd {
            buttons: bt::BT_ATTACK,
            ..Default::default()
        };

        tick_player(&mut gs, cmd, None);
        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            StateNum(ids::S_MISSILE1),
            "the first launcher attack tic should enter the windup state"
        );
        assert_eq!(gs.player.ammo(AmmoType::Rockets as usize), 3);
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::Rocket),
            rockets_before,
            "the launcher windup state must not spawn a rocket yet"
        );

        for _ in 0..8 {
            tick_player(&mut gs, cmd, None);
        }

        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            StateNum(ids::S_MISSILE2),
            "after the windup, the launcher should advance into its fire state"
        );
        assert_eq!(gs.player.ammo(AmmoType::Rockets as usize), 2);
        assert_eq!(
            count_mobjs_of_kind(&gs, MobjKind::Rocket),
            rockets_before + 1,
            "the launcher should spawn a rocket when the fire state begins"
        );

        // Vanilla `S_MISSILE3` carries A_ReFire, so a held launcher auto-refires
        // once the ~20-tic fire cycle completes (next rocket near tic 28).
        for _ in 0..20 {
            tick_player(&mut gs, cmd, None);
        }

        assert_eq!(
            gs.player.ammo(AmmoType::Rockets as usize),
            1,
            "held rocket launcher auto-refires via A_ReFire once its cycle completes"
        );
    }

    #[test]
    fn tick_player_weapon_change() {
        use doom_types::weapons::WeaponType;
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;

        let cmd = TicCmd {
            buttons: bt::BT_CHANGE | (2u8 << 3),
            ..Default::default()
        };
        tick_player(&mut gs, cmd, None);

        assert_eq!(gs.player.weapon, WeaponType::Pistol);
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Shotgun));
        assert_eq!(
            gs.player.psprites[crate::player::psprite_slots::WEAPON].state,
            StateNum(ids::S_PISTOLDOWN)
        );
    }

    #[test]
    fn tick_player_no_change_unowned_weapon() {
        use doom_types::weapons::WeaponType;
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = false;
        let original = gs.player.weapon;

        let cmd = TicCmd {
            buttons: bt::BT_CHANGE | (2u8 << 3),
            ..Default::default()
        };
        tick_player(&mut gs, cmd, None);

        assert_eq!(gs.player.weapon, original);
    }

    #[test]
    fn tick_player_missing_handle_is_noop() {
        let mut gs = GameState::new("test");
        // player.handle defaults to MobjHandle::NULL -- no panic expected.
        tick_player(
            &mut gs,
            TicCmd {
                forward_move: 50,
                ..Default::default()
            },
            None,
        );
    }

    // =======================================================================
    // Tests: state transition chains
    // =======================================================================

    #[test]
    fn tick_mobj_invalid_state_transitions_to_null() {
        let mut gs = make_game_state();
        let invalid_state = StateNum(crate::tables::states().len() as u16 + 100);
        let trooper = make_trooper(invalid_state, 1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = tick_mobj(&mut gs, handle, None);

        // When transitioning to StateNum::NULL, p_set_mobj_state removes it and returns false,
        // which makes tick_mobj return Remove.
        assert!(matches!(result, TickMobjResult::Remove));
    }

    #[test]
    fn state_transition_run1_to_run2() {
        let mut gs = make_game_state();
        // S_POSS_RUN1: 4 tics, next = S_POSS_RUN2, action = A_Chase.
        // A_Chase needs a valid alive target or it reverts to idle.
        let trooper = make_trooper(StateNum(ids::S_POSS_RUN1), 1);
        let handle = gs.mobjslab.alloc(trooper);
        // Set the player as the trooper's target so A_Chase doesn't revert.
        gs.mobjslab
            .get_mut(handle)
            .expect("item must exist in tests")
            .target = gs.player.handle;

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_RUN2));
        assert_eq!(mo.tics, 4);
    }

    #[test]
    fn state_transition_run8_back_to_run1() {
        let mut gs = make_game_state();
        // Vanilla S_POSS_RUN8: 4 tics, next = S_POSS_RUN1, action = A_Chase.
        let trooper = make_trooper(StateNum(ids::S_POSS_RUN8), 1);
        let handle = gs.mobjslab.alloc(trooper);
        gs.mobjslab
            .get_mut(handle)
            .expect("item must exist in tests")
            .target = gs.player.handle;

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_RUN1));
        assert_eq!(mo.tics, 4);
    }

    #[test]
    fn imp_run_state_advances_every_three_tics() {
        // Regression for the RUN-cadence bug: a chasing imp (TROO) must hold each
        // RUN state for 3 tics (vanilla info.c), not 4. Enter S_TROO_RUN1 fresh
        // (tics loaded from the table via p_set_mobj_state), keep a live target so
        // A_Chase does not revert to idle, and confirm it advances to RUN2 on the
        // 3rd tick and not before.
        let mut gs = make_game_state();
        let mut imp = make_trooper(StateNum(ids::S_TROO_STND), 1);
        imp.kind = MobjKind::Imp;
        let handle = gs.mobjslab.alloc(imp);
        gs.mobjslab
            .get_mut(handle)
            .expect("imp must exist in tests")
            .target = gs.player.handle;

        // Enter RUN1 fresh so tics come from the STATES table.
        assert!(p_set_mobj_state(
            &mut gs,
            handle,
            StateNum(ids::S_TROO_RUN1),
            None
        ));
        assert_eq!(
            gs.mobjslab.get(handle).unwrap().tics,
            3,
            "TROO_RUN1 must load 3 tics"
        );

        // Two ticks: still in RUN1.
        tick_mobj(&mut gs, handle, None);
        assert_eq!(
            gs.mobjslab.get(handle).unwrap().state,
            StateNum(ids::S_TROO_RUN1)
        );
        tick_mobj(&mut gs, handle, None);
        assert_eq!(
            gs.mobjslab.get(handle).unwrap().state,
            StateNum(ids::S_TROO_RUN1)
        );

        // Third tick: advances to RUN2 (cadence = 3, not 4).
        tick_mobj(&mut gs, handle, None);
        assert_eq!(
            gs.mobjslab.get(handle).unwrap().state,
            StateNum(ids::S_TROO_RUN2),
            "imp must advance RUN state every 3 tics, not 4"
        );
    }

    #[test]
    fn state_transition_pain_without_target_returns_to_idle() {
        let mut gs = make_game_state();
        // Vanilla S_POSS_PAIN (3 tics) -> S_POSS_PAIN2 (3 tics, A_Pain) ->
        // S_POSS_RUN1. Without a target A_Chase immediately falls back to idle.
        let trooper = make_trooper(StateNum(ids::S_POSS_PAIN), 1);
        let handle = gs.mobjslab.alloc(trooper);

        tick_mobj(&mut gs, handle, None);
        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_PAIN2));
        assert_eq!(mo.tics, 3);

        for _ in 0..3 {
            tick_mobj(&mut gs, handle, None);
        }

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_STND));
        assert_eq!(mo.tics, 10);
    }

    #[test]
    fn state_transition_atk3_to_run1() {
        let mut gs = make_game_state();
        // S_POSS_ATK3: 4 tics, next = S_POSS_RUN1, action = Action::NoAction.
        // But S_POSS_RUN1 entry fires A_Chase, which needs a target.
        let trooper = make_trooper(StateNum(ids::S_POSS_ATK3), 1);
        let handle = gs.mobjslab.alloc(trooper);
        gs.mobjslab
            .get_mut(handle)
            .expect("item must exist in tests")
            .target = gs.player.handle;

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_RUN1));
        assert_eq!(mo.tics, 4);
    }

    #[test]
    fn full_death_sequence_die1_through_die2() {
        let mut gs = make_game_state();
        // S_POSS_DIE1: 8 tics, next = S_POSS_DIE2 (8 tics, chains to die3)
        let trooper = make_trooper(StateNum(ids::S_POSS_DIE1), 8);
        let handle = gs.mobjslab.alloc(trooper);

        // Tick 8 times to count down DIE1 (7 decrements + 1 transition).
        for _ in 0..7 {
            let result = tick_mobj(&mut gs, handle, None);
            assert!(matches!(result, TickMobjResult::Alive));
        }
        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(
            mo.state,
            StateNum(ids::S_POSS_DIE1),
            "should still be in DIE1"
        );
        assert_eq!(mo.tics, 1, "one tic left");

        // Final tick transitions to DIE2.
        let result = tick_mobj(&mut gs, handle, None);
        assert!(matches!(result, TickMobjResult::Alive));

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.state, StateNum(ids::S_POSS_DIE2));
        assert_eq!(mo.tics, 5, "DIE2 runs for 5 tics before chaining to DIE3");
    }

    // =======================================================================
    // Tests: S_NULL removal
    // =======================================================================

    #[test]
    fn tick_all_mobjs_removes_s_null_actors() {
        let mut gs = make_game_state();
        // S_POSS_DIE5 has next_state = S_NULL and tics = -1 (holds forever).
        // Override tics to 1 so the transition to S_NULL fires.
        let mut trooper = make_trooper(StateNum(ids::S_POSS_DIE5), 1);
        trooper.health = 0;
        let handle = gs.mobjslab.alloc(trooper);

        // Before tick: the mobj exists.
        assert!(gs.mobjslab.get(handle).is_some());

        tick_all_mobjs(&mut gs, None);

        // After tick: the mobj should have been removed.
        assert!(
            gs.mobjslab.get(handle).is_none(),
            "mobj that transitioned to S_NULL must be removed from slab"
        );
    }

    #[test]
    fn s_null_removal_does_not_affect_other_actors() {
        let mut gs = make_game_state();
        // One trooper that will be removed (S_NULL next from DIE5).
        let mut dying = make_trooper(StateNum(ids::S_POSS_DIE5), 1);
        dying.health = 0;
        let dying_handle = gs.mobjslab.alloc(dying);

        // One trooper that stays alive.
        let alive = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let alive_handle = gs.mobjslab.alloc(alive);

        tick_all_mobjs(&mut gs, None);

        assert!(
            gs.mobjslab.get(dying_handle).is_none(),
            "dying mobj should be removed"
        );
        assert!(
            gs.mobjslab.get(alive_handle).is_some(),
            "alive mobj should remain"
        );
        assert_eq!(
            gs.mobjslab
                .get(alive_handle)
                .expect("item must exist in tests")
                .tics,
            4
        );
    }

    // =======================================================================
    // Tests: projectile movement via tick_mobj
    // =======================================================================

    #[test]
    fn missile_position_advances_on_tick() {
        let mut gs = make_game_state();
        let missile = make_missile(10, -5, 2);
        let handle = gs.mobjslab.alloc(missile);

        // tics is 5, so it won't transition yet — but wait, the MF_MISSILE
        // position update only happens on state transition in tick_mobj.
        // Set tics to 1 so it transitions.
        gs.mobjslab
            .get_mut(handle)
            .expect("item must exist in tests")
            .tics = 1;

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(mo.x, Fixed16_16::from_int(10));
        assert_eq!(mo.y, Fixed16_16::from_int(-5));
        assert_eq!(mo.z, Fixed16_16::from_int(2));
    }

    #[test]
    fn non_missile_advances_by_momentum() {
        // Vanilla `P_MobjThinker` runs `P_XYMovement` for ANY mobj carrying
        // momentum, integrating it into position before the state machine. A
        // monster holding thrust momentum therefore advances each tic (and the
        // momentum then decays by friction).
        let mut gs = make_game_state();
        let mut trooper = make_trooper(StateNum(ids::S_POSS_STND), 100);
        let momx = Fixed16_16::from_int(5);
        let momy = Fixed16_16::from_int(3);
        trooper.momx = momx;
        trooper.momy = momy;
        let handle = gs.mobjslab.alloc(trooper);

        tick_mobj(&mut gs, handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(
            mo.x,
            Fixed16_16::from_int(5000) + momx,
            "non-missile x should advance by momx"
        );
        assert_eq!(
            mo.y,
            Fixed16_16::from_int(5000) + momy,
            "non-missile y should advance by momy"
        );
    }

    // =======================================================================
    // Tests: backward-compatible tick
    // =======================================================================

    #[test]
    fn tick_increments_tic_num() {
        let mut gs = make_game_state();
        assert_eq!(gs.tic_num, 0);
        gs.tick(TicCmd::default(), None);
        assert_eq!(gs.tic_num, 1);
        gs.tick(TicCmd::default(), None);
        assert_eq!(gs.tic_num, 2);
    }

    #[test]
    fn tic_num_wraps_at_u32_max() {
        let mut gs = make_game_state();
        gs.tic_num = u32::MAX;
        gs.tick(TicCmd::default(), None);
        assert_eq!(gs.tic_num, 0);
    }

    #[test]
    fn no_input_keeps_player_at_origin() {
        // Trig tables not initialized -> sin/cos = 0 -> no thrust -> no movement.
        let mut gs = make_game_state();
        gs.tick(TicCmd::default(), None);
        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        assert_eq!(mo.x, Fixed16_16::ZERO);
        assert_eq!(mo.y, Fixed16_16::ZERO);
    }

    #[test]
    fn angle_turn_updates_mobj_angle() {
        let mut gs = make_game_state();
        let cmd = TicCmd {
            angle_turn: 640,
            ..Default::default()
        };
        gs.tick(cmd, None);
        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        // angle_turn = 640 << 16 in 32-bit BAM.
        let expected = Bam((640i32 as u32).wrapping_shl(16));
        assert_eq!(mo.angle, expected);
    }

    #[test]
    fn friction_drains_existing_momentum() {
        let mut gs = make_game_state();
        // Inject momentum directly (bypassing thrust, since trig tables uninitialized).
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(4);

        gs.tick(TicCmd::default(), None);

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        // After FRICTION (approx 0.906): 4 -> ~3.625. Must be < 4 and > 0.
        assert!(
            mo.momx < Fixed16_16::from_int(4),
            "friction must reduce momx"
        );
        assert!(
            mo.momx > Fixed16_16::ZERO,
            "friction must not zero momx in one step"
        );
    }

    #[test]
    fn momentum_carries_position_forward() {
        let mut gs = make_game_state();
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(2);

        gs.tick(TicCmd::default(), None);

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        // x started at 0, momx = 2 -> x = 2 after one tick.
        assert_eq!(mo.x, Fixed16_16::from_int(2));
    }

    #[test]
    fn maxmove_clamps_excessive_velocity() {
        let mut gs = make_game_state();
        // Inject extreme velocity.
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(1000);

        gs.tick(TicCmd::default(), None);

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        // After friction + clamp: must be <= MAXMOVE.
        assert!(
            mo.momx <= MAXMOVE,
            "momx={:?} must be clamped to MAXMOVE={:?}",
            mo.momx,
            MAXMOVE
        );
    }

    #[test]
    fn missing_player_handle_is_noop() {
        // If the player handle is NULL, p_move_player should silently do nothing.
        let mut gs = GameState::new("test");
        // player.handle defaults to MobjHandle::NULL -- no panic expected.
        gs.tick(
            TicCmd {
                forward_move: 50,
                ..Default::default()
            },
            None,
        );
        assert_eq!(gs.tic_num, 1);
    }

    #[test]
    fn ticcmd_size_is_8_bytes() {
        assert_eq!(core::mem::size_of::<TicCmd>(), 8);
    }

    #[test]
    fn bt_change_switches_weapon_when_owned() {
        use doom_types::weapons::WeaponType;
        let mut gs = make_game_state();
        // Give player the shotgun.
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.give_ammo(AmmoType::Shells as usize, 4);
        // BT_CHANGE | (weapon_num=2 << 3) = 0x04 | 0x10 = 0x14
        let cmd = TicCmd {
            buttons: bt::BT_CHANGE | (2u8 << 3),
            ..Default::default()
        };
        gs.tick(cmd, None);
        assert_eq!(
            gs.player.weapon,
            WeaponType::Pistol,
            "psprite-owned switching keeps the old weapon active until the lower/raise transition completes"
        );
        assert_eq!(
            gs.player.pending_weapon,
            Some(WeaponType::Shotgun),
            "owned BT_CHANGE should stage the requested weapon"
        );
        for _ in 0..48 {
            gs.tick(TicCmd::default(), None);
        }
        assert_eq!(
            gs.player.weapon,
            WeaponType::Shotgun,
            "staged weapon should become active after the lower/raise transition"
        );
    }

    #[test]
    fn bt_change_ignores_unowned_weapon() {
        use doom_types::weapons::WeaponType;
        let mut gs = make_game_state();
        // Confirm player does NOT have the shotgun.
        gs.player.weapons[WeaponType::Shotgun as usize] = false;
        let original_weapon = gs.player.weapon;

        // Attempt to switch to shotgun (weapon_num=2).
        let cmd = TicCmd {
            buttons: bt::BT_CHANGE | (2u8 << 3),
            ..Default::default()
        };
        gs.tick(cmd, None);

        assert_eq!(
            gs.player.weapon, original_weapon,
            "Should not switch to unowned weapon"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: level_time
    // -----------------------------------------------------------------------

    #[test]
    fn level_time_increments_each_tick() {
        let mut gs = make_game_state();
        assert_eq!(gs.stats.level_time, 0, "level_time starts at 0");
        gs.tick(TicCmd::default(), None);
        assert_eq!(
            gs.stats.level_time, 1,
            "level_time must be 1 after first tick"
        );
        gs.tick(TicCmd::default(), None);
        assert_eq!(
            gs.stats.level_time, 2,
            "level_time must be 2 after second tick"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: exit_request cleared each tick
    // -----------------------------------------------------------------------

    #[test]
    fn exit_request_cleared_at_tick_start() {
        let mut gs = make_game_state();
        gs.exit_request = Some(crate::state::ExitRequest::Normal);
        gs.tick(TicCmd::default(), None);
        assert_eq!(
            gs.exit_request, None,
            "exit_request must be cleared at the start of each tick"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: secret sector detection (special type 9)
    // -----------------------------------------------------------------------

    fn make_secret_level(floor_height: i16) -> doom_map::Level {
        let bm = make_minimal_blockmap();
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("item must exist in tests");
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floor_height)),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(floor_height + 128)),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 9, // secret sector
                tag: 0,
            }],
            reject,
            blockmap: bm,
        }
    }

    fn make_minimal_blockmap() -> doom_map::Blockmap {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        doom_map::Blockmap::parse_lump(&bm_data).expect("item must exist in tests")
    }

    fn make_partition_step_level(right_floor: i16, left_floor: i16) -> doom_map::Level {
        use doom_map::{
            Blockmap, FLAG_TWO_SIDED, Linedef, Node, NodeBBox, Reject, Sector, Seg, Sidedef,
            Ssector, Vertex, lumps::NODE_SUBSECTOR_BIT,
        };

        let vertexes = vec![
            Vertex { x: 64, y: -128 },
            Vertex { x: 64, y: 128 },
            Vertex { x: 0, y: -128 },
            Vertex { x: 0, y: 128 },
        ];
        let linedefs = vec![
            Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: FLAG_TWO_SIDED,
                special: 0,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: 1,
            },
            Linedef {
                from_vertex: 2,
                to_vertex: 3,
                flags: FLAG_TWO_SIDED,
                special: 0,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: 1,
            },
        ];
        let sidedefs = vec![
            Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"UPPER\0\0\0",
                lower_texture: *b"LOWER\0\0\0",
                middle_texture: *b"-\0\0\0\0\0\0\0",
                sector: 0,
            },
            Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"UPPER\0\0\0",
                lower_texture: *b"LOWER\0\0\0",
                middle_texture: *b"-\0\0\0\0\0\0\0",
                sector: 1,
            },
        ];
        let sectors = vec![
            Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(right_floor)),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            },
            Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(left_floor)),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            },
        ];
        let segs = vec![
            Seg {
                from_vertex: 0,
                to_vertex: 1,
                angle: 0,
                linedef: 0,
                direction: 0,
                offset: 0,
            },
            Seg {
                from_vertex: 3,
                to_vertex: 2,
                angle: 0,
                linedef: 1,
                direction: 1,
                offset: 0,
            },
        ];
        let ssectors = vec![
            Ssector {
                seg_count: 1,
                first_seg: 0,
            },
            Ssector {
                seg_count: 1,
                first_seg: 1,
            },
        ];
        let nodes = vec![Node {
            x: 64,
            y: 0,
            dx: 0,
            dy: 1,
            right_bbox: NodeBBox {
                ymax: 128,
                ymin: -128,
                xmin: 64,
                xmax: 256,
            },
            left_bbox: NodeBBox {
                ymax: 128,
                ymin: -128,
                xmin: -128,
                xmax: 64,
            },
            right_child: NODE_SUBSECTOR_BIT,
            left_child: NODE_SUBSECTOR_BIT | 1,
        }];

        let mut bm_data = Vec::new();
        bm_data.extend_from_slice(&0i16.to_le_bytes());
        bm_data.extend_from_slice(&0i16.to_le_bytes());
        bm_data.extend_from_slice(&1u16.to_le_bytes());
        bm_data.extend_from_slice(&1u16.to_le_bytes());
        let data_start = 4u16 + 1;
        bm_data.extend_from_slice(&data_start.to_le_bytes());
        bm_data.extend_from_slice(&0u16.to_le_bytes());
        bm_data.extend_from_slice(&0u16.to_le_bytes());
        bm_data.extend_from_slice(&1u16.to_le_bytes());
        bm_data.extend_from_slice(&0xFFFFu16.to_le_bytes());
        let blockmap = Blockmap::parse_lump(&bm_data).expect("item must exist in tests");
        let reject = Reject::parse_lump(&[0u8], 2).expect("item must exist in tests");

        doom_map::Level {
            name: "STEP".to_string(),
            things: vec![],
            linedefs,
            sidedefs,
            vertexes,
            segs,
            ssectors,
            nodes,
            sectors,
            reject,
            blockmap,
        }
    }

    #[test]
    fn secret_sector_increments_secret_count() {
        let mut gs = make_game_state();
        // Player mobj is at z=0, matching the secret sector floor.
        let mut level = make_secret_level(0);
        assert_eq!(gs.player.secret_count, 0);

        gs.tick(TicCmd::default(), Some(&mut level));

        assert_eq!(
            gs.player.secret_count, 1,
            "entering a secret sector (special=9) must increment secret_count"
        );
    }

    #[test]
    fn secret_sector_only_counts_once() {
        let mut gs = make_game_state();
        let mut level = make_secret_level(0);

        gs.tick(TicCmd::default(), Some(&mut level));
        assert_eq!(gs.player.secret_count, 1);
        assert_eq!(
            level.sectors[0].special, 0,
            "secret sector special must be cleared after discovery"
        );

        // Tick again -- sector no longer has special=9, count must not increase.
        gs.tick(TicCmd::default(), Some(&mut level));
        assert_eq!(
            gs.player.secret_count, 1,
            "secret_count must not increment again after sector special is cleared"
        );
    }

    #[test]
    fn damaging_floor_in_gameplay_is_periodic_not_every_tic() {
        let mut gs = make_game_state();
        let mut level = make_damage_level(0, 5);

        for _ in 0..33 {
            gs.tick(TicCmd::default(), Some(&mut level));
        }

        let health = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("item must exist in tests")
            .health;
        assert_eq!(
            health, 80,
            "vanilla hellslime (special 5) deals 10 damage on leveltime 0 and 32 only"
        );
    }

    #[test]
    fn tick_player_keeps_support_floor_while_descending_partial_dropoff() {
        let mut gs = make_game_state();
        let mut level = make_partition_step_level(64, 0);
        let mo = gs
            .mobjslab
            .get_mut(gs.player.handle)
            .expect("player should exist");
        mo.flags |= flags::MF_DROPOFF;
        mo.x = Fixed16_16::from_int(96);
        mo.y = Fixed16_16::ZERO;
        mo.z = Fixed16_16::from_int(64);
        // Vanilla P_XYMovement clamps momentum to MAXMOVE (30) before moving,
        // so this -40 request advances only -30 units this tic (96 -> 66).
        mo.momx = Fixed16_16::from_int(-40);

        tick_player(&mut gs, TicCmd::default(), Some(&mut level));

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        assert_eq!(mo.x, Fixed16_16::from_int(66));
        assert_eq!(
            mo.z,
            Fixed16_16::from_int(64),
            "player should stay supported by the higher stair until their bbox fully clears the dropoff"
        );
    }

    #[test]
    fn tick_player_can_keep_moving_after_starting_down_stairs() {
        let mut gs = make_game_state();
        let mut level = make_partition_step_level(64, 0);
        let mo = gs
            .mobjslab
            .get_mut(gs.player.handle)
            .expect("player should exist");
        mo.flags |= flags::MF_DROPOFF;
        mo.x = Fixed16_16::from_int(96);
        mo.y = Fixed16_16::ZERO;
        mo.z = Fixed16_16::from_int(64);
        mo.momx = Fixed16_16::from_int(-40);

        tick_player(&mut gs, TicCmd::default(), Some(&mut level));

        let mo = gs
            .mobjslab
            .get_mut(gs.player.handle)
            .expect("player should exist");
        mo.momx = Fixed16_16::from_int(-4);
        mo.momy = Fixed16_16::ZERO;

        tick_player(&mut gs, TicCmd::default(), Some(&mut level));

        let mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        // Tic 1 clamps -40 -> -30 (96 -> 66); tic 2 moves -4 (66 -> 62).
        assert_eq!(
            mo.x,
            Fixed16_16::from_int(62),
            "player should continue descending instead of getting stuck on the stair edge"
        );
    }

    // -----------------------------------------------------------------------
    // MF_CORPSE step-slide friction exception (vanilla P_XYMovement)
    // -----------------------------------------------------------------------

    #[test]
    fn corpse_on_step_with_momentum_skips_friction() {
        // Regression for the DEMO3/E1M7 leveltime-409 one-tic `py` stall: a
        // shot corpse sliding while "halfway off a step" (support floor differs
        // from the center-point sector floor) keeps its momentum this tic.
        let sliding = Fixed16_16::from_int(1); // > FRACUNIT/4
        let support = Fixed16_16::from_int(64);
        let center = Fixed16_16::from_int(0);
        assert!(
            corpse_skips_friction(
                flags::MF_CORPSE,
                Fixed16_16::ZERO,
                -sliding,
                support,
                center
            ),
            "corpse straddling a step with momentum must skip friction"
        );
    }

    #[test]
    fn corpse_flat_floor_still_gets_friction() {
        // Same corpse fully over one sector (support == center) decelerates.
        let sliding = Fixed16_16::from_int(1);
        let floor = Fixed16_16::from_int(64);
        assert!(
            !corpse_skips_friction(flags::MF_CORPSE, Fixed16_16::ZERO, -sliding, floor, floor),
            "corpse on flat floor must not skip friction"
        );
    }

    #[test]
    fn corpse_below_quarter_unit_gets_friction() {
        // |mom| <= FRACUNIT/4 never triggers the exception, even on a step.
        let slow = Fixed16_16(0x4000); // exactly FRACUNIT/4 (not > FRACUNIT/4)
        let support = Fixed16_16::from_int(64);
        let center = Fixed16_16::from_int(0);
        assert!(
            !corpse_skips_friction(flags::MF_CORPSE, slow, slow, support, center),
            "sub-quarter-unit momentum must not skip friction"
        );
    }

    #[test]
    fn non_corpse_on_step_gets_friction() {
        // A live actor (no MF_CORPSE) on a step is unaffected by the clause.
        let sliding = Fixed16_16::from_int(1);
        let support = Fixed16_16::from_int(64);
        let center = Fixed16_16::from_int(0);
        assert!(
            !corpse_skips_friction(0, Fixed16_16::ZERO, -sliding, support, center),
            "non-corpse must not skip friction"
        );
    }

    fn make_walk_exit_level() -> doom_map::Level {
        let bm = make_minimal_blockmap();
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("item must exist in tests");
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0x0004,
                special: 52, // W1 exit
                tag: 0,
                right_sidedef: 0,
                left_sidedef: 1,
            }],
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
            vertexes: vec![
                doom_map::Vertex { x: 0, y: -10 },
                doom_map::Vertex { x: 0, y: 10 },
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
            blockmap: bm,
        }
    }

    /// A two-sector test level split by a single two-sided linedef at x=0
    /// (from (0,-64) to (0,64)) carrying `special`, with the linedef and the
    /// back sector both tagged `tag`. Both sectors are floor 0 / ceil 128 so a
    /// monster passes freely and the opening never blocks the move.
    fn make_lift_line_level(special: u16, tag: u16) -> doom_map::Level {
        let bm = make_minimal_blockmap();
        let reject = doom_map::Reject::parse_lump(&[0u8], 2).expect("item must exist in tests");
        let sector = |t: u16| doom_map::Sector {
            floor_height: doom_types::Fixed16_16::from_int(0),
            ceil_height: doom_types::Fixed16_16::from_int(128),
            floor_flat: *b"FLAT1\0\0\0",
            ceil_flat: *b"FLAT2\0\0\0",
            light_level: 192,
            special: 0,
            tag: t,
        };
        let side = |sec: u16| doom_map::Sidedef {
            x_offset: 0,
            y_offset: 0,
            upper_texture: *b"\0\0\0\0\0\0\0\0",
            lower_texture: *b"\0\0\0\0\0\0\0\0",
            middle_texture: *b"\0\0\0\0\0\0\0\0",
            sector: sec,
        };
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0x0004, // ML_TWOSIDED
                special,
                tag,
                right_sidedef: 0,
                left_sidedef: 1,
            }],
            sidedefs: vec![side(0), side(1)],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: -64 },
                doom_map::Vertex { x: 0, y: 64 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![sector(0), sector(tag)],
            reject,
            blockmap: bm,
        }
    }

    /// Regression (DEMO1/E1M5, leveltime ~2087): a monster sliding under
    /// residual thrust momentum through `p_xy_movement_mobj` (vanilla
    /// `P_XYMovement`) must fire the walkover lift-trigger line its centre
    /// crosses, exactly as `A_Chase`'s `P_Move` does. Previously the momentum
    /// path used the untracked `p_try_move_commit` and silently walked over the
    /// line, so an imp knocked across a type-88 WR plat line never lowered the
    /// tag-3 lift and the player fell onto it 5 tics early.
    #[test]
    fn momentum_slide_fires_monster_walkover_lift_line() {
        let mut gs = make_game_state();
        let level = make_lift_line_level(88, 1); // WR plat down-wait-up-stay, tag 1.

        // Move the make_game_state player out of the monster's path (it spawns at
        // the origin, exactly where the trigger line is crossed) so it does not
        // block the move via PIT_CheckThing.
        gs.mobjslab.unset_thing_position(gs.player.handle);
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.x = Fixed16_16::from_int(10000);
            mo.y = Fixed16_16::from_int(10000);
        }
        gs.mobjslab.set_thing_position(gs.player.handle);

        // Trooper on the ground at x=-5, thrust east fast enough to cross x=0.
        let mut mo = Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(-5),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 30;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        mo.momx = Fixed16_16::from_int(10);
        let handle = gs.mobjslab.alloc(mo);
        gs.mobjslab.set_thing_position(handle);

        p_xy_movement_mobj(&mut gs, handle, Some(&level));

        assert_eq!(
            gs.pending_monster_crossings.len(),
            1,
            "a momentum slide across a monster-crossable type-88 line must queue the crossing"
        );
        assert_eq!(
            gs.pending_monster_crossings[0].0, 0,
            "the queued crossing must be linedef 0 (the lift trigger)"
        );
    }

    /// Regression (DEMO1/E1M5, tic 3022): a monster sliding under residual
    /// thrust momentum through `p_xy_movement_mobj` onto a HIGHER step must have
    /// its z raised onto the new floor the same tic (vanilla `P_ZMovement`
    /// floor-clip `if (mo->z <= mo->floorz) mo->z = mo->floorz`). Previously the
    /// momentum path moved x,y without re-clamping z, so a thrust imp kept its
    /// old lower z (oracle z=-160 vs doom-rs z=-168, off by the 8-unit step).
    /// The clamp only fires for actors that actually carried momentum this tic;
    /// an idle monster is untouched (guards DEMO2/DEMO3 bit-exact sync).
    #[test]
    fn momentum_slide_onto_higher_step_raises_z_to_new_floor() {
        // Left sector (x<64) floor 0, right sector (x>64) floor 8.
        let level = make_partition_step_level(8, 0);
        let mut gs = make_game_state();

        // Park the player far away so it cannot block the slide.
        gs.mobjslab.unset_thing_position(gs.player.handle);
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.x = Fixed16_16::from_int(10000);
            mo.y = Fixed16_16::from_int(10000);
        }
        gs.mobjslab.set_thing_position(gs.player.handle);

        // Imp resting on the low floor at x=40 (center + bbox in the low sector),
        // thrust east across the x=64 step edge into the high (floor 8) sector.
        let mut mo = Mobj::new(
            MobjKind::Imp,
            Fixed16_16::from_int(40),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 5;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        mo.z = Fixed16_16::ZERO;
        mo.momx = Fixed16_16::from_int(30);
        let handle = gs.mobjslab.alloc(mo);
        gs.mobjslab.set_thing_position(handle);

        p_xy_movement_mobj(&mut gs, handle, Some(&level));
        // The slide stored the high sector's floor; `P_ZMovement` lifts the
        // imp onto it in the same thinker call.
        assert_eq!(
            gs.mobjslab.get(handle).expect("imp exists").floorz,
            Fixed16_16::from_int(8)
        );
        p_z_movement(&mut gs, handle, Some(&level));

        let after = gs.mobjslab.get(handle).expect("imp exists");
        assert!(
            after.x > Fixed16_16::from_int(64),
            "the imp must have slid past the x=64 step into the high sector (x={:?})",
            after.x
        );
        assert_eq!(
            after.z,
            Fixed16_16::from_int(8),
            "the imp's z must be raised onto the higher (8-unit) step floor, not left at 0"
        );
    }

    fn make_damage_level(floor_height: i16, special: u16) -> doom_map::Level {
        let bm = make_minimal_blockmap();
        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("item must exist in tests");
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(i32::from(floor_height)),
                ceil_height: doom_types::Fixed16_16::from_int(i32::from(floor_height + 128)),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special,
                tag: 0,
            }],
            reject,
            blockmap: bm,
        }
    }

    #[test]
    fn tick_sets_exit_request_when_player_crosses_walk_line() {
        let mut gs = make_game_state();
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(40);
        let mut level = make_walk_exit_level();

        gs.tick(TicCmd::default(), Some(&mut level));

        assert_eq!(
            gs.exit_request,
            Some(crate::state::ExitRequest::Normal),
            "walk-trigger exits should be processed during the game tick, not only in the app wrapper"
        );
    }

    // -----------------------------------------------------------------------
    // Tests: ExitRequest derive traits
    // -----------------------------------------------------------------------

    #[test]
    fn exit_request_clone_copy_partial_eq() {
        use crate::state::ExitRequest;
        let a = ExitRequest::Normal;
        let b = a; // Copy
        let c = a; // Clone
        assert_eq!(a, b, "ExitRequest must implement Copy");
        assert_eq!(a, c, "ExitRequest must implement Clone");
        assert_ne!(ExitRequest::Normal, ExitRequest::Secret, "Normal != Secret");
    }

    // =======================================================================
    // Tests: tick_world ordering
    // =======================================================================

    #[test]
    fn tick_world_processes_mobjs_before_movers() {
        // Verify that mobjs are ticked before level_time increment.
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 3);
        let handle = gs.mobjslab.alloc(trooper);

        let initial_level_time = gs.stats.level_time;
        tick_world(&mut gs, None);

        // Mobj should have been processed.
        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(
            mo.tics, 2,
            "mobj should be ticked before level_time increment"
        );
        assert_eq!(gs.stats.level_time, initial_level_time + 1);
    }

    #[test]
    fn tick_world_with_multiple_actor_types() {
        let mut gs = make_game_state();

        // Add a trooper (regular actor, far from player).
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let trooper_handle = gs.mobjslab.alloc(trooper);

        // Add a missile far from the player to avoid collision removal.
        let mut missile = Mobj::new(
            MobjKind::Rocket,
            Fixed16_16::from_int(9000),
            Fixed16_16::from_int(9000),
            Bam::ZERO,
        );
        missile.flags = flags::MF_MISSILE | flags::MF_NOGRAVITY | flags::MF_NOBLOCKMAP;
        missile.momx = Fixed16_16::from_int(3);
        missile.momy = Fixed16_16::from_int(4);
        missile.momz = Fixed16_16::ZERO;
        missile.state = StateNum(ids::S_POSS_DIE1); // 8 tics, Action::NoAction
        missile.tics = 5;
        missile.health = 1;
        let missile_handle = gs.mobjslab.alloc(missile);

        // Add a scrolling wall.
        gs.movers.scrolling_walls.push(crate::state::ScrollingWall {
            linedef_index: 0,
            speed_x: 2,
            speed_y: 0,
            accumulated_x: 0,
            accumulated_y: 0,
        });

        tick_world(&mut gs, None);

        // Trooper should have been ticked.
        let mo = gs
            .mobjslab
            .get(trooper_handle)
            .expect("trooper should exist");
        assert_eq!(mo.tics, 4);

        // Missile should have been ticked (still alive since it's far away).
        let missile_mo = gs
            .mobjslab
            .get(missile_handle)
            .expect("missile should exist");
        assert_eq!(missile_mo.tics, 4);

        // Scrolling wall should have advanced.
        assert_eq!(gs.movers.scrolling_walls[0].accumulated_x, 2);

        // Level time should have incremented.
        assert_eq!(gs.stats.level_time, 1);
    }

    // =======================================================================
    // Tests: integration — tick calls tick_world
    // =======================================================================

    #[test]
    fn tick_calls_tick_world_which_advances_actors() {
        let mut gs = make_game_state();
        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let handle = gs.mobjslab.alloc(trooper);

        gs.tick(TicCmd::default(), None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(
            mo.tics, 4,
            "tick should call tick_world which advances actors"
        );
    }

    #[test]
    fn tick_processes_both_player_and_world() {
        let mut gs = make_game_state();
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("item must exist in tests")
            .momx = Fixed16_16::from_int(2);

        let trooper = make_trooper(StateNum(ids::S_POSS_STND), 5);
        let trooper_handle = gs.mobjslab.alloc(trooper);

        gs.tick(TicCmd::default(), None);

        // Player should have moved.
        let player_mo = gs
            .mobjslab
            .get(gs.player.handle)
            .expect("player should exist");
        assert_eq!(player_mo.x, Fixed16_16::from_int(2), "player should move");

        // Trooper should have been ticked.
        let trooper_mo = gs
            .mobjslab
            .get(trooper_handle)
            .expect("trooper should exist");
        assert_eq!(trooper_mo.tics, 4, "trooper should be ticked");
    }

    #[test]
    fn player_mobj_runs_its_vanilla_state_cycle() {
        use crate::states::ids;
        let mut gs = make_game_state();
        let handle = gs.player.handle;
        p_set_mobj_state(&mut gs, handle, StateNum(ids::S_PLAY), None);

        // Standing still: S_PLAY holds (-1 tics).
        tick_player(&mut gs, TicCmd::default(), None);
        let state = |gs: &GameState| gs.mobjslab.get(handle).map(|m| m.state.0);
        assert_eq!(state(&gs), Some(ids::S_PLAY));

        // Moving starts the run cycle, which loops RUN1..RUN4 every 4 tics.
        let walk = TicCmd {
            forward_move: 25,
            ..TicCmd::default()
        };
        tick_player(&mut gs, walk, None);
        assert_eq!(state(&gs), Some(ids::S_PLAY_RUN1));
        for _ in 0..4 {
            tick_player(&mut gs, walk, None);
        }
        assert_eq!(state(&gs), Some(ids::S_PLAY_RUN2));

        // The attack frame falls back to S_PLAY after its 12 tics.
        p_set_mobj_state(&mut gs, handle, StateNum(ids::S_PLAY_ATK1), None);
        for _ in 0..12 {
            assert_eq!(state(&gs), Some(ids::S_PLAY_ATK1));
            tick_player_mobj_state(&mut gs, None);
        }
        assert_eq!(state(&gs), Some(ids::S_PLAY));
    }

    #[test]
    fn tick_player_tracks_use_button_hold_state() {
        let mut gs = make_game_state();
        assert!(!gs.player.use_down);

        tick_player(
            &mut gs,
            TicCmd {
                buttons: bt::BT_USE,
                ..TicCmd::default()
            },
            None,
        );
        assert!(gs.player.use_down, "use_down must latch while use is held");

        tick_player(&mut gs, TicCmd::default(), None);
        assert!(
            !gs.player.use_down,
            "use_down must clear when the key is released"
        );
    }

    #[test]
    fn tick_mobj_removes_entity_when_current_state_is_null() {
        let mut gs = make_game_state();
        let trooper = make_trooper(crate::mobj::StateNum::NULL, 1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = super::tick_mobj(&mut gs, handle, None);
        assert!(
            matches!(result, super::TickMobjResult::Remove),
            "tick_mobj should return Remove when current state is NULL"
        );
    }

    #[test]
    fn tick_mobj_with_invalid_next_state_removes_entity() {
        let mut gs = make_game_state();
        let trooper = make_trooper(crate::mobj::StateNum(65535), 1);
        let handle = gs.mobjslab.alloc(trooper);

        let result = super::tick_mobj(&mut gs, handle, None);
        assert!(
            matches!(result, super::TickMobjResult::Remove),
            "invalid state fallback to StateNum::NULL must return Remove"
        );
    }

    #[test]
    fn advance_mobj_state_with_invalid_state_holds_forever() {
        let mut gs = make_game_state();
        let trooper = make_trooper(crate::mobj::StateNum(65535), 1);
        let handle = gs.mobjslab.alloc(trooper);

        gs.advance_mobj_state(handle, None);

        let mo = gs.mobjslab.get(handle).expect("trooper mobj should exist");
        assert_eq!(
            mo.tics, -1,
            "advance_mobj_state falling back to StateNum::NULL should hold the state forever (-1 tics)"
        );
    }
}

#[cfg(test)]
#[path = "zmove_tests.rs"]
mod zmove_tests;
