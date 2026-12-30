//! Verus proofs for the deterministic Doom RNG and the monster code pointers
//! in `monster_attacks.rs`.
//!
//! These proofs are verified with the Verus verifier, NOT `rustc`. Run
//! `verus --crate-type lib crates/doom-game/src/proofs.rs` to verify (the
//! `doom-game` build script runs exactly this when `DOOM_VERIFY=1`).
//!
//! They are about the *shape* of the real code in `random.rs` / `state.rs`:
//! - `DoomRng::next_byte` advances `self.index = (self.index + 1) & 255` and
//!   reads `RNG_TABLE[index]` (a 256-entry `[u8; 256]` table);
//! - `GameState::p_subrandom` returns `p_random() as i32 - p_random() as i32`;
//! - `monster_attacks::steer_toward` turns a revenant missile by at most
//!   `TRACEANGLE` per adjustment;
//! - `monster_attacks::a_pain_shoot_skull` refuses to spawn above 20 souls;
//! - `monster_attacks::boss_death_effect` gates the boss-death specials;
//! - `boss_brain::a_brain_spit` keeps `braintargeton` in range and, on the
//!   easy skills, fires on exactly every other call;
//! - `finale` keeps the cast index in range, never lands on `S_NULL` when a
//!   monster has any attack, and clamps the bunny scroll to the screen;
//! - `player::PlayerState::ammo_slot`/`decrease_ammo_slot` map every
//!   `DeHackEd`-reachable ammo type (0..8) onto `ammo[]` or `maxammo[]` in
//!   bounds, and never underflow; `give_ammo` (vanilla `P_GiveAmmo`) keeps
//!   `0 <= ammo <= maxammo`; `pickups::give_ammo`'s clip amount is never
//!   negative; `tic::tick_player_counters` strictly counts timed powers down;
//! - `player_view::move_viewheight` keeps the eye in `[VIEWHEIGHT/2,
//!   VIEWHEIGHT]` and always springs back from a squat;
//! - `mover_sound::stnmov_due` (vanilla `!(leveltime & 7)`) fires on exactly
//!   every eighth tic;
//! - `plane::t_move_plane` (vanilla `T_MovePlane`) never moves an unblocked
//!   plane past its destination, reports `pastdest` only when a full step
//!   would overshoot (so an exact landing arrives one tic later), and an
//!   unblocked mover arrives after exactly `(h - dest) / speed + 1` steps;
//! - `ceiling` (vanilla `p_ceilng.c`): a crush stop followed by a restart
//!   gives back the ceiling exactly as it was, a second stop cannot make the
//!   ceiling forget its direction, and a crusher's speed is always one of
//!   `CEILSPEED / 8`, `CEILSPEED` or `2 * CEILSPEED` (so it is never 0 and
//!   a moving crusher always moves).
//! - `tic::z_movement_step` (vanilla `P_ZMovement`) leaves an actor that fits
//!   its opening between its floor and ceiling, never moves or accelerates
//!   one resting on its floor, accelerates a falling one downward, and
//!   explodes a missile exactly when it touches the floor or ceiling.
//! - `teleport::select_teleport_dest` (vanilla `EV_Teleport`) only picks a
//!   destination standing in a sector with the line's tag, that sector is
//!   the lowest-numbered tagged sector holding any destination, the pick is
//!   the first destination in thinker order there, and it finds nothing
//!   only when no tagged sector holds one; a teleported player is frozen
//!   for exactly `TELEPORT_REACTIONTIME` tics.
//! - `pickups::check_thing_touches` (the `MF_SPECIAL` branch of vanilla
//!   `PIT_CheckThing` under `P_CheckPosition`) touches, in blockmap order,
//!   exactly the overlapping specials up to and including the first
//!   overlapping solid thing: never a thing past that blocker, never a
//!   non-special or non-overlapping one, each at most once.
//! - `mobj::MobjSlab::things_near` (vanilla `P_BlockThingsIterator`) visits
//!   every thing linked into the walked cells exactly once, so no
//!   `PIT_CheckThing` side effect (a pickup, a missile's or a lost soul's
//!   hit) can run twice for one thing; whether the walk finds a blocking
//!   solid thing depends only on which things it visits, not their order.
//! - `screen_palette::step` keeps the damage and pickup tints inside their
//!   own runs of `PLAYPAL`, and doom-renderer's `wipe` starts every melt
//!   column 0 to 15 tics late, never reads past the screen and always ends.
//! - `movement::p_slide_move_vanilla` after a teleport fired by one of its
//!   tries: the zeroed momentum makes the rest of the slide (`P_HitSlideLine`
//!   included) a zero move, so the actor stays on the destination.
//! - `tic::run_thinkers_in_range`: actors and movers numbered by one counter
//!   and sorted by it are exactly vanilla's thinker list; every `EV_*`
//!   function leaves at most one mover per sector.
//! - `doors` (vanilla `p_doors.c`): a player's use always turns a moving
//!   raise door round, a monster's never closes one, and a sector special 14
//!   door opens on tic 10,500.
//! - `floors::t_move_floor`: a floor that changes its flat keeps the old one
//!   until exactly the tic it arrives.
//!
//! The concrete 256 byte values of `RNG_TABLE` live in `random.rs` and are
//! pinned byte-for-byte by the `rng_table_matches_vanilla_anchor_values` unit
//! test; here the table is modelled as an abstract 256-element sequence, which
//! is the exact shape these safety/determinism properties depend on.

// Only compiled when verus processes this file.
#![cfg(verus_keep_ghost)]

use vstd::arithmetic::div_mod::{lemma_add_mod_noop_right, lemma_small_mod};
use vstd::prelude::*;

verus! {

/// Models `random.rs::DoomRng::next_byte`'s index update
/// `self.index = (self.index + 1) & 255`.
pub open spec fn rng_next_index(i: u32) -> u32 {
    add(i, 1) & 255
}

/// Models the table read `RNG_TABLE[self.index]` over an abstract 256-entry
/// table `t` (the real `RNG_TABLE: [u8; 256]`).
pub open spec fn rng_out(t: Seq<u8>, i: u32) -> u8 {
    t[rng_next_index(i) as int]
}

/// Table index is ALWAYS a valid subscript into the 256-entry `RNG_TABLE`.
///
/// Models `random.rs::next_byte`: the advanced index `(index + 1) & 255` is
/// `< 256` for every `u32`, so `RNG_TABLE[self.index as usize]` can never index
/// out of bounds (no panic), regardless of the incoming index value.
proof fn lemma_rng_index_in_bounds(i: u32)
    ensures
        rng_next_index(i) < 256,
{
    assert((add(i, 1) & 255) < 256) by (bit_vector);
}

/// The RNG index stays in `0..256` across calls and wraps mod 256.
///
/// Models `random.rs::next_byte`: given the documented invariant that
/// `index ∈ 0..256`, after the update the index is still `< 256`; it increments
/// by one, and steps from `255` back to `0` (the mod-256 wrap).
proof fn lemma_rng_index_mod256(i: u32)
    requires
        i < 256,
    ensures
        rng_next_index(i) < 256,
        i == 255 ==> rng_next_index(i) == 0,
        i < 255 ==> rng_next_index(i) == i + 1,
{
    assert((add(i, 1) & 255) < 256) by (bit_vector);
    assert(i == 255 ==> (add(i, 1) & 255) == 0) by (bit_vector);
    assert(i < 255 ==> (add(i, 1) & 255) == i + 1) by (bit_vector);
}

/// Determinism: `next_byte`'s result is a pure function of the index alone.
///
/// Models `random.rs::next_byte`. With a fixed table `t`, the returned byte
/// depends only on the current `index` (no hidden state) — equal indices give
/// equal outputs — and the read is always in bounds. This is what makes the
/// RNG replay bit-identically across peers and demo playback.
proof fn lemma_rng_deterministic(t: Seq<u8>, i: u32, j: u32)
    requires
        t.len() == 256,
        i == j,
    ensures
        0 <= rng_next_index(i) < t.len(),
        rng_out(t, i) == rng_out(t, j),
{
    assert((add(i, 1) & 255) < 256) by (bit_vector);
}

/// `p_subrandom` stays within `[-255, 255]`.
///
/// Models `state.rs::p_subrandom` = `p_random() as i32 - p_random() as i32`.
/// Both draws are bytes (`u8 ∈ [0, 255]`), so their difference is bounded by
/// `±255` — the invariant relied on by `p_missile_angle_spread` (`<< 20`).
proof fn lemma_p_subrandom_range(a: u8, b: u8)
    ensures
        -255 <= (a as int) - (b as int) <= 255,
{
}

// ---------------------------------------------------------------------------
// monster_attacks.rs: A_Tracer steering
// ---------------------------------------------------------------------------

/// `TRACEANGLE` (`0x0c000000`).
pub open spec fn traceangle() -> u32 {
    0x0c00_0000u32
}

/// Models `monster_attacks::steer_toward` on wrapping `u32` BAM angles.
pub open spec fn steer_toward_spec(angle: u32, exact: u32) -> u32 {
    if exact == angle {
        angle
    } else if sub(exact, angle) > 0x8000_0000u32 {
        if sub(exact, sub(angle, 0x0c00_0000u32)) < 0x8000_0000u32 {
            exact
        } else {
            sub(angle, 0x0c00_0000u32)
        }
    } else {
        if sub(exact, add(angle, 0x0c00_0000u32)) > 0x8000_0000u32 {
            exact
        } else {
            add(angle, 0x0c00_0000u32)
        }
    }
}

/// A revenant missile on course stays on course.
proof fn lemma_steer_fixed_point(angle: u32)
    ensures
        steer_toward_spec(angle, angle) == angle,
{
}

/// `A_Tracer` never turns by more than `TRACEANGLE` in either direction:
/// the new heading is within `TRACEANGLE` of the old one, measured the short
/// way round the circle. This is what keeps homing missiles dodgeable.
proof fn lemma_steer_turn_bounded(angle: u32, exact: u32)
    ensures
        sub(steer_toward_spec(angle, exact), angle) <= 0x0c00_0000u32
            || sub(angle, steer_toward_spec(angle, exact)) <= 0x0c00_0000u32,
{
    assert(
        sub(exact, angle) > 0x8000_0000u32 && sub(exact, sub(angle, 0x0c00_0000u32)) < 0x8000_0000u32
            ==> sub(angle, exact) <= 0x0c00_0000u32
    ) by (bit_vector);
    assert(sub(angle, sub(angle, 0x0c00_0000u32)) == 0x0c00_0000u32) by (bit_vector);
    assert(
        exact != angle && sub(exact, angle) <= 0x8000_0000u32
            && sub(exact, add(angle, 0x0c00_0000u32)) > 0x8000_0000u32
            ==> sub(exact, angle) <= 0x0c00_0000u32
    ) by (bit_vector);
    assert(sub(add(angle, 0x0c00_0000u32), angle) == 0x0c00_0000u32) by (bit_vector);
}

/// When the target bearing is within one step, the missile snaps exactly onto
/// it rather than overshooting and oscillating.
proof fn lemma_steer_snaps_when_close(angle: u32, exact: u32)
    requires
        sub(exact, angle) <= 0x0c00_0000u32 || sub(angle, exact) <= 0x0c00_0000u32,
    ensures
        steer_toward_spec(angle, exact) == exact,
{
    assert(
        exact != angle && sub(exact, angle) > 0x8000_0000u32 && sub(angle, exact) <= 0x0c00_0000u32
            ==> sub(exact, sub(angle, 0x0c00_0000u32)) < 0x8000_0000u32
    ) by (bit_vector);
    // Exactly one full step ahead, vanilla's overshoot test is false
    // (`exact - (angle + TRACEANGLE)` is 0), but the full step lands on
    // `exact` anyway.
    assert(
        exact != angle && sub(exact, angle) <= 0x8000_0000u32 && sub(exact, angle) <= 0x0c00_0000u32
            ==> sub(exact, add(angle, 0x0c00_0000u32)) > 0x8000_0000u32
            || add(angle, 0x0c00_0000u32) == exact
    ) by (bit_vector);
    assert(
        exact != angle && sub(exact, angle) <= 0x8000_0000u32 && sub(angle, exact) <= 0x0c00_0000u32
            ==> sub(exact, angle) >= 0xf400_0000u32
    ) by (bit_vector);
}

// ---------------------------------------------------------------------------
// monster_attacks.rs: A_PainShootSkull lost-soul cap
// ---------------------------------------------------------------------------

/// Models one `A_PainShootSkull` call on the lost-soul count: vanilla bails
/// when `count > 20`, otherwise one soul is added.
pub open spec fn pain_shoot_count(count: nat) -> nat {
    if count > 20 {
        count
    } else {
        count + 1
    }
}

/// Pain elementals alone can never push a level past 21 lost souls: the
/// bound is preserved by every `A_PainAttack` and each of the three
/// `A_PainDie` spits.
proof fn lemma_lost_soul_cap_preserved(count: nat)
    requires
        count <= 21,
    ensures
        pain_shoot_count(count) <= 21,
        pain_shoot_count(pain_shoot_count(pain_shoot_count(count))) <= 21,
{
}

// ---------------------------------------------------------------------------
// monster_attacks.rs: A_BossDeath gating
// ---------------------------------------------------------------------------

/// `MobjKind` discriminants used by the boss rules (vanilla `mobjtype_t`:
/// `MT_BRUISER`, `MT_BABY`, `MT_FATSO`, `MT_SPIDER`, `MT_CYBORG`).
pub open spec fn k_baron() -> u8 { 15 }
pub open spec fn k_baby() -> u8 { 20 }
pub open spec fn k_fatso() -> u8 { 8 }
pub open spec fn k_spider() -> u8 { 19 }
pub open spec fn k_cyber() -> u8 { 21 }

/// `BossDeathEffect` as codes: 0 None, 1 LowerFloor666, 2 RaiseFloor667,
/// 3 BlazeOpenDoor666, 4 ExitLevel.
pub open spec fn boss_death_effect_spec(
    commercial: bool,
    ultimate: bool,
    episode: u8,
    map: u8,
    kind: u8,
) -> u8 {
    if commercial {
        if map == 7 && kind == k_fatso() {
            1
        } else if map == 7 && kind == k_baby() {
            2
        } else {
            0
        }
    } else {
        let boss_end = if ultimate {
            if episode == 1 {
                map == 8 && kind == k_baron()
            } else if episode == 2 {
                map == 8 && kind == k_cyber()
            } else if episode == 3 {
                map == 8 && kind == k_spider()
            } else if episode == 4 {
                (map == 6 && kind == k_cyber()) || (map == 8 && kind == k_spider())
            } else {
                map == 8
            }
        } else {
            map == 8 && !(kind == k_baron() && episode != 1)
        };
        if !boss_end {
            0
        } else if episode == 1 || (episode == 4 && map == 8) {
            1
        } else if episode == 4 && map == 6 {
            3
        } else {
            4
        }
    }
}

/// Doom II only reacts on MAP07, and only to mancubi and arachnotrons.
proof fn lemma_boss_doom2_only_map07(ultimate: bool, episode: u8, map: u8, kind: u8)
    ensures
        boss_death_effect_spec(true, ultimate, episode, map, kind) != 0 ==> map == 7
            && (kind == k_fatso() || kind == k_baby()),
{
}

/// Before Ultimate Doom every boss special is on a map-8 level, and a stray
/// baron outside episode 1 never ends the level.
proof fn lemma_boss_pre_ultimate_map8(episode: u8, map: u8, kind: u8)
    ensures
        boss_death_effect_spec(false, false, episode, map, kind) != 0 ==> map == 8,
        kind == k_baron() && episode != 1 ==> boss_death_effect_spec(
            false,
            false,
            episode,
            map,
            kind,
        ) == 0,
{
}

/// Under the Ultimate rules the shorter E2M8/E3M8 boss fights only end when
/// that episode's own boss dies (the fix for the baron-on-E2M8 exploit).
proof fn lemma_boss_ultimate_own_boss_only(map: u8, kind: u8)
    ensures
        boss_death_effect_spec(false, true, 2, map, kind) != 0 ==> kind == k_cyber(),
        boss_death_effect_spec(false, true, 3, map, kind) != 0 ==> kind == k_spider(),
        boss_death_effect_spec(false, true, 1, map, kind) != 0 ==> kind == k_baron(),
{
}

/// The E4M6 blazing door is reachable only under the Ultimate rules.
proof fn lemma_boss_e4m6_door_is_ultimate_only(commercial: bool, ultimate: bool, kind: u8)
    ensures
        boss_death_effect_spec(commercial, ultimate, 4, 6, kind) == 3 ==> ultimate && !commercial
            && kind == k_cyber(),
{
}

// ---------------------------------------------------------------------------
// boss_brain.rs: A_BrainSpit target rotation and easy-skill throttle
// ---------------------------------------------------------------------------

/// Models `braintargeton = (braintargeton + 1) % numbraintargets`.
pub open spec fn next_target_on(on: nat, n: nat) -> nat
    recommends
        n > 0,
{
    (on + 1) % n
}

/// The rotation index is always a valid subscript into `braintargets`, so the
/// `braintargets[braintargeton]` read can never go out of bounds.
proof fn lemma_target_on_in_bounds(on: nat, n: nat)
    requires
        n > 0,
    ensures
        next_target_on(on, n) < n,
{
}

/// The rotation visits every target: after `k` spits from index 0 the index
/// is `k mod n`.
proof fn lemma_target_on_cycles(k: nat, n: nat)
    requires
        n > 0,
    ensures
        target_on_after(k, n) == k % n,
    decreases k,
{
    if k > 0 {
        lemma_target_on_cycles((k - 1) as nat, n);
        // (1 + (k-1) % n) % n == (1 + (k-1)) % n == k % n
        lemma_add_mod_noop_right(1, (k - 1) as int, n as int);
        assert(1 + (k - 1) as int == k as int);
    } else {
        lemma_small_mod(0, n);
    }
}

/// The index after `k` spits starting from 0.
pub open spec fn target_on_after(k: nat, n: nat) -> nat
    recommends
        n > 0,
    decreases k,
{
    if k == 0 {
        0
    } else {
        next_target_on(target_on_after((k - 1) as nat, n), n)
    }
}

/// Models the `easy ^= 1; if (skill <= sk_easy && !easy) return;` throttle:
/// the toggle after `k` calls from its initial `0`.
pub open spec fn easy_after(k: nat) -> bool
    decreases k,
{
    if k == 0 {
        false
    } else {
        !easy_after((k - 1) as nat)
    }
}

/// On the easy skills the brain fires on odd-numbered calls only, so it spits
/// exactly half as often (the toggle after the `k`-th call is `k` odd).
proof fn lemma_easy_toggle_alternates(k: nat)
    ensures
        easy_after(k) == (k % 2 == 1),
    decreases k,
{
    if k > 0 {
        lemma_easy_toggle_alternates((k - 1) as nat);
    }
}

// ---------------------------------------------------------------------------
// finale.rs: F_CastTicker and F_BunnyScroll
// ---------------------------------------------------------------------------

/// Number of `castorder` entries (`CAST_ORDER.len()`).
pub open spec fn cast_len() -> nat {
    17
}

/// Models `castnum++; if (castorder[castnum].name == NULL) castnum = 0;`,
/// written in `finale.rs` as `(num + 1) % CAST_ORDER.len()`.
pub open spec fn next_cast_num(num: nat) -> nat {
    (num + 1) % cast_len()
}

/// The cast index is always a valid subscript into `CAST_ORDER`.
proof fn lemma_cast_num_in_bounds(num: nat)
    ensures
        next_cast_num(num) < cast_len(),
{
}

/// After the last member (the hero) the cast starts over at the zombieman.
proof fn lemma_cast_wraps_to_zombieman()
    ensures
        next_cast_num((cast_len() - 1) as nat) == 0,
{
}

/// Models the attack pick in `F_CastTicker`: try the state the toggle names,
/// flip the toggle, and if that state is `S_NULL` (0) use the other one.
pub open spec fn cast_attack(melee: u16, missile: u16, on_melee: bool) -> u16 {
    let first = if on_melee { melee } else { missile };
    if first == 0 {
        if !on_melee { melee } else { missile }
    } else {
        first
    }
}

/// Every cast member has a melee or a missile state, so the attack never
/// lands on `S_NULL`, whichever way the toggle points.
proof fn lemma_cast_attack_not_null(melee: u16, missile: u16, on_melee: bool)
    requires
        melee != 0 || missile != 0,
    ensures
        cast_attack(melee, missile, on_melee) != 0,
{
}

/// Models `F_BunnyScroll`'s `scrolled = 320 - (finalecount - 230) / 2`,
/// clamped to the screen.
pub open spec fn bunny_scrolled(count: int) -> int {
    let raw = 320 - (count - 230) / 2;
    if raw > 320 {
        320
    } else if raw < 0 {
        0
    } else {
        raw
    }
}

/// The scroll offset always names columns inside the two 320-wide pictures.
proof fn lemma_bunny_scroll_on_screen(count: int)
    ensures
        0 <= bunny_scrolled(count) <= 320,
{
}


// ---------------------------------------------------------------------------
// Ammo slots and pickups (M12d)
// ---------------------------------------------------------------------------

/// Models `PlayerState::ammo_slot`'s index mapping: indices 0..4 address
/// `ammo[i]` (`false`), 4 and up address `maxammo[i - 4]` (`true`), the way
/// vanilla's unchecked `player->ammo[i]` overflows into `maxammo[]`.
pub open spec fn ammo_slot_target(i: nat) -> (bool, nat) {
    if i < 4 { (false, i) } else { (true, (i - 4) as nat) }
}

/// Every ammo type a `DeHackEd` weapon may carry (validated to 0..8) lands
/// inside one of the two 4-entry arrays.
proof fn lemma_ammo_slot_in_bounds(i: nat)
    requires i < 8,
    ensures ammo_slot_target(i).1 < 4,
{
}

/// `am_noammo` (5) aliases `maxammo[am_shell]`, which is why vanilla's
/// `P_CheckAmmo` must test for it before reading the slot.
proof fn lemma_noammo_aliases_max_shells()
    ensures ammo_slot_target(5) == (true, 1nat),
{
}

/// Models `decrease_ammo_slot`'s saturating `DecreaseAmmo`.
pub open spec fn decrease_ammo_spec(cur: nat, amount: nat) -> nat {
    if cur >= amount { (cur - amount) as nat } else { 0 }
}

proof fn lemma_decrease_ammo_never_grows(cur: nat, amount: nat)
    ensures
        decrease_ammo_spec(cur, amount) <= cur,
        amount <= cur ==> decrease_ammo_spec(cur, amount) + amount == cur,
{
}

/// Models `PlayerState::give_ammo` (vanilla `P_GiveAmmo` after the amount
/// is computed): refused at exactly `max`, else add and clamp to `max`.
pub open spec fn give_ammo_spec(cur: int, max: int, n: int) -> int {
    if cur == max { cur } else if cur + n > max { max } else { cur + n }
}

/// The `0 <= ammo <= maxammo` invariant survives any pickup.
proof fn lemma_give_ammo_keeps_invariant(cur: int, max: int, n: int)
    requires 0 <= cur <= max, n >= 0,
    ensures 0 <= give_ammo_spec(cur, max, n) <= max,
{
}

/// Above the maximum (a `DeHackEd` weapon drained `maxammo[]`), a pickup
/// pulls the count down to the maximum, as vanilla's clamp does.
proof fn lemma_give_ammo_clamps_overflowed_count(cur: int, max: int, n: int)
    requires cur > max, n >= 0,
    ensures give_ammo_spec(cur, max, n) == max,
{
}

/// Models `pickups::give_ammo`'s amount: `num` clips (0 means half a clip),
/// doubled on I'm Too Young To Die and Nightmare.
pub open spec fn clip_amount_spec(num: int, clip: int, double: bool) -> int {
    let base = if num == 0 { clip / 2 } else { num * clip };
    if double { base * 2 } else { base }
}

proof fn lemma_clip_amount_non_negative(num: int, clip: int, double: bool)
    requires num >= 0, clip >= 0,
    ensures clip_amount_spec(num, clip, double) >= 0,
{
    assert(num * clip >= 0) by (nonlinear_arith)
        requires num >= 0, clip >= 0;
}

/// Models one tic of a timed power in `tick_player_counters`.
pub open spec fn power_countdown(p: nat) -> nat {
    if p == 0 { 0 } else { (p - 1) as nat }
}

/// An active timed power strictly decreases, so it always runs out.
proof fn lemma_power_runs_out(p: nat)
    ensures
        p > 0 ==> power_countdown(p) < p,
        p == 0 ==> power_countdown(p) == 0,
{
}

/// `player_view::VIEWHEIGHT` (41 units) and its half, in raw 16.16.
pub open spec fn viewheight_raw() -> int { 41int * 65536int }
pub open spec fn min_viewheight_raw() -> int { viewheight_raw() / 2 }

/// Models `player_view::move_viewheight` (vanilla `P_CalcHeight`,
/// `PST_LIVE`) on unbounded integers: the `saturating_add`s never saturate
/// for the in-range inputs the lemmas require.
pub open spec fn move_viewheight_spec(vh: int, d: int) -> (int, int) {
    let vh1 = vh + d;
    let (vh2, d2) = if vh1 > viewheight_raw() { (viewheight_raw(), 0int) } else { (vh1, d) };
    let (vh3, d3) = if vh2 < min_viewheight_raw() {
        (min_viewheight_raw(), if d2 <= 0 { 1int } else { d2 })
    } else {
        (vh2, d2)
    };
    let d4 = if d3 != 0 { if d3 + 16384 == 0 { 1int } else { d3 + 16384 } } else { 0int };
    (vh3, d4)
}

/// The eye never leaves `[VIEWHEIGHT/2, VIEWHEIGHT]` after a tic.
proof fn lemma_viewheight_bounded(vh: int, d: int)
    ensures
        min_viewheight_raw() <= move_viewheight_spec(vh, d).0 <= viewheight_raw(),
{
}

/// A squat always springs back: while `deltaviewheight` is non-zero it
/// strictly grows each tic, unless the view just reached `VIEWHEIGHT`
/// and came to rest.
proof fn lemma_viewheight_delta_rises(vh: int, d: int)
    requires
        d != 0,
    ensures
        ({
            let (vh2, d2) = move_viewheight_spec(vh, d);
            d2 > d || (vh2 == viewheight_raw() && d2 == 0)
        }),
{
}

/// A standing view at rest stays at rest.
proof fn lemma_standing_view_is_fixed()
    ensures
        move_viewheight_spec(viewheight_raw(), 0) == (viewheight_raw(), 0int),
{
}

/// Models vanilla `T_MoveFloor`/`T_MoveCeiling`'s `!(leveltime & 7)`.
pub open spec fn stnmov_due_spec(t: u32) -> bool {
    (t & 7) == 0
}

/// `mover_sound::stnmov_due` (`level_time.is_multiple_of(8)`) is exactly
/// vanilla's bit test.
proof fn lemma_stnmov_every_eighth_tic(t: u32)
    ensures
        stnmov_due_spec(t) <==> t % 8 == 0,
{
    assert(((t & 7) == 0) <==> (t % 8 == 0)) by (bit_vector);
}

/// The grind repeats with period 8, and of any 8 consecutive tics exactly
/// the one at a multiple of 8 plays it: a moving plane is never silent for
/// more than 7 tics and never plays two `stnmov`s within 8 tics.
proof fn lemma_stnmov_period_8(t: u32)
    requires
        t <= 0xFFFF_FFF7,
    ensures
        stnmov_due_spec(t) == stnmov_due_spec((t + 8) as u32),
        stnmov_due_spec(t) ==> !stnmov_due_spec((t + 1) as u32),
{
    assert(((t & 7) == 0) == ((add(t, 8) & 7) == 0)) by (bit_vector)
        requires t <= 0xFFFF_FFF7u32;
    assert(((t & 7) == 0) ==> !((add(t, 1) & 7) == 0)) by (bit_vector)
        requires t <= 0xFFFF_FFF7u32;
}

/// Models `plane::t_move_plane` for an unblocked plane moving down (a
/// lowering floor or a closing ceiling): `(new height, pastdest)`. Moving up
/// is the mirror image (`dest - h`), so the lemmas below cover both.
pub open spec fn plane_step_down(h: int, speed: int, dest: int) -> (int, bool) {
    if h - speed < dest { (dest, true) } else { (h - speed, false) }
}

/// An unblocked plane never passes its destination, and it is on the
/// destination whenever it reports `pastdest`.
proof fn lemma_plane_step_never_passes_dest(h: int, speed: int, dest: int)
    requires
        speed > 0,
        h >= dest,
    ensures
        plane_step_down(h, speed, dest).0 >= dest,
        plane_step_down(h, speed, dest).0 <= h,
        plane_step_down(h, speed, dest).1 ==> plane_step_down(h, speed, dest).0 == dest,
{
}

/// A step that lands exactly on the destination is `ok`, not `pastdest`;
/// the next step from there is `pastdest` and stays put.
proof fn lemma_exact_landing_arrives_next_tic(h: int, speed: int)
    requires
        speed > 0,
    ensures
        plane_step_down(h, speed, h - speed) == (h - speed, false),
        plane_step_down(h - speed, speed, h - speed) == (h - speed, true),
{
}

/// Steps an unblocked plane takes from `h` until (and including) the
/// `pastdest` step.
pub open spec fn steps_to_pastdest(h: int, speed: int, dest: int) -> int
    decreases h - dest + 1,
{
    if speed <= 0 || h < dest || h - speed < dest {
        1
    } else {
        1 + steps_to_pastdest(h - speed, speed, dest)
    }
}

/// An unblocked mover reports `pastdest` on step `(h - dest) / speed + 1`:
/// one step later than the naive count when `speed` divides the distance.
proof fn lemma_steps_to_pastdest(h: int, speed: int, dest: int)
    requires
        speed > 0,
        h >= dest,
    ensures
        steps_to_pastdest(h, speed, dest) == (h - dest) / speed + 1,
    decreases h - dest,
{
    if h - speed < dest {
        lemma_small_div_is_zero(h - dest, speed);
    } else {
        lemma_steps_to_pastdest(h - speed, speed, dest);
        lemma_div_minus_one(h - dest, speed);
    }
}

proof fn lemma_small_div_is_zero(x: int, d: int)
    requires
        0 <= x < d,
    ensures
        x / d == 0,
{
    vstd::arithmetic::div_mod::lemma_basic_div(x, d);
}

proof fn lemma_div_minus_one(x: int, d: int)
    requires
        d > 0,
        x >= d,
    ensures
        (x - d) / d + 1 == x / d,
{
    vstd::arithmetic::div_mod::lemma_div_plus_one(x - d, d);
}


// ---------------------------------------------------------------------------
// ceiling.rs: stasis and crusher speeds (vanilla p_ceilng.c)
// ---------------------------------------------------------------------------

/// `CEILSPEED` (`FRACUNIT`).
pub open spec fn ceilspeed() -> int { 65536 }

/// The parts of `CeilingMover` the stasis lines touch:
/// `(direction_up, in_stasis)`.
pub struct CeilingStasis {
    pub up: bool,
    pub in_stasis: bool,
}

/// Models `ceiling::ev_ceiling_crush_stop` for one ceiling with the line's
/// tag: a moving ceiling enters stasis; one already in stasis is untouched
/// (vanilla tests `direction != 0`, so `olddirection` is not overwritten).
pub open spec fn crush_stop(c: CeilingStasis) -> CeilingStasis {
    CeilingStasis { up: c.up, in_stasis: true }
}

/// Models `ceiling::activate_in_stasis_ceiling` for one ceiling with the
/// line's tag.
pub open spec fn restart(c: CeilingStasis) -> CeilingStasis {
    CeilingStasis { up: c.up, in_stasis: false }
}

/// A stop then a restart gives back the moving ceiling unchanged, in the
/// direction it had; stopping twice is the same as stopping once; and a
/// restart does nothing to a moving ceiling.
proof fn lemma_stasis_round_trip(c: CeilingStasis)
    ensures
        !c.in_stasis ==> restart(crush_stop(c)) == c,
        crush_stop(crush_stop(c)) == crush_stop(c),
        crush_stop(c).up == c.up,
        !c.in_stasis ==> restart(c) == c,
{
}

/// The speeds a crusher can hold: `CEILSPEED / 8`, `CEILSPEED`, or
/// `2 * CEILSPEED` for `fastCrushAndRaise`.
pub open spec fn valid_ceiling_speed(speed: int) -> bool {
    speed == ceilspeed() / 8 || speed == ceilspeed() || speed == 2 * ceilspeed()
}

/// Models the speed update of `ceiling::t_move_ceiling`: `crushed` slows a
/// slowing kind to `CEILSPEED / 8`, `pastdest` at the bottom resets the
/// `CEILSPEED` kinds, and nothing else changes the speed.
pub open spec fn next_ceiling_speed(speed: int, slows: bool, crushed: bool, bottom: bool) -> int {
    if crushed && slows {
        ceilspeed() / 8
    } else if bottom && slows {
        ceilspeed()
    } else {
        speed
    }
}

/// Every speed a ceiling starts with is valid, every update keeps it valid,
/// and a valid speed is a positive step that never exceeds a 128-unit cell.
proof fn lemma_ceiling_speed_stays_valid(speed: int, slows: bool, crushed: bool, bottom: bool)
    requires
        valid_ceiling_speed(speed),
    ensures
        valid_ceiling_speed(ceilspeed()),
        valid_ceiling_speed(2 * ceilspeed()),
        valid_ceiling_speed(next_ceiling_speed(speed, slows, crushed, bottom)),
        speed > 0,
        ceilspeed() / 8 == 8192,
{
}


// ---------------------------------------------------------------------------
// tic.rs: P_ZMovement for every non-player thinker (vanilla p_mobj.c)
// ---------------------------------------------------------------------------

/// `GRAVITY` (`FRACUNIT`).
pub open spec fn gravity() -> int { 65536 }

/// `FLOATSPEED` (`4 * FRACUNIT`).
pub open spec fn floatspeed() -> int { 262144 }

/// The actor fields `tic::z_movement_step` reads and writes (`ZMove`), with
/// the flag bits it tests split out. Fixed-point values are modelled as
/// mathematical integers: map heights are far inside `i32`, so the real
/// additions never wrap.
pub struct ZState {
    pub z: int,
    pub momz: int,
    pub floorz: int,
    pub ceilingz: int,
    pub height: int,
    pub nogravity: bool,
    pub skullfly: bool,
    pub infloat: bool,
    pub explodes: bool,
}

/// The float step: `Some((dist, target_z))` for an `MF_FLOAT` actor with a
/// target. Models the `delta`/`dist` comparison in `z_movement_step`.
pub open spec fn float_adjust(s: ZState, z: int, target: Option<(int, int)>) -> int {
    match target {
        Some((dist, tz)) => {
            if s.skullfly || s.infloat {
                z
            } else {
                let delta = tz + s.height / 2 - z;
                if delta < 0 && dist < -(delta * 3) {
                    z - floatspeed()
                } else if delta > 0 && dist < delta * 3 {
                    z + floatspeed()
                } else {
                    z
                }
            }
        },
        None => z,
    }
}

/// Models `tic::z_movement_step`: returns the new state and whether the
/// missile explodes. `bounce` is `correct_lost_soul_bounce`.
pub open spec fn z_step(s: ZState, target: Option<(int, int)>, bounce: bool) -> (ZState, bool) {
    let z1 = float_adjust(s, s.z + s.momz, target);
    // Floor clip, or gravity.
    let hit_floor = z1 <= s.floorz;
    let m_a = if hit_floor && bounce && s.skullfly { -s.momz } else { s.momz };
    let m_b = if hit_floor && m_a < 0 { 0 } else { m_a };
    let m_c = if hit_floor && !bounce && s.skullfly { -m_b } else { m_b };
    let z2 = if hit_floor { s.floorz } else { z1 };
    let m_d = if !hit_floor && !s.nogravity {
        if m_c == 0 { -2 * gravity() } else { m_c - gravity() }
    } else {
        m_c
    };
    if hit_floor && s.explodes {
        (ZState { z: z2, momz: m_d, ..s }, true)
    } else {
        // Ceiling clip.
        let hit_ceiling = z2 + s.height > s.ceilingz;
        let m_e = if hit_ceiling && m_d > 0 { 0 } else { m_d };
        let m_f = if hit_ceiling && s.skullfly { -m_e } else { m_e };
        let z3 = if hit_ceiling { s.ceilingz - s.height } else { z2 };
        (ZState { z: z3, momz: m_f, ..s }, hit_ceiling && s.explodes)
    }
}

/// An actor that fits its opening ends between its floor and ceiling (unless
/// a missile exploded on the floor, which stops it on the floor).
proof fn lemma_z_step_stays_in_opening(s: ZState, target: Option<(int, int)>, bounce: bool)
    requires
        s.height >= 0,
        s.ceilingz - s.floorz >= s.height,
    ensures
        z_step(s, target, bounce).0.z >= s.floorz,
        z_step(s, target, bounce).0.z + s.height <= s.ceilingz,
{
}

/// An actor resting on its floor with no vertical momentum, no float pull
/// and room to stand is left exactly where it is.
proof fn lemma_z_step_resting_is_still(s: ZState, bounce: bool)
    requires
        s.z == s.floorz,
        s.momz == 0,
        s.height >= 0,
        s.ceilingz - s.floorz >= s.height,
    ensures
        z_step(s, None, bounce).0.z == s.z,
        z_step(s, None, bounce).0.momz == 0,
{
}

/// Gravity: an actor that is still above its floor after the step, without
/// `MF_NOGRAVITY`, ends with strictly less vertical momentum than it had
/// (at least `GRAVITY` less, `2 * GRAVITY` on the first tic of a fall).
proof fn lemma_z_step_gravity_pulls_down(s: ZState, target: Option<(int, int)>, bounce: bool)
    requires
        !s.nogravity,
        float_adjust(s, s.z + s.momz, target) > s.floorz,
        s.z + s.momz + s.height <= s.ceilingz - floatspeed(),
    ensures
        z_step(s, target, bounce).0.momz <= s.momz - gravity(),
        s.momz == 0 ==> z_step(s, target, bounce).0.momz == -2 * gravity(),
{
}

/// A missile explodes exactly when it reaches its floor or its ceiling.
proof fn lemma_z_step_missile_explodes_on_contact(s: ZState, bounce: bool)
    requires
        s.explodes,
        !s.skullfly,
        s.nogravity,
        s.height >= 0,
    ensures
        z_step(s, None, bounce).1 == (s.z + s.momz <= s.floorz || s.z + s.momz + s.height
            > s.ceilingz),
{
}

/// A floating actor's step toward its target is at most `FLOATSPEED`.
proof fn lemma_float_adjust_is_bounded(s: ZState, z: int, target: Option<(int, int)>)
    ensures
        float_adjust(s, z, target) - z <= floatspeed(),
        z - float_adjust(s, z, target) <= floatspeed(),
{
}


// ---------------------------------------------------------------------------
// teleport.rs: EV_Teleport destination selection (vanilla p_telept.c)
// ---------------------------------------------------------------------------

/// The first destination at or after `from` (thinker order) that stands in
/// sector `i`: vanilla's inner thinker loop.
pub open spec fn first_dest_in(dests: Seq<Option<nat>>, i: nat, from: nat) -> Option<nat>
    decreases dests.len() - from,
{
    if from >= dests.len() {
        None
    } else if dests[from as int] == Some(i) {
        Some(from)
    } else {
        first_dest_in(dests, i, from + 1)
    }
}

/// Models `teleport::select_teleport_dest` from sector `i` on: vanilla's outer
/// sector loop, which returns from inside the first tagged sector that holds
/// a destination.
pub open spec fn select_dest_from(tags: Seq<int>, dests: Seq<Option<nat>>, tag: int, i: nat) -> Option<nat>
    decreases tags.len() - i,
{
    if i >= tags.len() {
        None
    } else if tags[i as int] == tag && first_dest_in(dests, i, 0).is_some() {
        first_dest_in(dests, i, 0)
    } else {
        select_dest_from(tags, dests, tag, i + 1)
    }
}

/// `first_dest_in` finds a destination in sector `i`, and the first one.
proof fn lemma_first_dest_in(dests: Seq<Option<nat>>, i: nat, from: nat)
    ensures
        match first_dest_in(dests, i, from) {
            Some(j) => from <= j < dests.len() && dests[j as int] == Some(i)
                && forall|k: int| from <= k < j ==> dests[k] != Some(i),
            None => forall|k: int| from <= k < dests.len() ==> dests[k] != Some(i),
        },
    decreases dests.len() - from,
{
    if from < dests.len() && dests[from as int] != Some(i) {
        lemma_first_dest_in(dests, i, from + 1);
    }
}

/// Soundness and minimality of the destination EV_Teleport picks: it stands
/// in a sector carrying `tag`, no lower tagged sector (from `i`) holds a
/// destination, and no earlier thinker stands in the same sector. `None`
/// means no tagged sector from `i` on holds one.
proof fn lemma_select_dest(tags: Seq<int>, dests: Seq<Option<nat>>, tag: int, i: nat)
    ensures
        match select_dest_from(tags, dests, tag, i) {
            Some(j) => j < dests.len() && dests[j as int].is_some()
                && i <= dests[j as int].unwrap() < tags.len()
                && tags[dests[j as int].unwrap() as int] == tag
                && (forall|k: int| 0 <= k < j ==> dests[k] != dests[j as int])
                && (forall|s: nat| i <= s < dests[j as int].unwrap() && tags[s as int] == tag
                    ==> #[trigger] first_dest_in(dests, s, 0).is_none()),
            None => forall|s: nat| i <= s < tags.len() && tags[s as int] == tag
                ==> #[trigger] first_dest_in(dests, s, 0).is_none(),
        },
    decreases tags.len() - i,
{
    if i < tags.len() {
        lemma_first_dest_in(dests, i, 0);
        if !(tags[i as int] == tag && first_dest_in(dests, i, 0).is_some()) {
            lemma_select_dest(tags, dests, tag, i + 1);
        }
    }
}

/// Whole-map form: the pick from sector 0 is in a tagged sector, and a
/// `None` means no tagged sector holds a destination.
proof fn lemma_select_dest_sound(tags: Seq<int>, dests: Seq<Option<nat>>, tag: int)
    ensures
        match select_dest_from(tags, dests, tag, 0) {
            Some(j) => j < dests.len() && dests[j as int].is_some()
                && tags[dests[j as int].unwrap() as int] == tag,
            None => forall|k: int, s: nat| #![trigger dests[k], tags[s as int]]
                0 <= k < dests.len() && dests[k] == Some(s) && s < tags.len()
                ==> tags[s as int] != tag,
        },
{
    lemma_select_dest(tags, dests, tag, 0);
    if select_dest_from(tags, dests, tag, 0).is_none() {
        assert forall|k: int, s: nat| #![trigger dests[k], tags[s as int]]
            0 <= k < dests.len() && dests[k] == Some(s) && s < tags.len()
            implies tags[s as int] != tag by {
            lemma_first_dest_in(dests, s, 0);
            if tags[s as int] == tag {
                assert(first_dest_in(dests, s, 0).is_none());
                assert(dests[k] != Some(s));
            }
        }
    }
}

/// `TELEPORT_REACTIONTIME`.
pub open spec fn teleport_reactiontime() -> int { 18 }

/// `P_PlayerThink`'s countdown: `reactiontime` after `n` tics from `rt`.
pub open spec fn reaction_after(rt: int, n: nat) -> int
    decreases n,
{
    if n == 0 {
        rt
    } else {
        let prev = reaction_after(rt, (n - 1) as nat);
        if prev == 0 { 0 } else { prev - 1 }
    }
}

/// A teleported player stays frozen (cannot run `P_MovePlayer`) on each of
/// the first 18 tics and moves on the 19th.
proof fn lemma_teleport_freeze(n: nat)
    requires
        n <= teleport_reactiontime(),
    ensures
        reaction_after(teleport_reactiontime(), n) == teleport_reactiontime() - n,
    decreases n,
{
    if n > 0 {
        lemma_teleport_freeze((n - 1) as nat);
    }
}

/// `player_t` as the view sees it around a teleport: `onground` and the
/// remaining `reactiontime`.
pub struct GroundState {
    pub onground: bool,
    pub reactiontime: nat,
}

/// Models `tic::tick_player`'s use of `onground` for one tic, where `feet`
/// is this tic's `mo->z <= mo->floorz`: `P_MovePlayer` stores it unless
/// `reactiontime` skips the call.
pub open spec fn ground_step(s: GroundState, feet: bool) -> GroundState {
    if s.reactiontime == 0 {
        GroundState { onground: feet, reactiontime: 0 }
    } else {
        GroundState { onground: s.onground, reactiontime: (s.reactiontime - 1) as nat }
    }
}

/// `ground_step` over a run of tics.
pub open spec fn ground_run(s: GroundState, feet: Seq<bool>) -> GroundState
    decreases feet.len(),
{
    if feet.len() == 0 {
        s
    } else {
        ground_step(ground_run(s, feet.drop_last()), feet.last())
    }
}

/// While frozen, `onground` keeps its value from before the teleport,
/// wherever the feet are; the first tic after the freeze reads them again.
proof fn lemma_onground_is_stale_while_frozen(s: GroundState, feet: Seq<bool>)
    ensures
        feet.len() <= s.reactiontime ==> ground_run(s, feet) == (GroundState {
            onground: s.onground,
            reactiontime: (s.reactiontime - feet.len()) as nat,
        }),
        feet.len() == s.reactiontime + 1 ==> ground_run(s, feet).onground == feet.last(),
    decreases feet.len(),
{
    if feet.len() > 0 {
        lemma_onground_is_stale_while_frozen(s, feet.drop_last());
    }
}

// ---------------------------------------------------------------------------
// P_CheckPosition's combined opening (movement::check_position)
// ---------------------------------------------------------------------------

/// `tmfloorz`, `tmceilingz` and `tmdropoffz`; also one line's `P_LineOpening`
/// (`openbottom`, `opentop`, `lowfloor`).
pub struct Opening {
    pub floorz: int,
    pub ceilingz: int,
    pub dropoffz: int,
}

pub open spec fn min_int(a: int, b: int) -> int { if a < b { a } else { b } }

pub open spec fn max_int(a: int, b: int) -> int { if a > b { a } else { b } }

/// `PIT_CheckLine`'s three comparisons for one two-sided line.
pub open spec fn narrow(tm: Opening, line: Opening) -> Opening {
    Opening {
        floorz: max_int(tm.floorz, line.floorz),
        ceilingz: min_int(tm.ceilingz, line.ceilingz),
        dropoffz: min_int(tm.dropoffz, line.dropoffz),
    }
}

/// The line pass over `lines`, from the sector under the centre.
pub open spec fn combined(centre: Opening, lines: Seq<Opening>) -> Opening
    decreases lines.len(),
{
    if lines.len() == 0 {
        centre
    } else {
        narrow(combined(centre, lines.drop_last()), lines.last())
    }
}

/// Models `CheckedPosition::admits` for a walker (none of `MF_NOCLIP`,
/// `MF_TELEPORT`, `MF_DROPOFF`, `MF_FLOAT`) with its feet at `z`.
pub open spec fn admits(tm: Opening, z: int, height: int) -> bool {
    &&& tm.ceilingz - tm.floorz >= height
    &&& tm.ceilingz - z >= height
    &&& tm.floorz - z <= 24
    &&& tm.floorz - tm.dropoffz <= 24
}

/// The combined opening lies within the centre's sector and every line's
/// opening.
proof fn lemma_combined_within_each(centre: Opening, lines: Seq<Opening>)
    ensures
        combined(centre, lines).floorz >= centre.floorz,
        combined(centre, lines).ceilingz <= centre.ceilingz,
        combined(centre, lines).dropoffz <= centre.dropoffz,
        forall|i: int| 0 <= i < lines.len() ==> {
            &&& combined(centre, lines).floorz >= (#[trigger] lines[i]).floorz
            &&& combined(centre, lines).ceilingz <= lines[i].ceilingz
            &&& combined(centre, lines).dropoffz <= lines[i].dropoffz
        },
    decreases lines.len(),
{
    if lines.len() > 0 {
        let init = lines.drop_last();
        lemma_combined_within_each(centre, init);
        assert forall|i: int| 0 <= i < lines.len() implies {
            &&& combined(centre, lines).floorz >= (#[trigger] lines[i]).floorz
            &&& combined(centre, lines).ceilingz <= lines[i].ceilingz
            &&& combined(centre, lines).dropoffz <= lines[i].dropoffz
        } by {
            if i < init.len() {
                assert(init[i] == lines[i]);
            }
        }
    }
}

/// Checking the combined opening is at least as strict as checking each line
/// alone: a move it admits passes every line's own test.
proof fn lemma_admitted_passes_each_line(centre: Opening, lines: Seq<Opening>, z: int, height: int)
    requires
        admits(combined(centre, lines), z, height),
    ensures
        forall|i: int| 0 <= i < lines.len() ==> admits(#[trigger] lines[i], z, height),
{
    lemma_combined_within_each(centre, lines);
}

/// It is strictly stricter: a 20-unit step and a 72-unit ceiling each admit
/// a 56-unit actor, and together they do not.
proof fn lemma_two_passable_lines_can_block()
    ensures
        ({
            let centre = Opening { floorz: 0, ceilingz: 128, dropoffz: 0 };
            let step = Opening { floorz: 20, ceilingz: 128, dropoffz: 0 };
            let low = Opening { floorz: 0, ceilingz: 72, dropoffz: 0 };
            &&& admits(narrow(centre, step), 0, 56)
            &&& admits(narrow(centre, low), 0, 56)
            &&& !admits(combined(centre, seq![step, low]), 0, 56)
        }),
{
    let centre = Opening { floorz: 0, ceilingz: 128, dropoffz: 0 };
    let step = Opening { floorz: 20, ceilingz: 128, dropoffz: 0 };
    let low = Opening { floorz: 0, ceilingz: 72, dropoffz: 0 };
    let lines = seq![step, low];
    assert(lines.drop_last() =~= seq![step]);
    assert(seq![step].drop_last() =~= Seq::<Opening>::empty());
    reveal_with_fuel(combined, 3);
}

/// Without a blocker the order of two lines does not matter.
proof fn lemma_narrow_commutes(tm: Opening, a: Opening, b: Opening)
    ensures
        narrow(narrow(tm, a), b) == narrow(narrow(tm, b), a),
{
}

// ---------------------------------------------------------------------------
// PIT_CheckThing item touches (pickups::check_thing_touches)
// ---------------------------------------------------------------------------

/// One thing in `P_CheckPosition`'s blockmap walk, as `PIT_CheckThing` sees
/// it: `overlaps` already folds in the `MF_SOLID|MF_SPECIAL|MF_SHOOTABLE`
/// gate, the box test and `thing != tmthing`.
pub struct ProbeThing {
    pub overlaps: bool,
    pub special: bool,
    pub solid: bool,
}

/// `PIT_CheckThing` stops the walk on this thing (`return !solid` /
/// `return !(thing->flags & MF_SOLID)` with an overlap).
pub open spec fn blocks(t: ProbeThing) -> bool {
    t.overlaps && t.solid
}

/// Models `check_thing_touches` from position `i` of the walk: the indices
/// of the things it hands to `P_TouchSpecialThing`, in order.
pub open spec fn touches_from(things: Seq<ProbeThing>, i: nat) -> Seq<nat>
    decreases things.len() - i,
{
    if i >= things.len() {
        Seq::empty()
    } else {
        let t = things[i as int];
        let here: Seq<nat> = if t.overlaps && t.special { seq![i] } else { Seq::empty() };
        if blocks(t) {
            here
        } else {
            here + touches_from(things, i + 1)
        }
    }
}

/// The intended meaning: `j` is touched by a walk from `i` exactly when it
/// is an overlapping special and nothing from `i` up to (not including) it
/// blocks.
pub open spec fn touched(things: Seq<ProbeThing>, i: nat, j: nat) -> bool {
    i <= j < things.len() && things[j as int].overlaps && things[j as int].special
        && forall|k: int| i <= k < j ==> !blocks(#[trigger] things[k])
}

/// Every index the walk returns lies in `[i, len)`, in strictly increasing
/// order (so no thing is touched twice).
proof fn lemma_touches_sorted(things: Seq<ProbeThing>, i: nat)
    ensures
        forall|a: int| 0 <= a < touches_from(things, i).len()
            ==> i <= #[trigger] touches_from(things, i)[a] < things.len(),
        forall|a: int, b: int| 0 <= a < b < touches_from(things, i).len()
            ==> touches_from(things, i)[a] < touches_from(things, i)[b],
    decreases things.len() - i,
{
    if i < things.len() {
        lemma_touches_sorted(things, i + 1);
        let t = things[i as int];
        let here: Seq<nat> = if t.overlaps && t.special { seq![i] } else { Seq::empty() };
        let rest = touches_from(things, i + 1);
        if blocks(t) {
            assert(touches_from(things, i) == here);
        } else {
            let all = here + rest;
            assert(touches_from(things, i) == all);
            assert forall|a: int| 0 <= a < all.len() implies i <= #[trigger] all[a] < things.len() by {
                if a >= here.len() {
                    assert(all[a] == rest[a - here.len()]);
                }
            }
            assert forall|a: int, b: int| 0 <= a < b < all.len() implies all[a] < all[b] by {
                assert(all[b] == rest[b - here.len()]) by {
                    if here.len() == 1 { assert(b >= 1); }
                };
                if a >= here.len() {
                    assert(all[a] == rest[a - here.len()]);
                } else {
                    assert(all[a] == i);
                }
            }
        }
    }
}

/// The walk returns exactly the touched things: sound (nothing past a
/// blocker, nothing that is not an overlapping special) and complete.
proof fn lemma_touches_exact(things: Seq<ProbeThing>, i: nat, j: nat)
    ensures
        touches_from(things, i).contains(j) <==> touched(things, i, j),
    decreases things.len() - i,
{
    lemma_touches_sorted(things, i);
    if i < things.len() {
        let t = things[i as int];
        let here: Seq<nat> = if t.overlaps && t.special { seq![i] } else { Seq::empty() };
        lemma_touches_exact(things, i + 1, j);
        lemma_touches_sorted(things, i + 1);
        if blocks(t) {
            assert(touches_from(things, i) == here);
            if touched(things, i, j) && j > i {
                assert(!blocks(things[i as int]));
            }
            if here.contains(j) {
                assert(here[0] == j);
            }
        } else {
            let rest = touches_from(things, i + 1);
            assert(touches_from(things, i) == here + rest);
            if touches_from(things, i).contains(j) {
                let a = choose|a: int| 0 <= a < (here + rest).len() && (here + rest)[a] == j;
                if a >= here.len() {
                    assert(rest[a - here.len()] == j);
                    assert(rest.contains(j));
                    assert forall|k: int| i <= k < j implies !blocks(#[trigger] things[k]) by {
                        if k > i {
                            assert(touched(things, i + 1, j));
                        }
                    }
                }
            }
            if touched(things, i, j) {
                if j == i {
                    assert((here + rest)[0] == j);
                } else {
                    assert(touched(things, i + 1, j));
                    let b = choose|b: int| 0 <= b < rest.len() && rest[b] == j;
                    assert((here + rest)[here.len() + b] == j);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// P_BlockThingsIterator (mobj::MobjSlab::things_near)
// ---------------------------------------------------------------------------

/// The walk over a run of blockmap cells, each a thing list from its head:
/// the cells' lists one after another, in the order the cells are walked.
pub open spec fn block_walk(cells: Seq<Seq<nat>>) -> Seq<nat>
    decreases cells.len(),
{
    if cells.len() == 0 {
        Seq::empty()
    } else {
        block_walk(cells.drop_last()) + cells.last()
    }
}

/// The blockmap links each thing into at most one cell, once
/// (`P_SetThingPosition` uses the cell of its centre).
pub open spec fn linked_once(cells: Seq<Seq<nat>>) -> bool {
    &&& forall|c: int| 0 <= c < cells.len() ==> #[trigger] cells[c].no_duplicates()
    &&& forall|c: int, d: int, i: int, j: int|
        0 <= c < d < cells.len() && 0 <= i < cells[c].len() && 0 <= j < cells[d].len()
            ==> #[trigger] cells[c][i] != #[trigger] cells[d][j]
}

/// A thing is in the walk exactly when one of the walked cells holds it.
proof fn lemma_block_walk_contains(cells: Seq<Seq<nat>>, x: nat)
    ensures
        block_walk(cells).contains(x) <==> exists|c: int| 0 <= c < cells.len() && #[trigger] cells[c].contains(x),
    decreases cells.len(),
{
    if cells.len() > 0 {
        let init = cells.drop_last();
        lemma_block_walk_contains(init, x);
        let w = block_walk(init);
        let l = cells.last();
        assert(block_walk(cells) == w + l);
        if (w + l).contains(x) {
            let k = choose|k: int| 0 <= k < (w + l).len() && (w + l)[k] == x;
            if k < w.len() {
                assert(w[k] == x);
                assert(w.contains(x));
                let c = choose|c: int| 0 <= c < init.len() && #[trigger] init[c].contains(x);
                assert(cells[c] == init[c]);
            } else {
                assert(l[k - w.len()] == x);
                assert(cells[cells.len() - 1].contains(x));
            }
        }
        if exists|c: int| 0 <= c < cells.len() && #[trigger] cells[c].contains(x) {
            let c = choose|c: int| 0 <= c < cells.len() && #[trigger] cells[c].contains(x);
            if c < cells.len() - 1 {
                assert(init[c] == cells[c]);
                assert(w.contains(x));
                let k = choose|k: int| 0 <= k < w.len() && w[k] == x;
                assert((w + l)[k] == x);
            } else {
                let k = choose|k: int| 0 <= k < l.len() && l[k] == x;
                assert((w + l)[w.len() + k] == x);
            }
        }
    }
}

/// Every linked thing in the walked cells is visited exactly once.
proof fn lemma_block_walk_visits_once(cells: Seq<Seq<nat>>)
    requires
        linked_once(cells),
    ensures
        block_walk(cells).no_duplicates(),
    decreases cells.len(),
{
    if cells.len() > 0 {
        let init = cells.drop_last();
        assert(linked_once(init)) by {
            assert forall|c: int| 0 <= c < init.len() implies #[trigger] init[c].no_duplicates() by {
                assert(init[c] == cells[c]);
            }
            assert forall|c: int, d: int, i: int, j: int|
                0 <= c < d < init.len() && 0 <= i < init[c].len() && 0 <= j < init[d].len()
                    implies #[trigger] init[c][i] != #[trigger] init[d][j] by {
                assert(init[c] == cells[c]);
                assert(init[d] == cells[d]);
            }
        }
        lemma_block_walk_visits_once(init);
        let w = block_walk(init);
        let l = cells.last();
        assert(l.no_duplicates()) by {
            assert(l == cells[cells.len() - 1]);
        }
        assert forall|a: int, b: int| 0 <= a < (w + l).len() && 0 <= b < (w + l).len() && a != b
            implies (w + l)[a] != (w + l)[b] by {
            if a < w.len() && b >= w.len() {
                lemma_disjoint_from_last(cells, w[a]);
                assert((w + l)[b] == l[b - w.len()]);
            } else if b < w.len() && a >= w.len() {
                lemma_disjoint_from_last(cells, w[b]);
                assert((w + l)[a] == l[a - w.len()]);
            } else if a >= w.len() {
                assert((w + l)[a] == l[a - w.len()]);
                assert((w + l)[b] == l[b - w.len()]);
            }
        }
        assert(block_walk(cells) == w + l);
    }
}

/// A thing the walk of the earlier cells visits is not in the last cell.
proof fn lemma_disjoint_from_last(cells: Seq<Seq<nat>>, x: nat)
    requires
        linked_once(cells),
        cells.len() > 0,
        block_walk(cells.drop_last()).contains(x),
    ensures
        !cells.last().contains(x),
{
    let init = cells.drop_last();
    lemma_block_walk_contains(init, x);
    let c = choose|c: int| 0 <= c < init.len() && #[trigger] init[c].contains(x);
    assert(init[c] == cells[c]);
    let i = choose|i: int| 0 <= i < cells[c].len() && cells[c][i] == x;
    let d = cells.len() - 1;
    if cells.last().contains(x) {
        let j = choose|j: int| 0 <= j < cells[d].len() && cells[d][j] == x;
        assert(cells[c][i] != cells[d][j]);
    }
}

/// `PIT_CheckThing`'s solid-thing stop over a walk, from position `i`:
/// does some thing from `i` on block?
pub open spec fn finds_blocker(things: Seq<ProbeThing>, i: nat) -> bool
    decreases things.len() - i,
{
    if i >= things.len() {
        false
    } else if blocks(things[i as int]) {
        true
    } else {
        finds_blocker(things, i + 1)
    }
}

/// The walk finds a blocker exactly when one of the things it visits
/// blocks, wherever it lies.
proof fn lemma_finds_blocker_any(things: Seq<ProbeThing>, i: nat)
    ensures
        finds_blocker(things, i) <==> exists|k: int| i <= k < things.len() && blocks(#[trigger] things[k]),
    decreases things.len() - i,
{
    if i < things.len() {
        lemma_finds_blocker_any(things, i + 1);
        if exists|k: int| i <= k < things.len() && blocks(#[trigger] things[k]) {
            let k = choose|k: int| i <= k < things.len() && blocks(#[trigger] things[k]);
            if k > i && !blocks(things[i as int]) {
                assert(i + 1 <= k);
            }
        }
    }
}

/// So the order of the walk cannot change whether a move is blocked: two
/// walks over the same things agree.
proof fn lemma_blocked_ignores_order(a: Seq<ProbeThing>, b: Seq<ProbeThing>)
    requires
        a.to_set() == b.to_set(),
    ensures
        finds_blocker(a, 0) == finds_blocker(b, 0),
{
    lemma_finds_blocker_any(a, 0);
    lemma_finds_blocker_any(b, 0);
    if finds_blocker(a, 0) {
        let k = choose|k: int| 0 <= k < a.len() && blocks(#[trigger] a[k]);
        assert(a.to_set().contains(a[k]));
        assert(b.to_set().contains(a[k]));
        let j = choose|j: int| 0 <= j < b.len() && b[j] == a[k];
        assert(blocks(b[j]));
    }
    if finds_blocker(b, 0) {
        let k = choose|k: int| 0 <= k < b.len() && blocks(#[trigger] b[k]);
        assert(b.to_set().contains(b[k]));
        assert(a.to_set().contains(b[k]));
        let j = choose|j: int| 0 <= j < a.len() && a[j] == b[k];
        assert(blocks(a[j]));
    }
}

// ---------------------------------------------------------------------------
// P_SlideMove after a mid-slide teleport (movement::p_slide_move_vanilla)
// ---------------------------------------------------------------------------

/// Vanilla `FixedMul`, as a floor division.
pub open spec fn fixed_mul(a: int, b: int) -> int {
    (a * b) / 65536
}

/// `P_HitSlideLine`'s projection of `(mx, my)` onto a wall: horizontal
/// (kind 0) zeroes `my`, vertical (kind 1) zeroes `mx`, any other wall
/// scales the move length `len` (`P_AproxDistance`) by the cosines.
pub open spec fn hit_slide(kind: int, mx: int, my: int, len: int, cosd: int, cosl: int, sinl: int) -> (int, int) {
    if kind == 0 {
        (mx, 0)
    } else if kind == 1 {
        (0, my)
    } else {
        let newlen = fixed_mul(len, cosd);
        (fixed_mul(newlen, cosl), fixed_mul(newlen, sinl))
    }
}

/// `P_AproxDistance(dx, dy)`: `dx + dy - min(dx, dy) / 2` on magnitudes.
pub open spec fn aprox_distance(dx: int, dy: int) -> int {
    let ax = if dx < 0 { -dx } else { dx };
    let ay = if dy < 0 { -dy } else { dy };
    if ax < ay { ax + ay - ax / 2 } else { ax + ay - ay / 2 }
}

/// After a teleport zeroed the momentum, the slide's remainder
/// (`FixedMul(mo->momx, frac)`, then `P_HitSlideLine`) is a zero move,
/// so its last `P_TryMove` targets the destination itself.
proof fn lemma_teleported_slide_stays(x: int, y: int, frac: int, kind: int, cosd: int, cosl: int, sinl: int)
    ensures ({
        let mx = fixed_mul(0, frac);
        let my = fixed_mul(0, frac);
        let (tx, ty) = hit_slide(kind, mx, my, aprox_distance(mx, my), cosd, cosl, sinl);
        x + tx == x && y + ty == y
    }),
{
    assert(fixed_mul(0, frac) == 0);
    assert(aprox_distance(0, 0) == 0);
    assert(fixed_mul(0, cosd) == 0);
    assert(fixed_mul(0, cosl) == 0);
    assert(fixed_mul(0, sinl) == 0);
}

// ---------------------------------------------------------------------------
// Sector thing lists (mobj::MobjSlab::set_thing_position, Mobj::sector_link)
// ---------------------------------------------------------------------------

/// A sector's `thinglist`, as the link stamps of its things, head first,
/// runs strictly from the newest link to the oldest.
pub open spec fn newest_first(s: Seq<int>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] > s[j]
}

/// Every stamp in the list was handed out at or before `clock`.
pub open spec fn stamped_by(s: Seq<int>, clock: int) -> bool {
    forall|i: int| 0 <= i < s.len() ==> s[i] <= clock
}

/// `P_SetThingPosition`: the clock ticks and the thing goes to the head
/// with the new stamp. The list stays newest first.
proof fn lemma_link_keeps_newest_first(s: Seq<int>, clock: int)
    requires
        newest_first(s),
        stamped_by(s, clock),
    ensures
        newest_first(seq![clock + 1] + s),
        stamped_by(seq![clock + 1] + s, clock + 1),
{
    let t = seq![clock + 1] + s;
    assert forall|i: int, j: int| 0 <= i < j < t.len() implies t[i] > t[j] by {
        if i == 0 {
            assert(t[j] == s[j - 1]);
        } else {
            assert(t[i] == s[i - 1] && t[j] == s[j - 1]);
        }
    }
    assert forall|i: int| 0 <= i < t.len() implies t[i] <= clock + 1 by {
        if i > 0 {
            assert(t[i] == s[i - 1]);
        }
    }
}

/// `P_UnsetThingPosition`: unlinking any thing keeps the rest newest first.
proof fn lemma_unlink_keeps_newest_first(s: Seq<int>, k: int, clock: int)
    requires
        newest_first(s),
        stamped_by(s, clock),
        0 <= k < s.len(),
    ensures
        newest_first(s.remove(k)),
        stamped_by(s.remove(k), clock),
{
    let t = s.remove(k);
    assert forall|i: int, j: int| 0 <= i < j < t.len() implies t[i] > t[j] by {
        let si = if i < k { i } else { i + 1 };
        let sj = if j < k { j } else { j + 1 };
        assert(t[i] == s[si] && t[j] == s[sj]);
    }
    assert forall|i: int| 0 <= i < t.len() implies t[i] <= clock by {
        let si = if i < k { i } else { i + 1 };
        assert(t[i] == s[si]);
    }
}

/// The head of a newest-first list is its largest stamp.
proof fn lemma_newest_first_head_is_max(s: Seq<int>, x: int)
    requires
        newest_first(s),
        s.len() > 0,
        s.contains(x),
    ensures
        s[0] >= x,
{
    let k = choose|k: int| 0 <= k < s.len() && s[k] == x;
    if k > 0 {
        assert(s[0] > s[k]);
    }
}

/// Two newest-first lists holding the same stamps are the same list: the
/// order by stamp is the only order a sector list can have, so sorting by
/// `Mobj::sector_link` reproduces vanilla's `thinglist` exactly.
proof fn lemma_newest_first_unique(a: Seq<int>, b: Seq<int>)
    requires
        newest_first(a),
        newest_first(b),
        a.len() == b.len(),
        forall|x: int| a.contains(x) <==> b.contains(x),
    ensures
        a == b,
    decreases a.len(),
{
    if a.len() > 0 {
        assert(a.contains(a[0]));
        assert(b.contains(b[0]));
        lemma_newest_first_head_is_max(a, b[0]);
        lemma_newest_first_head_is_max(b, a[0]);
        assert(a[0] == b[0]);
        let ta = a.subrange(1, a.len() as int);
        let tb = b.subrange(1, b.len() as int);
        assert(newest_first(ta)) by {
            assert forall|i: int, j: int| 0 <= i < j < ta.len() implies ta[i] > ta[j] by {
                assert(ta[i] == a[i + 1] && ta[j] == a[j + 1]);
            }
        }
        assert(newest_first(tb)) by {
            assert forall|i: int, j: int| 0 <= i < j < tb.len() implies tb[i] > tb[j] by {
                assert(tb[i] == b[i + 1] && tb[j] == b[j + 1]);
            }
        }
        assert forall|x: int| ta.contains(x) <==> tb.contains(x) by {
            if ta.contains(x) {
                let k = choose|k: int| 0 <= k < ta.len() && ta[k] == x;
                assert(a[k + 1] == x);
                assert(a[0] > a[k + 1]);
                assert(b.contains(x));
                let m = choose|m: int| 0 <= m < b.len() && b[m] == x;
                assert(m != 0);
                assert(tb[m - 1] == x);
            }
            if tb.contains(x) {
                let k = choose|k: int| 0 <= k < tb.len() && tb[k] == x;
                assert(b[k + 1] == x);
                assert(b[0] > b[k + 1]);
                assert(a.contains(x));
                let m = choose|m: int| 0 <= m < a.len() && a[m] == x;
                assert(m != 0);
                assert(ta[m - 1] == x);
            }
        }
        lemma_newest_first_unique(ta, tb);
        assert(a =~= seq![a[0]] + ta);
        assert(b =~= seq![b[0]] + tb);
    }
}

// ---------------------------------------------------------------------------
// Door wait at the top (doors::VDOORWAIT)
// ---------------------------------------------------------------------------

/// Vanilla `VDOORWAIT`.
pub open spec fn vdoorwait() -> int { 150 }

/// `T_VerticalDoor`'s `topcountdown` after `n` waiting tics.
pub open spec fn door_countdown_after(n: nat) -> int {
    vdoorwait() - n
}

/// The door stays at the top on each of the first 149 waiting tics and
/// starts closing on the 150th (`if (!--door->topcountdown)`).
proof fn lemma_door_waits_vdoorwait(n: nat)
    requires
        1 <= n <= vdoorwait(),
    ensures
        (door_countdown_after(n) == 0) <==> (n == vdoorwait()),
        door_countdown_after(n) >= 0,
{
}

// ---------------------------------------------------------------------------
// Quicksave slot (menu::saves::QuickSlot, vanilla quickSaveSlot)
// ---------------------------------------------------------------------------

/// `quickSaveSlot`: -1 unset, -2 picking, otherwise a slot.
pub open spec fn quick_slot_ok(q: int) -> bool {
    -2 <= q < 6
}

/// `M_DoSave(slot)`.
pub open spec fn quick_after_save(q: int, slot: int) -> int {
    if q == -2 { slot } else { q }
}

/// `M_QuickSave` in a level: ask for a slot, or keep the one there is.
pub open spec fn quick_after_f6(q: int) -> int {
    if q < 0 { -2 } else { q }
}

/// The quicksave slot after `saves`, a sequence of finished saves.
pub open spec fn quick_after_saves(q: int, saves: Seq<int>) -> int
    decreases saves.len(),
{
    if saves.len() == 0 {
        q
    } else {
        quick_after_saves(quick_after_save(q, saves[0]), saves.subrange(1, saves.len() as int))
    }
}

/// Every step keeps the slot in range, so quickload never names a slot the
/// Load page does not have.
proof fn lemma_quick_slot_in_range(q: int, slot: int)
    requires
        quick_slot_ok(q),
        0 <= slot < 6,
    ensures
        quick_slot_ok(quick_after_save(q, slot)),
        quick_slot_ok(quick_after_f6(q)),
{
}

/// Once picked, no later save moves the quicksave slot.
proof fn lemma_picked_slot_is_stable(q: int, saves: Seq<int>)
    requires
        q >= 0,
    ensures
        quick_after_saves(q, saves) == q,
    decreases saves.len(),
{
    if saves.len() > 0 {
        lemma_picked_slot_is_stable(q, saves.subrange(1, saves.len() as int));
    }
}

// ---------------------------------------------------------------------------
// Menu letter shortcuts (menu::GameMenu::shortcut, vanilla alphaKey)
// ---------------------------------------------------------------------------

/// The row `offset` steps below the cursor, wrapping.
pub open spec fn row_below(cursor: int, offset: int, len: int) -> int {
    if cursor + offset < len { cursor + offset } else { cursor + offset - len }
}

/// The row a key jumps to: the first match at `offset` or further below the
/// cursor, ending with the cursor's own row, which is also the answer when
/// nothing matches.
pub open spec fn shortcut_row(keys: Seq<int>, cursor: int, key: int, offset: int) -> int
    decreases keys.len() - offset,
{
    let row = row_below(cursor, offset, keys.len() as int);
    if offset >= keys.len() || keys[row] == key {
        row
    } else {
        shortcut_row(keys, cursor, key, offset + 1)
    }
}

/// A shortcut never leaves the page, and never lands on another key's row
/// except by staying put.
proof fn lemma_shortcut_row(keys: Seq<int>, cursor: int, key: int, offset: int)
    requires
        0 <= cursor < keys.len(),
        1 <= offset <= keys.len(),
    ensures
        0 <= shortcut_row(keys, cursor, key, offset) < keys.len(),
        keys[shortcut_row(keys, cursor, key, offset)] == key || shortcut_row(
            keys,
            cursor,
            key,
            offset,
        ) == cursor,
    decreases keys.len() - offset,
{
    if offset < keys.len() && keys[row_below(cursor, offset, keys.len() as int)] != key {
        lemma_shortcut_row(keys, cursor, key, offset + 1);
    }
}

/// The first save after F6 picks the slot, whatever is saved later.
proof fn lemma_first_save_after_f6_picks(q: int, saves: Seq<int>)
    requires
        q < 0,
        saves.len() > 0,
        saves[0] >= 0,
    ensures
        quick_after_saves(quick_after_f6(q), saves) == saves[0],
{
    lemma_picked_slot_is_stable(saves[0], saves.subrange(1, saves.len() as int));
}

// ---------------------------------------------------------------------------
// The thinker list (tic::run_thinkers_in_range, thinkers.rs; ADR 0020)
// ---------------------------------------------------------------------------

/// The thinker list as creation numbers: `P_AddThinker` appends, so it runs
/// strictly from the oldest thinker to the newest.
pub open spec fn oldest_first(s: Seq<int>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] < s[j]
}

/// `P_AddThinker`: a thinker that takes the next number goes last, whether it
/// is an actor or a mover, and the list stays oldest first.
proof fn lemma_add_thinker_keeps_order(s: Seq<int>, next: int)
    requires
        oldest_first(s),
        forall|i: int| 0 <= i < s.len() ==> s[i] < next,
    ensures
        oldest_first(s.push(next)),
        forall|i: int| 0 <= i < s.push(next).len() ==> s.push(next)[i] < next + 1,
{
}

/// `P_RemoveThinker`: removing a thinker keeps the others in order.
proof fn lemma_remove_thinker_keeps_order(s: Seq<int>, k: int)
    requires
        oldest_first(s),
        0 <= k < s.len(),
    ensures
        oldest_first(s.remove(k)),
{
    let t = s.remove(k);
    assert forall|i: int, j: int| 0 <= i < j < t.len() implies t[i] < t[j] by {
        let si = if i < k { i } else { i + 1 };
        let sj = if j < k { j } else { j + 1 };
        assert(t[i] == s[si] && t[j] == s[sj]);
    }
}

/// Two oldest-first lists with the same thinkers are the same list. So the
/// actors and the four mover lists, merged and sorted by number, are exactly
/// vanilla's thinker list.
proof fn lemma_thinker_order_unique(a: Seq<int>, b: Seq<int>)
    requires
        oldest_first(a),
        oldest_first(b),
        a.len() == b.len(),
        forall|x: int| a.contains(x) <==> b.contains(x),
    ensures
        a == b,
{
    let na = a.map_values(|x: int| -x);
    let nb = b.map_values(|x: int| -x);
    assert forall|x: int| na.contains(x) <==> nb.contains(x) by {
        if na.contains(x) {
            let k = choose|k: int| 0 <= k < na.len() && na[k] == x;
            assert(a[k] == -x);
            assert(b.contains(-x));
            let m = choose|m: int| 0 <= m < b.len() && b[m] == -x;
            assert(nb[m] == x);
        }
        if nb.contains(x) {
            let k = choose|k: int| 0 <= k < nb.len() && nb[k] == x;
            assert(b[k] == -x);
            assert(a.contains(-x));
            let m = choose|m: int| 0 <= m < a.len() && a[m] == -x;
            assert(na[m] == x);
        }
    }
    lemma_newest_first_unique(na, nb);
    assert forall|i: int| 0 <= i < a.len() implies a[i] == b[i] by {
        assert(na[i] == nb[i]);
    }
    assert(a =~= b);
}

// ---------------------------------------------------------------------------
// sector->specialdata: one mover per sector (SectorMovers::sector_has_mover)
// ---------------------------------------------------------------------------

/// Starting a mover on sector `s` when the sectors in `owned` have one: the
/// `if (sec->specialdata) continue;` of every tagged `EV_*` function.
pub open spec fn start_mover(owned: Seq<int>, s: int) -> Seq<int> {
    if owned.contains(s) { owned } else { owned.push(s) }
}

/// No sector ever gets a second mover, and the sector has one afterwards.
proof fn lemma_one_mover_per_sector(owned: Seq<int>, s: int)
    requires
        owned.no_duplicates(),
    ensures
        start_mover(owned, s).no_duplicates(),
        start_mover(owned, s).contains(s),
{
    if !owned.contains(s) {
        let t = owned.push(s);
        assert(t[owned.len() as int] == s);
        assert forall|i: int, j: int| 0 <= i < t.len() && 0 <= j < t.len() && i != j implies t[i]
            != t[j] by {
            if i < owned.len() {
                assert(owned.contains(owned[i]));
            }
            if j < owned.len() {
                assert(owned.contains(owned[j]));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// doors.rs: using a moving raise door (EV_VerticalDoor), and special 14
// ---------------------------------------------------------------------------

/// `vldoor_t::direction`: -1 down, 0 waiting, 1 up, 2 initial wait.
pub open spec fn use_door(direction: int, is_player: bool) -> int {
    if direction == -1 {
        1
    } else if is_player {
        -1
    } else {
        direction
    }
}

/// A player's use always turns the door round: open, opening and waiting
/// doors close, a closing door opens, and a second use undoes the first.
/// A monster's use never closes a door.
proof fn lemma_using_a_door(direction: int)
    requires
        -1 <= direction <= 2,
    ensures
        use_door(direction, true) != direction,
        direction >= 0 ==> use_door(direction, true) == -1,
        use_door(use_door(direction, true), true) == -use_door(direction, true),
        use_door(direction, false) >= 0,
{
}

/// A sector special 14 door stays shut for five minutes to the tic: its
/// countdown of `5 * 60 * 35` first reaches 0 on tic 10,500.
proof fn lemma_special_14_opens_after_five_minutes(n: nat)
    requires
        1 <= n <= 10500,
    ensures
        (5 * 60 * 35 - n == 0) <==> (n == 10500),
        5 * 60 * 35 - n >= 0,
{
}

// ---------------------------------------------------------------------------
// floors.rs: lowerAndChange and donutRaise change the floor on arrival
// ---------------------------------------------------------------------------

/// The flat of a floor moving `h -> dest` after `n` tics: `T_MoveFloor` sets
/// the new one only when `T_MovePlane` returns `pastdest`.
pub open spec fn flat_after(h: int, speed: int, dest: int, old: int, new: int, n: nat) -> int
    decreases n,
{
    if n == 0 {
        old
    } else if plane_step_down(h, speed, dest).1 {
        new
    } else {
        flat_after(plane_step_down(h, speed, dest).0, speed, dest, old, new, (n - 1) as nat)
    }
}

/// The floor keeps its old flat on every tic before the one that arrives,
/// and has the new one from then on.
proof fn lemma_flat_changes_on_arrival(h: int, speed: int, dest: int, old: int, new: int, n: nat)
    requires
        speed > 0,
        h >= dest,
    ensures
        n < steps_to_pastdest(h, speed, dest) ==> flat_after(h, speed, dest, old, new, n) == old,
        n >= steps_to_pastdest(h, speed, dest) ==> flat_after(h, speed, dest, old, new, n) == new,
    decreases n,
{
    lemma_steps_positive(h, speed, dest);
    if n > 0 && h - speed >= dest {
        lemma_flat_changes_on_arrival(h - speed, speed, dest, old, new, (n - 1) as nat);
    }
}

proof fn lemma_steps_positive(h: int, speed: int, dest: int)
    ensures
        steps_to_pastdest(h, speed, dest) >= 1,
    decreases h - dest + 1,
{
    if speed > 0 && h >= dest && h - speed >= dest {
        lemma_steps_positive(h - speed, speed, dest);
    }
}

// ---------------------------------------------------------------------------
// The status bar face (face.rs, vanilla ST_updateFaceWidget)
// ---------------------------------------------------------------------------

/// `ST_calcPainOffset`: `ST_FACESTRIDE * (((100-health)*ST_NUMPAINFACES)/101)`.
pub open spec fn pain_offset(health: int) -> int {
    let h = if health > 100 { 100 } else if health < 0 { 0 } else { health };
    8 * (((100 - h) * 5) / 101)
}

/// Any face of a pain row (offset below `ST_FACESTRIDE`) is one of the first
/// 40 entries of `FACE_PATCHES`, so with the god (40) and dead (41) faces the
/// table read in `patch_name` never panics.
proof fn lemma_face_index_in_bounds(health: int, offset: int)
    requires
        0 <= offset < 8,
    ensures
        0 <= pain_offset(health) + offset < 40,
        pain_offset(health) % 8 == 0,
{
    let h = if health > 100 { 100 } else if health < 0 { 0 } else { health };
    let tier = ((100 - h) * 5) / 101;
    assert(0 <= tier <= 4) by (nonlinear_arith)
        requires
            0 <= h <= 100,
            tier == ((100 - h) * 5) / 101,
    ;
}

/// A worse row never shows for better health.
proof fn lemma_pain_offset_antitone(a: int, b: int)
    requires
        a <= b,
    ensures
        pain_offset(a) >= pain_offset(b),
{
}

/// A face goes up only when no face of the same or higher priority is up
/// (`if (priority < p)`), or when its time ran out.
pub open spec fn face_may_change(current: int, count: int, event: int) -> bool {
    current < event || count == 0
}

/// The dead face (priority 9) beats every other face, and nothing but the
/// timer ends it.
proof fn lemma_dead_face_wins(current: int, count: int, event: int)
    requires
        0 <= current < 9,
        0 <= event <= 9,
        count > 0,
    ensures
        face_may_change(current, count, 9),
        !face_may_change(9, count, event),
{
}

/// `wipe_initMelt` draws 320 bytes: `MRandom::skip_melt` adds 320 mod 256.
proof fn lemma_melt_draws(index: int)
    requires
        0 <= index < 256,
    ensures
        (index + 320) % 256 == (index + 64) % 256,
{
}

/// `screen_palette::step`: `(count + 7) >> 3`, held below `palettes`.
pub open spec fn palette_step(count: int, palettes: int) -> int {
    let step = (count + 7) / 8;
    if step < palettes { step } else { palettes - 1 }
}

/// A damage tint is one of the 8 red palettes (1 to 8) and a pickup tint one
/// of the 4 gold ones (9 to 12). Neither runs into the next color's palettes,
/// and any count but 0 shows.
proof fn lemma_palette_step(count: int)
    requires
        0 < count,
    ensures
        2 <= 1 + palette_step(count, 8) <= 8,
        10 <= 9 + palette_step(count, 4) <= 12,
{
}

/// A fading tint only ever gets paler.
proof fn lemma_palette_step_monotone(a: int, b: int, palettes: int)
    requires
        0 <= a <= b,
        0 < palettes,
    ensures
        palette_step(a, palettes) <= palette_step(b, palettes),
{
}

/// `wipe::next_offset`: a melt column's start, from its neighbor's and a
/// random byte.
pub open spec fn melt_offset(neighbor: int, random: int) -> int {
    let r = neighbor + random % 3 - 1;
    if r > 0 { 0 } else if r < -15 { -15 } else { r }
}

/// Every column starts 0 to 15 tics late and within a tic of its neighbor.
proof fn lemma_melt_offset(neighbor: int, random: int)
    requires
        -15 <= neighbor <= 0,
        0 <= random < 256,
    ensures
        -15 <= melt_offset(neighbor, random) <= 0,
        -1 <= melt_offset(neighbor, random) - neighbor <= 1,
{
}

/// `wipe::slide`: one tic of one column of a 200-row screen.
pub open spec fn melt_slide(y: int) -> int {
    if y < 0 {
        y + 1
    } else {
        let to = y + if y < 16 { y + 1 } else { 8 };
        if to < 200 { to } else { 200 }
    }
}

pub open spec fn melt_after(y: int, tics: nat) -> int
    decreases tics,
{
    if tics == 0 { y } else { melt_after(if y < 200 { melt_slide(y) } else { y }, (tics - 1) as nat) }
}

/// A column that has not arrived moves down every tic and stays on the
/// screen, so `render` reads no row past the end.
proof fn lemma_melt_slide(y: int)
    requires
        -15 <= y < 200,
    ensures
        y < melt_slide(y) <= 200,
{
}

/// The melt ends: at most 215 tics after it started every column is down.
/// (In fact 42 are enough; the tests count them.)
proof fn lemma_melt_ends(y: int, tics: nat)
    requires
        -15 <= y <= 200,
        tics >= 200 - y,
    ensures
        melt_after(y, tics) == 200,
    decreases tics,
{
    if tics > 0 {
        if y < 200 {
            lemma_melt_slide(y);
            lemma_melt_ends(melt_slide(y), (tics - 1) as nat);
        } else {
            lemma_melt_ends(y, (tics - 1) as nat);
        }
    }
}

// ---------------------------------------------------------------------------
// switch.rs: P_ChangeSwitchTexture, P_StartButton and P_UpdateSpecials
// ---------------------------------------------------------------------------

/// `switchlist[i ^ 1]`: the other texture of a pair.
pub open spec fn switch_opposite(i: int) -> int {
    if i % 2 == 0 {
        i + 1
    } else {
        i - 1
    }
}

/// Flipping stays inside the pair and undoes itself, so an even number of
/// pellets leaves a repeatable gun switch as it was.
proof fn lemma_switch_flip_is_an_involution(i: int, pairs: int)
    requires
        0 <= i < 2 * pairs,
    ensures
        0 <= switch_opposite(i) < 2 * pairs,
        switch_opposite(i) != i,
        switch_opposite(i) / 2 == i / 2,
        switch_opposite(switch_opposite(i)) == i,
{
}

/// The timer of a button after `n` runs of `P_UpdateSpecials`; 0 is a free slot.
pub open spec fn button_timer(start: int, n: nat) -> int
    decreases n,
{
    if n == 0 {
        start
    } else {
        let t = button_timer(start, (n - 1) as nat);
        if t > 0 {
            t - 1
        } else {
            0
        }
    }
}

/// A button (`BUTTONTIME` = 35) stays in for exactly 35 runs and its slot is
/// free from then on.
proof fn lemma_button_pops_after_buttontime(n: nat)
    ensures
        n < 35 ==> button_timer(35, n) == 35 - n,
        n >= 35 ==> button_timer(35, n) == 0,
    decreases n,
{
    if n > 0 {
        lemma_button_pops_after_buttontime((n - 1) as nat);
    }
}

/// No line is pressed in twice.
pub open spec fn one_button_per_line(lines: Seq<int>) -> bool {
    forall|i: int, j: int| 0 <= i < j < lines.len() ==> lines[i] != lines[j]
}

/// `P_StartButton`: a line that is already pressed in gets no second button.
pub open spec fn start_button(lines: Seq<int>, line: int) -> Seq<int> {
    if lines.contains(line) {
        lines
    } else {
        lines.push(line)
    }
}

/// Starting a button keeps one per line, so no switch is flipped back twice.
proof fn lemma_one_button_per_line(lines: Seq<int>, line: int)
    requires
        one_button_per_line(lines),
    ensures
        one_button_per_line(start_button(lines, line)),
        start_button(lines, line).contains(line),
{
    if !lines.contains(line) {
        let after = lines.push(line);
        assert(after[lines.len() as int] == line);
        assert forall|i: int, j: int| 0 <= i < j < after.len() implies after[i] != after[j] by {
            if j == lines.len() {
                assert(lines[i] == after[i]);
                assert(lines.contains(lines[i]));
            }
        }
    }
}

} // verus!
