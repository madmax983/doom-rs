use crate::mobj::MobjHandle;
use crate::prelude::*;
use crate::state::{GameState, LockedDoorColor};
use doom_types::Fixed16_16;
use doom_types::sfx::SfxId;

/// A sound event emitted by the game simulation.
///
/// The app (doom-app) drains `GameState::sound_queue` each tic and maps each
/// variant to a vanilla sound number and its `DS*` lump. The game crate
/// intentionally has no audio dependency — it only describes *what* happened.
///
/// Actor sounds carry the vanilla [`SfxId`] the game chose, so a `DeHackEd`
/// patch that changes a thing's sounds (`Alert sound`, `Death sound`, ...)
/// changes what plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundRequest {
    /// Vanilla `S_StartSound(mo, sfx)`: a sound from an actor.
    /// Fields: (sound, `origin_handle`, `map_x`, `map_y`), where `map_x/map_y`
    /// are the emitter's position in `Fixed16_16` map units.
    Sfx(SfxId, MobjHandle, Fixed16_16, Fixed16_16),
    /// Vanilla `S_StartSound(NULL, sfx)`: a sound with no origin, heard at
    /// full volume everywhere (boss sight and death sounds, the Icon of Sin,
    /// pickups).
    GlobalSfx(SfxId),
    /// Player pressed use into a blocking ordinary wall.
    PlayerUseFail,
    /// Player tried to use a keyed door without the required key color.
    PlayerUseLockedDoor(LockedDoorColor),
    /// Vanilla `S_StartSound(&sec->soundorg, sfx)`: a sound from a moving
    /// sector (door, lift, floor, ceiling). Fields: (sound, sector,
    /// `map_x`, `map_y`), where `map_x/map_y` is the sector's sound origin.
    ///
    /// Like an actor, a sector owns at most one channel: a new sound from the
    /// same sector cuts off the previous one (`stnmov` restarting every 8
    /// tics, `pstop` cutting the last `stnmov`).
    SectorSfx(SfxId, SectorId, Fixed16_16, Fixed16_16),
    /// The repeatable switch in this button slot flipped back.
    ///
    /// Vanilla passes `&buttonlist[i].soundorg`, the address of the pointer
    /// instead of the pointer. The position it reads there is the next slot's
    /// timer and texture, a fraction of a map unit, so the click comes from
    /// the map's origin (0, 0) wherever the switch is.
    ButtonRelease(usize),
    /// The player picked up an item.  Fields: (class, `map_x`, `map_y`).
    ItemPickup(PickupClass, Fixed16_16, Fixed16_16),
    /// An actor teleported; sound plays at the destination.
    /// Fields: (`map_x`, `map_y`).
    Teleport(Fixed16_16, Fixed16_16),
}

/// A sector index used as a sound origin (vanilla `sec->soundorg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SectorId(pub u32);

impl SectorId {
    /// The sector at `index` in `level.sectors`.
    ///
    /// Vanilla maps hold at most 65 535 sectors, so the index always fits.
    #[must_use]
    pub fn from_index(index: usize) -> Self {
        Self(u32::try_from(index).unwrap_or(u32::MAX))
    }
}

/// What a playing sound belongs to.
///
/// Vanilla `S_StartSound` stops the origin's previous sound before it starts
/// a new one, so each origin holds at most one channel. Actors and sector
/// sound origins (`sec->soundorg`) are both origins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundOrigin {
    /// An actor (`S_StartSound(mo, ...)`).
    Mobj(MobjHandle),
    /// A sector's sound origin (`S_StartSound(&sec->soundorg, ...)`).
    Sector(SectorId),
    /// A slot of the button list (`S_StartSound(&buttonlist[i].soundorg, ...)`).
    Button(usize),
}

/// Which pickup jingle an [`SoundRequest::ItemPickup`] maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupClass {
    /// Ordinary item (health, armor, ammo) — DSITEMUP.
    Item,
    /// Weapon — DSWPNUP.
    Weapon,
    /// Powerup (spheres, invulnerability, berserk, ...) — DSGETPOW.
    Powerup,
}

impl SoundRequest {
    /// The vanilla sound this request plays.
    ///
    /// ```
    /// use doom_game::sound_prop::SoundRequest;
    /// use doom_types::sfx::SfxId;
    ///
    /// assert_eq!(SoundRequest::PlayerUseFail.sfx(), SfxId::NOWAY);
    /// assert_eq!(SoundRequest::GlobalSfx(SfxId::BOSSIT).sfx(), SfxId::BOSSIT);
    /// ```
    #[must_use]
    pub const fn sfx(&self) -> SfxId {
        match *self {
            Self::Sfx(sfx, ..) | Self::SectorSfx(sfx, ..) | Self::GlobalSfx(sfx) => sfx,
            Self::PlayerUseFail => SfxId::NOWAY,
            Self::PlayerUseLockedDoor(_) => SfxId::OOF,
            Self::ButtonRelease(_) => SfxId::SWTCHN,
            Self::ItemPickup(PickupClass::Item, ..) => SfxId::ITEMUP,
            Self::ItemPickup(PickupClass::Weapon, ..) => SfxId::WPNUP,
            Self::ItemPickup(PickupClass::Powerup, ..) => SfxId::GETPOW,
            Self::Teleport(..) => SfxId::TELEPT,
        }
    }

    /// Returns the (x, y) map coordinates where this sound originated, or
    /// `None` for a sound heard at full volume.
    ///
    /// Useful for distance attenuation and stereo panning in the audio subsystem.
    ///
    /// # Examples
    ///
    /// ```
    /// use doom_game::sound_prop::SoundRequest;
    /// use doom_game::mobj::MobjHandle;
    /// use doom_types::Fixed16_16;
    /// use doom_types::sfx::SfxId;
    ///
    /// let req = SoundRequest::Sfx(
    ///     SfxId::POSIT1,
    ///     MobjHandle::NULL,
    ///     Fixed16_16::from_int(100),
    ///     Fixed16_16::from_int(200),
    /// );
    /// assert_eq!(
    ///     req.emitter(),
    ///     Some((Fixed16_16::from_int(100), Fixed16_16::from_int(200)))
    /// );
    /// assert_eq!(SoundRequest::GlobalSfx(SfxId::BOSSIT).emitter(), None);
    /// ```
    #[must_use]
    pub const fn emitter(&self) -> Option<(Fixed16_16, Fixed16_16)> {
        match *self {
            Self::Sfx(_, _, x, y)
            | Self::SectorSfx(_, _, x, y)
            | Self::ItemPickup(_, x, y)
            | Self::Teleport(x, y) => Some((x, y)),
            Self::ButtonRelease(_) => Some((Fixed16_16::ZERO, Fixed16_16::ZERO)),
            Self::PlayerUseFail | Self::PlayerUseLockedDoor(_) | Self::GlobalSfx(_) => None,
        }
    }

    /// Returns the handle of the mobj that made this sound, if any.
    ///
    /// The audio system uses it to keep one channel per actor (vanilla
    /// `S_StartSound` stops the origin's previous sound) and to track the
    /// actor's position while the sound plays.
    ///
    /// ```
    /// use doom_game::sound_prop::SoundRequest;
    /// use doom_game::mobj::MobjHandle;
    /// use doom_types::Fixed16_16;
    /// use doom_types::sfx::SfxId;
    ///
    /// let req = SoundRequest::Sfx(SfxId::PISTOL, MobjHandle::NULL, Fixed16_16::ZERO, Fixed16_16::ZERO);
    /// assert_eq!(req.origin_handle(), Some(MobjHandle::NULL));
    /// assert_eq!(SoundRequest::PlayerUseFail.origin_handle(), None);
    /// ```
    #[must_use]
    pub const fn origin_handle(&self) -> Option<MobjHandle> {
        match *self {
            Self::Sfx(_, handle, _, _) => Some(handle),
            Self::PlayerUseFail
            | Self::PlayerUseLockedDoor(_)
            | Self::SectorSfx(..)
            | Self::ButtonRelease(_)
            | Self::ItemPickup(_, _, _)
            | Self::Teleport(_, _)
            | Self::GlobalSfx(_) => None,
        }
    }

    /// The origin that owns this sound's channel, if any: the actor for
    /// [`Self::Sfx`], the sector for [`Self::SectorSfx`].
    ///
    /// ```
    /// use doom_game::sound_prop::{SectorId, SoundOrigin, SoundRequest};
    /// use doom_types::Fixed16_16;
    /// use doom_types::sfx::SfxId;
    ///
    /// let z = Fixed16_16::ZERO;
    /// let req = SoundRequest::SectorSfx(SfxId::STNMOV, SectorId(3), z, z);
    /// assert_eq!(req.origin(), Some(SoundOrigin::Sector(SectorId(3))));
    /// assert_eq!(SoundRequest::GlobalSfx(SfxId::BOSSIT).origin(), None);
    /// ```
    #[must_use]
    pub const fn origin(&self) -> Option<SoundOrigin> {
        match *self {
            Self::Sfx(_, handle, _, _) => Some(SoundOrigin::Mobj(handle)),
            Self::SectorSfx(_, sector, _, _) => Some(SoundOrigin::Sector(sector)),
            Self::ButtonRelease(slot) => Some(SoundOrigin::Button(slot)),
            _ => None,
        }
    }
}

/// `S_CLIPPING_DIST` and `S_CLOSE_DIST`.
const CLIPPING_DIST: i32 = 1200 << 16;
const CLOSE_DIST: i32 = 200 << 16;
/// `S_ATTENUATOR`: `(S_CLIPPING_DIST - S_CLOSE_DIST) >> FRACBITS`.
const ATTENUATOR: i32 = 1000;
/// `snd_SfxVolume` at the default menu setting (8 of 15, times 8).
const DEFAULT_SFX_VOLUME: i32 = 64;

/// Queue `request`, drawing the `M_Random` byte `S_StartSound` spends on the
/// pitch of every audible sound except `sfx_itemup` and `sfx_tink`.
///
/// Every sound must go through here: the face reads the same `M_Random`
/// stream, so a missed draw changes which way it looks.
pub(crate) fn queue_sound(gs: &mut GameState, request: SoundRequest) {
    if !matches!(request.sfx(), SfxId::ITEMUP | SfxId::TINK) && is_audible(gs, &request) {
        let _pitch = gs.m_random.next_byte();
    }
    gs.sound.sound_queue.push(request);
}

/// Whether `S_StartSound` gets past `S_AdjustSoundParams`, at the default
/// sound volume.
fn is_audible(gs: &GameState, request: &SoundRequest) -> bool {
    let (x, y) = match *request {
        SoundRequest::Sfx(_, origin, x, y) if origin != gs.player.handle => (x, y),
        SoundRequest::SectorSfx(_, _, x, y) | SoundRequest::Teleport(x, y) => (x, y),
        SoundRequest::ButtonRelease(_) => (Fixed16_16::ZERO, Fixed16_16::ZERO),
        // From the player or with no origin.
        _ => return true,
    };
    // `gamemap == 8` is loud everywhere, MAP08 included.
    if gs.level_name.ends_with("M8") || gs.level_name == "MAP08" {
        return true;
    }
    let Some(listener) = gs.mobjslab.get(gs.player.handle) else {
        return true;
    };
    let dist = crate::geom::p_aprox_distance(
        listener.x.raw().wrapping_sub(x.raw()),
        listener.y.raw().wrapping_sub(y.raw()),
    );
    dist < CLOSE_DIST
        || (dist <= CLIPPING_DIST
            && DEFAULT_SFX_VOLUME * ((CLIPPING_DIST - dist) >> 16) / ATTENUATOR > 0)
}

/// Vanilla `S_StartSound(mo, sfx)`: queue `sfx` from the actor `origin`.
///
/// Does nothing for [`SfxId::NONE`] or a freed actor.
pub fn start_sound(gs: &mut GameState, origin: MobjHandle, sfx: SfxId) {
    if sfx == SfxId::NONE {
        return;
    }
    if let Some(mo) = gs.mobjslab.get(origin) {
        let (x, y) = (mo.x, mo.y);
        queue_sound(gs, SoundRequest::Sfx(sfx, origin, x, y));
    }
}

/// Vanilla `S_StartSound(NULL, sfx)`: queue `sfx` at full volume.
///
/// Does nothing for [`SfxId::NONE`].
pub fn start_global_sound(gs: &mut GameState, sfx: SfxId) {
    if sfx != SfxId::NONE {
        queue_sound(gs, SoundRequest::GlobalSfx(sfx));
    }
}

/// The sound vanilla `A_Look` and `A_Scream` play for a thing's
/// `seesound` or `deathsound`, drawing the variant pick from `P_Random`.
///
/// The zombie sight and death sounds (`posit1-3`, `podth1-3`) pick one of
/// three by `P_Random()%3`; the imp ones (`bgsit1-2`, `bgdth1-2`) one of two
/// by `P_Random()%2`. Any other sound plays as is and draws nothing. The
/// switch is on the live (patchable) sound number, so a patched thing whose
/// sound is `posit2` draws too.
pub fn pick_variant_sound(gs: &mut GameState, sfx: SfxId) -> SfxId {
    let (base, count) = match sfx {
        SfxId::POSIT1 | SfxId::POSIT2 | SfxId::POSIT3 => (SfxId::POSIT1, 3),
        SfxId::BGSIT1 | SfxId::BGSIT2 => (SfxId::BGSIT1, 2),
        SfxId::PODTH1 | SfxId::PODTH2 | SfxId::PODTH3 => (SfxId::PODTH1, 3),
        SfxId::BGDTH1 | SfxId::BGDTH2 => (SfxId::BGDTH1, 2),
        _ => return sfx,
    };
    SfxId(base.0 + u16::from(gs.p_random()) % count)
}

/// Vanilla's boss check in `A_Look` and `A_Scream`: the Spider Mastermind and
/// the Cyberdemon play their sight and death sounds at full volume.
#[must_use]
pub const fn is_full_volume_boss(kind: doom_types::mobj_kind::MobjKind) -> bool {
    matches!(
        kind,
        doom_types::mobj_kind::MobjKind::SpiderMastermind
            | doom_types::mobj_kind::MobjKind::Cyberdemon
    )
}

/// Sound propagation and event queues.
///
/// Mirrors vanilla Doom's `P_RecursiveSound` state exactly:
/// - `sound_gen` is the global `validcount`, incremented once per `P_NoiseAlert`.
/// - `sound_valid[sec]` is the per-sector `validcount` stamp.
/// - `sound_traversed[sec]` is the per-sector `soundtraversed` value, i.e.
///   `soundblocks + 1` — the number of `ML_SOUNDBLOCK` lines crossed to reach
///   the sector, plus one.  A sector may be re-entered within the same flood if
///   it is reached at a strictly-lower block depth (see `recursive_sound`).
#[derive(Clone, Debug, Default)]
pub struct SoundPropagation {
    /// Per-sector sound target: which actor made noise that this sector "heard".
    /// Indexed by sector index. `None` = no noise has reached this sector.
    pub sound_targets: Vec<Option<MobjHandle>>,
    /// Per-sector `validcount` stamp (vanilla `sec->validcount`).
    pub sound_valid: Vec<u32>,
    /// Per-sector `soundtraversed` = `soundblocks + 1` (vanilla
    /// `sec->soundtraversed`).  Only meaningful when `sound_valid[sec]` equals
    /// the current `sound_gen`.
    pub sound_traversed: Vec<i32>,
    /// Global `validcount`, incremented once per `P_NoiseAlert`.
    pub sound_gen: u32,
    /// Sound events queued this tic.
    pub sound_queue: Vec<SoundRequest>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use doom_types::mobj_kind::MobjKind;

    fn state_with_actor() -> (GameState, MobjHandle) {
        let mut gs = GameState::new("test");
        let mobj = crate::mobj::Mobj::new(
            MobjKind::Trooper,
            Fixed16_16::from_int(5),
            Fixed16_16::from_int(6),
            doom_types::Bam::ZERO,
        );
        let handle = gs.mobjslab.alloc(mobj);
        (gs, handle)
    }

    #[test]
    fn origin_less_requests_have_no_handle_or_emitter() {
        for req in [
            SoundRequest::PlayerUseFail,
            SoundRequest::PlayerUseLockedDoor(crate::state::LockedDoorColor::Red),
            SoundRequest::GlobalSfx(SfxId::BOSSIT),
        ] {
            assert_eq!(req.origin_handle(), None);
            assert_eq!(req.emitter(), None);
        }
    }

    #[test]
    fn fixed_requests_map_to_vanilla_sounds() {
        let (x, y) = (Fixed16_16::ZERO, Fixed16_16::ZERO);
        assert_eq!(
            SoundRequest::SectorSfx(SfxId::PSTOP, SectorId(1), x, y).sfx(),
            SfxId::PSTOP
        );
        assert_eq!(SoundRequest::ButtonRelease(0).sfx(), SfxId::SWTCHN);
        assert_eq!(
            SoundRequest::ItemPickup(PickupClass::Item, x, y).sfx(),
            SfxId::ITEMUP
        );
        assert_eq!(
            SoundRequest::ItemPickup(PickupClass::Weapon, x, y).sfx(),
            SfxId::WPNUP
        );
        assert_eq!(
            SoundRequest::ItemPickup(PickupClass::Powerup, x, y).sfx(),
            SfxId::GETPOW
        );
        assert_eq!(SoundRequest::Teleport(x, y).sfx(), SfxId::TELEPT);
        assert_eq!(
            SoundRequest::PlayerUseLockedDoor(crate::state::LockedDoorColor::Blue).sfx(),
            SfxId::OOF
        );
    }

    #[test]
    fn start_sound_queues_from_the_actor_position() {
        let (mut gs, handle) = state_with_actor();
        start_sound(&mut gs, handle, SfxId::PISTOL);
        start_sound(&mut gs, handle, SfxId::NONE);
        assert_eq!(
            gs.sound.sound_queue,
            vec![SoundRequest::Sfx(
                SfxId::PISTOL,
                handle,
                Fixed16_16::from_int(5),
                Fixed16_16::from_int(6)
            )]
        );
        assert_eq!(gs.sound.sound_queue[0].origin_handle(), Some(handle));
    }

    #[test]
    fn start_sound_ignores_a_freed_actor() {
        let (mut gs, handle) = state_with_actor();
        gs.mobjslab.free(handle);
        start_sound(&mut gs, handle, SfxId::PISTOL);
        assert_eq!(gs.sound.sound_queue, Vec::new());
    }

    #[test]
    fn start_global_sound_skips_none() {
        let (mut gs, _) = state_with_actor();
        start_global_sound(&mut gs, SfxId::NONE);
        start_global_sound(&mut gs, SfxId::BOSPN);
        assert_eq!(
            gs.sound.sound_queue,
            vec![SoundRequest::GlobalSfx(SfxId::BOSPN)]
        );
    }

    #[test]
    fn variant_sounds_draw_like_vanilla() {
        let (mut gs, _) = state_with_actor();
        for (sfx, base, count) in [
            (SfxId::POSIT2, SfxId::POSIT1, 3),
            (SfxId::BGSIT2, SfxId::BGSIT1, 2),
            (SfxId::PODTH3, SfxId::PODTH1, 3),
            (SfxId::BGDTH1, SfxId::BGDTH1, 2),
        ] {
            let mut probe = gs.clone();
            let expected = SfxId(base.0 + u16::from(probe.p_random()) % count);
            assert_eq!(pick_variant_sound(&mut gs, sfx), expected);
        }
    }

    #[test]
    fn single_sounds_draw_nothing() {
        let (mut gs, _) = state_with_actor();
        let mut probe = gs.clone();
        assert_eq!(pick_variant_sound(&mut gs, SfxId::CACSIT), SfxId::CACSIT);
        assert_eq!(pick_variant_sound(&mut gs, SfxId::NONE), SfxId::NONE);
        assert_eq!(gs.p_random(), probe.p_random());
    }

    #[test]
    fn only_spider_and_cyberdemon_are_full_volume() {
        assert!(is_full_volume_boss(MobjKind::SpiderMastermind));
        assert!(is_full_volume_boss(MobjKind::Cyberdemon));
        assert!(!is_full_volume_boss(MobjKind::BossBrain));
        assert!(!is_full_volume_boss(MobjKind::Trooper));
    }

    /// How many `M_Random` bytes `request` draws with the player at the
    /// origin of `level`.
    fn draws(level: &str, request: SoundRequest) -> u8 {
        let mut gs = GameState::new(level);
        let mo = crate::mobj::Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            doom_types::Bam::ZERO,
        );
        gs.player.handle = gs.mobjslab.alloc(mo);
        queue_sound(&mut gs, request);
        assert_eq!(gs.sound.sound_queue, vec![request], "always queued");
        gs.m_random.index()
    }

    #[test]
    fn audible_sounds_draw_one_pitch_byte() {
        let at = |x: i32| {
            SoundRequest::SectorSfx(
                SfxId::DOROPN,
                SectorId(0),
                Fixed16_16::from_int(x),
                Fixed16_16::ZERO,
            )
        };
        assert_eq!(draws("E1M1", at(199)), 1);
        // 64 * (1200 - dist) / 1000 has to reach 1.
        assert_eq!(draws("E1M1", at(1184)), 1);
        assert_eq!(draws("E1M1", at(1185)), 0);
        assert_eq!(draws("E1M1", at(5000)), 0);
        assert_eq!(draws("E1M8", at(5000)), 1);
        assert_eq!(draws("MAP08", at(5000)), 1);
        assert_eq!(draws("MAP18", at(5000)), 0);
    }

    #[test]
    fn item_pickups_keep_their_pitch() {
        let far = Fixed16_16::from_int(5000);
        let pickup = |class| SoundRequest::ItemPickup(class, far, far);
        assert_eq!(draws("E1M1", pickup(PickupClass::Item)), 0);
        assert_eq!(draws("E1M1", pickup(PickupClass::Weapon)), 1);
        assert_eq!(draws("E1M1", SoundRequest::GlobalSfx(SfxId::BOSPN)), 1);
        assert_eq!(draws("E1M1", SoundRequest::PlayerUseFail), 1);
    }
}
