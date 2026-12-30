//! Top-level game simulation state.
//!
//! `GameState` is fully self-contained and `Clone`-able for rollback.
//! It must never contain `Arc`, `Rc`, raw pointers, `HashMap`, or any
//! non-deterministic source (no `Instant::now()`, no OS calls).

use crate::mobj::{MobjHandle, MobjSlab};
use crate::player::PlayerState;
use crate::prelude::*;
use crate::spawn::Skill;

use crate::face::FaceState;
use crate::random::{DoomRng, MRandom};
use crate::stats::LevelStats;

pub use crate::sound_prop::{SoundPropagation, SoundRequest};

pub use crate::movers::*;

// ---------------------------------------------------------------------------
// Sound events
// ---------------------------------------------------------------------------

/// Represents the required key color when a locked door is denied access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockedDoorColor {
    /// A blue keycard or skull key is required.
    Blue,
    /// A red keycard or skull key is required.
    Red,
    /// A yellow keycard or skull key is required.
    Yellow,
}

// ---------------------------------------------------------------------------
// Exit request
// ---------------------------------------------------------------------------

/// The type of level exit the player triggered.
///
/// Set by `linedef_dispatch::dispatch_linedef` when a switch or walk-trigger exit line is
/// activated.  Cleared to `None` at the start of each tick so the caller
/// can observe it exactly once.
#[derive(strum_macros::FromRepr, Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ExitRequest {
    /// Normal exit (next sequential map).
    Normal,
    /// Secret exit (secret map).
    Secret,
}

/// Complete, self-contained game simulation state.
///
/// All simulation ticks are pure functions of this struct + the (immutable)
/// level geometry.  The struct can be `Clone`d for rollback netcode.
///
/// # Determinism requirements
/// - No `HashMap` — use `Vec` + sorted indices or `BTreeMap`.
/// - No `Instant::now()` inside tic logic.
/// - No `Arc`/`Rc` — everything must deep-clone cleanly.
/// - RNG state (`rng`) is the only source of "randomness".
#[derive(Clone, Debug)]
pub struct GameState {
    /// Monotonically increasing tic counter (wraps at `u32::MAX`).
    pub tic_num: u32,

    /// Deterministic RNG — must advance identically on all peers.
    pub rng: DoomRng,

    /// Vanilla `M_Random`, for the status bar face and sound pitches. Local
    /// to this machine: the playsim never reads it.
    pub m_random: MRandom,

    /// The status bar face, advanced by [`Self::st_ticker`].
    pub face: FaceState,

    /// All live (and recently-killed) actors.
    pub mobjslab: MobjSlab,

    /// Player 1 state.
    pub player: PlayerState,

    /// Current level identifier (e.g. `"E1M1"`).
    pub level_name: String,

    /// Player statistics tracking for the end-of-level intermission screen.
    pub stats: LevelStats,

    /// Manager for active doors, lifts, ceilings, and crushers.
    pub movers: SectorMovers,

    /// Sound emission and propagation state (blockmap sound zones).
    pub sound: SoundPropagation,

    /// Level exit requested this tic (cleared to `None` at start of each tick).
    pub exit_request: Option<ExitRequest>,
    /// The dead player pressed use (`PST_REBORN`): the next tic starts the
    /// level over.
    pub reborn: bool,

    // --- Automap ---
    /// `ML_MAPPED` per linedef: `true` once the 3D view has drawn part of
    /// the line (`R_StoreWallRange`), so the automap shows it. Grown on
    /// demand by [`Self::map_lines`]; a missing entry is unmapped.
    pub mapped_lines: Vec<bool>,

    // --- Difficulty ---
    /// Current skill level (affects Nightmare respawning).
    pub skill: Skill,

    /// Actor `generation` boundary separating level-setup actors from
    /// gameplay-spawned ones. Every actor created during `P_SetupLevel`
    /// (map things) has `generation < thinker_setup_boundary`; missiles, puffs,
    /// dropped items, etc. spawned during play have `generation >=` it.
    ///
    /// Vanilla's single thinker list is created in the order
    /// `[map things] [sector specials] [gameplay spawns]`, so sector-light
    /// thinkers (which draw `P_Random`) tick AFTER the setup monsters but
    /// BEFORE any gameplay-spawned actor. `tick_world` uses this boundary to
    /// place the sector-light pass at that point. Defaults to `u32::MAX`, which
    /// preserves the legacy "all mobjs, then lights" order for unit tests and
    /// any caller that never freezes the boundary.
    pub thinker_setup_boundary: u32,

    /// Use the Ultimate Doom (`exe_ultimate`+) `A_BossDeath` rules, where each
    /// episode's exit only reacts to that episode's own boss. Chocolate Doom
    /// selects these for the Ultimate (4-episode) IWAD; earlier executables
    /// let any `ExM8` boss end the level. The app sets this from the detected
    /// game mode; it defaults to `false` (the Doom 1.9 rules).
    pub ultimate_boss_rules: bool,

    /// Vanilla `gamemode` as far as the playsim reads it: which release the
    /// IWAD is. `P_CheckAmmo` skips the plasma rifle and BFG in shareware and
    /// only offers the super shotgun in commercial games, and the megasphere
    /// can only be picked up in commercial games. The app sets this from the
    /// detected IWAD; it defaults to [`Edition::Registered`].
    pub edition: Edition,

    // --- Boss Brain (Icon of Sin) ---
    /// Vanilla `braintargets[]`: every `MT_BOSSTARGET` in thinker order,
    /// collected by `A_BrainAwake`.
    pub brain_targets: Vec<MobjHandle>,
    /// Vanilla `braintargeton`: the next target `A_BrainSpit` aims at.
    pub brain_target_on: usize,
    /// Vanilla `A_BrainSpit`'s `static int easy`, toggled on every call so
    /// that easy skills only spit every other time.
    pub brain_spit_easy: bool,
    /// The style meter, which tracks rapid multi-kills and assigns a DMC-like style rank.
    #[cfg(feature = "style_meter")]
    pub style: crate::style::StyleMeter,
    #[cfg(feature = "telemetry")]
    /// Tracks spatial player path data over the session.
    pub telemetry: crate::telemetry::SessionTelemetry,
    /// Walkover special lines crossed by monsters during their thinker,
    /// as `(linedef_index, activator)` in crossing order.
    ///
    /// Vanilla `P_TryMove` fires `P_CrossSpecialLine` inline during a monster's
    /// move, but our AI tick borrows the level immutably, so these are recorded
    /// here and dispatched right after that thinker (before the next one
    /// runs) — the same tic, matching vanilla's appended-thinker timing.
    pub pending_monster_crossings: Vec<(usize, MobjHandle)>,
    /// W1 teleport lines (39, 125) a monster used during this tic's actor
    /// pass. The teleport itself runs at once; clearing the line needs the
    /// mutable level, so it waits for `dispatch_pending_monster_crossings`.
    /// Always empty between tics.
    pub pending_line_clears: Vec<usize>,
    /// Special lines hit or passed by the current thinker's hitscans and
    /// melee swings, as `(linedef_index, shooter)` in order. See
    /// `linedef_dispatch::dispatch_pending_shot_lines`. Always empty between
    /// tics.
    pub pending_shot_lines: Vec<(usize, MobjHandle)>,
    /// Actors spawned this tic by code that had no level to hand (a monster
    /// killed through `P_DamageMobj` drops its item this way), with whether
    /// the spawn asked for vanilla `ONFLOORZ`.
    ///
    /// Vanilla `P_SpawnMobj` seeds `floorz`/`ceilingz` (and resolves
    /// `ONFLOORZ`) from the sector under the new actor at once; doom-rs does
    /// it in `spawn::resolve_pending_spawns` as soon as `tick_world` has the
    /// level again, before any of these actors thinks or the movers re-clip
    /// it. Always empty between tics.
    pub pending_spawns: Vec<(MobjHandle, bool)>,
}

/// The release an IWAD belongs to, as vanilla `gamemode` (`doomdef.h`)
/// distinguishes it for gameplay purposes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Edition {
    /// Doom 1 shareware (episode 1 only).
    Shareware,
    /// Doom 1 registered (episodes 1-3). The default.
    #[default]
    Registered,
    /// The Ultimate Doom (episodes 1-4).
    Retail,
    /// Doom II and Final Doom (`MAPxx` maps).
    Commercial,
}

impl Edition {
    /// Vanilla `gamemode == shareware`.
    #[must_use]
    pub const fn is_shareware(self) -> bool {
        matches!(self, Self::Shareware)
    }

    /// Vanilla `gamemode == commercial`.
    #[must_use]
    pub const fn is_commercial(self) -> bool {
        matches!(self, Self::Commercial)
    }
}

impl GameState {
    /// Create a fresh game state for a pistol-start entry on `level_name`.
    ///
    /// The caller is responsible for:
    /// 1. Spawning the player `Mobj` into `mobjslab`.
    /// 2. Setting `player.handle` to the returned handle.
    /// 3. Spawning all level actors.
    #[must_use]
    pub fn new(level_name: &str) -> Self {
        Self {
            tic_num: 0,
            rng: DoomRng::new(),
            m_random: MRandom::default(),
            face: FaceState::new(),
            mobjslab: MobjSlab::new(),
            player: PlayerState::default(),
            level_name: level_name.to_string(),
            stats: LevelStats::default(),
            movers: SectorMovers::default(),
            sound: SoundPropagation::default(),
            exit_request: None,
            reborn: false,
            mapped_lines: Vec::new(),
            skill: Skill::Medium,
            thinker_setup_boundary: u32::MAX,
            ultimate_boss_rules: false,
            edition: Edition::Registered,
            brain_targets: Vec::new(),
            brain_target_on: 0,
            brain_spit_easy: false,
            #[cfg(feature = "style_meter")]
            style: crate::style::StyleMeter::new(),
            #[cfg(feature = "telemetry")]
            telemetry: crate::telemetry::SessionTelemetry::new(),
            pending_monster_crossings: Vec::new(),
            pending_line_clears: Vec::new(),
            pending_shot_lines: Vec::new(),
            pending_spawns: Vec::new(),
        }
    }

    /// Freeze the setup/gameplay actor-generation boundary at the current
    /// point. Call once after all level-setup actors (map things) and sector
    /// specials have been created and before the first tic, so `tick_world` can
    /// order the sector-light thinker pass like vanilla's unified thinker list
    /// (setup monsters, then setup-time lights, then gameplay spawns).
    pub const fn freeze_thinker_setup_boundary(&mut self) {
        self.thinker_setup_boundary = self.mobjslab.next_generation();
    }

    /// Mirror `PlayerState::health()` onto the live player mobj.
    ///
    /// Several gameplay systems still consult the player mobj health directly
    /// (for example monster target liveness), so pickup/heal/damage paths must
    /// keep both representations aligned.
    pub fn sync_player_mobj_health(&mut self) {
        let health = self.player.health();
        if let Some(player_mo) = self.mobjslab.get_mut(self.player.handle) {
            player_mo.health = health;
        }
    }

    /// Apply damage to the player and keep the player mobj health in sync.
    pub fn damage_player(&mut self, amount: i32) {
        self.player.apply_damage(amount);
        self.sync_player_mobj_health();
    }

    /// Heal the player up to the normal cap and keep the player mobj in sync.
    pub fn heal_player(&mut self, amount: i32) {
        self.player.heal(amount);
        self.sync_player_mobj_health();
    }

    /// Heal the player past 100 up to `cap`, keeping the player mobj in sync.
    pub fn heal_player_overheal(&mut self, amount: i32, cap: i32) {
        self.player.heal_overheal(amount, cap);
        self.sync_player_mobj_health();
    }

    /// Set the player's health directly and keep the player mobj in sync.
    pub fn set_player_health_capped(&mut self, value: i32, cap: i32) {
        self.player.set_health_capped(value, cap);
        self.sync_player_mobj_health();
    }

    // -----------------------------------------------------------------------
    // P_Random helpers — deterministic RNG used for all game randomness
    // -----------------------------------------------------------------------

    /// Return the next random byte from Doom's deterministic RNG table and
    /// advance the index.
    ///
    /// Port of `P_Random()` from `m_random.c`.
    #[inline]
    pub fn p_random(&mut self) -> u8 {
        self.rng.next_byte()
    }

    /// Return a random value in `[min, max]` using `p_random`.
    ///
    /// If `min >= max`, returns `min`.
    pub fn p_random_range(&mut self, min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        // Use abs_diff and saturating_add to prevent i32 overflow
        // on extremely large ranges (e.g., i32::MIN to i32::MAX).
        let span = min.abs_diff(max).saturating_add(1);
        let r = u32::from(self.p_random());

        let offset = r % span;
        // Compute securely in i64 to avoid wrapping the u32 offset into a negative i32.
        let result = i64::from(min) + i64::from(offset);
        result.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }

    /// Return `p_random() as i32 - p_random() as i32`.
    ///
    /// Result is in `[-255, 255]`.  Used for angle spread and other symmetric
    /// randomness (e.g. bullet spread, melee miss offset).
    ///
    /// Port of `P_SubRandom()` from various Doom source files.
    // Verified in proofs.rs::lemma_p_subrandom_range: the result is always in
    // [-255, 255] (both draws are bytes).
    pub fn p_subrandom(&mut self) -> i32 {
        let a = i32::from(self.p_random());
        let b = i32::from(self.p_random());
        a - b
    }

    // -----------------------------------------------------------------------
    // Automap: lines the 3D view has drawn
    // -----------------------------------------------------------------------

    /// Set `ML_MAPPED` on each linedef in `lines` (indices into a level of
    /// `line_count` linedefs), as `R_StoreWallRange` does for every wall it
    /// draws. Out-of-range indices are ignored.
    pub fn map_lines(&mut self, lines: impl IntoIterator<Item = usize>, line_count: usize) {
        if self.mapped_lines.len() < line_count {
            self.mapped_lines.resize(line_count, false);
        }
        for line in lines {
            if let Some(mapped) = self.mapped_lines.get_mut(line) {
                *mapped = true;
            }
        }
    }

    /// Return the accumulated scroll offset for a given linedef index.
    ///
    /// Returns `(0, 0)` if no `ScrollingWall` exists for this linedef.
    /// The renderer adds these offsets to the sidedef's `x_offset`/`y_offset`
    /// when drawing the wall texture.
    #[must_use]
    pub fn get_scroll_offset(&self, linedef_index: usize) -> (i32, i32) {
        for sw in &self.movers.scrolling_walls {
            if sw.linedef_index == linedef_index {
                return (sw.accumulated_x, sw.accumulated_y);
            }
        }
        (0, 0)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_table_has_256_entries() {
        assert_eq!(crate::random::RNG_TABLE.len(), 256);
    }

    #[test]
    fn rng_wraps_at_256() {
        let mut rng = DoomRng::new();
        for _ in 0..256 {
            rng.next_byte();
        }
        assert_eq!(rng.index(), 0, "RNG must wrap to index 0 after 256 calls");
    }

    #[test]
    fn rng_is_deterministic() {
        let mut a = DoomRng::new();
        let mut b = DoomRng::new();
        for _ in 0..256 {
            assert_eq!(a.next_byte(), b.next_byte());
        }
    }

    #[test]
    fn rng_snapshot_restore() {
        let mut rng = DoomRng::new();
        for _ in 0..77 {
            rng.next_byte();
        }
        let saved = rng.index();
        let seq1: Vec<u8> = (0..10).map(|_| rng.next_byte()).collect();
        rng.set_index(saved);
        let seq2: Vec<u8> = (0..10).map(|_| rng.next_byte()).collect();
        assert_eq!(
            seq1, seq2,
            "RNG must replay identical sequence after set_index"
        );
    }

    #[test]
    fn game_state_new_is_clean() {
        let gs = GameState::new("E1M1");
        assert_eq!(gs.tic_num, 0);
        assert_eq!(gs.level_name, "E1M1");
        assert!(gs.mobjslab.is_empty());
        assert_eq!(gs.stats.kill_count, 0);
    }

    #[test]
    fn game_state_clone_is_independent() {
        let mut gs = GameState::new("E1M1");
        gs.tic_num = 42;
        let gs2 = gs.clone();
        assert_eq!(gs2.tic_num, 42);
        gs.tic_num = 99;
        assert_eq!(
            gs2.tic_num, 42,
            "clone must not share tic_num with original"
        );
    }

    fn setup_player_gs() -> GameState {
        let mut gs = GameState::new("E1M1");
        let mut player_mo = crate::mobj::Mobj::new(
            doom_types::mobj_kind::MobjKind::Player,
            doom_types::Fixed16_16::ZERO,
            doom_types::Fixed16_16::ZERO,
            doom_types::Bam::ZERO,
        );
        player_mo.health = 100;
        let handle = gs.mobjslab.alloc(player_mo);
        gs.player.handle = handle;
        gs.player.set_health_capped(100, 100);
        gs
    }

    #[test]
    fn test_sync_player_mobj_health() {
        let mut gs = setup_player_gs();
        gs.player.set_health_capped(50, 100);

        // Before sync, mobj health is still 100
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            100
        );

        gs.sync_player_mobj_health();

        // After sync, mobj health matches player state
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            50
        );
    }

    #[test]
    fn test_damage_player() {
        let mut gs = setup_player_gs();
        gs.damage_player(30);

        assert_eq!(gs.player.health(), 70);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            70
        );
    }

    #[test]
    fn test_heal_player() {
        let mut gs = setup_player_gs();
        gs.damage_player(50);
        assert_eq!(gs.player.health(), 50);

        gs.heal_player(20);
        assert_eq!(gs.player.health(), 70);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            70
        );

        // Heal up to max capacity
        gs.heal_player(100);
        assert_eq!(gs.player.health(), 100);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            100
        );
    }

    #[test]
    fn test_heal_player_overheal() {
        let mut gs = setup_player_gs();
        gs.heal_player_overheal(50, 200);

        assert_eq!(gs.player.health(), 150);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            150
        );

        // Ensure cap works
        gs.heal_player_overheal(100, 200);
        assert_eq!(gs.player.health(), 200);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            200
        );
    }

    #[test]
    fn test_set_player_health_capped() {
        let mut gs = setup_player_gs();
        gs.set_player_health_capped(120, 150);

        assert_eq!(gs.player.health(), 120);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            120
        );

        // Ensure cap works
        gs.set_player_health_capped(200, 150);
        assert_eq!(gs.player.health(), 150);
        assert_eq!(
            gs.mobjslab
                .get(gs.player.handle)
                .expect("item must exist in tests")
                .health,
            150
        );
    }

    #[test]
    fn test_p_random_range() {
        let mut gs = GameState::new("E1M1");

        // Single value
        assert_eq!(gs.p_random_range(5, 5), 5);
        assert_eq!(gs.p_random_range(10, 5), 10); // min > max returns min

        // Small range
        let mut found_min = false;
        let mut found_max = false;
        for _ in 0..1000 {
            let v = gs.p_random_range(1, 10);
            assert!((1..=10).contains(&v));
            if v == 1 {
                found_min = true;
            }
            if v == 10 {
                found_max = true;
            }
        }
        assert!(found_min && found_max);

        // Negative range
        let mut found_min_neg = false;
        let mut found_max_neg = false;
        for _ in 0..1000 {
            let v = gs.p_random_range(-20, -10);
            assert!((-20..=-10).contains(&v));
            if v == -20 {
                found_min_neg = true;
            }
            if v == -10 {
                found_max_neg = true;
            }
        }
        assert!(found_min_neg && found_max_neg);

        // Range crossing zero
        let v = gs.p_random_range(-10, 10);
        assert!((-10..=10).contains(&v));

        // Large range that would overflow max - min
        let v = gs.p_random_range(-2_000_000_000, 2_000_000_000);
        assert!((-2_000_000_000..=2_000_000_000).contains(&v));

        // Extreme i32 range
        let _v = gs.p_random_range(i32::MIN, i32::MAX);
        // This should not panic
    }

    #[test]
    fn test_p_subrandom() {
        let mut gs = GameState::new("E1M1");

        let mut found_neg = false;
        let mut found_pos = false;
        for _ in 0..1000 {
            let v = gs.p_subrandom();
            assert!((-255..=255).contains(&v));
            if v < 0 {
                found_neg = true;
            }
            if v > 0 {
                found_pos = true;
            }
        }
        assert!(found_neg && found_pos);
    }
}
