use crate::mobj::MobjHandle;
use crate::state::LockedDoorColor;
use doom_types::mobj_kind::MobjKind;

/// A sound event emitted by the game simulation.
///
/// The app (doom-app) drains `GameState::sound_queue` each tic and maps each
/// variant to the appropriate WAD lump name for playback.  The game crate
/// intentionally has no audio dependency — it only describes *what* happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundRequest {
    /// Monster spotted the player / woke up.
    /// Fields: (kind, `origin_handle`, `map_x`, `map_y`), where `map_x/map_y` are the
    /// emitter's position in `Fixed16_16` map units.
    MonsterWake(
        MobjKind,
        MobjHandle,
        doom_types::Fixed16_16,
        doom_types::Fixed16_16,
    ),
    /// Monster was killed.  Fields: (kind, `origin_handle`, `map_x`, `map_y`).
    MonsterDie(
        MobjKind,
        MobjHandle,
        doom_types::Fixed16_16,
        doom_types::Fixed16_16,
    ),
    /// Monster fired a hitscan or projectile attack.
    /// Fields: (kind, `origin_handle`, `map_x`, `map_y`).
    MonsterAttack(
        MobjKind,
        MobjHandle,
        doom_types::Fixed16_16,
        doom_types::Fixed16_16,
    ),
    /// Monster flinched (`A_Pain` → `info->painsound`).
    /// Fields: (kind, `origin_handle`, `map_x`, `map_y`).
    MonsterPain(
        MobjKind,
        MobjHandle,
        doom_types::Fixed16_16,
        doom_types::Fixed16_16,
    ),
    /// A fixed actor sound from a monster code pointer (`S_StartSound(mo, sfx)`).
    /// Fields: (sound, `origin_handle`, `map_x`, `map_y`).
    ActorSfx(
        ActorSfx,
        MobjHandle,
        doom_types::Fixed16_16,
        doom_types::Fixed16_16,
    ),
    /// Player weapon actually fired this tic.
    PlayerWeaponFire(doom_types::weapons::WeaponType),
    /// Super shotgun break-open sound.
    PlayerSuperShotgunOpen,
    /// Super shotgun shell-load sound.
    PlayerSuperShotgunLoad,
    /// Super shotgun close-and-lock sound.
    PlayerSuperShotgunClose,
    /// Player died.
    PlayerDie,
    /// Player pressed use into a blocking ordinary wall.
    PlayerUseFail,
    /// Player tried to use a keyed door without the required key color.
    PlayerUseLockedDoor(LockedDoorColor),
    /// A door started opening.  Fields: (fast, `map_x`, `map_y`) — position is
    /// the door sector's sound origin; `fast` selects the blazing-door lump.
    DoorOpen(bool, doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// A door started closing.  Fields: (fast, `map_x`, `map_y`).
    DoorClose(bool, doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// A platform or lift started moving.  Fields: (`map_x`, `map_y`).
    PlatformStart(doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// A platform or lift stopped moving.  Fields: (`map_x`, `map_y`).
    PlatformStop(doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// A switch was pressed.  Fields: (`is_exit_switch`, `map_x`, `map_y`).
    SwitchPressed(bool, doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// The player picked up an item.  Fields: (class, `map_x`, `map_y`).
    ItemPickup(PickupClass, doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// An actor teleported; sound plays at the destination.
    /// Fields: (`map_x`, `map_y`).
    Teleport(doom_types::Fixed16_16, doom_types::Fixed16_16),
    /// A sound with no origin (vanilla `S_StartSound(NULL, sfx)`), heard at
    /// full volume everywhere — the Icon of Sin's shrieks.
    GlobalSfx(ActorSfx),
}

/// Fixed sounds started by monster code pointers in `p_enemy.c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorSfx {
    /// `sfx_claw` — baron / knight / imp claw (`DSCLAW`).
    Claw,
    /// `sfx_skeswg` — revenant swing (`DSSKESWG`).
    SkelSwing,
    /// `sfx_skepch` — revenant punch (`DSSKEPCH`).
    SkelPunch,
    /// `sfx_manatk` — mancubus wind-up (`DSMANATK`).
    MancubusAttack,
    /// `sfx_metal` — cyberdemon / spider step (`DSMETAL`).
    Metal,
    /// `sfx_bspwlk` — arachnotron step (`DSBSPWLK`).
    BabyWalk,
    /// `sfx_hoof` — cyberdemon hoof (`DSHOOF`).
    Hoof,
    /// `sfx_sklatk` — lost soul charge (`DSSKLATK`).
    SkullAttack,
    /// `sfx_slop` — corpse resurrection (`DSSLOP`).
    Slop,
    /// `sfx_vilatk` — arch-vile attack wind-up (`DSVILATK`).
    VileAttack,
    /// `sfx_flamst` — arch-vile fire ignition (`DSFLAMST`).
    FlameStart,
    /// `sfx_flame` — arch-vile fire crackle (`DSFLAME`).
    Flame,
    /// `sfx_barexp` — arch-vile blast (`DSBAREXP`).
    BarrelExplode,
    /// `sfx_bossit` — Icon of Sin wakes up (`DSBOSSIT`).
    BossSight,
    /// `sfx_bospn` — Icon of Sin pain (`DSBOSPN`).
    BossPain,
    /// `sfx_bosdth` — Icon of Sin death (`DSBOSDTH`).
    BossDeath,
    /// `sfx_bospit` — Icon of Sin spits a cube (`DSBOSPIT`).
    BossSpit,
    /// `sfx_boscub` — spawn cube in flight (`DSBOSCUB`).
    BossCube,
    /// `sfx_pldeth`: the player's death cry (`A_PlayerScream`).
    PlayerDeath,
    /// `sfx_pdiehi`: the Doom II over-kill death cry (`A_PlayerScream`).
    PlayerDeathHigh,
}

impl ActorSfx {
    /// The `DS*` lump that plays this sound.
    #[must_use]
    pub const fn lump(self) -> &'static str {
        match self {
            Self::Claw => "DSCLAW",
            Self::SkelSwing => "DSSKESWG",
            Self::SkelPunch => "DSSKEPCH",
            Self::MancubusAttack => "DSMANATK",
            Self::Metal => "DSMETAL",
            Self::BabyWalk => "DSBSPWLK",
            Self::Hoof => "DSHOOF",
            Self::SkullAttack => "DSSKLATK",
            Self::Slop => "DSSLOP",
            Self::VileAttack => "DSVILATK",
            Self::FlameStart => "DSFLAMST",
            Self::Flame => "DSFLAME",
            Self::BarrelExplode => "DSBAREXP",
            Self::BossSight => "DSBOSSIT",
            Self::BossPain => "DSBOSPN",
            Self::BossDeath => "DSBOSDTH",
            Self::BossSpit => "DSBOSPIT",
            Self::BossCube => "DSBOSCUB",
            Self::PlayerDeath => "DSPLDETH",
            Self::PlayerDeathHigh => "DSPDIEHI",
        }
    }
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
    /// Returns the (x, y) map coordinates where this sound originated, if any.
    ///
    /// Useful for distance attenuation and stereo panning in the audio subsystem.
    /// Player-originated sounds will return the provided `player_x` and `player_y`.
    ///
    /// # Examples
    ///
    /// ```
    /// use doom_game::sound_prop::SoundRequest;
    /// use doom_types::mobj_kind::MobjKind;
    /// use doom_game::mobj::MobjHandle;
    /// use doom_types::Fixed16_16;
    ///
    /// // Simulate a handle allocation with index 1
    /// let mut slab = doom_game::mobj::MobjSlab::new();
    /// let mobj = doom_game::mobj::Mobj::new(
    ///     MobjKind::Player,
    ///     Fixed16_16::from_raw(100),
    ///     Fixed16_16::from_raw(200),
    ///     doom_types::Bam::ZERO
    /// );
    /// let handle = slab.alloc(mobj);
    ///
    /// let req = SoundRequest::MonsterWake(
    ///     MobjKind::Player,
    ///     handle,
    ///     Fixed16_16::from_int(100),
    ///     Fixed16_16::from_int(200),
    /// );
    ///
    /// let px = Fixed16_16::from_int(0);
    /// let py = Fixed16_16::from_int(0);
    ///
    /// let (x, y) = req.emitter(px, py).expect("item must exist in tests");
    /// assert_eq!(x, Fixed16_16::from_int(100));
    /// assert_eq!(y, Fixed16_16::from_int(200));
    /// ```
    #[must_use]
    pub const fn emitter(
        &self,
        player_x: doom_types::Fixed16_16,
        player_y: doom_types::Fixed16_16,
    ) -> Option<(doom_types::Fixed16_16, doom_types::Fixed16_16)> {
        match *self {
            Self::MonsterWake(_, _, x, y)
            | Self::MonsterPain(_, _, x, y)
            | Self::ActorSfx(_, _, x, y)
            | Self::MonsterAttack(_, _, x, y)
            | Self::MonsterDie(_, _, x, y)
            | Self::DoorOpen(_, x, y)
            | Self::DoorClose(_, x, y)
            | Self::PlatformStart(x, y)
            | Self::PlatformStop(x, y)
            | Self::SwitchPressed(_, x, y)
            | Self::ItemPickup(_, x, y)
            | Self::Teleport(x, y) => Some((x, y)),
            Self::PlayerWeaponFire(_)
            | Self::PlayerSuperShotgunOpen
            | Self::PlayerSuperShotgunLoad
            | Self::PlayerSuperShotgunClose => Some((player_x, player_y)),
            Self::PlayerDie
            | Self::PlayerUseFail
            | Self::PlayerUseLockedDoor(_)
            | Self::GlobalSfx(_) => None,
        }
    }

    /// Returns the handle of the mob object that generated this sound, if any.
    ///
    /// Useful for checking if the object is still alive or tracking its position
    /// dynamically as the sound plays. Player-originated sounds will return the
    /// provided `player_origin` handle.
    ///
    /// # Examples
    ///
    /// ```
    /// use doom_game::sound_prop::SoundRequest;
    /// use doom_types::mobj_kind::MobjKind;
    /// use doom_game::mobj::MobjHandle;
    ///
    /// // Simulate a handle allocation
    /// let mut slab = doom_game::mobj::MobjSlab::new();
    /// let mobj = doom_game::mobj::Mobj::new(
    ///     MobjKind::Player,
    ///     doom_types::Fixed16_16::ZERO,
    ///     doom_types::Fixed16_16::ZERO,
    ///     doom_types::Bam::ZERO
    /// );
    /// let handle = slab.alloc(mobj);
    ///
    /// let req = SoundRequest::MonsterAttack(
    ///     MobjKind::Player,
    ///     handle,
    ///     doom_types::Fixed16_16::ZERO,
    ///     doom_types::Fixed16_16::ZERO,
    /// );
    ///
    /// assert_eq!(req.origin_handle(None), Some(handle));
    /// ```
    #[must_use]
    pub const fn origin_handle(
        &self,
        player_origin: Option<crate::mobj::MobjHandle>,
    ) -> Option<crate::mobj::MobjHandle> {
        match *self {
            Self::MonsterWake(_, handle, _, _)
            | Self::MonsterPain(_, handle, _, _)
            | Self::ActorSfx(_, handle, _, _)
            | Self::MonsterAttack(_, handle, _, _)
            | Self::MonsterDie(_, handle, _, _) => Some(handle),
            Self::PlayerWeaponFire(_)
            | Self::PlayerSuperShotgunOpen
            | Self::PlayerSuperShotgunLoad
            | Self::PlayerSuperShotgunClose => player_origin,
            Self::PlayerDie
            | Self::PlayerUseFail
            | Self::PlayerUseLockedDoor(_)
            | Self::DoorOpen(_, _, _)
            | Self::DoorClose(_, _, _)
            | Self::PlatformStart(_, _)
            | Self::PlatformStop(_, _)
            | Self::SwitchPressed(_, _, _)
            | Self::ItemPickup(_, _, _)
            | Self::Teleport(_, _)
            | Self::GlobalSfx(_) => None,
        }
    }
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
    use doom_types::{Fixed16_16, weapons::WeaponType};

    #[test]
    fn origin_handle_with_no_player_returns_none() {
        let req1 = SoundRequest::PlayerUseFail;
        let req2 = SoundRequest::PlayerDie;
        let req3 = SoundRequest::PlayerUseLockedDoor(crate::state::LockedDoorColor::Red);

        let mut slab = crate::mobj::MobjSlab::new();
        let mobj = crate::mobj::Mobj::new(
            doom_types::mobj_kind::MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            doom_types::Bam::ZERO,
        );
        let dummy_handle = slab.alloc(mobj);

        assert_eq!(req1.origin_handle(Some(dummy_handle)), None);
        assert_eq!(req2.origin_handle(Some(dummy_handle)), None);
        assert_eq!(req3.origin_handle(Some(dummy_handle)), None);
    }

    #[test]
    fn origin_handle_with_player_returns_player() {
        let req1 = SoundRequest::PlayerWeaponFire(WeaponType::Pistol);
        let req2 = SoundRequest::PlayerSuperShotgunOpen;
        let req3 = SoundRequest::PlayerSuperShotgunLoad;
        let req4 = SoundRequest::PlayerSuperShotgunClose;

        let mut slab = crate::mobj::MobjSlab::new();
        let mobj = crate::mobj::Mobj::new(
            doom_types::mobj_kind::MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            doom_types::Bam::ZERO,
        );
        let dummy_handle = slab.alloc(mobj);

        assert_eq!(req1.origin_handle(Some(dummy_handle)), Some(dummy_handle));
        assert_eq!(req2.origin_handle(Some(dummy_handle)), Some(dummy_handle));
        assert_eq!(req3.origin_handle(Some(dummy_handle)), Some(dummy_handle));
        assert_eq!(req4.origin_handle(Some(dummy_handle)), Some(dummy_handle));
    }

    #[test]
    fn emitter_with_no_position_returns_none() {
        let req1 = SoundRequest::PlayerDie;
        let req2 = SoundRequest::PlayerUseFail;
        let req3 = SoundRequest::PlayerUseLockedDoor(crate::state::LockedDoorColor::Blue);

        let px = Fixed16_16::from_int(10);
        let py = Fixed16_16::from_int(20);

        assert_eq!(req1.emitter(px, py), None);
        assert_eq!(req2.emitter(px, py), None);
        assert_eq!(req3.emitter(px, py), None);
    }

    #[test]
    fn emitter_with_player_position_returns_position() {
        let req1 = SoundRequest::PlayerWeaponFire(WeaponType::Pistol);
        let req2 = SoundRequest::PlayerSuperShotgunOpen;
        let req3 = SoundRequest::PlayerSuperShotgunLoad;
        let req4 = SoundRequest::PlayerSuperShotgunClose;

        let px = Fixed16_16::from_int(30);
        let py = Fixed16_16::from_int(40);

        assert_eq!(req1.emitter(px, py), Some((px, py)));
        assert_eq!(req2.emitter(px, py), Some((px, py)));
        assert_eq!(req3.emitter(px, py), Some((px, py)));
        assert_eq!(req4.emitter(px, py), Some((px, py)));
    }
}
