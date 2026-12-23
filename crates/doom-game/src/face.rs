//! The status bar face (`ST_updateFaceWidget`, `st_stuff.c`).
//!
//! [`GameState::st_ticker`] is `ST_Ticker`: once per tic, after the playsim,
//! it draws one `M_Random` byte and advances [`FaceState`]. The renderer then
//! draws the lump named by [`FaceState::patch_name`].

use crate::geom::r_point_to_angle2;
use crate::mobj::MobjHandle;
use crate::player::{PlayerState, powers::PW_INVULNERABILITY};
use crate::state::GameState;
use doom_types::limits::NUM_WEAPONS;
use doom_types::weapons::WeaponType;

const TICRATE: i32 = 35;

const NUM_PAIN_FACES: i32 = 5;
const NUM_STRAIGHT_FACES: u8 = 3;
/// `ST_FACESTRIDE`: straight (3), turned (2), ouch, evil grin, rampage.
const FACE_STRIDE: u8 = 8;
/// `ST_TURNOFFSET`: turned right; the next face is turned left.
const TURN_OFFSET: u8 = 3;
const OUCH_OFFSET: u8 = 5;
const EVIL_GRIN_OFFSET: u8 = 6;
const RAMPAGE_OFFSET: u8 = 7;
const GOD_FACE: u8 = 40;
const DEAD_FACE: u8 = 41;

const EVIL_GRIN_COUNT: i32 = 2 * TICRATE;
const STRAIGHT_FACE_COUNT: i32 = TICRATE / 2;
const TURN_COUNT: i32 = TICRATE;
const RAMPAGE_DELAY: i32 = 2 * TICRATE;
const MUCH_PAIN: i32 = 20;

const ANG45: u32 = 0x2000_0000;
const ANG180: u32 = 0x8000_0000;

/// Every face lump in vanilla `faces[]` order (`ST_loadUnloadGraphics`).
pub static FACE_PATCHES: [&str; 42] = [
    "STFST00", "STFST01", "STFST02", "STFTR00", "STFTL00", "STFOUCH0", "STFEVL0", "STFKILL0",
    "STFST10", "STFST11", "STFST12", "STFTR10", "STFTL10", "STFOUCH1", "STFEVL1", "STFKILL1",
    "STFST20", "STFST21", "STFST22", "STFTR20", "STFTL20", "STFOUCH2", "STFEVL2", "STFKILL2",
    "STFST30", "STFST31", "STFST32", "STFTR30", "STFTL30", "STFOUCH3", "STFEVL3", "STFKILL3",
    "STFST40", "STFST41", "STFST42", "STFTR40", "STFTL40", "STFOUCH4", "STFEVL4", "STFKILL4",
    "STFGOD0", "STFDEAD0",
];

/// Where the player's attacker stands, for the turned faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AttackBearing {
    /// The player's view angle.
    facing: u32,
    /// `R_PointToAngle2` from the player to the attacker.
    to_attacker: u32,
}

/// The state of the face: vanilla's `st_faceindex`, `st_facecount`,
/// `st_oldhealth` and `oldweaponsowned`, plus the two statics inside
/// `ST_updateFaceWidget`.
///
/// Vanilla never resets `count`, `priority` or `last_attack_down` between
/// levels, so a new level must take over the old level's value and call
/// [`Self::start`] on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceState {
    /// Index into [`FACE_PATCHES`].
    index: u8,
    /// Tics until the face is picked at random again.
    count: i32,
    /// A face only gives way to an event of higher priority.
    priority: u8,
    /// Tics of held fire left before the rampage face; -1 when not firing.
    last_attack_down: i32,
    /// Health after the previous tic, -1 at level start.
    old_health: i32,
    /// Weapons already grinned about.
    old_weapons: [bool; NUM_WEAPONS],
}

impl FaceState {
    /// The face at program start, for a pistol-start player.
    #[must_use]
    pub const fn new() -> Self {
        let mut old_weapons = [false; NUM_WEAPONS];
        old_weapons[WeaponType::Fist as usize] = true;
        old_weapons[WeaponType::Pistol as usize] = true;
        Self {
            index: 0,
            count: 0,
            priority: 0,
            last_attack_down: -1,
            old_health: -1,
            old_weapons,
        }
    }

    /// `ST_Start` (`ST_initData`): the player spawned owning `weapons`.
    pub const fn start(&mut self, weapons: [bool; NUM_WEAPONS]) {
        self.index = 0;
        self.old_health = -1;
        self.old_weapons = weapons;
    }

    /// The lump to draw.
    #[must_use]
    pub fn patch_name(&self) -> &'static str {
        FACE_PATCHES[usize::from(self.index)]
    }

    /// `ST_updateFaceWidget`, then `st_oldhealth = plyr->health`.
    ///
    /// `attack` is `None` without an attacker other than the player.
    fn tick(&mut self, player: &PlayerState, attack: Option<AttackBearing>, random: u8) {
        let health = player.health();
        let pain = pain_offset(health);
        // Vanilla has this the wrong way round: the ouch face needs health to
        // have *risen* by more than 20 on a tic that also hurt.
        let ouch = health - self.old_health > MUCH_PAIN;

        if self.priority < 10 && player.is_dead() {
            self.show(9, DEAD_FACE, 1);
        }

        if self.priority < 9 && player.bonus_count != 0 && self.old_weapons != player.weapons {
            self.old_weapons = player.weapons;
            self.show(8, pain + EVIL_GRIN_OFFSET, EVIL_GRIN_COUNT);
        }

        if self.priority < 8
            && player.damage_count != 0
            && let Some(bearing) = attack
        {
            let offset = if ouch {
                OUCH_OFFSET
            } else {
                turn_offset(bearing)
            };
            self.show(7, pain + offset, TURN_COUNT);
        }

        if self.priority < 7 && player.damage_count != 0 {
            if ouch {
                self.show(7, pain + OUCH_OFFSET, TURN_COUNT);
            } else {
                self.show(6, pain + RAMPAGE_OFFSET, TURN_COUNT);
            }
        }

        if self.priority < 6 {
            if !player.attack_down {
                self.last_attack_down = -1;
            } else if self.last_attack_down == -1 {
                self.last_attack_down = RAMPAGE_DELAY;
            } else {
                self.last_attack_down -= 1;
                if self.last_attack_down == 0 {
                    self.show(5, pain + RAMPAGE_OFFSET, 1);
                    self.last_attack_down = 1;
                }
            }
        }

        if self.priority < 5 && (player.god_mode || player.powers[PW_INVULNERABILITY] != 0) {
            self.show(4, GOD_FACE, 1);
        }

        // Look left or right once the face has timed out.
        if self.count == 0 {
            self.show(0, pain + random % NUM_STRAIGHT_FACES, STRAIGHT_FACE_COUNT);
        }
        self.count -= 1;

        self.old_health = health;
    }

    const fn show(&mut self, priority: u8, index: u8, count: i32) {
        self.priority = priority;
        self.index = index;
        self.count = count;
    }
}

impl Default for FaceState {
    fn default() -> Self {
        Self::new()
    }
}

/// `ST_calcPainOffset`: the first face of the row for `health`.
// Verified in proofs.rs::lemma_face_index_in_bounds: with any offset below
// `FACE_STRIDE` this stays inside `FACE_PATCHES`.
fn pain_offset(health: i32) -> u8 {
    let tier = (100 - health.clamp(0, 100)) * NUM_PAIN_FACES / 101;
    FACE_STRIDE * tier.unsigned_abs() as u8
}

/// Which way to look at an attacker: ahead (the rampage face), right or left.
const fn turn_offset(bearing: AttackBearing) -> u8 {
    let AttackBearing {
        facing,
        to_attacker,
    } = bearing;
    let (diff, right) = if to_attacker > facing {
        let diff = to_attacker - facing;
        (diff, diff > ANG180)
    } else {
        let diff = facing - to_attacker;
        (diff, diff <= ANG180)
    };
    if diff < ANG45 {
        RAMPAGE_OFFSET
    } else if right {
        TURN_OFFSET
    } else {
        TURN_OFFSET + 1
    }
}

impl GameState {
    /// `ST_Ticker`: draw the tic's `M_Random` byte and update the face.
    ///
    /// [`Self::tick`] ends with this. Call it alone on a tic the menu pauses:
    /// vanilla's `P_Ticker` returns early then, but `ST_Ticker` still runs.
    pub fn st_ticker(&mut self) {
        let random = self.m_random.next_byte();
        let attack = self.attack_bearing();
        self.face.tick(&self.player, attack, random);
    }

    /// `None` as well when the attacker's mobj has been freed. Vanilla then
    /// reads the stale memory.
    fn attack_bearing(&self) -> Option<AttackBearing> {
        let attacker = self.player.attacker;
        if attacker == MobjHandle::NULL || attacker == self.player.handle {
            return None;
        }
        let from = self.mobjslab.get(self.player.handle)?;
        let to = self.mobjslab.get(attacker)?;
        Some(AttackBearing {
            facing: from.angle.0,
            to_attacker: r_point_to_angle2(from.x.raw(), from.y.raw(), to.x.raw(), to.y.raw()),
        })
    }
}

#[cfg(test)]
#[path = "face_tests.rs"]
mod tests;
