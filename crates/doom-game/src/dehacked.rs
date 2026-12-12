//! `DeHackEd` patch parser and applier.
//!
//! Reads `.deh` patches the way Chocolate Doom does (`deh_main.c`,
//! `deh_thing.c`, `deh_frame.c`, `deh_ptr.c` and friends):
//!
//! - A section starts with a header line such as `Thing 1 (Zombieman)` or
//!   `Frame 174`, and runs until a blank line. Lines starting with `#` are
//!   comments.
//! - Field lines are `Key = value`. Keys are matched without regard to case.
//!   Values are read like C `atoi`: leading whitespace, an optional sign, then
//!   digits; anything after the digits is ignored and no digits means 0.
//! - `Thing N` patches `mobjinfo[N - 1]`; `Frame N` patches `states[N]`;
//!   `Pointer K (Frame N)` sets `states[N]`'s code pointer to the *original*
//!   code pointer of `states[K]` (via `Codep frame = K`).
//! - Values are raw vanilla units: `Width`/`Height` are fixed-point, `Speed`
//!   is whatever vanilla stores (map units for monsters, fixed-point for
//!   missiles), and `Sprite subnumber` carries `FF_FULLBRIGHT` as `0x8000`.
//! - `Text X Y` is followed by exactly `X + Y` characters (newlines count):
//!   the old string, then its replacement. The replacement may be no longer
//!   than the original rounded up to its 4-byte slot in doom.exe, unless a
//!   `*allow-long-strings*` comment came first. Replacements land in
//!   [`InfoTables::strings`] and are read back through
//!   [`crate::tables::deh_string`].
//!
//! - `Cheat` lines (`God mode = iddqd`) replace a cheat's sequence, cut at
//!   the vanilla length unless a `*allow-long-cheats*` comment came first.
//!
//! The BEX extensions `[CODEPTR]` (`FRAME n = A_Name`) and `[STRINGS]`
//! (`MNEMONIC = text`, `\` continues a line) are understood too.
//!
//! Parsing records every assignment as a [`DehOp`] in file order, and
//! [`DehPatch::apply`] replays them over an [`InfoTables`], so a later
//! assignment wins exactly as it does in vanilla.

use crate::actions::Action;
use crate::cheats::{CheatId, MAX_CHEAT_LEN};
use crate::mobj::{MobjStateEntry, StateNum, flags};
use crate::mobjinfo::MobjInfo;
use crate::prelude::*;
use crate::states::STATES;
use crate::strings::BEX_STRINGS;
use crate::tables::InfoTables;
use doom_types::Fixed16_16;
use doom_types::sfx::SfxId;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from parsing or applying a `DeHackEd` patch.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DehError {
    /// A section header could not be read, such as `Thing x`.
    #[error("line {line}: bad section header: {text}")]
    BadHeader {
        /// 1-based line number.
        line: usize,
        /// The header text.
        text: String,
    },
    /// A section header names an entry that does not exist, such as
    /// `Thing 999`.
    #[error("line {line}: {section} {number} is out of range")]
    OutOfRange {
        /// 1-based line number.
        line: usize,
        /// The section kind.
        section: &'static str,
        /// The number from the header.
        number: i64,
    },
    /// A `Text` section runs past the end of the file or is too large.
    #[error("line {line}: bad Text section: {reason}")]
    BadText {
        /// 1-based line number.
        line: usize,
        /// What was wrong.
        reason: &'static str,
    },
    /// A `Cheat` sequence and its parameters do not fit `MAX_CHEAT_LEN`
    /// (Chocolate Doom's "Cheat sequence too long!").
    #[error("line {line}: cheat sequence too long")]
    CheatTooLong {
        /// 1-based line number.
        line: usize,
    },
    /// A value is out of range for the field it is assigned to.
    #[error("{what} {index}: {field} = {value} is out of range")]
    BadValue {
        /// The section kind.
        what: &'static str,
        /// The entry index.
        index: usize,
        /// The field name.
        field: &'static str,
        /// The value.
        value: i64,
    },
}

// ---------------------------------------------------------------------------
// Fields
// ---------------------------------------------------------------------------

/// A `Thing` section field (vanilla `mobjinfo_t`, `deh_thing.c` names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThingField {
    /// `ID #`: `doomednum`.
    IdNum,
    /// `Initial frame`: `spawnstate`.
    InitialFrame,
    /// `Hit points`: `spawnhealth`.
    HitPoints,
    /// `First moving frame`: `seestate`.
    FirstMovingFrame,
    /// `Alert sound`: `seesound`.
    AlertSound,
    /// `Reaction time`: `reactiontime`.
    ReactionTime,
    /// `Attack sound`: `attacksound`.
    AttackSound,
    /// `Injury frame`: `painstate`.
    InjuryFrame,
    /// `Pain chance`: `painchance`.
    PainChance,
    /// `Pain sound`: `painsound`.
    PainSound,
    /// `Close attack frame`: `meleestate`.
    CloseAttackFrame,
    /// `Far attack frame`: `missilestate`.
    FarAttackFrame,
    /// `Death frame`: `deathstate`.
    DeathFrame,
    /// `Exploding frame`: `xdeathstate`.
    ExplodingFrame,
    /// `Death sound`: `deathsound`.
    DeathSound,
    /// `Speed`: `speed` (raw).
    Speed,
    /// `Width`: `radius` (fixed-point).
    Width,
    /// `Height`: `height` (fixed-point).
    Height,
    /// `Mass`: `mass`.
    Mass,
    /// `Missile damage`: `damage`.
    MissileDamage,
    /// `Action sound`: `activesound`.
    ActionSound,
    /// `Bits`: `flags`.
    Bits,
    /// `Respawn frame`: `raisestate`.
    RespawnFrame,
}

impl ThingField {
    const ALL: [(&'static str, Self); 23] = [
        ("ID #", Self::IdNum),
        ("Initial frame", Self::InitialFrame),
        ("Hit points", Self::HitPoints),
        ("First moving frame", Self::FirstMovingFrame),
        ("Alert sound", Self::AlertSound),
        ("Reaction time", Self::ReactionTime),
        ("Attack sound", Self::AttackSound),
        ("Injury frame", Self::InjuryFrame),
        ("Pain chance", Self::PainChance),
        ("Pain sound", Self::PainSound),
        ("Close attack frame", Self::CloseAttackFrame),
        ("Far attack frame", Self::FarAttackFrame),
        ("Death frame", Self::DeathFrame),
        ("Exploding frame", Self::ExplodingFrame),
        ("Death sound", Self::DeathSound),
        ("Speed", Self::Speed),
        ("Width", Self::Width),
        ("Height", Self::Height),
        ("Mass", Self::Mass),
        ("Missile damage", Self::MissileDamage),
        ("Action sound", Self::ActionSound),
        ("Bits", Self::Bits),
        ("Respawn frame", Self::RespawnFrame),
    ];

    /// The vanilla key for this field, such as `"Hit points"`.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, f)| *f == self)
            .map_or("", |(k, _)| k)
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, f)| *f)
    }
}

/// A `Frame` section field (vanilla `state_t`, `deh_frame.c` names).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameField {
    /// `Sprite number`: index into `sprnames[]`.
    SpriteNumber,
    /// `Sprite subnumber`: frame letter, `0x8000` = fullbright.
    SpriteSubnumber,
    /// `Duration`: tics, `-1` = forever.
    Duration,
    /// `Next frame`: next state number.
    NextFrame,
    /// `Unknown 1`: `misc1`, a psprite x offset for weapon states.
    Unknown1,
    /// `Unknown 2`: `misc2`, a psprite y offset for weapon states.
    Unknown2,
}

impl FrameField {
    const ALL: [(&'static str, Self); 6] = [
        ("Sprite number", Self::SpriteNumber),
        ("Sprite subnumber", Self::SpriteSubnumber),
        ("Duration", Self::Duration),
        ("Next frame", Self::NextFrame),
        ("Unknown 1", Self::Unknown1),
        ("Unknown 2", Self::Unknown2),
    ];

    /// The vanilla key for this field, such as `"Duration"`.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, f)| *f == self)
            .map_or("", |(k, _)| k)
    }

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, f)| *f)
    }
}

/// A `Weapon` section field (vanilla `weaponinfo_t`, `deh_weapon.c` names).
///
/// Note vanilla's naming: `Deselect frame` is `upstate` and `Select frame` is
/// `downstate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponField {
    /// `Ammo type`: `ammo`.
    AmmoType,
    /// `Deselect frame`: `upstate`.
    DeselectFrame,
    /// `Select frame`: `downstate`.
    SelectFrame,
    /// `Bobbing frame`: `readystate`.
    BobbingFrame,
    /// `Shooting frame`: `atkstate`.
    ShootingFrame,
    /// `Firing frame`: `flashstate`.
    FiringFrame,
}

impl WeaponField {
    const ALL: [(&'static str, Self); 6] = [
        ("Ammo type", Self::AmmoType),
        ("Deselect frame", Self::DeselectFrame),
        ("Select frame", Self::SelectFrame),
        ("Bobbing frame", Self::BobbingFrame),
        ("Shooting frame", Self::ShootingFrame),
        ("Firing frame", Self::FiringFrame),
    ];

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, f)| *f)
    }

    /// The vanilla key for this field, such as `"Firing frame"`.
    #[must_use]
    pub fn key(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(_, f)| *f == self)
            .map_or("", |(k, _)| k)
    }
}

/// An `Ammo` section field (`deh_ammo.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmoField {
    /// `Max ammo`: `maxammo[]`.
    MaxAmmo,
    /// `Per ammo`: `clipammo[]`.
    PerAmmo,
}

impl AmmoField {
    /// The vanilla key for this field.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::MaxAmmo => "Max ammo",
            Self::PerAmmo => "Per ammo",
        }
    }
}

/// A `Misc` section field (`deh_misc.c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiscField {
    /// `Initial Health`.
    InitialHealth,
    /// `Initial Bullets`.
    InitialBullets,
    /// `Max Health`.
    MaxHealth,
    /// `Max Armor`.
    MaxArmor,
    /// `Green Armor Class`.
    GreenArmorClass,
    /// `Blue Armor Class`.
    BlueArmorClass,
    /// `Max Soulsphere`.
    MaxSoulsphere,
    /// `Soulsphere Health`.
    SoulsphereHealth,
    /// `Megasphere Health`.
    MegasphereHealth,
    /// `God Mode Health`.
    GodModeHealth,
    /// `IDFA Armor`.
    IdfaArmor,
    /// `IDFA Armor Class`.
    IdfaArmorClass,
    /// `IDKFA Armor`.
    IdkfaArmor,
    /// `IDKFA Armor Class`.
    IdkfaArmorClass,
    /// `BFG Cells/Shot`.
    BfgCellsPerShot,
    /// `Monsters Infight`.
    MonstersInfight,
}

impl MiscField {
    const ALL: [(&'static str, Self); 16] = [
        ("Initial Health", Self::InitialHealth),
        ("Initial Bullets", Self::InitialBullets),
        ("Max Health", Self::MaxHealth),
        ("Max Armor", Self::MaxArmor),
        ("Green Armor Class", Self::GreenArmorClass),
        ("Blue Armor Class", Self::BlueArmorClass),
        ("Max Soulsphere", Self::MaxSoulsphere),
        ("Soulsphere Health", Self::SoulsphereHealth),
        ("Megasphere Health", Self::MegasphereHealth),
        ("God Mode Health", Self::GodModeHealth),
        ("IDFA Armor", Self::IdfaArmor),
        ("IDFA Armor Class", Self::IdfaArmorClass),
        ("IDKFA Armor", Self::IdkfaArmor),
        ("IDKFA Armor Class", Self::IdkfaArmorClass),
        ("BFG Cells/Shot", Self::BfgCellsPerShot),
        ("Monsters Infight", Self::MonstersInfight),
    ];

    fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, f)| *f)
    }
}

// ---------------------------------------------------------------------------
// Ops
// ---------------------------------------------------------------------------

/// One assignment from a patch, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DehOp {
    /// `mobjinfo[index].field = value`.
    Thing {
        /// 0-based `mobjinfo` index (`Thing N` patches `N - 1`).
        index: usize,
        /// The field.
        field: ThingField,
        /// The raw value.
        value: i32,
    },
    /// `states[index].field = value`.
    Frame {
        /// State number.
        index: usize,
        /// The field.
        field: FrameField,
        /// The raw value.
        value: i32,
    },
    /// `states[frame].action = original states[codep_frame].action`.
    Pointer {
        /// The state to change.
        frame: usize,
        /// The state whose original code pointer is copied.
        codep_frame: usize,
    },
    /// BEX `[CODEPTR]`: `states[frame].action = action`.
    CodePointer {
        /// The state to change.
        frame: usize,
        /// The code pointer.
        action: Action,
    },
    /// `weaponinfo[index].field = value`.
    Weapon {
        /// 0-based weapon number.
        index: usize,
        /// The field.
        field: WeaponField,
        /// The raw value.
        value: i32,
    },
    /// `maxammo[index]` or `clipammo[index] = value`.
    Ammo {
        /// 0-based ammo type.
        index: usize,
        /// The field.
        field: AmmoField,
        /// The value.
        value: i32,
    },
    /// A `Misc` setting.
    Misc {
        /// The field.
        field: MiscField,
        /// The value.
        value: i32,
    },
    /// `Text`: replace the string `from` with `to`.
    Text {
        /// The original string.
        from: String,
        /// The replacement.
        to: String,
    },
    /// `Cheat`: replace a cheat's sequence.
    Cheat {
        /// The cheat.
        cheat: CheatId,
        /// The new sequence, already cut at the vanilla length unless
        /// `*allow-long-cheats*` came first.
        sequence: Vec<u8>,
    },
    /// BEX `[STRINGS]`: replace the string named `mnemonic`.
    BexString {
        /// The BEX mnemonic, such as `"GOTARMOR"`.
        mnemonic: String,
        /// The replacement.
        value: String,
    },
}

impl DehOp {
    /// The section name this op came from, for reports.
    #[must_use]
    pub const fn section(&self) -> &'static str {
        match self {
            Self::Thing { .. } => "Thing",
            Self::Frame { .. } => "Frame",
            Self::Pointer { .. } => "Pointer",
            Self::CodePointer { .. } => "[CODEPTR]",
            Self::Weapon { .. } => "Weapon",
            Self::Ammo { .. } => "Ammo",
            Self::Misc { .. } => "Misc",
            Self::Text { .. } => "Text",
            Self::Cheat { .. } => "Cheat",
            Self::BexString { .. } => "[STRINGS]",
        }
    }
}

/// A parsed `DeHackEd` patch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DehPatch {
    /// `Doom version = N` from the header, if present.
    pub doom_version: Option<i32>,
    /// `Patch format = N` from the header, if present.
    pub patch_format: Option<i32>,
    /// Every assignment, in file order.
    pub ops: Vec<DehOp>,
    /// Lines that were skipped, as `line N: reason`. Chocolate Doom prints
    /// these as warnings and carries on, and so do we.
    pub warnings: Vec<String>,
    /// A `*allow-long-strings*` comment came before the `Text` sections that
    /// need it, lifting doom.exe's replacement length limit (Chocolate Doom's
    /// Chex Quest escape hatch).
    pub allow_long_strings: bool,
    /// A `*allow-long-cheats*` comment came before the `Cheat` lines that
    /// need it, so sequences may outgrow the vanilla ones.
    pub allow_long_cheats: bool,
}

/// What [`DehPatch::apply`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyReport {
    /// Ops applied to the info tables.
    pub applied: usize,
    /// Ops parsed but not applied (their tables are not patchable yet), by
    /// section name with a count, in first-seen order.
    pub not_applied: Vec<(&'static str, usize)>,
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// The longest `Text` section we accept: the vanilla executable is about
/// 700 KB, so no real replacement is anywhere near this.
const MAX_TEXT_LEN: usize = 1024 * 1024;

/// Number of vanilla weapons (`NUMWEAPONS`).
const NUM_WEAPONS: i64 = crate::tables::NUM_WEAPONS as i64;
/// Number of vanilla ammo types (`NUMAMMO`).
const NUM_AMMO: i64 = crate::tables::NUM_AMMO as i64;

/// C `atoi`: optional whitespace and sign, then digits; stops at the first
/// non-digit, and saturates instead of overflowing.
fn atoi(s: &str) -> i64 {
    let s = s.trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut v: i64 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        v = v.saturating_mul(10).saturating_add(i64::from(b - b'0'));
    }
    if neg { -v } else { v }
}

/// Clamp an `atoi` result to `i32`, as a C `int` field would hold it.
fn to_i32(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

/// BEX `Bits` mnemonics (also accepted by most source ports).
const BIT_NAMES: [(&str, u32); 27] = [
    ("SPECIAL", flags::MF_SPECIAL),
    ("SOLID", flags::MF_SOLID),
    ("SHOOTABLE", flags::MF_SHOOTABLE),
    ("NOSECTOR", flags::MF_NOSECTOR),
    ("NOBLOCKMAP", flags::MF_NOBLOCKMAP),
    ("AMBUSH", flags::MF_AMBUSH),
    ("JUSTHIT", flags::MF_JUSTHIT),
    ("JUSTATTACKED", flags::MF_JUSTATTACKED),
    ("SPAWNCEILING", flags::MF_SPAWNCEILING),
    ("NOGRAVITY", flags::MF_NOGRAVITY),
    ("DROPOFF", flags::MF_DROPOFF),
    ("PICKUP", flags::MF_PICKUP),
    ("NOCLIP", flags::MF_NOCLIP),
    ("SLIDE", flags::MF_SLIDE),
    ("FLOAT", flags::MF_FLOAT),
    ("TELEPORT", flags::MF_TELEPORT),
    ("MISSILE", flags::MF_MISSILE),
    ("DROPPED", flags::MF_DROPPED),
    ("SHADOW", flags::MF_SHADOW),
    ("NOBLOOD", flags::MF_NOBLOOD),
    ("CORPSE", flags::MF_CORPSE),
    ("INFLOAT", flags::MF_INFLOAT),
    ("COUNTKILL", flags::MF_COUNTKILL),
    ("COUNTITEM", flags::MF_COUNTITEM),
    ("SKULLFLY", flags::MF_SKULLFLY),
    ("NOTDMATCH", flags::MF_NOTDMATCH),
    ("TRANSLATION", flags::MF_TRANSLATION),
];

/// Parse a `Bits` value: a number, or BEX mnemonics joined by `+`, `|`,
/// `,` or spaces. Returns `None` if a mnemonic is unknown.
fn parse_bits(value: &str) -> Option<i32> {
    let v = value.trim();
    if v.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') {
        return Some(to_i32(atoi(v)));
    }
    let mut bits = 0u32;
    for word in v
        .split(|c: char| c == '+' || c == '|' || c == ',' || c.is_whitespace())
        .filter(|w| !w.is_empty())
    {
        let (_, bit) = BIT_NAMES
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(word))?;
        bits |= bit;
    }
    Some(bits.cast_signed())
}

/// Which section the parser is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    Thing(usize),
    Frame(usize),
    Pointer(usize),
    Weapon(usize),
    Ammo(usize),
    Misc,
    Cheat,
    Sound,
    CodePtr,
    Strings,
    /// A BEX section we do not understand: skip its lines.
    Skip,
}

/// Split `key = value`; `None` if there is no `=`.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once('=')?;
    Some((k.trim(), v.trim()))
}

/// The first whitespace-separated word, and the rest.
fn first_word(line: &str) -> (&str, &str) {
    let line = line.trim_start();
    line.split_once(char::is_whitespace)
        .map_or((line, ""), |(w, r)| (w, r.trim_start()))
}

impl DehPatch {
    /// Parse a `.deh` / `.bex` patch.
    ///
    /// Unknown sections and keys, and malformed field lines, are recorded in
    /// [`DehPatch::warnings`] and skipped, as Chocolate Doom does.
    ///
    /// # Errors
    ///
    /// [`DehError::BadHeader`] or [`DehError::OutOfRange`] for a section
    /// header that names no real entry, and [`DehError::BadText`] for a
    /// truncated or oversized `Text` section. Vanilla aborts on these too.
    pub fn parse(input: &str) -> Result<Self, DehError> {
        let mut patch = Self::default();
        let mut section = Section::None;
        let mut rest = input;
        let mut line_no = 0usize;
        // BEX `[STRINGS]` continuation: (mnemonic, text so far).
        let mut pending_string: Option<(String, String)> = None;

        while !rest.is_empty() {
            let (raw, tail) = rest.split_once('\n').unwrap_or((rest, ""));
            rest = tail;
            line_no += 1;
            let line = raw.trim_end_matches('\r');

            if let Some((mnemonic, mut text)) = pending_string.take() {
                let piece = line.trim();
                if let Some(more) = piece.strip_suffix('\\') {
                    text.push_str(more);
                    pending_string = Some((mnemonic, text));
                } else {
                    text.push_str(piece);
                    patch.push_bex_string(mnemonic, &text);
                }
                continue;
            }

            let trimmed = line.trim();
            if trimmed.starts_with('#') {
                if trimmed.contains("*allow-long-strings*") {
                    patch.allow_long_strings = true;
                }
                if trimmed.contains("*allow-long-cheats*") {
                    patch.allow_long_cheats = true;
                }
                continue;
            }
            if trimmed.is_empty() {
                // A blank line ends a vanilla section; BEX sections run on
                // until the next header.
                if !matches!(section, Section::CodePtr | Section::Strings | Section::Skip) {
                    section = Section::None;
                }
                continue;
            }

            if let Some(new_section) = Self::section_header(trimmed, line_no)? {
                if new_section == Section::Skip {
                    patch
                        .warnings
                        .push(format!("line {line_no}: unsupported section {trimmed}"));
                }
                section = new_section;
                continue;
            }
            if let Some(text_args) = strip_prefix_ci(trimmed, "Text") {
                let (from_len, to_len) = text_lengths(text_args, line_no)?;
                if !patch.allow_long_strings && to_len > max_replacement_len(from_len) {
                    return Err(DehError::BadText {
                        line: line_no,
                        reason: "replacement string is longer than doom.exe allows",
                    });
                }
                let (from, to, consumed) = read_text(rest, from_len, to_len, line_no)?;
                line_no += consumed[..].matches('\n').count();
                rest = &rest[consumed.len()..];
                patch.ops.push(DehOp::Text { from, to });
                section = Section::None;
                continue;
            }

            match section {
                Section::None => patch.top_level_line(trimmed, line_no),
                Section::Skip => {}
                Section::Strings => {
                    if let Some((k, v)) = assignment(trimmed) {
                        if let Some(more) = v.strip_suffix('\\') {
                            pending_string = Some((k.to_owned(), more.to_owned()));
                        } else {
                            patch.push_bex_string(k.to_owned(), v);
                        }
                    } else {
                        patch.warn(line_no, "expected MNEMONIC = text");
                    }
                }
                Section::Cheat => patch.cheat_line(trimmed, line_no)?,
                _ => patch.field_line(section, trimmed, line_no),
            }
        }
        if let Some((mnemonic, text)) = pending_string {
            patch.push_bex_string(mnemonic, &text);
        }
        Ok(patch)
    }

    fn warn(&mut self, line: usize, msg: impl core::fmt::Display) {
        self.warnings.push(format!("line {line}: {msg}"));
    }

    fn push_bex_string(&mut self, mnemonic: String, text: &str) {
        self.ops.push(DehOp::BexString {
            mnemonic,
            value: text.replace("\\n", "\n"),
        });
    }

    /// Lines outside any section: the `Doom version` / `Patch format` header
    /// and the `Patch File for DeHackEd` banner.
    fn top_level_line(&mut self, line: &str, line_no: usize) {
        if let Some((k, v)) = assignment(line) {
            if k.eq_ignore_ascii_case("Doom version") {
                self.doom_version = Some(to_i32(atoi(v)));
                return;
            }
            if k.eq_ignore_ascii_case("Patch format") {
                self.patch_format = Some(to_i32(atoi(v)));
                return;
            }
        }
        if strip_prefix_ci(line, "Patch File for DeHackEd").is_some() {
            return;
        }
        self.warn(line_no, format_args!("text outside a section: {line}"));
    }

    /// Recognise a section header. `Ok(None)` if `line` is not one.
    fn section_header(line: &str, line_no: usize) -> Result<Option<Section>, DehError> {
        if line.starts_with('[') {
            let name = line.trim_end_matches(']').trim_start_matches('[');
            return Ok(Some(if name.eq_ignore_ascii_case("CODEPTR") {
                Section::CodePtr
            } else if name.eq_ignore_ascii_case("STRINGS") {
                Section::Strings
            } else {
                Section::Skip
            }));
        }
        // A field line such as `Sprite number = 30` or BEX `FRAME 1 = A_Chase`
        // is never a header: no vanilla header contains `=`.
        if line.contains('=') {
            return Ok(None);
        }
        let (word, rest) = first_word(line);
        let number = || -> Result<i64, DehError> {
            let (n, _) = first_word(rest);
            if n.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
                Ok(atoi(n))
            } else {
                Err(DehError::BadHeader {
                    line: line_no,
                    text: line.to_owned(),
                })
            }
        };
        let in_range = |section: &'static str, n: i64, len: i64| {
            if (0..len).contains(&n) {
                usize::try_from(n).map_err(|_| DehError::OutOfRange {
                    line: line_no,
                    section,
                    number: n,
                })
            } else {
                Err(DehError::OutOfRange {
                    line: line_no,
                    section,
                    number: n,
                })
            }
        };
        let states = i64::try_from(STATES.len()).unwrap_or(i64::MAX);
        let things = i64::try_from(doom_types::mobj_kind::MobjKind::COUNT).unwrap_or(i64::MAX);
        let section = if word.eq_ignore_ascii_case("Thing") {
            let n = number()?;
            Section::Thing(in_range("Thing", n - 1, things)?)
        } else if word.eq_ignore_ascii_case("Frame") {
            Section::Frame(in_range("Frame", number()?, states)?)
        } else if word.eq_ignore_ascii_case("Pointer") {
            // `Pointer K (Frame N)`: the state changed is N.
            let frame = rest
                .split_once('(')
                .and_then(|(_, r)| r.split_once(')'))
                .map(|(inner, _)| first_word(inner).1)
                .filter(|n| n.starts_with(|c: char| c.is_ascii_digit()))
                .ok_or_else(|| DehError::BadHeader {
                    line: line_no,
                    text: line.to_owned(),
                })?;
            Section::Pointer(in_range("Pointer", atoi(frame), states)?)
        } else if word.eq_ignore_ascii_case("Weapon") {
            Section::Weapon(in_range("Weapon", number()?, NUM_WEAPONS)?)
        } else if word.eq_ignore_ascii_case("Ammo") {
            Section::Ammo(in_range("Ammo", number()?, NUM_AMMO)?)
        } else if word.eq_ignore_ascii_case("Misc") {
            Section::Misc
        } else if word.eq_ignore_ascii_case("Cheat") {
            Section::Cheat
        } else if word.eq_ignore_ascii_case("Sound") {
            // Chocolate Doom accepts Sound sections but ignores their fields.
            Section::Sound
        } else if word.eq_ignore_ascii_case("Sprite") {
            Section::Skip
        } else {
            return Ok(None);
        };
        Ok(Some(section))
    }

    /// A `Key = value` line inside a section.
    fn field_line(&mut self, section: Section, line: &str, line_no: usize) {
        if section == Section::CodePtr {
            self.codeptr_line(line, line_no);
            return;
        }
        let Some((key, value)) = assignment(line) else {
            self.warn(line_no, format_args!("expected Key = value: {line}"));
            return;
        };
        let v = to_i32(atoi(value));
        let op = match section {
            Section::Thing(index) => ThingField::from_key(key).and_then(|field| {
                let value = if field == ThingField::Bits {
                    parse_bits(value)?
                } else {
                    v
                };
                Some(DehOp::Thing {
                    index,
                    field,
                    value,
                })
            }),
            Section::Frame(index) => FrameField::from_key(key).map(|field| DehOp::Frame {
                index,
                field,
                value: v,
            }),
            Section::Pointer(frame) => key
                .eq_ignore_ascii_case("Codep Frame")
                .then(|| usize::try_from(v).ok().filter(|k| *k < STATES.len()))
                .flatten()
                .map(|codep_frame| DehOp::Pointer { frame, codep_frame }),
            Section::Weapon(index) => WeaponField::from_key(key).map(|field| DehOp::Weapon {
                index,
                field,
                value: v,
            }),
            Section::Ammo(index) => {
                let field = if key.eq_ignore_ascii_case("Max ammo") {
                    Some(AmmoField::MaxAmmo)
                } else if key.eq_ignore_ascii_case("Per ammo") {
                    Some(AmmoField::PerAmmo)
                } else {
                    None
                };
                field.map(|field| DehOp::Ammo {
                    index,
                    field,
                    value: v,
                })
            }
            Section::Misc => MiscField::from_key(key).map(|field| DehOp::Misc { field, value: v }),
            // Chocolate Doom ignores every Sound field.
            Section::Sound => return,
            Section::Cheat
            | Section::None
            | Section::CodePtr
            | Section::Strings
            | Section::Skip => None,
        };
        match op {
            Some(op) => self.ops.push(op),
            None => self.warn(line_no, format_args!("unknown or invalid field: {line}")),
        }
    }

    /// A `Cheat` line, as Chocolate Doom's `DEH_CheatParseLine`: the value
    /// runs to a NUL or `0xff`; past the vanilla sequence length it is cut
    /// with a warning (unless `*allow-long-cheats*`), and past
    /// `MAX_CHEAT_LEN` it is an error.
    fn cheat_line(&mut self, line: &str, line_no: usize) -> Result<(), DehError> {
        let Some((key, value)) = assignment(line) else {
            self.warn(line_no, "failed to parse assignment");
            return Ok(());
        };
        let Some(cheat) = CheatId::from_deh_name(key) else {
            self.warn(line_no, format_args!("unknown cheat '{key}'"));
            return Ok(());
        };
        let mut sequence = Vec::new();
        for c in value.chars().take_while(|c| !matches!(c, '\0' | '\u{ff}')) {
            if !self.allow_long_cheats && sequence.len() >= cheat.vanilla_sequence().len() {
                self.warn(
                    line_no,
                    "cheat sequence longer than supported by vanilla dehacked",
                );
                break;
            }
            sequence.push(u8::try_from(u32::from(c)).unwrap_or(b'?'));
            if sequence.len() >= MAX_CHEAT_LEN - cheat.parameter_chars() {
                return Err(DehError::CheatTooLong { line: line_no });
            }
        }
        self.ops.push(DehOp::Cheat { cheat, sequence });
        Ok(())
    }

    /// BEX `[CODEPTR]`: `FRAME n = A_Name`.
    fn codeptr_line(&mut self, line: &str, line_no: usize) {
        let parsed = assignment(line).and_then(|(lhs, rhs)| {
            let (word, num) = first_word(lhs);
            if !word.eq_ignore_ascii_case("FRAME") {
                return None;
            }
            let frame = usize::try_from(atoi(num))
                .ok()
                .filter(|f| *f < STATES.len())?;
            Some((frame, Action::from_codeptr_name(rhs)?))
        });
        match parsed {
            Some((frame, action)) => self.ops.push(DehOp::CodePointer { frame, action }),
            None => self.warn(line_no, format_args!("bad [CODEPTR] line: {line}")),
        }
    }

    /// Replay the patch over `tables`, in file order.
    ///
    /// Every op changes the tables except a `[STRINGS]` line whose mnemonic
    /// is not in [`BEX_STRINGS`]; those are counted in
    /// [`ApplyReport::not_applied`].
    ///
    /// # Errors
    ///
    /// [`DehError::BadValue`] if a value does not fit its field: a state,
    /// sprite or sound number out of range, or a duration beyond the tic
    /// range. Nothing past the failing op is applied.
    pub fn apply(&self, tables: &mut InfoTables) -> Result<ApplyReport, DehError> {
        let mut report = ApplyReport::default();
        for op in &self.ops {
            match *op {
                DehOp::Thing {
                    index,
                    field,
                    value,
                } => {
                    let info = tables
                        .mobjinfo
                        .get_mut(index)
                        .ok_or_else(|| bad("Thing", index + 1, field.key(), value))?;
                    apply_thing(info, index, field, value)?;
                }
                DehOp::Frame {
                    index,
                    field,
                    value,
                } => {
                    let st = tables
                        .states
                        .get_mut(index)
                        .ok_or_else(|| bad("Frame", index, field.key(), value))?;
                    apply_frame(st, index, field, value)?;
                }
                DehOp::Pointer { frame, codep_frame } => {
                    // Vanilla copies from `codeptrs[]`, a snapshot of the
                    // original table taken before any patch.
                    let action = STATES
                        .get(codep_frame)
                        .map(|s| s.action)
                        .ok_or_else(|| bad("Pointer", frame, "Codep Frame", codep_frame))?;
                    let st = tables
                        .states
                        .get_mut(frame)
                        .ok_or_else(|| bad("Pointer", frame, "Codep Frame", codep_frame))?;
                    st.action = action;
                }
                DehOp::CodePointer { frame, action } => {
                    let st = tables
                        .states
                        .get_mut(frame)
                        .ok_or_else(|| bad("[CODEPTR]", frame, "FRAME", frame))?;
                    st.action = action as u8;
                }
                DehOp::Weapon {
                    index,
                    field,
                    value,
                } => apply_weapon(tables, index, field, value)?,
                DehOp::Ammo {
                    index,
                    field,
                    value,
                } => {
                    let table = match field {
                        AmmoField::MaxAmmo => &mut tables.max_ammo,
                        AmmoField::PerAmmo => &mut tables.clip_ammo,
                    };
                    let slot = table
                        .get_mut(index)
                        .ok_or_else(|| bad("Ammo", index, field.key(), value))?;
                    *slot = value;
                }
                DehOp::Misc { field, value } => apply_misc(&mut tables.misc, field, value),
                DehOp::Cheat {
                    cheat,
                    ref sequence,
                } => tables.cheats[cheat.index()].clone_from(sequence),
                DehOp::Text { ref from, ref to } => {
                    tables.strings.insert(from.clone(), to.clone());
                }
                // Chocolate Doom matches the mnemonic case-sensitively and
                // ignores one it does not know.
                DehOp::BexString {
                    ref mnemonic,
                    ref value,
                } if BEX_STRINGS.iter().any(|(m, _)| m == mnemonic) => {
                    for (_, original) in BEX_STRINGS.iter().filter(|(m, _)| m == mnemonic) {
                        tables.strings.insert((*original).to_owned(), value.clone());
                    }
                }
                // An unknown mnemonic: Chocolate ignores it.
                DehOp::BexString { .. } => {
                    let name = op.section();
                    match report.not_applied.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, count)) => *count += 1,
                        None => report.not_applied.push((name, 1)),
                    }
                    continue;
                }
            }
            report.applied += 1;
        }
        Ok(report)
    }
}

/// Case-insensitive `strip_prefix` that also requires a word boundary.
fn strip_prefix_ci<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let head = line.get(..prefix.len())?;
    let rest = &line[prefix.len()..];
    (head.eq_ignore_ascii_case(prefix)
        && (rest.is_empty() || rest.starts_with(char::is_whitespace)))
    .then(|| rest.trim_start())
}

/// The two lengths of a `Text X Y` header.
fn text_lengths(args: &str, line: usize) -> Result<(usize, usize), DehError> {
    let mut it = args.split_whitespace();
    let mut next = || {
        it.next()
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or(DehError::BadText {
                line,
                reason: "expected Text <old length> <new length>",
            })
    };
    let from = next()?;
    let to = next()?;
    if from.saturating_add(to) > MAX_TEXT_LEN {
        return Err(DehError::BadText {
            line,
            reason: "text is too long",
        });
    }
    Ok((from, to))
}

/// Chocolate Doom's `TXT_MaxStringLength`: doom.exe keeps its strings on
/// 4-byte boundaries, so a replacement may use the padding after the
/// original's NUL terminator, and no more.
const fn max_replacement_len(len: usize) -> usize {
    (len + 1).next_multiple_of(4) - 1
}

/// Read the `from_len + to_len` characters after a `Text` header. Returns
/// the two strings and the consumed slice (plus one trailing newline).
fn read_text(
    rest: &str,
    from_len: usize,
    to_len: usize,
    line: usize,
) -> Result<(String, String, &str), DehError> {
    let truncated = DehError::BadText {
        line,
        reason: "file ends inside the text",
    };
    let mut chars = rest.char_indices().filter(|(_, c)| *c != '\r');
    let mut take = |n: usize| -> Result<String, DehError> {
        let mut s = String::with_capacity(n);
        for _ in 0..n {
            let (_, c) = chars.next().ok_or_else(|| truncated.clone())?;
            s.push(c);
        }
        Ok(s)
    };
    let from = take(from_len)?;
    let to = take(to_len)?;
    let mut end = chars.next().map_or(rest.len(), |(i, _)| i);
    // Swallow the newline that ends the replacement text.
    if rest[end..].starts_with('\n') {
        end += 1;
    } else if rest[end..].starts_with("\r\n") {
        end += 2;
    }
    Ok((from, to, &rest[..end]))
}

fn bad(
    what: &'static str,
    index: usize,
    field: &'static str,
    value: impl TryInto<i64>,
) -> DehError {
    DehError::BadValue {
        what,
        index,
        field,
        value: value.try_into().unwrap_or(i64::MAX),
    }
}

fn state_ref(index: usize, field: ThingField, value: i32) -> Result<StateNum, DehError> {
    u16::try_from(value)
        .ok()
        .filter(|v| usize::from(*v) < STATES.len())
        .map(StateNum)
        .ok_or_else(|| bad("Thing", index + 1, field.key(), value))
}

fn sound_ref(index: usize, field: ThingField, value: i32) -> Result<SfxId, DehError> {
    u16::try_from(value)
        .ok()
        .filter(|v| usize::from(*v) < SfxId::COUNT)
        .map(SfxId)
        .ok_or_else(|| bad("Thing", index + 1, field.key(), value))
}

fn apply_thing(
    info: &mut MobjInfo,
    index: usize,
    field: ThingField,
    value: i32,
) -> Result<(), DehError> {
    match field {
        ThingField::IdNum => info.doomednum = value,
        ThingField::InitialFrame => info.spawn_state = state_ref(index, field, value)?,
        ThingField::HitPoints => info.spawn_health = value,
        ThingField::FirstMovingFrame => info.see_state = state_ref(index, field, value)?,
        ThingField::AlertSound => info.see_sound = sound_ref(index, field, value)?,
        ThingField::ReactionTime => info.reaction_time = value,
        ThingField::AttackSound => info.attack_sound = sound_ref(index, field, value)?,
        ThingField::InjuryFrame => info.pain_state = state_ref(index, field, value)?,
        ThingField::PainChance => info.pain_chance = value,
        ThingField::PainSound => info.pain_sound = sound_ref(index, field, value)?,
        ThingField::CloseAttackFrame => info.melee_state = state_ref(index, field, value)?,
        ThingField::FarAttackFrame => info.missile_state = state_ref(index, field, value)?,
        ThingField::DeathFrame => info.death_state = state_ref(index, field, value)?,
        ThingField::ExplodingFrame => info.xdeath_state = state_ref(index, field, value)?,
        ThingField::DeathSound => info.death_sound = sound_ref(index, field, value)?,
        ThingField::Speed => info.speed = value,
        ThingField::Width => info.radius = Fixed16_16(value),
        ThingField::Height => info.height = Fixed16_16(value),
        ThingField::Mass => info.mass = value,
        ThingField::MissileDamage => info.damage = value,
        ThingField::ActionSound => info.active_sound = sound_ref(index, field, value)?,
        ThingField::Bits => info.flags = value.cast_unsigned(),
        ThingField::RespawnFrame => info.raise_state = state_ref(index, field, value)?,
    }
    Ok(())
}

fn apply_weapon(
    tables: &mut InfoTables,
    index: usize,
    field: WeaponField,
    value: i32,
) -> Result<(), DehError> {
    let err = || bad("Weapon", index, field.key(), value);
    let state = || {
        u16::try_from(value)
            .ok()
            .filter(|v| usize::from(*v) < STATES.len())
            .map(StateNum)
            .ok_or_else(err)
    };
    let w = tables.weapons.get_mut(index).ok_or_else(err)?;
    match field {
        // 0..4 index `ammo[]`, 5 is `am_noammo`, and vanilla reads 4..8 out of
        // `maxammo[]` (emulated by the fire code). Anything else would read
        // arbitrary memory in vanilla.
        WeaponField::AmmoType => {
            if !(0..8).contains(&value) {
                return Err(err());
            }
            w.ammo = value;
        }
        WeaponField::DeselectFrame => w.upstate = state()?,
        WeaponField::SelectFrame => w.downstate = state()?,
        WeaponField::BobbingFrame => w.readystate = state()?,
        WeaponField::ShootingFrame => w.atkstate = state()?,
        WeaponField::FiringFrame => w.flashstate = state()?,
    }
    Ok(())
}

/// `deh_misc.c`: every value is a plain assignment except
/// `Monsters Infight`, where 202 turns species infighting on and 221 off;
/// Chocolate Doom ignores any other value, and so do we.
const fn apply_misc(misc: &mut crate::tables::MiscInfo, field: MiscField, value: i32) {
    let slot = match field {
        MiscField::InitialHealth => &mut misc.initial_health,
        MiscField::InitialBullets => &mut misc.initial_bullets,
        MiscField::MaxHealth => &mut misc.max_health,
        MiscField::MaxArmor => &mut misc.max_armor,
        MiscField::GreenArmorClass => &mut misc.green_armor_class,
        MiscField::BlueArmorClass => &mut misc.blue_armor_class,
        MiscField::MaxSoulsphere => &mut misc.max_soulsphere,
        MiscField::SoulsphereHealth => &mut misc.soulsphere_health,
        MiscField::MegasphereHealth => &mut misc.megasphere_health,
        MiscField::GodModeHealth => &mut misc.god_mode_health,
        MiscField::IdfaArmor => &mut misc.idfa_armor,
        MiscField::IdfaArmorClass => &mut misc.idfa_armor_class,
        MiscField::IdkfaArmor => &mut misc.idkfa_armor,
        MiscField::IdkfaArmorClass => &mut misc.idkfa_armor_class,
        MiscField::BfgCellsPerShot => &mut misc.bfg_cells_per_shot,
        MiscField::MonstersInfight => {
            match value {
                202 => misc.species_infighting = true,
                221 => misc.species_infighting = false,
                _ => {}
            }
            return;
        }
    };
    *slot = value;
}

fn apply_frame(
    st: &mut MobjStateEntry,
    index: usize,
    field: FrameField,
    value: i32,
) -> Result<(), DehError> {
    let err = || bad("Frame", index, field.key(), value);
    match field {
        FrameField::SpriteNumber => {
            st.sprite = u16::try_from(value)
                .ok()
                .filter(|v| usize::from(*v) < crate::states::sprite_names::SPRITE_NAMES.len())
                .ok_or_else(err)?;
        }
        FrameField::SpriteSubnumber => {
            // Vanilla `FF_FULLBRIGHT` is 0x8000; doom-rs keeps it as 0x80.
            let letter = u8::try_from(value & 0x7FFF)
                .ok()
                .filter(|l| *l < MobjStateEntry::FF_FULLBRIGHT)
                .ok_or_else(err)?;
            let fullbright = if value & 0x8000 != 0 {
                MobjStateEntry::FF_FULLBRIGHT
            } else {
                0
            };
            st.frame = letter | fullbright;
        }
        FrameField::Duration => st.tics = i16::try_from(value).map_err(|_| err())?,
        FrameField::NextFrame => {
            st.next_state = u16::try_from(value)
                .ok()
                .filter(|v| usize::from(*v) < STATES.len())
                .map(StateNum)
                .ok_or_else(err)?;
        }
        // Vanilla `P_SetPsprite` moves a psprite to (misc1, misc2) when misc1
        // is set; mobj states ignore them.
        FrameField::Unknown1 => st.misc1 = value,
        FrameField::Unknown2 => st.misc2 = value,
    }
    Ok(())
}

#[cfg(test)]
mod tests;
