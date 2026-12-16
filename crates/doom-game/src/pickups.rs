//! Item pickup system -- `p_check_pickups` and `p_touch_special_thing`.
//!
//! Called each tic to check whether the player has walked over any
//! `MF_SPECIAL` actor.  If so, the item's effect is applied and the
//! actor is removed from the slab (consumed).
//!
//! Items that cannot be picked up (e.g. health when already full) are
//! left in the world -- `p_touch_special_thing` returns `false`.

use crate::mobj::{MobjHandle, flags};
use crate::player::{self, powers};
use crate::prelude::*;
use crate::sound_prop::PickupClass;
use crate::spawn::Skill;
use crate::state::GameState;
use doom_types::Fixed16_16;
use doom_types::limits::NUM_AMMO;
use doom_types::mobj_kind::MobjKind;
use doom_types::weapons::AmmoType;
use doom_types::weapons::WeaponType;

// ---------------------------------------------------------------------------
// Power-up duration constants (in tics, 35 tics = 1 second)
// ---------------------------------------------------------------------------

/// Vanilla `INVULNTICS` (30 seconds).
const INVULN_TICS: u32 = 30 * 35;

/// Vanilla `INVISTICS` (60 seconds).
const INVIS_TICS: u32 = 60 * 35;

/// Vanilla `IRONTICS` (60 seconds).
const IRONFEET_TICS: u32 = 60 * 35;

/// Vanilla `INFRATICS` (120 seconds).
const INFRARED_TICS: u32 = 120 * 35;

/// Vanilla `BONUSADD`: palette flash tics added per pickup.
const BONUS_ADD: u32 = 6;

/// Vanilla `MAXHEALTH`: the cap for stimpacks, medikits and berserk. Unlike
/// the health bonus cap this one is not `DeHackEd`-patchable.
const MAXHEALTH: i32 = 100;

/// Vanilla `am_noammo`.
const AM_NOAMMO: usize = 5;

// ---------------------------------------------------------------------------
// DoomEd type -> MobjKind mapping
// ---------------------------------------------------------------------------

/// Map a `DoomEd` thing type number to a `MobjKind`.
///
/// Player 1's start (type 1) maps to [`MobjKind::Player`]; every other number
/// is looked up in vanilla `mobjinfo[]` the way `P_SpawnMapThing` does.
/// Returns `None` for numbers no `mobjinfo` entry places.
#[must_use]
pub fn doomed_type_to_kind(doomed_type: u16) -> Option<MobjKind> {
    if doomed_type == 1 {
        return Some(MobjKind::Player);
    }
    crate::mobjinfo::kind_for_doomednum(doomed_type)
}

/// Reverse of [`doomed_type_to_kind`]: the `DoomEd` type number that places
/// `kind` in a map.
///
/// Returns `None` for kinds that are never placed in maps (projectiles,
/// visual effects).
#[must_use]
pub fn kind_to_doomed_type(kind: MobjKind) -> Option<u16> {
    if kind == MobjKind::Player {
        return Some(1);
    }
    u16::try_from(crate::tables::mobjinfo()[kind as usize].doomednum).ok()
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Check every `MF_SPECIAL` actor in the slab.
///
/// If the player's AABB overlaps it, attempt to pick it up.
/// Items that are successfully picked up are freed (consumed).
/// Items that cannot be picked up (e.g. health at max) are left in place.
/// Dead players cannot pick up items.
///
/// Avoids intermediate `.collect::<Vec<_>>()` by processing generations directly.
pub fn p_check_pickups(gs: &mut GameState) {
    let Some((x, y)) = gs.mobjslab.get(gs.player.handle).map(|mo| (mo.x, mo.y)) else {
        return;
    };
    p_touch_specials_at(gs, x, y);
}

/// The `MF_SPECIAL` branch of vanilla `PIT_CheckThing` for the player's
/// `P_CheckPosition` at `(x, y)`: every item whose box overlaps the player's
/// box there is passed to `P_TouchSpecialThing`, which samples the player's
/// CURRENT `z` (the attempted position is not committed yet).
///
/// Vanilla runs this from every `P_CheckPosition` of a mover with
/// `MF_PICKUP` — each `P_TryMove` step of `P_XYMovement` and `P_SlideMove`,
/// blocked or not, and the height clip of `P_ChangeSector` — so the player
/// thinker calls it at each probed position, in probe order. A dead player
/// touches nothing (`P_TouchSpecialThing`: "can happen with a sliding player
/// corpse"). Items picked up are freed.
pub fn p_touch_specials_at(gs: &mut GameState, x: Fixed16_16, y: Fixed16_16) {
    if gs.player.is_dead() {
        return;
    }
    let player = gs.player.handle;
    let Some(mo) = gs.mobjslab.get(player) else {
        return;
    };
    if mo.flags & flags::MF_PICKUP == 0 {
        return;
    }
    for handle in check_thing_touches(&gs.mobjslab, player, mo.radius, x, y) {
        if p_touch_special_thing(gs, handle) {
            // Item was picked up: free (consume) the actor.
            gs.mobjslab.free(handle);
        }
    }
}

/// The specials vanilla `PIT_CheckThing` touches for `mover` (box half-width
/// `radius`) probing `(x, y)`, in order.
///
/// `P_CheckPosition` walks the blockmap cells under the box widened by
/// `MAXRADIUS`, column by column (`x` outer, `y` inner), each cell's thing
/// list from its head, and stops at the first overlapping `MF_SOLID` thing:
/// specials past it are not touched (a dying imp still solid beside a bonus
/// shields it, DEMO1/E1M5 leveltime 268). Overlap is the fixed-point
/// `abs(thing->x - tmx) < thing->radius + tmthing->radius` on both axes —
/// truncating to whole units shifts boundary pickups by a tic. Without a
/// blockmap (unit tests) every slot is visited in slab order.
fn check_thing_touches(
    slab: &crate::mobj::MobjSlab,
    mover: MobjHandle,
    radius: Fixed16_16,
    x: Fixed16_16,
    y: Fixed16_16,
) -> Vec<MobjHandle> {
    /// Vanilla `MAXRADIUS`.
    const MAXRADIUS: i32 = 32 << 16;
    /// Vanilla `MAPBLOCKSHIFT`.
    const MAPBLOCKSHIFT: u32 = 16 + 7;

    let mut order: Vec<MobjHandle> = Vec::new();
    if slab.bmap_width() > 0 && slab.bmap_height() > 0 {
        let (orgx, orgy) = (slab.bmap_orgx(), slab.bmap_orgy());
        let cell = |v: i32| v >> MAPBLOCKSHIFT;
        let xl = cell(
            (x - radius)
                .raw()
                .wrapping_sub(orgx)
                .wrapping_sub(MAXRADIUS),
        );
        let xh = cell(
            (x + radius)
                .raw()
                .wrapping_sub(orgx)
                .wrapping_add(MAXRADIUS),
        );
        let yl = cell(
            (y - radius)
                .raw()
                .wrapping_sub(orgy)
                .wrapping_sub(MAXRADIUS),
        );
        let yh = cell(
            (y + radius)
                .raw()
                .wrapping_sub(orgy)
                .wrapping_add(MAXRADIUS),
        );
        for bx in xl..=xh {
            for by in yl..=yh {
                let mut h = slab.block_things_head(bx, by);
                while let Some(t) = slab.get(h) {
                    order.push(h);
                    h = t.bnext;
                }
            }
        }
    } else {
        order.extend((0..slab.slot_count()).filter_map(|i| slab.handle_at(i)));
    }

    let mut touched = Vec::new();
    for handle in order {
        let Some(t) = slab.get(handle) else {
            continue;
        };
        if t.flags & (flags::MF_SOLID | flags::MF_SPECIAL | flags::MF_SHOOTABLE) == 0 {
            continue;
        }
        let blockdist = t.radius + radius;
        if (t.x - x).abs() >= blockdist || (t.y - y).abs() >= blockdist || handle == mover {
            continue;
        }
        if t.flags & flags::MF_SPECIAL != 0 {
            touched.push(handle);
        }
        if t.flags & flags::MF_SOLID != 0 {
            break;
        }
    }
    touched
}

/// Vanilla `P_TouchSpecialThing` (`p_inter.c`): called when the player
/// overlaps an `MF_SPECIAL` item.
///
/// The item is identified by the sprite of its current state, exactly as
/// vanilla does, so a `DeHackEd` patch that gives a thing another item's
/// sprite also gives it that item's pickup. Amounts come from the live
/// `clipammo[]`, `maxammo[]`, `weaponinfo[]` and Misc tables.
///
/// Returns `true` if the item was picked up (caller should remove it).
/// Returns `false` if the item cannot be picked up right now (e.g. health
/// when already at max) -- the item stays in the world.
pub fn p_touch_special_thing(gs: &mut GameState, item_handle: MobjHandle) -> bool {
    use crate::states::sprite_names as spr;

    let Some(mo) = gs.mobjslab.get(item_handle) else {
        return false;
    };
    let special_z = mo.z;
    let special_flags = mo.flags;
    let sprite = crate::tables::states()
        .get(mo.state.0 as usize)
        .map_or(u16::MAX, |st| st.sprite);
    let dropped = special_flags & flags::MF_DROPPED != 0;

    // Vanilla `P_TouchSpecialThing` begins with a Z-reach gate:
    //   delta = special->z - toucher->z;
    //   if (delta > toucher->height || delta < -8*FRACUNIT) return; // out of reach
    // Items well above the toucher, or more than 8 units below its feet, are
    // "out of reach" and cannot be collected. On descending stairs the player
    // reaches a low item only once it is within this window, so the pickup tic
    // matches vanilla (e.g. DEMO3/E1M7 health bonus at z=24 collected at
    // leveltime 530, not earlier).
    if let Some(toucher) = gs.mobjslab.get(gs.player.handle) {
        let delta = special_z - toucher.z;
        if delta > toucher.height || delta < doom_types::Fixed16_16::from_int(-8) {
            return false;
        }
        // "Dead thing touching. Can happen with a sliding player corpse."
        if toucher.health <= 0 {
            return false;
        }
    }

    let misc = *crate::tables::misc();
    // Vanilla only announces a key the player did not have yet.
    let had_key = key_for_sprite(sprite).is_some_and(|key| gs.player.has_key(key));
    let mut class = PickupClass::Item;
    let picked_up = match sprite {
        // ---- Armor ----
        spr::SPR_ARM1 => give_armor(gs, misc.green_armor_class),
        spr::SPR_ARM2 => give_armor(gs, misc.blue_armor_class),

        // ---- Bonus items ----
        spr::SPR_BON1 => {
            // Can go over 100%, up to `Max Health`.
            let health = gs.player.health().saturating_add(1);
            gs.set_player_health_capped(health, misc.max_health);
            true
        }
        spr::SPR_BON2 => {
            // Can go over 100%, up to `Max Armor`. The helmet always gives
            // class 1 when the player has none.
            let armor = gs.player.armor().saturating_add(1).min(misc.max_armor);
            let armor_type = gs.player.armor_type.max(1);
            gs.player.set_armor(armor, armor_type);
            true
        }
        spr::SPR_SOUL => {
            let health = gs.player.health().saturating_add(misc.soulsphere_health);
            gs.set_player_health_capped(health, misc.max_soulsphere);
            class = PickupClass::Powerup;
            true
        }
        spr::SPR_MEGA => {
            if !gs.edition.is_commercial() {
                return false;
            }
            gs.set_player_health_capped(misc.megasphere_health, misc.megasphere_health);
            // Always armor class 2: DeHackEd only changes the MegaArmor.
            give_armor(gs, 2);
            class = PickupClass::Powerup;
            true
        }

        // ---- Keys ----
        spr::SPR_BKEY => give_card(gs, player::KEY_BLUE_CARD),
        spr::SPR_YKEY => give_card(gs, player::KEY_YELLOW_CARD),
        spr::SPR_RKEY => give_card(gs, player::KEY_RED_CARD),
        spr::SPR_BSKU => give_card(gs, player::KEY_BLUE_SKULL),
        spr::SPR_YSKU => give_card(gs, player::KEY_YELLOW_SKULL),
        spr::SPR_RSKU => give_card(gs, player::KEY_RED_SKULL),

        // ---- Medikits, heals ----
        spr::SPR_STIM => give_body(gs, 10),
        spr::SPR_MEDI => give_body(gs, 25),

        // ---- Power-ups ----
        spr::SPR_PINV | spr::SPR_PINS | spr::SPR_SUIT | spr::SPR_PMAP | spr::SPR_PVIS => {
            let power = match sprite {
                spr::SPR_PINV => powers::PW_INVULNERABILITY,
                spr::SPR_PINS => powers::PW_INVISIBILITY,
                spr::SPR_SUIT => powers::PW_IRONFEET,
                spr::SPR_PMAP => powers::PW_ALLMAP,
                _ => powers::PW_INFRARED,
            };
            class = PickupClass::Powerup;
            give_power(gs, power)
        }
        spr::SPR_PSTR => {
            give_power(gs, powers::PW_STRENGTH);
            if gs.player.weapon != WeaponType::Fist {
                gs.player.pending_weapon = Some(WeaponType::Fist);
            }
            class = PickupClass::Powerup;
            true
        }

        // ---- Ammo ----
        spr::SPR_CLIP => give_ammo(gs, AmmoType::Bullets as usize, i32::from(!dropped)),
        spr::SPR_AMMO => give_ammo(gs, AmmoType::Bullets as usize, 5),
        spr::SPR_ROCK => give_ammo(gs, AmmoType::Rockets as usize, 1),
        spr::SPR_BROK => give_ammo(gs, AmmoType::Rockets as usize, 5),
        spr::SPR_CELL => give_ammo(gs, AmmoType::Cells as usize, 1),
        spr::SPR_CELP => give_ammo(gs, AmmoType::Cells as usize, 5),
        spr::SPR_SHEL => give_ammo(gs, AmmoType::Shells as usize, 1),
        spr::SPR_SBOX => give_ammo(gs, AmmoType::Shells as usize, 5),
        spr::SPR_BPAK => {
            if !gs.player.backpack {
                for max in &mut gs.player.max_ammo {
                    *max = max.saturating_mul(2);
                }
                gs.player.backpack = true;
            }
            for ammo in 0..NUM_AMMO {
                give_ammo(gs, ammo, 1);
            }
            true
        }

        // ---- Weapons ----
        spr::SPR_BFUG
        | spr::SPR_MGUN
        | spr::SPR_CSAW
        | spr::SPR_LAUN
        | spr::SPR_PLAS
        | spr::SPR_SHOT
        | spr::SPR_SGN2 => {
            let (weapon, honours_dropped) = match sprite {
                spr::SPR_BFUG => (WeaponType::Bfg, false),
                spr::SPR_MGUN => (WeaponType::Chaingun, true),
                spr::SPR_CSAW => (WeaponType::Chainsaw, false),
                spr::SPR_LAUN => (WeaponType::RocketLauncher, false),
                spr::SPR_PLAS => (WeaponType::PlasmaRifle, false),
                spr::SPR_SHOT => (WeaponType::Shotgun, true),
                _ => (WeaponType::SuperShotgun, true),
            };
            class = PickupClass::Weapon;
            give_weapon(gs, weapon, honours_dropped && dropped)
        }

        // Vanilla stops with "P_SpecialThing: Unknown gettable thing"; here the
        // item simply stays put.
        _ => false,
    };

    if !picked_up {
        return false;
    }
    if let Some(msg) = pickup_message(sprite, had_key, gs.player.health()) {
        gs.player.message = Some(alloc::borrow::Cow::Borrowed(crate::tables::deh_string(msg)));
    }

    // Vanilla `P_TouchSpecialThing` does `player->itemcount++` for MF_COUNTITEM
    // pickups, so the collected total lives on the player (matching `kill_count`
    // and `secret_count`, and what the intermission / verify log read).
    if special_flags & flags::MF_COUNTITEM != 0 {
        gs.player.item_count += 1;
    }
    #[cfg(feature = "telemetry")]
    if let Some(mo) = gs.mobjslab.get(item_handle) {
        let name = format!("{:?}", mo.kind);
        gs.telemetry.record(
            gs.tic_num,
            mo.x.to_int(),
            mo.y.to_int(),
            crate::telemetry::TelemetryKind::ItemPickup(name),
        );
    }
    gs.player.bonus_count = gs.player.bonus_count.saturating_add(BONUS_ADD);

    // Pickup jingle: sfx_itemup, sfx_wpnup or sfx_getpow, as vanilla picks it.
    if let Some(mo) = gs.mobjslab.get(item_handle) {
        let (ix, iy) = (mo.x, mo.y);
        gs.sound
            .sound_queue
            .push(crate::state::SoundRequest::ItemPickup(class, ix, iy));
    }

    true
}

/// The key bit a key sprite gives, if `sprite` is a key.
const fn key_for_sprite(sprite: u16) -> Option<u8> {
    use crate::states::sprite_names as spr;
    match sprite {
        spr::SPR_BKEY => Some(player::KEY_BLUE_CARD),
        spr::SPR_YKEY => Some(player::KEY_YELLOW_CARD),
        spr::SPR_RKEY => Some(player::KEY_RED_CARD),
        spr::SPR_BSKU => Some(player::KEY_BLUE_SKULL),
        spr::SPR_YSKU => Some(player::KEY_YELLOW_SKULL),
        spr::SPR_RSKU => Some(player::KEY_RED_SKULL),
        _ => None,
    }
}

/// The vanilla `player->message` for a pickup of `sprite`, before
/// `DEH_String`. `had_key` is whether the player owned the key before this
/// pickup; `health` is the health after it.
///
/// The medikit keeps vanilla's bug: it tests `health < 25` after healing, so
/// `GOTMEDINEED` never shows.
const fn pickup_message(sprite: u16, had_key: bool, health: i32) -> Option<&'static str> {
    use crate::states::sprite_names as spr;
    use crate::strings as s;
    Some(match sprite {
        spr::SPR_ARM1 => s::GOTARMOR,
        spr::SPR_ARM2 => s::GOTMEGA,
        spr::SPR_BON1 => s::GOTHTHBONUS,
        spr::SPR_BON2 => s::GOTARMBONUS,
        spr::SPR_SOUL => s::GOTSUPER,
        spr::SPR_MEGA => s::GOTMSPHERE,
        spr::SPR_BKEY
        | spr::SPR_YKEY
        | spr::SPR_RKEY
        | spr::SPR_BSKU
        | spr::SPR_YSKU
        | spr::SPR_RSKU
            if had_key =>
        {
            return None;
        }
        spr::SPR_BKEY => s::GOTBLUECARD,
        spr::SPR_YKEY => s::GOTYELWCARD,
        spr::SPR_RKEY => s::GOTREDCARD,
        spr::SPR_BSKU => s::GOTBLUESKUL,
        spr::SPR_YSKU => s::GOTYELWSKUL,
        spr::SPR_RSKU => s::GOTREDSKULL,
        spr::SPR_STIM => s::GOTSTIM,
        spr::SPR_MEDI if health < 25 => s::GOTMEDINEED,
        spr::SPR_MEDI => s::GOTMEDIKIT,
        spr::SPR_PINV => s::GOTINVUL,
        spr::SPR_PSTR => s::GOTBERSERK,
        spr::SPR_PINS => s::GOTINVIS,
        spr::SPR_SUIT => s::GOTSUIT,
        spr::SPR_PMAP => s::GOTMAP,
        spr::SPR_PVIS => s::GOTVISOR,
        spr::SPR_CLIP => s::GOTCLIP,
        spr::SPR_AMMO => s::GOTCLIPBOX,
        spr::SPR_ROCK => s::GOTROCKET,
        spr::SPR_BROK => s::GOTROCKBOX,
        spr::SPR_CELL => s::GOTCELL,
        spr::SPR_CELP => s::GOTCELLBOX,
        spr::SPR_SHEL => s::GOTSHELLS,
        spr::SPR_SBOX => s::GOTSHELLBOX,
        spr::SPR_BPAK => s::GOTBACKPACK,
        spr::SPR_BFUG => s::GOTBFG9000,
        spr::SPR_MGUN => s::GOTCHAINGUN,
        spr::SPR_CSAW => s::GOTCHAINSAW,
        spr::SPR_LAUN => s::GOTLAUNCHER,
        spr::SPR_PLAS => s::GOTPLASMA,
        spr::SPR_SHOT => s::GOTSHOTGUN,
        spr::SPR_SGN2 => s::GOTSHOTGUN2,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Helpers (vanilla P_Give*)
// ---------------------------------------------------------------------------

/// Vanilla `P_GiveAmmo`: `num` is a count of clips from the live
/// `clipammo[]` table (0 means half a clip), doubled on I'm Too Young To Die
/// and Nightmare. Returns `false` when the ammo can't be picked up at all.
fn give_ammo(gs: &mut GameState, ammo: usize, num: i32) -> bool {
    // Vanilla treats am_noammo as "nothing to give" and stops with an error for
    // the other out-of-range types a DeHackEd weapon can carry.
    if ammo == AM_NOAMMO || ammo >= NUM_AMMO {
        return false;
    }
    let clip = crate::tables::clip_ammo()[ammo];
    let mut amount = if num == 0 {
        clip / 2
    } else {
        num.saturating_mul(clip)
    };
    if matches!(gs.skill, Skill::Baby | Skill::Nightmare) {
        amount = amount.saturating_mul(2);
    }
    gs.player
        .give_ammo(ammo, u32::try_from(amount).unwrap_or(0))
}

/// Vanilla `P_GiveWeapon` (single player): one clip of the weapon's live
/// `weaponinfo[]` ammo for a dropped weapon, two for a placed one; the
/// weapon itself if not yet owned. Picked up if either was given.
fn give_weapon(gs: &mut GameState, weapon: WeaponType, dropped: bool) -> bool {
    let ammo = crate::weapon_fire::weapon_ammo(weapon);
    let gave_ammo = ammo != AM_NOAMMO && give_ammo(gs, ammo, if dropped { 1 } else { 2 });
    let gave_weapon = !gs.player.weapons[weapon as usize];
    if gave_weapon {
        gs.player.weapons[weapon as usize] = true;
        gs.player.pending_weapon = Some(weapon);
    }
    gave_weapon || gave_ammo
}

/// Vanilla `P_GiveBody`: heal by `num` up to `MAXHEALTH` (100); refused at
/// or above it.
fn give_body(gs: &mut GameState, num: i32) -> bool {
    if gs.player.health() >= MAXHEALTH {
        return false;
    }
    let health = gs.player.health().saturating_add(num).min(MAXHEALTH);
    gs.set_player_health_capped(health, MAXHEALTH);
    true
}

/// Vanilla `P_GiveArmor`: `class * 100` points, refused when the player
/// already has at least that many.
fn give_armor(gs: &mut GameState, class: i32) -> bool {
    let hits = class.saturating_mul(100);
    if gs.player.armor() >= hits {
        return false;
    }
    gs.player
        .set_armor(hits, u8::try_from(class).unwrap_or(u8::MAX));
    true
}

/// Vanilla `P_GiveCard`. Keys are always picked up in single player.
const fn give_card(gs: &mut GameState, key_bit: u8) -> bool {
    if !gs.player.has_key(key_bit) {
        gs.player.bonus_count = BONUS_ADD;
        gs.player.give_key(key_bit);
    }
    true
}

/// Vanilla `P_GivePower`. Returns `false` only for the computer map when
/// the player already has it.
pub(crate) fn give_power(gs: &mut GameState, power: usize) -> bool {
    match power {
        powers::PW_INVULNERABILITY => gs.player.powers[power] = INVULN_TICS,
        powers::PW_INVISIBILITY => {
            gs.player.powers[power] = INVIS_TICS;
            if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
                mo.flags |= flags::MF_SHADOW;
            }
        }
        powers::PW_INFRARED => gs.player.powers[power] = INFRARED_TICS,
        powers::PW_IRONFEET => gs.player.powers[power] = IRONFEET_TICS,
        powers::PW_STRENGTH => {
            give_body(gs, 100);
            gs.player.powers[power] = 1;
        }
        _ => {
            if gs.player.powers[power] != 0 {
                return false; // already got it
            }
            gs.player.powers[power] = 1;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::{Mobj, flags};
    use crate::player::PlayerState;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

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
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_PICKUP;
        mo.radius = Fixed16_16::from_int(16);
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    /// Spawn a `MF_SPECIAL` item at (x, y) with radius 20.
    fn spawn_item(gs: &mut GameState, kind: MobjKind, x: i32, y: i32) -> MobjHandle {
        let mut mo = Mobj::new(
            kind,
            Fixed16_16::from_int(x),
            Fixed16_16::from_int(y),
            Bam::ZERO,
        );
        mo.flags = flags::MF_SPECIAL;
        mo.radius = Fixed16_16::from_int(20);
        // Pickups are identified by the sprite of the current state.
        mo.state = crate::tables::mobjinfo()[kind as usize].spawn_state;
        gs.mobjslab.alloc(mo)
    }

    // =======================================================================
    // Pickup messages
    // =======================================================================

    #[test]
    fn pickups_set_the_vanilla_player_message() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::GreenArmor, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.message.as_deref(), Some(crate::strings::GOTARMOR));

        let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.message.as_deref(), Some(crate::strings::GOTCLIP));
    }

    #[test]
    fn refused_pickups_leave_the_message_alone() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Medikit, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item), "full health");
        assert_eq!(gs.player.message.as_deref(), None);
    }

    #[test]
    fn medikit_keeps_vanillas_never_shown_low_health_message() {
        let mut gs = make_game_state();
        gs.player.apply_damage(90);
        let item = spawn_item(&mut gs, MobjKind::Medikit, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        // 10 + 25 = 35: vanilla tests `health < 25` after healing.
        assert_eq!(
            gs.player.message.as_deref(),
            Some(crate::strings::GOTMEDIKIT)
        );
        assert_eq!(
            pickup_message(crate::states::sprite_names::SPR_MEDI, false, 24),
            Some(crate::strings::GOTMEDINEED)
        );
    }

    #[test]
    fn a_key_is_announced_only_the_first_time() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::BlueCard, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(
            gs.player.message.as_deref(),
            Some(crate::strings::GOTBLUECARD)
        );
        gs.player.message = None;
        let item = spawn_item(&mut gs, MobjKind::BlueCard, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.message.as_deref(), None);
    }

    #[test]
    fn every_pickup_sprite_has_a_message() {
        use crate::states::sprite_names as spr;
        for sprite in [
            spr::SPR_ARM1,
            spr::SPR_ARM2,
            spr::SPR_BON1,
            spr::SPR_BON2,
            spr::SPR_SOUL,
            spr::SPR_MEGA,
            spr::SPR_BKEY,
            spr::SPR_YKEY,
            spr::SPR_RKEY,
            spr::SPR_BSKU,
            spr::SPR_YSKU,
            spr::SPR_RSKU,
            spr::SPR_STIM,
            spr::SPR_MEDI,
            spr::SPR_PINV,
            spr::SPR_PSTR,
            spr::SPR_PINS,
            spr::SPR_SUIT,
            spr::SPR_PMAP,
            spr::SPR_PVIS,
            spr::SPR_CLIP,
            spr::SPR_AMMO,
            spr::SPR_ROCK,
            spr::SPR_BROK,
            spr::SPR_CELL,
            spr::SPR_CELP,
            spr::SPR_SHEL,
            spr::SPR_SBOX,
            spr::SPR_BPAK,
            spr::SPR_BFUG,
            spr::SPR_MGUN,
            spr::SPR_CSAW,
            spr::SPR_LAUN,
            spr::SPR_PLAS,
            spr::SPR_SHOT,
            spr::SPR_SGN2,
        ] {
            assert!(
                pickup_message(sprite, false, 100).is_some(),
                "sprite {sprite}"
            );
        }
        assert_eq!(pickup_message(spr::SPR_TROO, false, 100), None);
        assert_eq!(pickup_message(spr::SPR_RSKU, true, 100), None);
    }

    // =======================================================================
    // Health pickups
    // =======================================================================

    #[test]
    fn pickup_health_bonus_adds_one() {
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.health(), 50);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 51);
    }

    #[test]
    fn pickup_health_bonus_syncs_player_mobj_health() {
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.health(), 50);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("value must exist in test")
                .health,
            100,
            "setup should start desynced so the pickup path has to repair it"
        );

        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));

        assert_eq!(gs.player.health(), 51);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("value must exist in test")
                .health,
            51,
            "pickup health must sync the live player mobj used by monster AI"
        );
    }

    #[test]
    fn pickup_health_bonus_caps_at_200() {
        let mut gs = make_game_state();
        gs.player.heal_overheal(100, 200); // health = 200
        assert_eq!(gs.player.health(), 200);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item)); // always picks up
        assert_eq!(gs.player.health(), 200); // capped at 200
    }

    #[test]
    fn pickup_stimpack_heals_10() {
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.health(), 50);
        let item = spawn_item(&mut gs, MobjKind::Stimpack, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 60);
    }

    #[test]
    fn pickup_stimpack_skipped_at_full_health() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.health(), 100);
        let item = spawn_item(&mut gs, MobjKind::Stimpack, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item)); // no pickup
    }

    #[test]
    fn pickup_medikit_heals_25hp() {
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.health(), 50);
        let item = spawn_item(&mut gs, MobjKind::Medikit, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 75);
    }

    #[test]
    fn pickup_medikit_skipped_at_full_health() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.health(), 100);
        let item = spawn_item(&mut gs, MobjKind::Medikit, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    #[test]
    fn pickup_soulsphere_overheals_to_200() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.health(), 100);
        let item = spawn_item(&mut gs, MobjKind::Soulsphere, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 200);
    }

    #[test]
    fn pickup_megasphere_full_health_and_armor() {
        let mut gs = make_game_state();
        gs.edition = crate::state::Edition::Commercial;
        let item = spawn_item(&mut gs, MobjKind::Megasphere, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 200);
        assert_eq!(gs.player.armor(), 200);
        assert_eq!(gs.player.armor_type, 2);
    }

    #[test]
    fn pickup_megasphere_is_left_alone_outside_commercial() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Megasphere, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 100);
    }

    #[test]
    fn ammo_is_doubled_on_baby_and_nightmare() {
        for (skill, expected) in [
            (Skill::Baby, 70),
            (Skill::Medium, 60),
            (Skill::Nightmare, 70),
        ] {
            let mut gs = make_game_state();
            gs.skill = skill;
            let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
            assert!(p_touch_special_thing(&mut gs, item));
            assert_eq!(
                gs.player.ammo(AmmoType::Bullets as usize),
                expected,
                "{skill:?}"
            );
        }
    }

    #[test]
    fn dropped_clip_gives_half_a_clip() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        if let Some(mo) = gs.mobjslab.get_mut(item) {
            mo.flags |= flags::MF_DROPPED;
        }
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 55);
    }

    #[test]
    fn owned_weapon_with_full_ammo_is_left_alone() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.set_ammo(AmmoType::Shells as usize, 50);
        let item = spawn_item(&mut gs, MobjKind::Shotgun, 0, 0);
        assert!(
            !p_touch_special_thing(&mut gs, item),
            "P_GiveWeapon gave nothing"
        );
    }

    #[test]
    fn chainsaw_pickup_is_refused_once_owned() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Chainsaw as usize] = true;
        let item = spawn_item(&mut gs, MobjKind::Chainsaw, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    #[test]
    fn invisibility_makes_the_player_a_shadow() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::BlurSphere, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        let shadow = gs
            .mobjslab
            .get(gs.player.handle)
            .is_some_and(|mo| mo.flags & flags::MF_SHADOW != 0);
        assert!(shadow);
    }

    #[test]
    fn allmap_is_refused_when_already_held() {
        let mut gs = make_game_state();
        gs.player.powers[powers::PW_ALLMAP] = 1;
        let item = spawn_item(&mut gs, MobjKind::Allmap, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    #[test]
    fn berserk_heals_only_up_to_100() {
        let mut gs = make_game_state();
        gs.heal_player_overheal(50, 200);
        let item = spawn_item(&mut gs, MobjKind::Berserk, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 150, "P_GiveBody leaves overheal alone");
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Fist));
    }

    #[test]
    fn pickups_add_to_the_bonus_flash() {
        let mut gs = make_game_state();
        gs.player.bonus_count = 3;
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.bonus_count, 9);
    }

    #[test]
    fn dead_toucher_picks_up_nothing() {
        let mut gs = make_game_state();
        if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
            mo.health = 0;
        }
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    #[test]
    fn items_are_identified_by_sprite_not_kind() {
        // A clip whose state shows the stimpack sprite heals like a stimpack.
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        if let Some(mo) = gs.mobjslab.get_mut(item) {
            mo.state = crate::tables::mobjinfo()[MobjKind::Stimpack as usize].spawn_state;
        }
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 60);
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 50);
    }

    // =======================================================================
    // Armor pickups
    // =======================================================================

    #[test]
    fn pickup_armor_bonus_adds_one() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.armor(), 0);
        let item = spawn_item(&mut gs, MobjKind::ArmorBonus, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.armor(), 1);
        assert_eq!(gs.player.armor_type, 1); // auto-set to green
    }

    #[test]
    fn pickup_green_armor() {
        let mut gs = make_game_state();
        assert_eq!(gs.player.armor(), 0);
        let item = spawn_item(&mut gs, MobjKind::GreenArmor, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.armor(), 100);
        assert_eq!(gs.player.armor_type, 1);
    }

    #[test]
    fn pickup_green_armor_skipped_if_blue_armor() {
        let mut gs = make_game_state();
        gs.player.give_armor(200, 2);
        let item = spawn_item(&mut gs, MobjKind::GreenArmor, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item)); // blue armor is better
    }

    #[test]
    fn pickup_blue_armor() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::BlueArmor, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.armor(), 200);
        assert_eq!(gs.player.armor_type, 2);
    }

    #[test]
    fn pickup_blue_armor_skipped_at_200() {
        let mut gs = make_game_state();
        gs.player.give_armor(200, 2);
        let item = spawn_item(&mut gs, MobjKind::BlueArmor, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    // =======================================================================
    // Ammo pickups
    // =======================================================================

    #[test]
    fn pickup_ammo_clip_gives_10_bullets() {
        let mut gs = make_game_state();
        // Drain starting ammo.
        gs.player.use_ammo(AmmoType::Bullets as usize, 50);
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 0);
        let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 10);
    }

    #[test]
    fn pickup_ammo_skipped_at_max() {
        let mut gs = make_game_state();
        gs.player.give_ammo(AmmoType::Bullets as usize, 10_000); // max out
        let item = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        assert!(!p_touch_special_thing(&mut gs, item));
    }

    #[test]
    fn pickup_clip_gives_10_bullets_via_p_check() {
        let mut gs = make_game_state();
        let bullets_before = gs.player.ammo(AmmoType::Bullets as usize);
        spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        p_check_pickups(&mut gs);
        let bullets_after = gs.player.ammo(AmmoType::Bullets as usize);
        assert_eq!(
            bullets_after,
            bullets_before + 10,
            "Clip should give 10 bullets"
        );
    }

    #[test]
    fn pickup_shellbox_gives_20_shells() {
        let mut gs = make_game_state();
        let shells_before = gs.player.ammo(AmmoType::Shells as usize);
        spawn_item(&mut gs, MobjKind::ShellBox, 0, 0);
        p_check_pickups(&mut gs);
        assert_eq!(
            gs.player.ammo(AmmoType::Shells as usize),
            shells_before + 20,
            "ShellBox should give 20 shells"
        );
    }

    #[test]
    fn pickup_cell_gives_20_cells() {
        let mut gs = make_game_state();
        let cells_before = gs.player.ammo(AmmoType::Cells as usize);
        spawn_item(&mut gs, MobjKind::Cell, 0, 0);
        p_check_pickups(&mut gs);
        assert_eq!(
            gs.player.ammo(AmmoType::Cells as usize),
            cells_before + 20,
            "Cell should give 20 cells"
        );
    }

    #[test]
    fn pickup_rocket_ammo_gives_1_rocket() {
        let mut gs = make_game_state();
        let rockets_before = gs.player.ammo(AmmoType::Rockets as usize);
        spawn_item(&mut gs, MobjKind::RocketAmmo, 0, 0);
        p_check_pickups(&mut gs);
        assert_eq!(
            gs.player.ammo(AmmoType::Rockets as usize),
            rockets_before + 1,
            "RocketAmmo should give 1 rocket"
        );
    }

    // =======================================================================
    // Weapon pickups
    // =======================================================================

    #[test]
    fn pickup_weapon_gives_weapon_and_ammo() {
        let mut gs = make_game_state();
        assert!(!gs.player.weapons[WeaponType::Shotgun as usize]);
        let shells_before = gs.player.ammo(AmmoType::Shells as usize);
        let item = spawn_item(&mut gs, MobjKind::Shotgun, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert!(gs.player.weapons[WeaponType::Shotgun as usize]);
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), shells_before + 8);
        assert_eq!(gs.player.weapon, WeaponType::Pistol);
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Shotgun));
    }

    #[test]
    fn pickup_weapon_already_owned_still_gives_ammo() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.weapon = WeaponType::Pistol;
        let shells_before = gs.player.ammo(AmmoType::Shells as usize);
        let item = spawn_item(&mut gs, MobjKind::Shotgun, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), shells_before + 8);
        // Should NOT auto-switch since player already has it.
        assert_eq!(gs.player.weapon, WeaponType::Pistol);
    }

    #[test]
    fn pickup_shotgun_grants_weapon_and_shells() {
        let mut gs = make_game_state();
        assert!(!gs.player.weapons[WeaponType::Shotgun as usize]);
        let shells_before = gs.player.ammo(AmmoType::Shells as usize);
        spawn_item(&mut gs, MobjKind::Shotgun, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.player.weapons[WeaponType::Shotgun as usize],
            "Should have shotgun after pickup"
        );
        assert!(
            gs.player.ammo(AmmoType::Shells as usize) > shells_before,
            "Should have shells after pickup"
        );
    }

    #[test]
    fn pickup_chainsaw() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Chainsaw, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert!(gs.player.weapons[WeaponType::Chainsaw as usize]);
        assert_eq!(gs.player.weapon, WeaponType::Pistol);
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Chainsaw));
    }

    // =======================================================================
    // Key pickups
    // =======================================================================

    #[test]
    fn pickup_blue_card_sets_key_bit() {
        let mut gs = make_game_state();
        assert!(!gs.player.has_key(player::KEY_BLUE_CARD));
        let item = spawn_item(&mut gs, MobjKind::BlueCard, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert!(gs.player.has_key(player::KEY_BLUE_CARD));
    }

    #[test]
    fn pickup_all_keys() {
        let mut gs = make_game_state();
        let keys = [
            (MobjKind::BlueCard, player::KEY_BLUE_CARD),
            (MobjKind::YellowCard, player::KEY_YELLOW_CARD),
            (MobjKind::RedCard, player::KEY_RED_CARD),
            (MobjKind::BlueSkull, player::KEY_BLUE_SKULL),
            (MobjKind::YellowSkull, player::KEY_YELLOW_SKULL),
            (MobjKind::RedSkull, player::KEY_RED_SKULL),
        ];
        for (kind, key_bit) in keys {
            let item = spawn_item(&mut gs, kind, 0, 0);
            assert!(p_touch_special_thing(&mut gs, item));
            assert!(gs.player.has_key(key_bit));
        }
    }

    #[test]
    fn pickup_blue_card_gives_key_via_p_check() {
        let mut gs = make_game_state();
        assert!(!gs.player.has_key(player::KEY_BLUE_CARD));
        spawn_item(&mut gs, MobjKind::BlueCard, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.player.has_key(player::KEY_BLUE_CARD),
            "Player should have blue card after pickup"
        );
    }

    #[test]
    fn pickup_red_skull_gives_key() {
        let mut gs = make_game_state();
        assert!(!gs.player.has_key(player::KEY_RED_SKULL));
        spawn_item(&mut gs, MobjKind::RedSkull, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.player.has_key(player::KEY_RED_SKULL),
            "Player should have red skull after pickup"
        );
    }

    // =======================================================================
    // Power-up pickups
    // =======================================================================

    #[test]
    fn pickup_berserk_heals_and_gives_fist() {
        let mut gs = make_game_state();
        gs.player.apply_damage(60);
        assert_eq!(gs.player.health(), 40);
        let item = spawn_item(&mut gs, MobjKind::Berserk, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.health(), 100);
        assert!(gs.player.weapons[WeaponType::Fist as usize]);
        assert_eq!(gs.player.weapon, WeaponType::Pistol);
        assert_eq!(gs.player.pending_weapon, Some(WeaponType::Fist));
        assert!(gs.player.powers[powers::PW_STRENGTH] > 0);
    }

    #[test]
    fn pickup_invulnerability_sphere() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::InvulnerabilitySphere, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.powers[powers::PW_INVULNERABILITY], INVULN_TICS);
    }

    #[test]
    fn pickup_blur_sphere() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::BlurSphere, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.powers[powers::PW_INVISIBILITY], INVIS_TICS);
    }

    #[test]
    fn pickup_rad_suit() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::RadSuit, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.powers[powers::PW_IRONFEET], IRONFEET_TICS);
    }

    #[test]
    fn pickup_computer_map() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Allmap, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert!(gs.player.powers[powers::PW_ALLMAP] > 0);
    }

    #[test]
    fn pickup_infrared() {
        let mut gs = make_game_state();
        let item = spawn_item(&mut gs, MobjKind::Infrared, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.powers[powers::PW_INFRARED], INFRARED_TICS);
    }

    // =======================================================================
    // Backpack
    // =======================================================================

    #[test]
    fn pickup_backpack_doubles_max_ammo() {
        let mut gs = make_game_state();
        use doom_types::limits::MAX_AMMO;
        let old_max = gs.player.max_ammo[0];
        assert_eq!(old_max, MAX_AMMO[0]);
        let item = spawn_item(&mut gs, MobjKind::Backpack, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.max_ammo[0], old_max * 2);
        assert_eq!(gs.player.max_ammo[1], MAX_AMMO[1] * 2);
        assert_eq!(gs.player.max_ammo[2], MAX_AMMO[2] * 2);
        assert_eq!(gs.player.max_ammo[3], MAX_AMMO[3] * 2);
    }

    #[test]
    fn pickup_backpack_gives_ammo() {
        let mut gs = make_game_state();
        gs.player.use_ammo(AmmoType::Bullets as usize, 50); // drain to 0
        let item = spawn_item(&mut gs, MobjKind::Backpack, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 10);
        assert_eq!(gs.player.ammo(AmmoType::Shells as usize), 4);
        assert_eq!(gs.player.ammo(AmmoType::Cells as usize), 20);
        assert_eq!(gs.player.ammo(AmmoType::Rockets as usize), 1);
    }

    #[test]
    fn pickup_backpack_does_not_triple_max() {
        let mut gs = make_game_state();
        use doom_types::limits::MAX_AMMO;
        // Pick up backpack twice.
        let item1 = spawn_item(&mut gs, MobjKind::Backpack, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item1));
        let item2 = spawn_item(&mut gs, MobjKind::Backpack, 0, 0);
        assert!(p_touch_special_thing(&mut gs, item2));
        // Max should still be 2x, not 4x.
        assert_eq!(gs.player.max_ammo[0], MAX_AMMO[0] * 2);
    }

    // =======================================================================
    // p_check_pickups integration
    // =======================================================================

    #[test]
    fn item_consumed_after_pickup() {
        let mut gs = make_game_state();
        let handle = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.mobjslab.get(handle).is_none(),
            "Item handle should be freed after pickup"
        );
    }

    #[test]
    fn out_of_range_item_not_consumed() {
        let mut gs = make_game_state();
        let handle = spawn_item(&mut gs, MobjKind::Clip, 200, 200);
        p_check_pickups(&mut gs);
        assert!(
            gs.mobjslab.get(handle).is_some(),
            "Out-of-range item should not be consumed"
        );
    }

    #[test]
    fn dead_player_does_not_pick_up() {
        let mut gs = make_game_state();
        gs.player.apply_damage(200);
        assert!(gs.player.is_dead());
        let handle = spawn_item(&mut gs, MobjKind::Clip, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.mobjslab.get(handle).is_some(),
            "Dead player should not consume items"
        );
    }

    #[test]
    fn p_check_pickups_removes_collected_items() {
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.health(), 50);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        p_check_pickups(&mut gs);
        assert!(gs.mobjslab.get(item).is_none(), "item should be removed");
        assert_eq!(gs.player.health(), 51);
    }

    // =======================================================================
    // Z-reach gate (vanilla P_TouchSpecialThing opening check) + item counting
    // =======================================================================

    #[test]
    fn pickup_z_gate_rejects_item_far_below() {
        // Vanilla: delta = special->z - toucher->z;
        //          if (delta < -8*FRACUNIT) return; // out of reach
        // A bonus more than 8 units below the player's feet is unreachable.
        // (DEMO3/E1M7 root: descending stairs onto a low health bonus.)
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        gs.mobjslab.get_mut(item).expect("item exists").z = Fixed16_16::from_int(-16); // delta = -16 < -8
        assert!(
            !p_touch_special_thing(&mut gs, item),
            "item 16u below the player is out of Z-reach"
        );
        assert_eq!(gs.player.health(), 50, "no heal while out of reach");
    }

    #[test]
    fn pickup_z_gate_rejects_item_far_above() {
        // Vanilla: if (delta > toucher->height) return; // out of reach
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        gs.mobjslab.get_mut(item).expect("item exists").z = Fixed16_16::from_int(57); // delta = 57 > height 56
        assert!(
            !p_touch_special_thing(&mut gs, item),
            "item above the player's head is out of Z-reach"
        );
        assert_eq!(gs.player.health(), 50);
    }

    #[test]
    fn pickup_z_gate_accepts_item_at_reach_boundary() {
        // delta == -8*FRACUNIT is still in reach (test is strictly `< -8`).
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        gs.mobjslab.get_mut(item).expect("item exists").z = Fixed16_16::from_int(-8); // delta = -8, not < -8
        assert!(
            p_touch_special_thing(&mut gs, item),
            "item exactly 8u below is still reachable"
        );
        assert_eq!(gs.player.health(), 51);
    }

    #[test]
    fn countitem_pickup_increments_player_item_count() {
        // Vanilla `player->itemcount++` for MF_COUNTITEM pickups -- the collected
        // total lives on the player (what the intermission / verify log read).
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        assert_eq!(gs.player.item_count, 0);
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 0);
        gs.mobjslab.get_mut(item).expect("item exists").flags |= flags::MF_COUNTITEM;
        assert!(p_touch_special_thing(&mut gs, item));
        assert_eq!(
            gs.player.item_count, 1,
            "MF_COUNTITEM pickup must increment player.item_count"
        );
    }

    #[test]
    fn pickup_aabb_compares_in_fixed_point() {
        // Combined radius = player 16 + item 20 = 36. With the player nudged half
        // a unit, the true fixed-point dy to an item at y=36 is 35.5 (< 36, so it
        // collects). Truncating both to whole units gives dy = 36, which fails the
        // strict `< 36` test and would miss the pickup one tic early
        // (DEMO1/DEMO2 boundary health bonuses).
        let mut gs = make_game_state();
        gs.player.apply_damage(50);
        gs.mobjslab
            .get_mut(gs.player.handle)
            .expect("player exists")
            .y = Fixed16_16::from_raw(1 << 15); // 0.5 units
        let item = spawn_item(&mut gs, MobjKind::HealthBonus, 0, 36);
        p_check_pickups(&mut gs);
        assert!(
            gs.mobjslab.get(item).is_none(),
            "fixed-point dy = 35.5 < 36 must collect (not truncate to 36)"
        );
        assert_eq!(gs.player.health(), 51);
    }

    #[test]
    fn unpickable_item_stays_in_world() {
        let mut gs = make_game_state();
        // Player at full health -- stimpack should not be picked up.
        assert_eq!(gs.player.health(), 100);
        let item = spawn_item(&mut gs, MobjKind::Stimpack, 0, 0);
        p_check_pickups(&mut gs);
        assert!(
            gs.mobjslab.get(item).is_some(),
            "Stimpack at full health should stay in world"
        );
    }

    // =======================================================================
    // DoomEd type mapping
    // =======================================================================

    #[test]
    fn doomed_type_maps_health_bonus() {
        assert_eq!(doomed_type_to_kind(2014), Some(MobjKind::HealthBonus));
    }

    #[test]
    fn doomed_type_maps_shotgun() {
        assert_eq!(doomed_type_to_kind(2001), Some(MobjKind::Shotgun));
    }

    #[test]
    fn doomed_type_maps_backpack() {
        assert_eq!(doomed_type_to_kind(8), Some(MobjKind::Backpack));
    }

    #[test]
    fn doomed_type_maps_invulnerability() {
        assert_eq!(
            doomed_type_to_kind(2022),
            Some(MobjKind::InvulnerabilitySphere)
        );
    }

    #[test]
    fn doomed_type_unknown_returns_none() {
        assert_eq!(doomed_type_to_kind(9999), None);
    }

    #[test]
    fn doomed_type_maps_all_keys() {
        assert_eq!(doomed_type_to_kind(5), Some(MobjKind::BlueCard));
        assert_eq!(doomed_type_to_kind(6), Some(MobjKind::YellowCard));
        assert_eq!(doomed_type_to_kind(13), Some(MobjKind::RedCard));
        assert_eq!(doomed_type_to_kind(40), Some(MobjKind::BlueSkull));
        assert_eq!(doomed_type_to_kind(39), Some(MobjKind::YellowSkull));
        assert_eq!(doomed_type_to_kind(38), Some(MobjKind::RedSkull));
    }

    #[test]
    fn doomed_type_maps_all_ammo() {
        assert_eq!(doomed_type_to_kind(2007), Some(MobjKind::Clip));
        assert_eq!(doomed_type_to_kind(2048), Some(MobjKind::ClipBox));
        assert_eq!(doomed_type_to_kind(2008), Some(MobjKind::Shell));
        assert_eq!(doomed_type_to_kind(2049), Some(MobjKind::ShellBox));
        assert_eq!(doomed_type_to_kind(2010), Some(MobjKind::RocketAmmo));
        assert_eq!(doomed_type_to_kind(2046), Some(MobjKind::RocketBox));
        assert_eq!(doomed_type_to_kind(2047), Some(MobjKind::Cell));
        assert_eq!(doomed_type_to_kind(17), Some(MobjKind::CellPack));
    }

    #[test]
    fn doomed_type_maps_all_weapons() {
        assert_eq!(doomed_type_to_kind(2001), Some(MobjKind::Shotgun));
        assert_eq!(doomed_type_to_kind(82), Some(MobjKind::SuperShotgun));
        assert_eq!(doomed_type_to_kind(2002), Some(MobjKind::Chaingun));
        assert_eq!(doomed_type_to_kind(2003), Some(MobjKind::RocketLauncher));
        assert_eq!(doomed_type_to_kind(2004), Some(MobjKind::PlasmaRifle));
        assert_eq!(doomed_type_to_kind(2006), Some(MobjKind::BfgPickup));
        assert_eq!(doomed_type_to_kind(2005), Some(MobjKind::Chainsaw));
    }

    #[test]
    fn doomed_type_maps_all_powerups() {
        assert_eq!(doomed_type_to_kind(2023), Some(MobjKind::Berserk));
        assert_eq!(doomed_type_to_kind(2024), Some(MobjKind::BlurSphere));
        assert_eq!(doomed_type_to_kind(2025), Some(MobjKind::RadSuit));
        assert_eq!(doomed_type_to_kind(2026), Some(MobjKind::Allmap));
        assert_eq!(doomed_type_to_kind(2045), Some(MobjKind::Infrared));
        assert_eq!(
            doomed_type_to_kind(2022),
            Some(MobjKind::InvulnerabilitySphere)
        );
        assert_eq!(doomed_type_to_kind(8), Some(MobjKind::Backpack));
    }

    // =======================================================================
    // PIT_CheckThing touch walk vs the Verus model (`proofs::touches_from`)
    // =======================================================================

    proptest::proptest! {
        #[test]
        fn check_thing_touches_matches_the_model(
            things in proptest::collection::vec((-60i32..60, -60i32..60, proptest::bool::ANY, proptest::bool::ANY, proptest::bool::ANY), 0..12)
        ) {
            let mut gs = make_game_state();
            let player = gs.player.handle;
            let mut handles = Vec::new();
            for &(x, y, solid, special, shootable) in &things {
                let mut mo = Mobj::new(MobjKind::Clip, Fixed16_16::from_int(x), Fixed16_16::from_int(y), Bam::ZERO);
                mo.radius = Fixed16_16::from_int(20);
                mo.flags = (if solid { flags::MF_SOLID } else { 0 })
                    | (if special { flags::MF_SPECIAL } else { 0 })
                    | (if shootable { flags::MF_SHOOTABLE } else { 0 });
                handles.push(gs.mobjslab.alloc(mo));
            }
            // Model: walk in slab order (no blockmap), skip the mover.
            let mut expect = Vec::new();
            for (&(x, y, solid, special, shootable), &h) in things.iter().zip(&handles) {
                let relevant = solid || special || shootable;
                let overlaps = relevant && x.abs() < 36 && y.abs() < 36;
                if overlaps && special {
                    expect.push(h);
                }
                if overlaps && solid {
                    break;
                }
            }
            let got = check_thing_touches(&gs.mobjslab, player, Fixed16_16::from_int(16), Fixed16_16::ZERO, Fixed16_16::ZERO);
            proptest::prop_assert_eq!(got, expect);
        }
    }
}
