#![allow(missing_docs)]
//! Mobj state machine table with sprite/frame data.
//!
//! Each `MobjStateEntry` carries `sprite` (index into `SPRITE_NAMES`),
//! `frame` (0=A, 1=B, ... plus fullbright bit 0x80), `tics`, `action`,
//! and `next_state`.

const BFG_SOUND: u8 = crate::actions::Action::BfgSound as u8;
const BRAIN_AWAKE: u8 = crate::actions::Action::BrainAwake as u8;
const BRAIN_DIE: u8 = crate::actions::Action::BrainDie as u8;
const BRAIN_EXPLODE: u8 = crate::actions::Action::BrainExplode as u8;
const BRAIN_SCREAM: u8 = crate::actions::Action::BrainScream as u8;
const BRAIN_SPIT: u8 = crate::actions::Action::BrainSpit as u8;
const BRUIS_ATTACK: u8 = crate::actions::Action::BruisAttack as u8;
const BSPI_ATTACK: u8 = crate::actions::Action::BspiAttack as u8;
const CHASE: u8 = crate::actions::Action::Chase as u8;
const CHECK_RELOAD: u8 = crate::actions::Action::CheckReload as u8;
const CLOSE_SHOTGUN2: u8 = crate::actions::Action::CloseShotgun2 as u8;
const CPOS_ATTACK: u8 = crate::actions::Action::CposAttack as u8;
const FACE_TARGET: u8 = crate::actions::Action::FaceTarget as u8;
const FALL: u8 = crate::actions::Action::Fall as u8;
const FAT_ATTACK1: u8 = crate::actions::Action::FatAttack1 as u8;
const FIRE: u8 = crate::actions::Action::Fire as u8;
const FIRE_BFG: u8 = crate::actions::Action::FireBfg as u8;
const FIRE_CGUN: u8 = crate::actions::Action::FireCgun as u8;
const FIRE_MISSILE: u8 = crate::actions::Action::FireMissile as u8;
const FIRE_PISTOL: u8 = crate::actions::Action::FirePistol as u8;
const FIRE_PLASMA: u8 = crate::actions::Action::FirePlasma as u8;
const FIRE_SHOTGUN: u8 = crate::actions::Action::FireShotgun as u8;
const FIRE_SHOTGUN2: u8 = crate::actions::Action::FireShotgun2 as u8;
const GUN_FLASH: u8 = crate::actions::Action::GunFlash as u8;
const LIGHT0: u8 = crate::actions::Action::Light0 as u8;
const LIGHT1: u8 = crate::actions::Action::Light1 as u8;
const LIGHT2: u8 = crate::actions::Action::Light2 as u8;
const LOAD_SHOTGUN2: u8 = crate::actions::Action::LoadShotgun2 as u8;
const LOOK: u8 = crate::actions::Action::Look as u8;
const LOWER: u8 = crate::actions::Action::Lower as u8;
const NONE: u8 = crate::actions::Action::NoAction as u8;
const EXPLODE: u8 = crate::actions::Action::Explode as u8;
const OPEN_SHOTGUN2: u8 = crate::actions::Action::OpenShotgun2 as u8;
const PAIN_ATTACK: u8 = crate::actions::Action::PainAttack as u8;
const POS_ATTACK: u8 = crate::actions::Action::PosAttack as u8;
const PUNCH: u8 = crate::actions::Action::Punch as u8;
const RAISE: u8 = crate::actions::Action::Raise as u8;
const REFIRE: u8 = crate::actions::Action::Refire as u8;
const SARG_ATTACK: u8 = crate::actions::Action::SargAttack as u8;
const SAW: u8 = crate::actions::Action::Saw as u8;
const SCREAM: u8 = crate::actions::Action::Scream as u8;
const XSCREAM: u8 = crate::actions::Action::XScream as u8;
const SKEL_MISSILE: u8 = crate::actions::Action::SkelMissile as u8;
const SKULL_ATTACK: u8 = crate::actions::Action::SkullAttack as u8;
const SPOS_ATTACK: u8 = crate::actions::Action::SposAttack as u8;
const TROO_ATTACK: u8 = crate::actions::Action::TrooAttack as u8;
const VILE_ATTACK: u8 = crate::actions::Action::VileAttack as u8;
const VILE_CHASE: u8 = crate::actions::Action::VileChase as u8;
const VILE_START: u8 = crate::actions::Action::VileStart as u8;
const VILE_TARGET: u8 = crate::actions::Action::VileTarget as u8;
const WEAPON_READY: u8 = crate::actions::Action::WeaponReady as u8;
const PAIN: u8 = crate::actions::Action::Pain as u8;
const SKEL_WHOOSH: u8 = crate::actions::Action::SkelWhoosh as u8;
const SKEL_FIST: u8 = crate::actions::Action::SkelFist as u8;
const FAT_RAISE: u8 = crate::actions::Action::FatRaise as u8;
const FAT_ATTACK2: u8 = crate::actions::Action::FatAttack2 as u8;
const FAT_ATTACK3: u8 = crate::actions::Action::FatAttack3 as u8;
const BOSS_DEATH: u8 = crate::actions::Action::BossDeath as u8;
const CPOS_REFIRE: u8 = crate::actions::Action::CposRefire as u8;
const HEAD_ATTACK: u8 = crate::actions::Action::HeadAttack as u8;
const METAL: u8 = crate::actions::Action::Metal as u8;
const SPID_REFIRE: u8 = crate::actions::Action::SpidRefire as u8;
const BABY_METAL: u8 = crate::actions::Action::BabyMetal as u8;
const HOOF: u8 = crate::actions::Action::Hoof as u8;
const CYBER_ATTACK: u8 = crate::actions::Action::CyberAttack as u8;
const PAIN_DIE: u8 = crate::actions::Action::PainDie as u8;
const KEEN_DIE: u8 = crate::actions::Action::KeenDie as u8;
const START_FIRE: u8 = crate::actions::Action::StartFire as u8;
const FIRE_CRACKLE: u8 = crate::actions::Action::FireCrackle as u8;
const TRACER: u8 = crate::actions::Action::Tracer as u8;
const BFG_SPRAY: u8 = crate::actions::Action::BfgSpray as u8;
const BRAIN_PAIN: u8 = crate::actions::Action::BrainPain as u8;
const SPAWN_SOUND: u8 = crate::actions::Action::SpawnSound as u8;
const SPAWN_FLY: u8 = crate::actions::Action::SpawnFly as u8;
const PLAYER_SCREAM: u8 = crate::actions::Action::PlayerScream as u8;
use crate::mobj::{MobjStateEntry, StateNum};

/// Fullbright bit for frame field.
const FB: u8 = 0x80;

// ---------------------------------------------------------------------------
// Sprite name table
// ---------------------------------------------------------------------------

/// Sprite name constants and lookup table for WAD sprite prefix matching.
pub mod sprite_names {
    pub const SPR_TROO: u16 = 0;
    pub const SPR_SHTG: u16 = 1;
    pub const SPR_PUNG: u16 = 2;
    pub const SPR_PISG: u16 = 3;
    pub const SPR_CHGG: u16 = 4;
    pub const SPR_ROCK: u16 = 5;
    pub const SPR_PLSG: u16 = 6;
    pub const SPR_BFGG: u16 = 7;
    pub const SPR_SAWG: u16 = 8;
    pub const SPR_SHT2: u16 = 9;
    pub const SPR_POSS: u16 = 10;
    pub const SPR_SPOS: u16 = 11;
    pub const SPR_SARG: u16 = 12;
    pub const SPR_HEAD: u16 = 13;
    pub const SPR_BOSS: u16 = 14;
    pub const SPR_BOS2: u16 = 15;
    pub const SPR_CYBR: u16 = 16;
    pub const SPR_SPID: u16 = 17;
    pub const SPR_SKUL: u16 = 18;
    pub const SPR_BSPI: u16 = 19;
    pub const SPR_PAIN: u16 = 20;
    pub const SPR_SKEL: u16 = 21;
    pub const SPR_FATT: u16 = 22;
    pub const SPR_VILE: u16 = 23;
    pub const SPR_CPOS: u16 = 24;
    pub const SPR_KEEN: u16 = 25;
    pub const SPR_BBRN: u16 = 26;
    pub const SPR_PLAY: u16 = 27;
    pub const SPR_BAL1: u16 = 28;
    pub const SPR_BAL2: u16 = 29;
    pub const SPR_MANF: u16 = 30;
    pub const SPR_FATB: u16 = 31;
    pub const SPR_MISL: u16 = 32;
    pub const SPR_PLSS: u16 = 33;
    pub const SPR_PLSE: u16 = 34;
    pub const SPR_BFS1: u16 = 35;
    pub const SPR_BFE1: u16 = 36;
    pub const SPR_BFE2: u16 = 37;
    pub const SPR_RSKE: u16 = 38;
    pub const SPR_APLS: u16 = 39;
    pub const SPR_APBX: u16 = 40;
    pub const SPR_PUFF: u16 = 41;
    pub const SPR_BLUD: u16 = 42;
    pub const SPR_TFOG: u16 = 43;
    pub const SPR_IFOG: u16 = 44;
    pub const SPR_CLIP: u16 = 45;
    pub const SPR_SHEL: u16 = 46;
    pub const SPR_CELL: u16 = 47;
    pub const SPR_AMMO: u16 = 48;
    pub const SPR_SBOX: u16 = 49;
    pub const SPR_BPAK: u16 = 50;
    pub const SPR_MEDI: u16 = 51;
    pub const SPR_STIM: u16 = 52;
    pub const SPR_BON1: u16 = 53;
    pub const SPR_BON2: u16 = 54;
    pub const SPR_SOUL: u16 = 55;
    pub const SPR_PINV: u16 = 56;
    pub const SPR_PINS: u16 = 57;
    pub const SPR_SUIT: u16 = 58;
    pub const SPR_PMAP: u16 = 59;
    pub const SPR_PVIS: u16 = 60;
    pub const SPR_MEGA: u16 = 61;
    pub const SPR_ARM1: u16 = 62;
    pub const SPR_ARM2: u16 = 63;
    pub const SPR_BKEY: u16 = 64;
    pub const SPR_RKEY: u16 = 65;
    pub const SPR_YKEY: u16 = 66;
    pub const SPR_BSKU: u16 = 67;
    pub const SPR_RSKU: u16 = 68;
    pub const SPR_YSKU: u16 = 69;
    pub const SPR_COLU: u16 = 70;
    pub const SPR_TBLU: u16 = 71;
    pub const SPR_TGRN: u16 = 72;
    pub const SPR_TRED: u16 = 73;
    pub const SPR_SMBT: u16 = 74;
    pub const SPR_SMGT: u16 = 75;
    pub const SPR_SMRT: u16 = 76;
    pub const SPR_CEYE: u16 = 77;
    pub const SPR_FSKU: u16 = 78;
    pub const SPR_FIRE: u16 = 79;
    pub const SPR_PLAS: u16 = 80;
    pub const SPR_BAR1: u16 = 81;
    pub const SPR_BEXP: u16 = 82;
    /// Crushed-corpse giblet pile (vanilla `SPR_POL5`, used by `S_GIBS`).
    pub const SPR_POL5: u16 = 83;
    pub const SPR_SSWV: u16 = 84;
    pub const SPR_FBXP: u16 = 85;
    pub const SPR_BAL7: u16 = 86;
    pub const SPR_BOSF: u16 = 87;
    pub const SPR_NONE: u16 = 0xFFFF;

    pub const SPRITE_COUNT: usize = 88;

    /// Sprite name strings for WAD lookup.
    pub const SPRITE_NAMES: [&str; SPRITE_COUNT] = [
        "TROO", "SHTG", "PUNG", "PISG", "CHGG", "ROCK", "PLSG", "BFGG", "SAWG", "SHT2", "POSS",
        "SPOS", "SARG", "HEAD", "BOSS", "BOS2", "CYBR", "SPID", "SKUL", "BSPI", "PAIN", "SKEL",
        "FATT", "VILE", "CPOS", "KEEN", "BBRN", "PLAY", "BAL1", "BAL2", "MANF", "FATB", "MISL",
        "PLSS", "PLSE", "BFS1", "BFE1", "BFE2", "RSKE", "APLS", "APBX", "PUFF", "BLUD", "TFOG",
        "IFOG", "CLIP", "SHEL", "CELL", "AMMO", "SBOX", "BPAK", "MEDI", "STIM", "BON1", "BON2",
        "SOUL", "PINV", "PINS", "SUIT", "PMAP", "PVIS", "MEGA", "ARM1", "ARM2", "BKEY", "RKEY",
        "YKEY", "BSKU", "RSKU", "YSKU", "COLU", "TBLU", "TGRN", "TRED", "SMBT", "SMGT", "SMRT",
        "CEYE", "FSKU", "FIRE", "PLAS", "BAR1", "BEXP", "POL5", "SSWV", "FBXP", "BAL7", "BOSF",
    ];
}

#[allow(
    clippy::wildcard_imports,
    reason = "all ~50 SPR_* constants are used by the state table"
)]
use sprite_names::*;

// ---------------------------------------------------------------------------
// State ID constants
// ---------------------------------------------------------------------------

/// Named indices into the `STATES` table.
pub mod ids {
    // --- Sentinel ---
    pub const S_NULL: u16 = 0;

    // --- Trooper (Zombie Man) ---
    pub const S_POSS_STND: u16 = 1;
    pub const S_POSS_RUN1: u16 = 2;
    pub const S_POSS_RUN2: u16 = 3;

    // --- Sergeant (Shotgun Guy) ---
    pub const S_SPOS_STND: u16 = 4;
    pub const S_SPOS_RUN1: u16 = 5;
    pub const S_SPOS_RUN2: u16 = 6;

    // --- Imp ---
    pub const S_TROO_STND: u16 = 7;
    pub const S_TROO_RUN1: u16 = 8;
    pub const S_TROO_RUN2: u16 = 9;

    // --- Demon (Pink Demon) ---
    pub const S_SARG_STND: u16 = 10;
    pub const S_SARG_RUN1: u16 = 11;
    pub const S_SARG_RUN2: u16 = 12;

    // --- Cacodemon ---
    pub const S_HEAD_STND: u16 = 13;
    pub const S_HEAD_RUN1: u16 = 14;
    pub const S_HEAD_RUN2: u16 = 15;

    // --- Baron of Hell ---
    pub const S_BOSS_STND: u16 = 16;
    pub const S_BOSS_RUN1: u16 = 17;
    pub const S_BOSS_RUN2: u16 = 18;

    // --- Cyberdemon ---
    pub const S_CYBER_STND: u16 = 19;
    pub const S_CYBER_RUN1: u16 = 20;
    pub const S_CYBER_RUN2: u16 = 21;

    // --- Spider Mastermind ---
    pub const S_SPID_STND: u16 = 22;
    pub const S_SPID_RUN1: u16 = 23;
    pub const S_SPID_RUN2: u16 = 24;

    // Death and pain states (original 8 monsters)
    pub const S_POSS_DIE1: u16 = 25;
    pub const S_POSS_DIE2: u16 = 26;
    pub const S_POSS_PAIN: u16 = 27;
    pub const S_SPOS_DIE1: u16 = 28;
    pub const S_SPOS_DIE2: u16 = 29;
    pub const S_SPOS_PAIN: u16 = 30;
    pub const S_TROO_DIE1: u16 = 31;
    pub const S_TROO_DIE2: u16 = 32;
    pub const S_TROO_PAIN: u16 = 33;
    pub const S_SARG_DIE1: u16 = 34;
    pub const S_SARG_DIE2: u16 = 35;
    pub const S_SARG_PAIN: u16 = 36;
    pub const S_HEAD_DIE1: u16 = 37;
    pub const S_HEAD_DIE2: u16 = 38;
    pub const S_HEAD_PAIN: u16 = 39;
    pub const S_BOSS_DIE1: u16 = 40;
    pub const S_BOSS_DIE2: u16 = 41;
    pub const S_BOSS_PAIN: u16 = 42;
    pub const S_CYBER_DIE1: u16 = 43;
    pub const S_CYBER_DIE2: u16 = 44;
    pub const S_CYBER_PAIN: u16 = 45;
    pub const S_SPID_DIE1: u16 = 46;
    pub const S_SPID_DIE2: u16 = 47;
    pub const S_SPID_PAIN: u16 = 48;
    // Extended death frames for original 8 monsters (appended after state 314)
    pub const S_POSS_DIE3: u16 = 315;
    pub const S_POSS_DIE4: u16 = 316;
    pub const S_POSS_DIE5: u16 = 317;
    pub const S_SPOS_DIE3: u16 = 318;
    pub const S_SPOS_DIE4: u16 = 319;
    pub const S_SPOS_DIE5: u16 = 320;
    pub const S_TROO_DIE3: u16 = 321;
    pub const S_TROO_DIE4: u16 = 322;
    pub const S_TROO_DIE5: u16 = 323;
    pub const S_SARG_DIE3: u16 = 324;
    pub const S_SARG_DIE4: u16 = 325;
    pub const S_SARG_DIE5: u16 = 326;
    pub const S_HEAD_DIE3: u16 = 327;
    pub const S_HEAD_DIE4: u16 = 328;
    pub const S_HEAD_DIE5: u16 = 329;
    pub const S_BOSS_DIE3: u16 = 330;
    pub const S_BOSS_DIE4: u16 = 331;
    pub const S_BOSS_DIE5: u16 = 332;
    pub const S_CYBER_DIE3: u16 = 333;
    pub const S_CYBER_DIE4: u16 = 334;
    pub const S_CYBER_DIE5: u16 = 335;
    pub const S_SPID_DIE3: u16 = 336;
    pub const S_SPID_DIE4: u16 = 337;
    pub const S_SPID_DIE5: u16 = 338;
    // Extended death frames for BOS2 (Hell Knight)
    pub const S_BOS2_DIE3: u16 = 339;
    pub const S_BOS2_DIE4: u16 = 340;
    pub const S_BOS2_DIE5: u16 = 341;

    // Attack states
    pub const S_POSS_ATK1: u16 = 49;
    pub const S_POSS_ATK2: u16 = 50;
    pub const S_POSS_ATK3: u16 = 51;
    pub const S_SPOS_ATK1: u16 = 52;
    pub const S_SPOS_ATK2: u16 = 53;
    pub const S_SPOS_ATK3: u16 = 54;
    pub const S_TROO_ATK1: u16 = 55;
    pub const S_TROO_ATK2: u16 = 56;
    pub const S_TROO_ATK3: u16 = 57;
    pub const S_SARG_ATK1: u16 = 58;
    pub const S_SARG_ATK2: u16 = 59;
    pub const S_SARG_ATK3: u16 = 60;

    // -----------------------------------------------------------------------
    // Projectile states (61..90)
    // -----------------------------------------------------------------------
    // Imp fireball (BAL1)
    pub const S_TBALL1: u16 = 61;
    pub const S_TBALL2: u16 = 62;
    pub const S_TBALLX1: u16 = 63;
    pub const S_TBALLX2: u16 = 64;
    pub const S_TBALLX3: u16 = 65;
    // Baron/HK fireball (BAL2)
    pub const S_RBALL1: u16 = 66;
    pub const S_RBALL2: u16 = 67;
    pub const S_RBALLX1: u16 = 68;
    pub const S_RBALLX2: u16 = 69;
    pub const S_RBALLX3: u16 = 70;
    // Rocket (MISL)
    pub const S_ROCKET: u16 = 71;
    pub const S_EXPLODE1: u16 = 72;
    pub const S_EXPLODE2: u16 = 73;
    pub const S_EXPLODE3: u16 = 74;
    // Plasma ball (PLSS/PLSE)
    pub const S_PLASBALL: u16 = 75;
    pub const S_PLASBALL2: u16 = 76;
    pub const S_PLASEXP: u16 = 77;
    pub const S_PLASEXP2: u16 = 78;
    pub const S_PLASEXP3: u16 = 79;
    pub const S_PLASEXP4: u16 = 80;
    // BFG ball (BFS1/BFE1)
    pub const S_BFGSHOT: u16 = 81;
    pub const S_BFGSHOT2: u16 = 82;
    pub const S_BFGLAND: u16 = 83;
    pub const S_BFGLAND2: u16 = 84;
    pub const S_BFGLAND3: u16 = 85;
    pub const S_BFGLAND4: u16 = 86;
    pub const S_BFGLAND5: u16 = 87;
    pub const S_BFGLAND6: u16 = 88;
    // Revenant tracer (RSKE)
    pub const S_TRACER1: u16 = 89;
    pub const S_TRACER2: u16 = 90;
    pub const S_TRACEEXP1: u16 = 91;
    pub const S_TRACEEXP2: u16 = 92;
    pub const S_TRACEEXP3: u16 = 93;
    // Arachnotron plasma (APLS/APBX)
    pub const S_ARACH_PLAZ: u16 = 94;
    pub const S_ARACH_PLAZ2: u16 = 95;
    pub const S_ARACH_PLEX: u16 = 96;
    pub const S_ARACH_PLEX2: u16 = 97;
    pub const S_ARACH_PLEX3: u16 = 98;
    // Mancubus fireball (FATB/MANF)
    pub const S_FATSHOT1: u16 = 99;
    pub const S_FATSHOT2: u16 = 100;
    pub const S_FATSHOTX1: u16 = 101;
    pub const S_FATSHOTX2: u16 = 102;
    pub const S_FATSHOTX3: u16 = 103;

    // -----------------------------------------------------------------------
    // Effect states (104..118)
    // -----------------------------------------------------------------------
    // Bullet puff (PUFF)
    pub const S_PUFF1: u16 = 104;
    pub const S_PUFF2: u16 = 105;
    pub const S_PUFF3: u16 = 106;
    pub const S_PUFF4: u16 = 107;
    // Blood splat (BLUD)
    pub const S_BLOOD1: u16 = 108;
    pub const S_BLOOD2: u16 = 109;
    pub const S_BLOOD3: u16 = 110;
    // Teleport fog (TFOG)
    pub const S_TFOG1: u16 = 111;
    pub const S_TFOG2: u16 = 112;
    pub const S_TFOG3: u16 = 113;
    pub const S_TFOG4: u16 = 114;
    pub const S_TFOG5: u16 = 115;
    // Item respawn fog (IFOG)
    pub const S_IFOG1: u16 = 116;
    pub const S_IFOG2: u16 = 117;
    pub const S_IFOG3: u16 = 118;
    pub const S_IFOG4: u16 = 119;
    pub const S_IFOG5: u16 = 120;

    // -----------------------------------------------------------------------
    // Doom 2 monster states (121..190)
    // -----------------------------------------------------------------------
    // Lost Soul (SKUL)
    pub const S_SKULL_STND: u16 = 121;
    pub const S_SKULL_STND2: u16 = 122;
    pub const S_SKULL_RUN1: u16 = 123;
    pub const S_SKULL_RUN2: u16 = 124;
    pub const S_SKULL_RUN3: u16 = 125;
    pub const S_SKULL_RUN4: u16 = 126;
    pub const S_SKULL_ATK1: u16 = 127;
    pub const S_SKULL_ATK2: u16 = 128;
    pub const S_SKULL_ATK3: u16 = 129;
    pub const S_SKULL_PAIN: u16 = 130;
    pub const S_SKULL_DIE1: u16 = 131;
    pub const S_SKULL_DIE2: u16 = 132;
    pub const S_SKULL_DIE3: u16 = 133;
    pub const S_SKULL_DIE4: u16 = 134;
    pub const S_SKULL_DIE5: u16 = 135;
    // Arachnotron (BSPI)
    pub const S_BSPI_STND: u16 = 136;
    pub const S_BSPI_STND2: u16 = 137;
    pub const S_BSPI_RUN1: u16 = 138;
    pub const S_BSPI_RUN2: u16 = 139;
    pub const S_BSPI_RUN3: u16 = 140;
    pub const S_BSPI_RUN4: u16 = 141;
    pub const S_BSPI_ATK1: u16 = 142;
    pub const S_BSPI_ATK2: u16 = 143;
    pub const S_BSPI_ATK3: u16 = 144;
    pub const S_BSPI_PAIN: u16 = 145;
    pub const S_BSPI_DIE1: u16 = 146;
    pub const S_BSPI_DIE2: u16 = 147;
    pub const S_BSPI_DIE3: u16 = 148;
    pub const S_BSPI_DIE4: u16 = 149;
    pub const S_BSPI_DIE5: u16 = 150;
    // Pain Elemental (PAIN)
    pub const S_PAIN_STND: u16 = 151;
    pub const S_PAIN_STND2: u16 = 152;
    pub const S_PAIN_RUN1: u16 = 153;
    pub const S_PAIN_RUN2: u16 = 154;
    pub const S_PAIN_RUN3: u16 = 155;
    pub const S_PAIN_RUN4: u16 = 156;
    pub const S_PAIN_ATK1: u16 = 157;
    pub const S_PAIN_ATK2: u16 = 158;
    pub const S_PAIN_ATK3: u16 = 159;
    pub const S_PAIN_PAIN1: u16 = 160;
    pub const S_PAIN_DIE1: u16 = 161;
    pub const S_PAIN_DIE2: u16 = 162;
    pub const S_PAIN_DIE3: u16 = 163;
    pub const S_PAIN_DIE4: u16 = 164;
    pub const S_PAIN_DIE5: u16 = 165;
    // Revenant (SKEL)
    pub const S_SKEL_STND: u16 = 166;
    pub const S_SKEL_STND2: u16 = 167;
    pub const S_SKEL_RUN1: u16 = 168;
    pub const S_SKEL_RUN2: u16 = 169;
    pub const S_SKEL_RUN3: u16 = 170;
    pub const S_SKEL_RUN4: u16 = 171;
    pub const S_SKEL_ATK1: u16 = 172;
    pub const S_SKEL_ATK2: u16 = 173;
    pub const S_SKEL_ATK3: u16 = 174;
    pub const S_SKEL_PAIN: u16 = 175;
    pub const S_SKEL_DIE1: u16 = 176;
    pub const S_SKEL_DIE2: u16 = 177;
    pub const S_SKEL_DIE3: u16 = 178;
    pub const S_SKEL_DIE4: u16 = 179;
    pub const S_SKEL_DIE5: u16 = 180;
    // Mancubus (FATT)
    pub const S_FATT_STND: u16 = 181;
    pub const S_FATT_STND2: u16 = 182;
    pub const S_FATT_RUN1: u16 = 183;
    pub const S_FATT_RUN2: u16 = 184;
    pub const S_FATT_RUN3: u16 = 185;
    pub const S_FATT_RUN4: u16 = 186;
    pub const S_FATT_ATK1: u16 = 187;
    pub const S_FATT_ATK2: u16 = 188;
    pub const S_FATT_ATK3: u16 = 189;
    pub const S_FATT_PAIN: u16 = 190;
    pub const S_FATT_DIE1: u16 = 191;
    pub const S_FATT_DIE2: u16 = 192;
    pub const S_FATT_DIE3: u16 = 193;
    pub const S_FATT_DIE4: u16 = 194;
    pub const S_FATT_DIE5: u16 = 195;
    // Arch-Vile (VILE)
    pub const S_VILE_STND: u16 = 196;
    pub const S_VILE_STND2: u16 = 197;
    pub const S_VILE_RUN1: u16 = 198;
    pub const S_VILE_RUN2: u16 = 199;
    pub const S_VILE_RUN3: u16 = 200;
    pub const S_VILE_RUN4: u16 = 201;
    pub const S_VILE_ATK1: u16 = 202;
    pub const S_VILE_ATK2: u16 = 203;
    pub const S_VILE_ATK3: u16 = 204;
    pub const S_VILE_PAIN: u16 = 205;
    pub const S_VILE_DIE1: u16 = 206;
    pub const S_VILE_DIE2: u16 = 207;
    pub const S_VILE_DIE3: u16 = 208;
    pub const S_VILE_DIE4: u16 = 209;
    pub const S_VILE_DIE5: u16 = 210;
    // Chaingunner (CPOS)
    pub const S_CPOS_STND: u16 = 211;
    pub const S_CPOS_STND2: u16 = 212;
    pub const S_CPOS_RUN1: u16 = 213;
    pub const S_CPOS_RUN2: u16 = 214;
    pub const S_CPOS_RUN3: u16 = 215;
    pub const S_CPOS_RUN4: u16 = 216;
    pub const S_CPOS_ATK1: u16 = 217;
    pub const S_CPOS_ATK2: u16 = 218;
    pub const S_CPOS_ATK3: u16 = 219;
    pub const S_CPOS_PAIN: u16 = 220;
    pub const S_CPOS_DIE1: u16 = 221;
    pub const S_CPOS_DIE2: u16 = 222;
    pub const S_CPOS_DIE3: u16 = 223;
    pub const S_CPOS_DIE4: u16 = 224;
    pub const S_CPOS_DIE5: u16 = 225;
    // Hell Knight (BOS2) -- own states
    pub const S_BOS2_STND: u16 = 226;
    pub const S_BOS2_RUN1: u16 = 227;
    pub const S_BOS2_RUN2: u16 = 228;
    pub const S_BOS2_ATK1: u16 = 229;
    pub const S_BOS2_ATK2: u16 = 230;
    pub const S_BOS2_ATK3: u16 = 231;
    pub const S_BOS2_PAIN: u16 = 232;
    pub const S_BOS2_DIE1: u16 = 233;
    pub const S_BOS2_DIE2: u16 = 234;

    // -----------------------------------------------------------------------
    // Weapon states (235..274)
    // -----------------------------------------------------------------------
    // Fist (PUNG)
    pub const S_PUNCH_UP: u16 = 235;
    pub const S_PUNCH_DOWN: u16 = 236;
    pub const S_PUNCH_READY: u16 = 237;
    pub const S_PUNCH1: u16 = 238;
    pub const S_PUNCH2: u16 = 239;
    pub const S_PUNCH3: u16 = 240;
    pub const S_PUNCH4: u16 = 241;
    // Pistol (PISG)
    pub const S_PISTOL_UP: u16 = 242;
    pub const S_PISTOL_DOWN: u16 = 243;
    pub const S_PISTOL_READY: u16 = 244;
    pub const S_PISTOL1: u16 = 245;
    pub const S_PISTOL2: u16 = 246;
    pub const S_PISTOL3: u16 = 247;
    pub const S_PISTOL_FLASH1: u16 = 248;
    pub const S_PISTOL_FLASH2: u16 = 249;
    // Shotgun (SHTG)
    pub const S_SGUN_UP: u16 = 250;
    pub const S_SGUN_DOWN: u16 = 251;
    pub const S_SGUN_READY: u16 = 252;
    pub const S_SGUN1: u16 = 253;
    pub const S_SGUN2: u16 = 254;
    pub const S_SGUN3: u16 = 255;
    pub const S_SGUN4: u16 = 256;
    pub const S_SGUN_FLASH1: u16 = 257;
    pub const S_SGUN_FLASH2: u16 = 258;
    // SSG (SHT2)
    pub const S_DSGUN_UP: u16 = 259;
    pub const S_DSGUN_DOWN: u16 = 260;
    pub const S_DSGUN_READY: u16 = 261;
    pub const S_DSGUN1: u16 = 262;
    pub const S_DSGUN2: u16 = 263;
    pub const S_DSGUN3: u16 = 264;
    pub const S_DSGUN4: u16 = 265;
    pub const S_DSGUN5: u16 = 266;
    pub const S_DSGUN6: u16 = 267;
    pub const S_DSGUN7: u16 = 268;
    pub const S_DSGUN_FLASH1: u16 = 269;
    pub const S_DSGUN_FLASH2: u16 = 270;
    // Chaingun (CHGG)
    pub const S_CHAIN_UP: u16 = 271;
    pub const S_CHAIN_DOWN: u16 = 272;
    pub const S_CHAIN_READY: u16 = 273;
    pub const S_CHAIN1: u16 = 274;
    pub const S_CHAIN2: u16 = 275;
    pub const S_CHAIN_FLASH1: u16 = 276;
    pub const S_CHAIN_FLASH2: u16 = 277;
    // Rocket launcher (ROCK)
    pub const S_MISSILE_UP: u16 = 278;
    pub const S_MISSILE_DOWN: u16 = 279;
    pub const S_MISSILE_READY: u16 = 280;
    pub const S_MISSILE1: u16 = 281;
    pub const S_MISSILE2: u16 = 282;
    pub const S_MISSILE3: u16 = 283;
    pub const S_MISSILE_FLASH1: u16 = 284;
    pub const S_MISSILE_FLASH2: u16 = 285;
    // Plasma gun (PLSG)
    pub const S_PLASMA_UP: u16 = 286;
    pub const S_PLASMA_DOWN: u16 = 287;
    pub const S_PLASMA_READY: u16 = 288;
    pub const S_PLASMA1: u16 = 289;
    pub const S_PLASMA2: u16 = 290;
    // BFG (BFGG)
    pub const S_BFG_UP: u16 = 291;
    pub const S_BFG_DOWN: u16 = 292;
    pub const S_BFG_READY: u16 = 293;
    pub const S_BFG1: u16 = 294;
    pub const S_BFG2: u16 = 295;
    pub const S_BFG_FLASH1: u16 = 296;
    pub const S_BFG_FLASH2: u16 = 297;
    // Chainsaw (SAWG)
    pub const S_SAW_UP: u16 = 298;
    pub const S_SAW_DOWN: u16 = 299;
    pub const S_SAW_READY1: u16 = 300;
    pub const S_SAW_READY2: u16 = 301;
    pub const S_SAW1: u16 = 302;
    pub const S_SAW2: u16 = 303;
    pub const S_SAW3: u16 = 304;

    // -----------------------------------------------------------------------
    // Fire column states (305..308) — Arch-Vile's fire effect
    // -----------------------------------------------------------------------
    pub const S_FIRE1: u16 = 305;
    pub const S_FIRE2: u16 = 306;
    pub const S_FIRE3: u16 = 307;
    pub const S_FIRE4: u16 = 308;

    // -----------------------------------------------------------------------
    // Boss Brain states (309..314)
    // -----------------------------------------------------------------------
    pub const S_BRAIN: u16 = 309;
    pub const S_BRAIN_SEE: u16 = 310;
    pub const S_BRAIN_SPIT: u16 = 311;
    pub const S_BRAIN_DIE1: u16 = 312;
    pub const S_BRAIN_DIE2: u16 = 313;
    pub const S_BRAIN_DIE3: u16 = 314;

    // -----------------------------------------------------------------------
    // Additional original-monster idle/run states (342..353)
    // -----------------------------------------------------------------------
    pub const S_POSS_STND2: u16 = 342;
    pub const S_POSS_RUN3: u16 = 343;
    pub const S_POSS_RUN4: u16 = 344;
    pub const S_SPOS_STND2: u16 = 345;
    pub const S_SPOS_RUN3: u16 = 346;
    pub const S_SPOS_RUN4: u16 = 347;
    pub const S_TROO_STND2: u16 = 348;
    pub const S_TROO_RUN3: u16 = 349;
    pub const S_TROO_RUN4: u16 = 350;
    pub const S_SARG_STND2: u16 = 351;
    pub const S_SARG_RUN3: u16 = 352;
    pub const S_SARG_RUN4: u16 = 353;
    pub const S_PLASMA_FLASH1: u16 = 354;
    pub const S_PLASMA_FLASH2: u16 = 355;
    pub const S_PUNCH5: u16 = 356;
    pub const S_SGUN5: u16 = 357;
    pub const S_CHAIN3: u16 = 358;
    pub const S_CHAIN_FLASH3: u16 = 359;
    pub const S_DSGUN8: u16 = 360;
    pub const S_DSGUN9: u16 = 361;
    pub const S_DSGUN_FLASH3: u16 = 362;
    pub const S_PLASMA3: u16 = 363;
    pub const S_PLASMA4: u16 = 364;
    pub const S_PLASMA5: u16 = 365;
    pub const S_PLAY: u16 = 366;
    pub const S_PLAY_ATK1: u16 = 367;
    pub const S_PLAY_ATK2: u16 = 368;
    pub const S_LIGHTDONE: u16 = 369;

    // -----------------------------------------------------------------------
    // Vanilla-parity states appended for demo-sync timing (370..375)
    // -----------------------------------------------------------------------
    /// Pistol refire state (vanilla `S_PISTOL4`).
    pub const S_PISTOL4: u16 = 370;
    /// Shotgun pump-animation states (vanilla `S_SGUN6..9`).
    pub const S_SGUN6: u16 = 371;
    pub const S_SGUN7: u16 = 372;
    pub const S_SGUN8: u16 = 373;
    pub const S_SGUN9: u16 = 374;
    /// Demon 6th death frame (vanilla `S_SARG_DIE6`).
    pub const S_SARG_DIE6: u16 = 375;
    /// Exploding-barrel idle loop (vanilla `S_BAR1`/`S_BAR2`).  Two 6-tic frames
    /// that cycle forever, keeping the barrel alive and `MF_SOLID` until shot.
    pub const S_BAR1: u16 = 376;
    pub const S_BAR2: u16 = 377;
    /// Exploding-barrel death animation (vanilla `S_BEXP`..`S_BEXP5`).  On death
    /// the barrel runs these five fullbright frames; `A_Explode` fires on entry
    /// to `S_BEXP4` (10-tic frame), dealing 128-radius splash damage.
    pub const S_BEXP: u16 = 378;
    pub const S_BEXP2: u16 = 379;
    pub const S_BEXP3: u16 = 380;
    pub const S_BEXP4: u16 = 381;
    pub const S_BEXP5: u16 = 382;

    /// Over-kill (gib / xdeath) chains, appended so existing state IDs are
    /// unchanged.  Entered from `P_KillMobj` when `health < -spawnhealth` and
    /// the actor has an `xdeath_state` (vanilla `info.c` `xdeathstate`).  The
    /// `A_XScream` on the second frame plays `sfx_slop` and draws no `P_Random`.
    // Trooper (MT_POSSESSED) — S_POSS_XDIE1..9 (9 frames).
    pub const S_POSS_XDIE1: u16 = 383;
    pub const S_POSS_XDIE2: u16 = 384;
    pub const S_POSS_XDIE3: u16 = 385;
    pub const S_POSS_XDIE4: u16 = 386;
    pub const S_POSS_XDIE5: u16 = 387;
    pub const S_POSS_XDIE6: u16 = 388;
    pub const S_POSS_XDIE7: u16 = 389;
    pub const S_POSS_XDIE8: u16 = 390;
    pub const S_POSS_XDIE9: u16 = 391;
    // Sergeant (MT_SHOTGUY) — S_SPOS_XDIE1..9 (9 frames).
    pub const S_SPOS_XDIE1: u16 = 392;
    pub const S_SPOS_XDIE2: u16 = 393;
    pub const S_SPOS_XDIE3: u16 = 394;
    pub const S_SPOS_XDIE4: u16 = 395;
    pub const S_SPOS_XDIE5: u16 = 396;
    pub const S_SPOS_XDIE6: u16 = 397;
    pub const S_SPOS_XDIE7: u16 = 398;
    pub const S_SPOS_XDIE8: u16 = 399;
    pub const S_SPOS_XDIE9: u16 = 400;
    // Imp (MT_TROOP) — S_TROO_XDIE1..8 (8 frames).
    pub const S_TROO_XDIE1: u16 = 401;
    pub const S_TROO_XDIE2: u16 = 402;
    pub const S_TROO_XDIE3: u16 = 403;
    pub const S_TROO_XDIE4: u16 = 404;
    pub const S_TROO_XDIE5: u16 = 405;
    pub const S_TROO_XDIE6: u16 = 406;
    pub const S_TROO_XDIE7: u16 = 407;
    pub const S_TROO_XDIE8: u16 = 408;
    /// Crushed-corpse resting frame (vanilla `S_GIBS`, sprite POL5, tics -1).
    pub const S_GIBS: u16 = 409;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_POSS_RUN5: u16 = 410;
    pub const S_POSS_RUN6: u16 = 411;
    pub const S_POSS_RUN7: u16 = 412;
    pub const S_POSS_RUN8: u16 = 413;
    pub const S_POSS_PAIN2: u16 = 414;
    pub const S_POSS_RAISE1: u16 = 415;
    pub const S_POSS_RAISE2: u16 = 416;
    pub const S_POSS_RAISE3: u16 = 417;
    pub const S_POSS_RAISE4: u16 = 418;
    pub const S_SPOS_RUN5: u16 = 419;
    pub const S_SPOS_RUN6: u16 = 420;
    pub const S_SPOS_RUN7: u16 = 421;
    pub const S_SPOS_RUN8: u16 = 422;
    pub const S_SPOS_PAIN2: u16 = 423;
    pub const S_SPOS_RAISE1: u16 = 424;
    pub const S_SPOS_RAISE2: u16 = 425;
    pub const S_SPOS_RAISE3: u16 = 426;
    pub const S_SPOS_RAISE4: u16 = 427;
    pub const S_SPOS_RAISE5: u16 = 428;
    pub const S_VILE_RUN5: u16 = 429;
    pub const S_VILE_RUN6: u16 = 430;
    pub const S_VILE_RUN7: u16 = 431;
    pub const S_VILE_RUN8: u16 = 432;
    pub const S_VILE_RUN9: u16 = 433;
    pub const S_VILE_RUN10: u16 = 434;
    pub const S_VILE_RUN11: u16 = 435;
    pub const S_VILE_RUN12: u16 = 436;
    pub const S_VILE_ATK4: u16 = 437;
    pub const S_VILE_ATK5: u16 = 438;
    pub const S_VILE_ATK6: u16 = 439;
    pub const S_VILE_ATK7: u16 = 440;
    pub const S_VILE_ATK8: u16 = 441;
    pub const S_VILE_ATK9: u16 = 442;
    pub const S_VILE_ATK10: u16 = 443;
    pub const S_VILE_ATK11: u16 = 444;
    pub const S_VILE_PAIN2: u16 = 445;
    pub const S_VILE_DIE6: u16 = 446;
    pub const S_VILE_DIE7: u16 = 447;
    pub const S_VILE_DIE8: u16 = 448;
    pub const S_VILE_DIE9: u16 = 449;
    pub const S_VILE_DIE10: u16 = 450;
    pub const S_SKEL_RUN5: u16 = 451;
    pub const S_SKEL_RUN6: u16 = 452;
    pub const S_SKEL_RUN7: u16 = 453;
    pub const S_SKEL_RUN8: u16 = 454;
    pub const S_SKEL_RUN9: u16 = 455;
    pub const S_SKEL_RUN10: u16 = 456;
    pub const S_SKEL_RUN11: u16 = 457;
    pub const S_SKEL_RUN12: u16 = 458;
    pub const S_SKEL_FIST1: u16 = 459;
    pub const S_SKEL_FIST2: u16 = 460;
    pub const S_SKEL_FIST3: u16 = 461;
    pub const S_SKEL_FIST4: u16 = 462;
    pub const S_SKEL_MISS1: u16 = 463;
    pub const S_SKEL_MISS2: u16 = 464;
    pub const S_SKEL_MISS3: u16 = 465;
    pub const S_SKEL_MISS4: u16 = 466;
    pub const S_SKEL_PAIN2: u16 = 467;
    pub const S_SKEL_DIE6: u16 = 468;
    pub const S_SKEL_RAISE1: u16 = 469;
    pub const S_SKEL_RAISE2: u16 = 470;
    pub const S_SKEL_RAISE3: u16 = 471;
    pub const S_SKEL_RAISE4: u16 = 472;
    pub const S_SKEL_RAISE5: u16 = 473;
    pub const S_SKEL_RAISE6: u16 = 474;
    pub const S_FATT_RUN5: u16 = 475;
    pub const S_FATT_RUN6: u16 = 476;
    pub const S_FATT_RUN7: u16 = 477;
    pub const S_FATT_RUN8: u16 = 478;
    pub const S_FATT_RUN9: u16 = 479;
    pub const S_FATT_RUN10: u16 = 480;
    pub const S_FATT_RUN11: u16 = 481;
    pub const S_FATT_RUN12: u16 = 482;
    pub const S_FATT_ATK4: u16 = 483;
    pub const S_FATT_ATK5: u16 = 484;
    pub const S_FATT_ATK6: u16 = 485;
    pub const S_FATT_ATK7: u16 = 486;
    pub const S_FATT_ATK8: u16 = 487;
    pub const S_FATT_ATK9: u16 = 488;
    pub const S_FATT_ATK10: u16 = 489;
    pub const S_FATT_PAIN2: u16 = 490;
    pub const S_FATT_DIE6: u16 = 491;
    pub const S_FATT_DIE7: u16 = 492;
    pub const S_FATT_DIE8: u16 = 493;
    pub const S_FATT_DIE9: u16 = 494;
    pub const S_FATT_DIE10: u16 = 495;
    pub const S_FATT_RAISE1: u16 = 496;
    pub const S_FATT_RAISE2: u16 = 497;
    pub const S_FATT_RAISE3: u16 = 498;
    pub const S_FATT_RAISE4: u16 = 499;
    pub const S_FATT_RAISE5: u16 = 500;
    pub const S_FATT_RAISE6: u16 = 501;
    pub const S_FATT_RAISE7: u16 = 502;
    pub const S_FATT_RAISE8: u16 = 503;
    pub const S_CPOS_RUN5: u16 = 504;
    pub const S_CPOS_RUN6: u16 = 505;
    pub const S_CPOS_RUN7: u16 = 506;
    pub const S_CPOS_RUN8: u16 = 507;
    pub const S_CPOS_ATK4: u16 = 508;
    pub const S_CPOS_PAIN2: u16 = 509;
    pub const S_CPOS_DIE6: u16 = 510;
    pub const S_CPOS_DIE7: u16 = 511;
    pub const S_CPOS_XDIE1: u16 = 512;
    pub const S_CPOS_XDIE2: u16 = 513;
    pub const S_CPOS_XDIE3: u16 = 514;
    pub const S_CPOS_XDIE4: u16 = 515;
    pub const S_CPOS_XDIE5: u16 = 516;
    pub const S_CPOS_XDIE6: u16 = 517;
    pub const S_CPOS_RAISE1: u16 = 518;
    pub const S_CPOS_RAISE2: u16 = 519;
    pub const S_CPOS_RAISE3: u16 = 520;
    pub const S_CPOS_RAISE4: u16 = 521;
    pub const S_CPOS_RAISE5: u16 = 522;
    pub const S_CPOS_RAISE6: u16 = 523;
    pub const S_CPOS_RAISE7: u16 = 524;
    pub const S_TROO_RUN5: u16 = 525;
    pub const S_TROO_RUN6: u16 = 526;
    pub const S_TROO_RUN7: u16 = 527;
    pub const S_TROO_RUN8: u16 = 528;
    pub const S_TROO_PAIN2: u16 = 529;
    pub const S_TROO_RAISE1: u16 = 530;
    pub const S_TROO_RAISE2: u16 = 531;
    pub const S_TROO_RAISE3: u16 = 532;
    pub const S_TROO_RAISE4: u16 = 533;
    pub const S_TROO_RAISE5: u16 = 534;
    pub const S_SARG_RUN5: u16 = 535;
    pub const S_SARG_RUN6: u16 = 536;
    pub const S_SARG_RUN7: u16 = 537;
    pub const S_SARG_RUN8: u16 = 538;
    pub const S_SARG_PAIN2: u16 = 539;
    pub const S_SARG_RAISE1: u16 = 540;
    pub const S_SARG_RAISE2: u16 = 541;
    pub const S_SARG_RAISE3: u16 = 542;
    pub const S_SARG_RAISE4: u16 = 543;
    pub const S_SARG_RAISE5: u16 = 544;
    pub const S_SARG_RAISE6: u16 = 545;
    pub const S_HEAD_ATK1: u16 = 546;
    pub const S_HEAD_ATK2: u16 = 547;
    pub const S_HEAD_ATK3: u16 = 548;
    pub const S_HEAD_PAIN2: u16 = 549;
    pub const S_HEAD_PAIN3: u16 = 550;
    pub const S_HEAD_DIE6: u16 = 551;
    pub const S_HEAD_RAISE1: u16 = 552;
    pub const S_HEAD_RAISE2: u16 = 553;
    pub const S_HEAD_RAISE3: u16 = 554;
    pub const S_HEAD_RAISE4: u16 = 555;
    pub const S_HEAD_RAISE5: u16 = 556;
    pub const S_HEAD_RAISE6: u16 = 557;
    pub const S_BOSS_STND2: u16 = 558;
    pub const S_BOSS_RUN3: u16 = 559;
    pub const S_BOSS_RUN4: u16 = 560;
    pub const S_BOSS_RUN5: u16 = 561;
    pub const S_BOSS_RUN6: u16 = 562;
    pub const S_BOSS_RUN7: u16 = 563;
    pub const S_BOSS_RUN8: u16 = 564;
    pub const S_BOSS_ATK1: u16 = 565;
    pub const S_BOSS_ATK2: u16 = 566;
    pub const S_BOSS_ATK3: u16 = 567;
    pub const S_BOSS_PAIN2: u16 = 568;
    pub const S_BOSS_DIE6: u16 = 569;
    pub const S_BOSS_DIE7: u16 = 570;
    pub const S_BOSS_RAISE1: u16 = 571;
    pub const S_BOSS_RAISE2: u16 = 572;
    pub const S_BOSS_RAISE3: u16 = 573;
    pub const S_BOSS_RAISE4: u16 = 574;
    pub const S_BOSS_RAISE5: u16 = 575;
    pub const S_BOSS_RAISE6: u16 = 576;
    pub const S_BOSS_RAISE7: u16 = 577;
    pub const S_BOS2_STND2: u16 = 578;
    pub const S_BOS2_RUN3: u16 = 579;
    pub const S_BOS2_RUN4: u16 = 580;
    pub const S_BOS2_RUN5: u16 = 581;
    pub const S_BOS2_RUN6: u16 = 582;
    pub const S_BOS2_RUN7: u16 = 583;
    pub const S_BOS2_RUN8: u16 = 584;
    pub const S_BOS2_PAIN2: u16 = 585;
    pub const S_BOS2_DIE6: u16 = 586;
    pub const S_BOS2_DIE7: u16 = 587;
    pub const S_BOS2_RAISE1: u16 = 588;
    pub const S_BOS2_RAISE2: u16 = 589;
    pub const S_BOS2_RAISE3: u16 = 590;
    pub const S_BOS2_RAISE4: u16 = 591;
    pub const S_BOS2_RAISE5: u16 = 592;
    pub const S_BOS2_RAISE6: u16 = 593;
    pub const S_BOS2_RAISE7: u16 = 594;
    pub const S_SKULL_ATK4: u16 = 595;
    pub const S_SKULL_PAIN2: u16 = 596;
    pub const S_SKULL_DIE6: u16 = 597;
    pub const S_SPID_STND2: u16 = 598;
    pub const S_SPID_RUN3: u16 = 599;
    pub const S_SPID_RUN4: u16 = 600;
    pub const S_SPID_RUN5: u16 = 601;
    pub const S_SPID_RUN6: u16 = 602;
    pub const S_SPID_RUN7: u16 = 603;
    pub const S_SPID_RUN8: u16 = 604;
    pub const S_SPID_RUN9: u16 = 605;
    pub const S_SPID_RUN10: u16 = 606;
    pub const S_SPID_RUN11: u16 = 607;
    pub const S_SPID_RUN12: u16 = 608;
    pub const S_SPID_ATK1: u16 = 609;
    pub const S_SPID_ATK2: u16 = 610;
    pub const S_SPID_ATK3: u16 = 611;
    pub const S_SPID_ATK4: u16 = 612;
    pub const S_SPID_PAIN2: u16 = 613;
    pub const S_SPID_DIE6: u16 = 614;
    pub const S_SPID_DIE7: u16 = 615;
    pub const S_SPID_DIE8: u16 = 616;
    pub const S_SPID_DIE9: u16 = 617;
    pub const S_SPID_DIE10: u16 = 618;
    pub const S_SPID_DIE11: u16 = 619;
    pub const S_BSPI_SIGHT: u16 = 620;
    pub const S_BSPI_RUN5: u16 = 621;
    pub const S_BSPI_RUN6: u16 = 622;
    pub const S_BSPI_RUN7: u16 = 623;
    pub const S_BSPI_RUN8: u16 = 624;
    pub const S_BSPI_RUN9: u16 = 625;
    pub const S_BSPI_RUN10: u16 = 626;
    pub const S_BSPI_RUN11: u16 = 627;
    pub const S_BSPI_RUN12: u16 = 628;
    pub const S_BSPI_ATK4: u16 = 629;
    pub const S_BSPI_PAIN2: u16 = 630;
    pub const S_BSPI_DIE6: u16 = 631;
    pub const S_BSPI_DIE7: u16 = 632;
    pub const S_BSPI_RAISE1: u16 = 633;
    pub const S_BSPI_RAISE2: u16 = 634;
    pub const S_BSPI_RAISE3: u16 = 635;
    pub const S_BSPI_RAISE4: u16 = 636;
    pub const S_BSPI_RAISE5: u16 = 637;
    pub const S_BSPI_RAISE6: u16 = 638;
    pub const S_BSPI_RAISE7: u16 = 639;
    pub const S_CYBER_STND2: u16 = 640;
    pub const S_CYBER_RUN3: u16 = 641;
    pub const S_CYBER_RUN4: u16 = 642;
    pub const S_CYBER_RUN5: u16 = 643;
    pub const S_CYBER_RUN6: u16 = 644;
    pub const S_CYBER_RUN7: u16 = 645;
    pub const S_CYBER_RUN8: u16 = 646;
    pub const S_CYBER_ATK1: u16 = 647;
    pub const S_CYBER_ATK2: u16 = 648;
    pub const S_CYBER_ATK3: u16 = 649;
    pub const S_CYBER_ATK4: u16 = 650;
    pub const S_CYBER_ATK5: u16 = 651;
    pub const S_CYBER_ATK6: u16 = 652;
    pub const S_CYBER_DIE6: u16 = 653;
    pub const S_CYBER_DIE7: u16 = 654;
    pub const S_CYBER_DIE8: u16 = 655;
    pub const S_CYBER_DIE9: u16 = 656;
    pub const S_CYBER_DIE10: u16 = 657;
    pub const S_PAIN_RUN5: u16 = 658;
    pub const S_PAIN_RUN6: u16 = 659;
    pub const S_PAIN_ATK4: u16 = 660;
    pub const S_PAIN_PAIN: u16 = 661;
    pub const S_PAIN_PAIN2: u16 = 662;
    pub const S_PAIN_DIE6: u16 = 663;
    pub const S_PAIN_RAISE1: u16 = 664;
    pub const S_PAIN_RAISE2: u16 = 665;
    pub const S_PAIN_RAISE3: u16 = 666;
    pub const S_PAIN_RAISE4: u16 = 667;
    pub const S_PAIN_RAISE5: u16 = 668;
    pub const S_PAIN_RAISE6: u16 = 669;
    pub const S_SSWV_STND: u16 = 670;
    pub const S_SSWV_STND2: u16 = 671;
    pub const S_SSWV_RUN1: u16 = 672;
    pub const S_SSWV_RUN2: u16 = 673;
    pub const S_SSWV_RUN3: u16 = 674;
    pub const S_SSWV_RUN4: u16 = 675;
    pub const S_SSWV_RUN5: u16 = 676;
    pub const S_SSWV_RUN6: u16 = 677;
    pub const S_SSWV_RUN7: u16 = 678;
    pub const S_SSWV_RUN8: u16 = 679;
    pub const S_SSWV_ATK1: u16 = 680;
    pub const S_SSWV_ATK2: u16 = 681;
    pub const S_SSWV_ATK3: u16 = 682;
    pub const S_SSWV_ATK4: u16 = 683;
    pub const S_SSWV_ATK5: u16 = 684;
    pub const S_SSWV_ATK6: u16 = 685;
    pub const S_SSWV_PAIN: u16 = 686;
    pub const S_SSWV_PAIN2: u16 = 687;
    pub const S_SSWV_DIE1: u16 = 688;
    pub const S_SSWV_DIE2: u16 = 689;
    pub const S_SSWV_DIE3: u16 = 690;
    pub const S_SSWV_DIE4: u16 = 691;
    pub const S_SSWV_DIE5: u16 = 692;
    pub const S_SSWV_XDIE1: u16 = 693;
    pub const S_SSWV_XDIE2: u16 = 694;
    pub const S_SSWV_XDIE3: u16 = 695;
    pub const S_SSWV_XDIE4: u16 = 696;
    pub const S_SSWV_XDIE5: u16 = 697;
    pub const S_SSWV_XDIE6: u16 = 698;
    pub const S_SSWV_XDIE7: u16 = 699;
    pub const S_SSWV_XDIE8: u16 = 700;
    pub const S_SSWV_XDIE9: u16 = 701;
    pub const S_SSWV_RAISE1: u16 = 702;
    pub const S_SSWV_RAISE2: u16 = 703;
    pub const S_SSWV_RAISE3: u16 = 704;
    pub const S_SSWV_RAISE4: u16 = 705;
    pub const S_SSWV_RAISE5: u16 = 706;
    pub const S_KEENSTND: u16 = 707;
    pub const S_COMMKEEN: u16 = 708;
    pub const S_COMMKEEN2: u16 = 709;
    pub const S_COMMKEEN3: u16 = 710;
    pub const S_COMMKEEN4: u16 = 711;
    pub const S_COMMKEEN5: u16 = 712;
    pub const S_COMMKEEN6: u16 = 713;
    pub const S_COMMKEEN7: u16 = 714;
    pub const S_COMMKEEN8: u16 = 715;
    pub const S_COMMKEEN9: u16 = 716;
    pub const S_COMMKEEN10: u16 = 717;
    pub const S_COMMKEEN11: u16 = 718;
    pub const S_COMMKEEN12: u16 = 719;
    pub const S_KEENPAIN: u16 = 720;
    pub const S_KEENPAIN2: u16 = 721;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_FIRE5: u16 = 722;
    pub const S_FIRE6: u16 = 723;
    pub const S_FIRE7: u16 = 724;
    pub const S_FIRE8: u16 = 725;
    pub const S_FIRE9: u16 = 726;
    pub const S_FIRE10: u16 = 727;
    pub const S_FIRE11: u16 = 728;
    pub const S_FIRE12: u16 = 729;
    pub const S_FIRE13: u16 = 730;
    pub const S_FIRE14: u16 = 731;
    pub const S_FIRE15: u16 = 732;
    pub const S_FIRE16: u16 = 733;
    pub const S_FIRE17: u16 = 734;
    pub const S_FIRE18: u16 = 735;
    pub const S_FIRE19: u16 = 736;
    pub const S_FIRE20: u16 = 737;
    pub const S_FIRE21: u16 = 738;
    pub const S_FIRE22: u16 = 739;
    pub const S_FIRE23: u16 = 740;
    pub const S_FIRE24: u16 = 741;
    pub const S_FIRE25: u16 = 742;
    pub const S_FIRE26: u16 = 743;
    pub const S_FIRE27: u16 = 744;
    pub const S_FIRE28: u16 = 745;
    pub const S_FIRE29: u16 = 746;
    pub const S_FIRE30: u16 = 747;
    pub const S_SMOKE1: u16 = 748;
    pub const S_SMOKE2: u16 = 749;
    pub const S_SMOKE3: u16 = 750;
    pub const S_SMOKE4: u16 = 751;
    pub const S_SMOKE5: u16 = 752;
    pub const S_TRACER: u16 = 753;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_VILE_HEAL1: u16 = 754;
    pub const S_VILE_HEAL2: u16 = 755;
    pub const S_VILE_HEAL3: u16 = 756;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_BRBALL1: u16 = 757;
    pub const S_BRBALL2: u16 = 758;
    pub const S_BRBALLX1: u16 = 759;
    pub const S_BRBALLX2: u16 = 760;
    pub const S_BRBALLX3: u16 = 761;
    pub const S_ARACH_PLEX4: u16 = 762;
    pub const S_ARACH_PLEX5: u16 = 763;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_PLASEXP5: u16 = 764;

    // -----------------------------------------------------------------------
    // Vanilla monster states appended for info.c chain parity (M10)
    // -----------------------------------------------------------------------
    pub const S_BFGEXP: u16 = 765;
    pub const S_BFGEXP2: u16 = 766;
    pub const S_BFGEXP3: u16 = 767;
    pub const S_BFGEXP4: u16 = 768;
    pub const S_BRAIN_PAIN: u16 = 769;
    pub const S_BRAIN_DIE4: u16 = 770;
    pub const S_BRAINEYE: u16 = 771;
    pub const S_BRAINEYESEE: u16 = 772;
    pub const S_BRAINEYE1: u16 = 773;
    pub const S_SPAWN1: u16 = 774;
    pub const S_SPAWN2: u16 = 775;
    pub const S_SPAWN3: u16 = 776;
    pub const S_SPAWN4: u16 = 777;
    pub const S_SPAWNFIRE1: u16 = 778;
    pub const S_SPAWNFIRE2: u16 = 779;
    pub const S_SPAWNFIRE3: u16 = 780;
    pub const S_SPAWNFIRE4: u16 = 781;
    pub const S_SPAWNFIRE5: u16 = 782;
    pub const S_SPAWNFIRE6: u16 = 783;
    pub const S_SPAWNFIRE7: u16 = 784;
    pub const S_SPAWNFIRE8: u16 = 785;
    pub const S_BRAINEXPLODE1: u16 = 786;
    pub const S_BRAINEXPLODE2: u16 = 787;
    pub const S_BRAINEXPLODE3: u16 = 788;

    // -----------------------------------------------------------------------
    // Vanilla player states (info.c), used by the Doom II cast call (M12)
    // -----------------------------------------------------------------------
    pub const S_PLAY_RUN1: u16 = 789;
    pub const S_PLAY_RUN2: u16 = 790;
    pub const S_PLAY_RUN3: u16 = 791;
    pub const S_PLAY_RUN4: u16 = 792;
    pub const S_PLAY_PAIN: u16 = 793;
    pub const S_PLAY_PAIN2: u16 = 794;
    pub const S_PLAY_DIE1: u16 = 795;
    pub const S_PLAY_DIE2: u16 = 796;
    pub const S_PLAY_DIE3: u16 = 797;
    pub const S_PLAY_DIE4: u16 = 798;
    pub const S_PLAY_DIE5: u16 = 799;
    pub const S_PLAY_DIE6: u16 = 800;
    pub const S_PLAY_DIE7: u16 = 801;
    pub const S_PLAY_XDIE1: u16 = 802;
    pub const S_PLAY_XDIE2: u16 = 803;
    pub const S_PLAY_XDIE3: u16 = 804;
    pub const S_PLAY_XDIE4: u16 = 805;
    pub const S_PLAY_XDIE5: u16 = 806;
    pub const S_PLAY_XDIE6: u16 = 807;
    pub const S_PLAY_XDIE7: u16 = 808;
    pub const S_PLAY_XDIE8: u16 = 809;
    pub const S_PLAY_XDIE9: u16 = 810;

    /// Total number of entries in the `STATES` table.
    pub const STATES_COUNT: usize = 811;
}

// ---------------------------------------------------------------------------
// Helper macro for state entries
// ---------------------------------------------------------------------------

/// Shorthand for `MobjStateEntry` construction.
macro_rules! st {
    ($spr:expr, $fr:expr, $t:expr, $act:expr, $nxt:expr) => {
        MobjStateEntry {
            sprite: $spr,
            frame: $fr,
            tics: $t,
            action: $act,
            next_state: StateNum($nxt),
        }
    };
}

// ---------------------------------------------------------------------------
// Global state table
// ---------------------------------------------------------------------------

/// The global Mobj state machine table.
pub static STATES: &[MobjStateEntry] = &[
    // 0: S_NULL
    st!(SPR_NONE, 0, -1, NONE, ids::S_NULL),
    // === Original monsters (1..60) ===

    // --- Trooper (1..3) ---
    st!(SPR_POSS, 0, 10, LOOK, ids::S_POSS_STND2), // 1: S_POSS_STND
    st!(SPR_POSS, 0, 4, CHASE, ids::S_POSS_RUN2),  // 2: S_POSS_RUN1
    st!(SPR_POSS, 0, 4, CHASE, ids::S_POSS_RUN3),  // 3: S_POSS_RUN2
    // --- Sergeant (4..6) --- vanilla S_SPOS_RUN* tics = 3
    st!(SPR_SPOS, 0, 10, LOOK, ids::S_SPOS_STND2), // 4: S_SPOS_STND
    st!(SPR_SPOS, 0, 3, CHASE, ids::S_SPOS_RUN2),  // 5: S_SPOS_RUN1
    st!(SPR_SPOS, 0, 3, CHASE, ids::S_SPOS_RUN3),  // 6: S_SPOS_RUN2
    // --- Imp (7..9) --- vanilla S_TROO_RUN* tics = 3
    st!(SPR_TROO, 0, 10, LOOK, ids::S_TROO_STND2), // 7: S_TROO_STND
    st!(SPR_TROO, 0, 3, CHASE, ids::S_TROO_RUN2),  // 8: S_TROO_RUN1
    st!(SPR_TROO, 0, 3, CHASE, ids::S_TROO_RUN3),  // 9: S_TROO_RUN2
    // --- Demon (10..12) --- vanilla S_SARG_RUN* tics = 2
    st!(SPR_SARG, 0, 10, LOOK, ids::S_SARG_STND2), // 10: S_SARG_STND
    st!(SPR_SARG, 0, 2, CHASE, ids::S_SARG_RUN2),  // 11: S_SARG_RUN1
    st!(SPR_SARG, 0, 2, CHASE, ids::S_SARG_RUN3),  // 12: S_SARG_RUN2
    // --- Cacodemon (13..15) --- vanilla S_HEAD_RUN1 tics = 3
    st!(SPR_HEAD, 0, 10, LOOK, ids::S_HEAD_STND), // 13: S_HEAD_STND
    st!(SPR_HEAD, 0, 3, CHASE, ids::S_HEAD_RUN1), // 14: S_HEAD_RUN1
    st!(SPR_HEAD, 1, 3, CHASE, ids::S_HEAD_RUN1),
    // --- Baron of Hell (16..18) --- vanilla S_BOSS_RUN* tics = 3
    st!(SPR_BOSS, 0, 10, LOOK, ids::S_BOSS_STND2), // 16: S_BOSS_STND
    st!(SPR_BOSS, 0, 3, CHASE, ids::S_BOSS_RUN2),  // 17: S_BOSS_RUN1
    st!(SPR_BOSS, 0, 3, CHASE, ids::S_BOSS_RUN3),  // 18: S_BOSS_RUN2
    // --- Cyberdemon (19..21) --- vanilla S_CYBER_RUN* tics = 3
    st!(SPR_CYBR, 0, 10, LOOK, ids::S_CYBER_STND2), // 19: S_CYBER_STND
    st!(SPR_CYBR, 0, 3, HOOF, ids::S_CYBER_RUN2),   // 20: S_CYBER_RUN1
    st!(SPR_CYBR, 0, 3, CHASE, ids::S_CYBER_RUN3),  // 21: S_CYBER_RUN2
    // --- Spider Mastermind (22..24) --- vanilla S_SPID_RUN* tics = 3
    st!(SPR_SPID, 0, 10, LOOK, ids::S_SPID_STND2), // 22: S_SPID_STND
    st!(SPR_SPID, 0, 3, METAL, ids::S_SPID_RUN2),  // 23: S_SPID_RUN1
    st!(SPR_SPID, 0, 3, CHASE, ids::S_SPID_RUN3),  // 24: S_SPID_RUN2
    // === Death and pain states (25..48) ===
    // Trooper — death starts at WAD frame H(7), pain at G(6)
    // vanilla POSS die: 7/5/-, 8/5/Scream, 9/5/Fall, 10/5/-, 11/-1
    st!(SPR_POSS, 7, 5, NONE, ids::S_POSS_DIE2), // 25: S_POSS_DIE1
    st!(SPR_POSS, 8, 5, SCREAM, ids::S_POSS_DIE3), // 26: S_POSS_DIE2
    st!(SPR_POSS, 6, 3, NONE, ids::S_POSS_PAIN2), // 27: S_POSS_PAIN
    // Sergeant — vanilla SPOS die: 7/5/-, 8/5/Scream, 9/5/Fall, 10/5/-, 11/-1
    st!(SPR_SPOS, 7, 5, NONE, ids::S_SPOS_DIE2), // 28: S_SPOS_DIE1
    st!(SPR_SPOS, 8, 5, SCREAM, ids::S_SPOS_DIE3), // 29: S_SPOS_DIE2
    st!(SPR_SPOS, 6, 3, NONE, ids::S_SPOS_PAIN2), // 30: S_SPOS_PAIN
    // Imp — vanilla TROO die: 8/8/-, 9/8/Scream, 10/6/-, 11/6/Fall, 12/-1
    st!(SPR_TROO, 8, 8, NONE, ids::S_TROO_DIE2), // 31: S_TROO_DIE1
    st!(SPR_TROO, 9, 8, SCREAM, ids::S_TROO_DIE3), // 32: S_TROO_DIE2
    st!(SPR_TROO, 7, 2, NONE, ids::S_TROO_PAIN2), // 33: S_TROO_PAIN
    // Demon — vanilla SARG die: 8/8/-, 9/8/Scream, 10/4/-, 11/4/Fall, 12/4/-, 13/-1
    st!(SPR_SARG, 8, 8, NONE, ids::S_SARG_DIE2), // 34: S_SARG_DIE1
    st!(SPR_SARG, 9, 8, SCREAM, ids::S_SARG_DIE3), // 35: S_SARG_DIE2
    st!(SPR_SARG, 7, 2, NONE, ids::S_SARG_PAIN2), // 36: S_SARG_PAIN
    // Cacodemon — death at E(4), pain at D(3)
    st!(SPR_HEAD, 6, 8, NONE, ids::S_HEAD_DIE2), // 37: S_HEAD_DIE1
    st!(SPR_HEAD, 7, 8, SCREAM, ids::S_HEAD_DIE3), // 38: S_HEAD_DIE2
    st!(SPR_HEAD, 4, 3, NONE, ids::S_HEAD_PAIN2), // 39: S_HEAD_PAIN
    // Baron of Hell — same layout as Trooper/Sergeant
    st!(SPR_BOSS, 8, 8, NONE, ids::S_BOSS_DIE2), // 40: S_BOSS_DIE1
    st!(SPR_BOSS, 9, 8, SCREAM, ids::S_BOSS_DIE3), // 41: S_BOSS_DIE2
    st!(SPR_BOSS, 7, 2, NONE, ids::S_BOSS_PAIN2), // 42: S_BOSS_PAIN
    // Cyberdemon — same layout
    st!(SPR_CYBR, 7, 10, NONE, ids::S_CYBER_DIE2), // 43: S_CYBER_DIE1
    st!(SPR_CYBR, 8, 10, SCREAM, ids::S_CYBER_DIE3), // 44: S_CYBER_DIE2
    st!(SPR_CYBR, 6, 10, PAIN, ids::S_CYBER_RUN1), // 45: S_CYBER_PAIN
    // Spider Mastermind — same layout
    st!(SPR_SPID, 9, 20, SCREAM, ids::S_SPID_DIE2), // 46: S_SPID_DIE1
    st!(SPR_SPID, 10, 10, FALL, ids::S_SPID_DIE3),  // 47: S_SPID_DIE2
    st!(SPR_SPID, 8, 3, NONE, ids::S_SPID_PAIN2),   // 48: S_SPID_PAIN
    // === Attack states (49..60) ===
    // Trooper
    // vanilla POSS atk: 4/10/FaceTarget, 5/8/PosAttack, 4/8/-
    st!(SPR_POSS, 4, 10, FACE_TARGET, ids::S_POSS_ATK2), // 49: S_POSS_ATK1
    st!(SPR_POSS, 5, 8, POS_ATTACK, ids::S_POSS_ATK3),   // 50: S_POSS_ATK2
    st!(SPR_POSS, 4, 8, NONE, ids::S_POSS_RUN1),         // 51: S_POSS_ATK3
    // vanilla SPOS atk: 4/10/FaceTarget, 5/10/SPosAttack, 4/10/-
    st!(SPR_SPOS, 4, 10, FACE_TARGET, ids::S_SPOS_ATK2), // 52: S_SPOS_ATK1
    st!(SPR_SPOS, 5 | FB, 10, SPOS_ATTACK, ids::S_SPOS_ATK3), // 53: S_SPOS_ATK2
    st!(SPR_SPOS, 4, 10, NONE, ids::S_SPOS_RUN1),        // 54: S_SPOS_ATK3
    // vanilla TROO atk: 4/8/FaceTarget, 5/8/FaceTarget, 6/6/TroopAttack
    st!(SPR_TROO, 4, 8, FACE_TARGET, ids::S_TROO_ATK2), // 55: S_TROO_ATK1
    st!(SPR_TROO, 5, 8, FACE_TARGET, ids::S_TROO_ATK3), // 56: S_TROO_ATK2
    st!(SPR_TROO, 6, 6, TROO_ATTACK, ids::S_TROO_RUN1), // 57: S_TROO_ATK3
    // vanilla SARG atk: 4/8/FaceTarget, 5/8/FaceTarget, 6/8/SargAttack
    st!(SPR_SARG, 4, 8, FACE_TARGET, ids::S_SARG_ATK2), // 58: S_SARG_ATK1
    st!(SPR_SARG, 5, 8, FACE_TARGET, ids::S_SARG_ATK3), // 59: S_SARG_ATK2
    st!(SPR_SARG, 6, 8, SARG_ATTACK, ids::S_SARG_RUN1), // 60: S_SARG_ATK3
    // ===================================================================
    // Projectile states (61..103)
    // ===================================================================
    // Imp fireball (BAL1) -- fly
    st!(SPR_BAL1, FB, 4, NONE, ids::S_TBALL2), // 61: S_TBALL1
    st!(SPR_BAL1, 1 | FB, 4, NONE, ids::S_TBALL1), // 62: S_TBALL2
    // Imp fireball -- death
    st!(SPR_BAL1, 2 | FB, 6, NONE, ids::S_TBALLX2), // 63: S_TBALLX1
    st!(SPR_BAL1, 3 | FB, 6, NONE, ids::S_TBALLX3), // 64: S_TBALLX2
    st!(SPR_BAL1, 4 | FB, 6, NONE, ids::S_NULL),    // 65: S_TBALLX3
    // Baron/HK fireball (BAL2) -- fly
    st!(SPR_BAL2, FB, 4, NONE, ids::S_RBALL2), // 66: S_RBALL1
    st!(SPR_BAL2, 1 | FB, 4, NONE, ids::S_RBALL1), // 67: S_RBALL2
    // Baron/HK fireball -- death
    st!(SPR_BAL2, 2 | FB, 6, NONE, ids::S_RBALLX2), // 68: S_RBALLX1
    st!(SPR_BAL2, 3 | FB, 6, NONE, ids::S_RBALLX3), // 69: S_RBALLX2
    st!(SPR_BAL2, 4 | FB, 6, NONE, ids::S_NULL),    // 70: S_RBALLX3
    // Rocket (MISL) -- fly
    st!(SPR_MISL, FB, 1, NONE, ids::S_ROCKET), // 71: S_ROCKET
    // Rocket -- death
    st!(SPR_MISL, 1 | FB, 8, EXPLODE, ids::S_EXPLODE2), // 72: S_EXPLODE1
    st!(SPR_MISL, 2 | FB, 6, NONE, ids::S_EXPLODE3),    // 73: S_EXPLODE2
    st!(SPR_MISL, 3 | FB, 4, NONE, ids::S_NULL),        // 74: S_EXPLODE3
    // Plasma ball (PLSS) -- fly
    st!(SPR_PLSS, FB, 6, NONE, ids::S_PLASBALL2), // 75: S_PLASBALL
    st!(SPR_PLSS, 1 | FB, 6, NONE, ids::S_PLASBALL), // 76: S_PLASBALL2
    // Plasma -- death (PLSE)
    st!(SPR_PLSE, FB, 4, NONE, ids::S_PLASEXP2), // 77: S_PLASEXP
    st!(SPR_PLSE, 1 | FB, 4, NONE, ids::S_PLASEXP3), // 78: S_PLASEXP2
    st!(SPR_PLSE, 2 | FB, 4, NONE, ids::S_PLASEXP4), // 79: S_PLASEXP3
    st!(SPR_PLSE, 3 | FB, 4, NONE, ids::S_PLASEXP5), // 80: S_PLASEXP4
    // BFG ball (BFS1) -- fly
    st!(SPR_BFS1, FB, 4, NONE, ids::S_BFGSHOT2), // 81: S_BFGSHOT
    st!(SPR_BFS1, 1 | FB, 4, NONE, ids::S_BFGSHOT), // 82: S_BFGSHOT2
    // BFG -- explode (BFE1)
    st!(SPR_BFE1, FB, 8, NONE, ids::S_BFGLAND2), // 83: S_BFGLAND
    st!(SPR_BFE1, 1 | FB, 8, NONE, ids::S_BFGLAND3), // 84: S_BFGLAND2
    st!(SPR_BFE1, 2 | FB, 8, BFG_SPRAY, ids::S_BFGLAND4), // 85: S_BFGLAND3
    st!(SPR_BFE1, 3 | FB, 8, NONE, ids::S_BFGLAND5), // 86: S_BFGLAND4
    st!(SPR_BFE1, 4 | FB, 8, NONE, ids::S_BFGLAND6), // 87: S_BFGLAND5
    st!(SPR_BFE1, 5 | FB, 8, NONE, ids::S_NULL), // 88: S_BFGLAND6
    // Revenant tracer (RSKE) -- fly
    st!(SPR_RSKE, FB, 2, NONE, ids::S_TRACER2),      // 89
    st!(SPR_FATB, 1 | FB, 2, TRACER, ids::S_TRACER), // 90: S_TRACER2
    // Revenant tracer -- death
    st!(SPR_FBXP, FB, 8, NONE, ids::S_TRACEEXP2), // 91: S_TRACEEXP1
    st!(SPR_FBXP, 1 | FB, 6, NONE, ids::S_TRACEEXP3), // 92: S_TRACEEXP2
    st!(SPR_FBXP, 2 | FB, 4, NONE, ids::S_NULL),  // 93: S_TRACEEXP3
    // Arachnotron plasma (APLS) -- fly
    st!(SPR_APLS, FB, 5, NONE, ids::S_ARACH_PLAZ2), // 94: S_ARACH_PLAZ
    st!(SPR_APLS, 1 | FB, 5, NONE, ids::S_ARACH_PLAZ), // 95: S_ARACH_PLAZ2
    // Arachnotron plasma -- death (APBX)
    st!(SPR_APBX, FB, 5, NONE, ids::S_ARACH_PLEX2), // 96: S_ARACH_PLEX
    st!(SPR_APBX, 1 | FB, 5, NONE, ids::S_ARACH_PLEX3), // 97: S_ARACH_PLEX2
    st!(SPR_APBX, 2 | FB, 5, NONE, ids::S_ARACH_PLEX4), // 98: S_ARACH_PLEX3
    // Mancubus fireball (FATB) -- fly
    st!(SPR_MANF, FB, 4, NONE, ids::S_FATSHOT2), // 99: S_FATSHOT1
    st!(SPR_MANF, 1 | FB, 4, NONE, ids::S_FATSHOT1), // 100: S_FATSHOT2
    // Mancubus fireball -- death (MANF)
    st!(SPR_MISL, 1 | FB, 8, NONE, ids::S_FATSHOTX2), // 101: S_FATSHOTX1
    st!(SPR_MISL, 2 | FB, 6, NONE, ids::S_FATSHOTX3), // 102: S_FATSHOTX2
    st!(SPR_MISL, 3 | FB, 4, NONE, ids::S_NULL),      // 103: S_FATSHOTX3
    // ===================================================================
    // Effect states (104..120)
    // ===================================================================
    // Bullet puff
    st!(SPR_PUFF, FB, 4, NONE, ids::S_PUFF2), // 104: S_PUFF1
    st!(SPR_PUFF, 1, 4, NONE, ids::S_PUFF3),  // 105: S_PUFF2
    st!(SPR_PUFF, 2, 4, NONE, ids::S_PUFF4),  // 106: S_PUFF3
    st!(SPR_PUFF, 3, 4, NONE, ids::S_NULL),   // 107: S_PUFF4
    // Blood splat
    st!(SPR_BLUD, 2, 8, NONE, ids::S_BLOOD2), // 108: S_BLOOD1
    st!(SPR_BLUD, 1, 8, NONE, ids::S_BLOOD3), // 109: S_BLOOD2
    st!(SPR_BLUD, 0, 8, NONE, ids::S_NULL),   // 110: S_BLOOD3
    // Teleport fog
    st!(SPR_TFOG, FB, 6, NONE, ids::S_TFOG2),     // 111
    st!(SPR_TFOG, 1 | FB, 6, NONE, ids::S_TFOG3), // 112
    st!(SPR_TFOG, FB, 6, NONE, ids::S_TFOG4),     // 113
    st!(SPR_TFOG, 1 | FB, 6, NONE, ids::S_TFOG5), // 114
    st!(SPR_TFOG, 2 | FB, 6, NONE, ids::S_NULL),  // 115
    // Item respawn fog
    st!(SPR_IFOG, FB, 6, NONE, ids::S_IFOG2),     // 116
    st!(SPR_IFOG, 1 | FB, 6, NONE, ids::S_IFOG3), // 117
    st!(SPR_IFOG, FB, 6, NONE, ids::S_IFOG4),     // 118
    st!(SPR_IFOG, 1 | FB, 6, NONE, ids::S_IFOG5), // 119
    st!(SPR_IFOG, 2 | FB, 6, NONE, ids::S_NULL),  // 120
    // ===================================================================
    // Doom 2 monster states (121..234)
    // ===================================================================

    // --- Lost Soul (121..135) ---
    st!(SPR_SKUL, FB, 10, LOOK, ids::S_SKULL_STND2), // 121: S_SKULL_STND
    st!(SPR_SKUL, 1 | FB, 10, LOOK, ids::S_SKULL_STND), // 122: S_SKULL_STND2
    st!(SPR_SKUL, FB, 6, CHASE, ids::S_SKULL_RUN2),  // 123: S_SKULL_RUN1
    st!(SPR_SKUL, 1 | FB, 6, CHASE, ids::S_SKULL_RUN1), // 124: S_SKULL_RUN2
    st!(SPR_SKUL, 2 | FB, 6, CHASE, ids::S_SKULL_RUN4), // 125
    st!(SPR_SKUL, 3 | FB, 6, CHASE, ids::S_SKULL_RUN1), // 126
    st!(SPR_SKUL, 2 | FB, 10, FACE_TARGET, ids::S_SKULL_ATK2), // 127: S_SKULL_ATK1
    st!(SPR_SKUL, 3 | FB, 4, SKULL_ATTACK, ids::S_SKULL_ATK3), // 128: S_SKULL_ATK2
    st!(SPR_SKUL, 2 | FB, 4, NONE, ids::S_SKULL_ATK4), // 129: S_SKULL_ATK3
    st!(SPR_SKUL, 4 | FB, 3, NONE, ids::S_SKULL_PAIN2), // 130: S_SKULL_PAIN
    st!(SPR_SKUL, 5 | FB, 6, NONE, ids::S_SKULL_DIE2), // 131: S_SKULL_DIE1
    st!(SPR_SKUL, 6 | FB, 6, SCREAM, ids::S_SKULL_DIE3), // 132: S_SKULL_DIE2
    st!(SPR_SKUL, 7 | FB, 6, NONE, ids::S_SKULL_DIE4), // 133: S_SKULL_DIE3
    st!(SPR_SKUL, 8 | FB, 6, FALL, ids::S_SKULL_DIE5), // 134: S_SKULL_DIE4
    st!(SPR_SKUL, 9, 6, NONE, ids::S_SKULL_DIE6),    // 135: S_SKULL_DIE5
    // --- Arachnotron (136..150) ---
    st!(SPR_BSPI, 0, 10, LOOK, ids::S_BSPI_STND2), // 136: S_BSPI_STND
    st!(SPR_BSPI, 1, 10, LOOK, ids::S_BSPI_STND),  // 137: S_BSPI_STND2
    st!(SPR_BSPI, 0, 3, BABY_METAL, ids::S_BSPI_RUN2), // 138: S_BSPI_RUN1
    st!(SPR_BSPI, 0, 3, CHASE, ids::S_BSPI_RUN3),  // 139: S_BSPI_RUN2
    st!(SPR_BSPI, 1, 3, CHASE, ids::S_BSPI_RUN4),  // 140: S_BSPI_RUN3
    st!(SPR_BSPI, 1, 3, CHASE, ids::S_BSPI_RUN5),  // 141: S_BSPI_RUN4
    st!(SPR_BSPI, FB, 20, FACE_TARGET, ids::S_BSPI_ATK2), // 142: S_BSPI_ATK1
    st!(SPR_BSPI, 6 | FB, 4, BSPI_ATTACK, ids::S_BSPI_ATK3), // 143: S_BSPI_ATK2
    st!(SPR_BSPI, 7 | FB, 4, NONE, ids::S_BSPI_ATK4), // 144: S_BSPI_ATK3
    st!(SPR_BSPI, 8, 3, NONE, ids::S_BSPI_PAIN2),  // 145: S_BSPI_PAIN
    st!(SPR_BSPI, 9, 20, SCREAM, ids::S_BSPI_DIE2), // 146: S_BSPI_DIE1
    st!(SPR_BSPI, 10, 7, FALL, ids::S_BSPI_DIE3),  // 147: S_BSPI_DIE2
    st!(SPR_BSPI, 11, 7, NONE, ids::S_BSPI_DIE4),  // 148: S_BSPI_DIE3
    st!(SPR_BSPI, 12, 7, NONE, ids::S_BSPI_DIE5),  // 149: S_BSPI_DIE4
    st!(SPR_BSPI, 13, 7, NONE, ids::S_BSPI_DIE6),  // 150: S_BSPI_DIE5
    // --- Pain Elemental (151..165) ---
    st!(SPR_PAIN, 0, 10, LOOK, ids::S_PAIN_STND), // 151: S_PAIN_STND
    st!(SPR_PAIN, 1, 10, LOOK, ids::S_PAIN_STND), // 152
    st!(SPR_PAIN, 0, 3, CHASE, ids::S_PAIN_RUN2), // 153: S_PAIN_RUN1
    st!(SPR_PAIN, 0, 3, CHASE, ids::S_PAIN_RUN3), // 154: S_PAIN_RUN2
    st!(SPR_PAIN, 1, 3, CHASE, ids::S_PAIN_RUN4), // 155: S_PAIN_RUN3
    st!(SPR_PAIN, 1, 3, CHASE, ids::S_PAIN_RUN5), // 156: S_PAIN_RUN4
    st!(SPR_PAIN, 3, 5, FACE_TARGET, ids::S_PAIN_ATK2), // 157: S_PAIN_ATK1
    st!(SPR_PAIN, 4, 5, FACE_TARGET, ids::S_PAIN_ATK3), // 158: S_PAIN_ATK2
    st!(SPR_PAIN, 5 | FB, 5, FACE_TARGET, ids::S_PAIN_ATK4), // 159: S_PAIN_ATK3
    st!(SPR_PAIN, 5, 6, NONE, ids::S_PAIN_RUN1),  // 160: pain
    st!(SPR_PAIN, 7 | FB, 8, NONE, ids::S_PAIN_DIE2), // 161: S_PAIN_DIE1
    st!(SPR_PAIN, 8 | FB, 8, SCREAM, ids::S_PAIN_DIE3), // 162: S_PAIN_DIE2
    st!(SPR_PAIN, 9 | FB, 8, NONE, ids::S_PAIN_DIE4), // 163: S_PAIN_DIE3
    st!(SPR_PAIN, 10 | FB, 8, NONE, ids::S_PAIN_DIE5), // 164: S_PAIN_DIE4
    st!(SPR_PAIN, 11 | FB, 8, PAIN_DIE, ids::S_PAIN_DIE6), // 165: S_PAIN_DIE5
    // --- Revenant (166..180) ---
    st!(SPR_SKEL, 0, 10, LOOK, ids::S_SKEL_STND2), // 166: S_SKEL_STND
    st!(SPR_SKEL, 1, 10, LOOK, ids::S_SKEL_STND),  // 167: S_SKEL_STND2
    st!(SPR_SKEL, 0, 2, CHASE, ids::S_SKEL_RUN2),  // 168: S_SKEL_RUN1
    st!(SPR_SKEL, 0, 2, CHASE, ids::S_SKEL_RUN3),  // 169: S_SKEL_RUN2
    st!(SPR_SKEL, 1, 2, CHASE, ids::S_SKEL_RUN4),  // 170: S_SKEL_RUN3
    st!(SPR_SKEL, 1, 2, CHASE, ids::S_SKEL_RUN5),  // 171: S_SKEL_RUN4
    st!(SPR_SKEL, 4, 6, NONE, ids::S_SKEL_ATK2),   // 172
    st!(SPR_SKEL, 5, 6, SKEL_MISSILE, ids::S_SKEL_ATK3), // 173
    st!(SPR_SKEL, 4, 6, NONE, ids::S_SKEL_RUN1),   // 174
    st!(SPR_SKEL, 11, 5, NONE, ids::S_SKEL_PAIN2), // 175: S_SKEL_PAIN
    st!(SPR_SKEL, 11, 7, NONE, ids::S_SKEL_DIE2),  // 176: S_SKEL_DIE1
    st!(SPR_SKEL, 12, 7, NONE, ids::S_SKEL_DIE3),  // 177: S_SKEL_DIE2
    st!(SPR_SKEL, 13, 7, SCREAM, ids::S_SKEL_DIE4), // 178: S_SKEL_DIE3
    st!(SPR_SKEL, 14, 7, FALL, ids::S_SKEL_DIE5),  // 179: S_SKEL_DIE4
    st!(SPR_SKEL, 15, 7, NONE, ids::S_SKEL_DIE6),  // 180: S_SKEL_DIE5
    // --- Mancubus (181..195) ---
    st!(SPR_FATT, 0, 15, LOOK, ids::S_FATT_STND2), // 181: S_FATT_STND
    st!(SPR_FATT, 1, 15, LOOK, ids::S_FATT_STND),  // 182: S_FATT_STND2
    st!(SPR_FATT, 0, 4, CHASE, ids::S_FATT_RUN2),  // 183: S_FATT_RUN1
    st!(SPR_FATT, 0, 4, CHASE, ids::S_FATT_RUN3),  // 184: S_FATT_RUN2
    st!(SPR_FATT, 1, 4, CHASE, ids::S_FATT_RUN4),  // 185: S_FATT_RUN3
    st!(SPR_FATT, 1, 4, CHASE, ids::S_FATT_RUN5),  // 186: S_FATT_RUN4
    st!(SPR_FATT, 6, 20, FAT_RAISE, ids::S_FATT_ATK2), // 187: S_FATT_ATK1
    st!(SPR_FATT, 7 | FB, 10, FAT_ATTACK1, ids::S_FATT_ATK3), // 188: S_FATT_ATK2
    st!(SPR_FATT, 8, 5, FACE_TARGET, ids::S_FATT_ATK4), // 189: S_FATT_ATK3
    st!(SPR_FATT, 9, 3, NONE, ids::S_FATT_PAIN2),  // 190: S_FATT_PAIN
    st!(SPR_FATT, 10, 6, NONE, ids::S_FATT_DIE2),  // 191: S_FATT_DIE1
    st!(SPR_FATT, 11, 6, SCREAM, ids::S_FATT_DIE3), // 192: S_FATT_DIE2
    st!(SPR_FATT, 12, 6, FALL, ids::S_FATT_DIE4),  // 193: S_FATT_DIE3
    st!(SPR_FATT, 13, 6, NONE, ids::S_FATT_DIE5),  // 194: S_FATT_DIE4
    st!(SPR_FATT, 14, 6, NONE, ids::S_FATT_DIE6),  // 195: S_FATT_DIE5
    // --- Arch-Vile (196..210) ---
    st!(SPR_VILE, 0, 10, LOOK, ids::S_VILE_STND2), // 196: S_VILE_STND
    st!(SPR_VILE, 1, 10, LOOK, ids::S_VILE_STND),  // 197: S_VILE_STND2
    st!(SPR_VILE, 0, 2, VILE_CHASE, ids::S_VILE_RUN2), // 198: S_VILE_RUN1
    st!(SPR_VILE, 0, 2, VILE_CHASE, ids::S_VILE_RUN3), // 199: S_VILE_RUN2
    st!(SPR_VILE, 1, 2, VILE_CHASE, ids::S_VILE_RUN4), // 200: S_VILE_RUN3
    st!(SPR_VILE, 1, 2, VILE_CHASE, ids::S_VILE_RUN5), // 201: S_VILE_RUN4
    st!(SPR_VILE, 6 | FB, 0, VILE_START, ids::S_VILE_ATK2), // 202: S_VILE_ATK1
    st!(SPR_VILE, 6 | FB, 10, FACE_TARGET, ids::S_VILE_ATK3), // 203: S_VILE_ATK2
    st!(SPR_VILE, 7 | FB, 8, VILE_TARGET, ids::S_VILE_ATK4), // 204: S_VILE_ATK3
    st!(SPR_VILE, 16, 5, NONE, ids::S_VILE_PAIN2), // 205: S_VILE_PAIN
    st!(SPR_VILE, 16, 7, NONE, ids::S_VILE_DIE2),  // 206: S_VILE_DIE1
    st!(SPR_VILE, 17, 7, SCREAM, ids::S_VILE_DIE3), // 207: S_VILE_DIE2
    st!(SPR_VILE, 18, 7, FALL, ids::S_VILE_DIE4),  // 208: S_VILE_DIE3
    st!(SPR_VILE, 19, 7, NONE, ids::S_VILE_DIE5),  // 209: S_VILE_DIE4
    st!(SPR_VILE, 20, 7, NONE, ids::S_VILE_DIE6),  // 210: S_VILE_DIE5
    // --- Chaingunner (211..225) ---
    st!(SPR_CPOS, 0, 10, LOOK, ids::S_CPOS_STND2), // 211: S_CPOS_STND
    st!(SPR_CPOS, 1, 10, LOOK, ids::S_CPOS_STND),  // 212: S_CPOS_STND2
    st!(SPR_CPOS, 0, 3, CHASE, ids::S_CPOS_RUN2),  // 213: S_CPOS_RUN1
    st!(SPR_CPOS, 0, 3, CHASE, ids::S_CPOS_RUN3),  // 214: S_CPOS_RUN2
    st!(SPR_CPOS, 1, 3, CHASE, ids::S_CPOS_RUN4),  // 215: S_CPOS_RUN3
    st!(SPR_CPOS, 1, 3, CHASE, ids::S_CPOS_RUN5),  // 216: S_CPOS_RUN4
    st!(SPR_CPOS, 4, 10, FACE_TARGET, ids::S_CPOS_ATK2), // 217: S_CPOS_ATK1
    st!(SPR_CPOS, 5 | FB, 4, CPOS_ATTACK, ids::S_CPOS_ATK3), // 218: S_CPOS_ATK2
    st!(SPR_CPOS, 4 | FB, 4, CPOS_ATTACK, ids::S_CPOS_ATK4), // 219: S_CPOS_ATK3
    st!(SPR_CPOS, 6, 3, NONE, ids::S_CPOS_PAIN2),  // 220: S_CPOS_PAIN
    st!(SPR_CPOS, 7, 5, NONE, ids::S_CPOS_DIE2),   // 221: S_CPOS_DIE1
    st!(SPR_CPOS, 8, 5, SCREAM, ids::S_CPOS_DIE3), // 222: S_CPOS_DIE2
    st!(SPR_CPOS, 9, 5, FALL, ids::S_CPOS_DIE4),   // 223: S_CPOS_DIE3
    st!(SPR_CPOS, 10, 5, NONE, ids::S_CPOS_DIE5),  // 224: S_CPOS_DIE4
    st!(SPR_CPOS, 11, 5, NONE, ids::S_CPOS_DIE6),  // 225: S_CPOS_DIE5
    // --- Hell Knight own states (226..234) ---
    st!(SPR_BOS2, 0, 10, LOOK, ids::S_BOS2_STND2), // 226: S_BOS2_STND
    st!(SPR_BOS2, 0, 3, CHASE, ids::S_BOS2_RUN2),  // 227: S_BOS2_RUN1
    st!(SPR_BOS2, 0, 3, CHASE, ids::S_BOS2_RUN3),  // 228: S_BOS2_RUN2
    st!(SPR_BOS2, 4, 8, FACE_TARGET, ids::S_BOS2_ATK2), // 229: S_BOS2_ATK1
    st!(SPR_BOS2, 5, 8, FACE_TARGET, ids::S_BOS2_ATK3), // 230: S_BOS2_ATK2
    st!(SPR_BOS2, 6, 8, BRUIS_ATTACK, ids::S_BOS2_RUN1), // 231: S_BOS2_ATK3
    st!(SPR_BOS2, 7, 2, NONE, ids::S_BOS2_PAIN2),  // 232: S_BOS2_PAIN
    st!(SPR_BOS2, 8, 8, NONE, ids::S_BOS2_DIE2),   // 233: S_BOS2_DIE1
    st!(SPR_BOS2, 9, 8, SCREAM, ids::S_BOS2_DIE3), // 234: S_BOS2_DIE2
    // ===================================================================
    // Weapon states (235..304)
    // ===================================================================

    // --- Fist (PUNG) 235..241 ---
    st!(SPR_PUNG, 0, 1, RAISE, ids::S_PUNCH_UP), // 235: up
    st!(SPR_PUNG, 0, 1, LOWER, ids::S_PUNCH_DOWN), // 236: down
    st!(SPR_PUNG, 0, 1, WEAPON_READY, ids::S_PUNCH_READY), // 237: ready
    st!(SPR_PUNG, 1, 4, PUNCH, ids::S_PUNCH2),   // 238: fire1
    st!(SPR_PUNG, 2, 4, NONE, ids::S_PUNCH3),    // 239: fire2
    st!(SPR_PUNG, 3, 5, NONE, ids::S_PUNCH4),    // 240: fire3
    st!(SPR_PUNG, 2, 4, NONE, ids::S_PUNCH5),    // 241: fire4
    // --- Pistol (PISG) 242..249 ---
    st!(SPR_PISG, 0, 1, RAISE, ids::S_PISTOL_UP), // 242: up
    st!(SPR_PISG, 0, 1, LOWER, ids::S_PISTOL_DOWN), // 243: down
    st!(SPR_PISG, 0, 1, WEAPON_READY, ids::S_PISTOL_READY), // 244: ready
    // vanilla pistol fire: PISTOL1 0/4/-, PISTOL2 1/6/FirePistol, PISTOL3 2/4/-, PISTOL4 1/5/ReFire
    st!(SPR_PISG, 0, 4, NONE, ids::S_PISTOL2), // 245: fire1 (A_FirePistol on fire2)
    st!(SPR_PISG, 1, 6, FIRE_PISTOL, ids::S_PISTOL3), // 246: fire2
    st!(SPR_PISG, 2, 4, NONE, ids::S_PISTOL4), // 247: fire3
    st!(SPR_PISG, 3 | FB, 7, LIGHT1, ids::S_PISTOL_FLASH2), // 248: flash1
    st!(SPR_PISG, 4 | FB, 7, NONE, ids::S_LIGHTDONE), // 249: flash2
    // --- Shotgun (SHTG) 250..258 ---
    st!(SPR_SHTG, 0, 1, RAISE, ids::S_SGUN_UP), // 250: up
    st!(SPR_SHTG, 0, 1, LOWER, ids::S_SGUN_DOWN), // 251: down
    st!(SPR_SHTG, 0, 1, WEAPON_READY, ids::S_SGUN_READY), // 252: ready
    // vanilla shotgun fire: SGUN1 0/3/-, SGUN2 0/7/FireShotgun, SGUN3 1/5/-, SGUN4 2/5/-,
    // SGUN5 3/4/-, SGUN6 2/5/-, SGUN7 1/5/-, SGUN8 0/3/-, SGUN9 0/7/ReFire
    st!(SPR_SHTG, 0, 3, NONE, ids::S_SGUN2), // 253: fire1
    st!(SPR_SHTG, 0, 7, FIRE_SHOTGUN, ids::S_SGUN3), // 254: fire2 (A_FireShotgun)
    st!(SPR_SHTG, 1, 5, NONE, ids::S_SGUN4), // 255: fire3
    st!(SPR_SHTG, 2, 5, NONE, ids::S_SGUN5), // 256: fire4
    st!(SPR_SHTG, 4 | FB, 4, LIGHT1, ids::S_SGUN_FLASH2), // 257: flash1
    st!(SPR_SHTG, 5 | FB, 3, LIGHT2, ids::S_LIGHTDONE), // 258: flash2
    // --- SSG (SHT2) 259..270 ---
    st!(SPR_SHT2, 0, 1, RAISE, ids::S_DSGUN_UP), // 259: up
    st!(SPR_SHT2, 0, 1, LOWER, ids::S_DSGUN_DOWN), // 260: down
    st!(SPR_SHT2, 0, 1, WEAPON_READY, ids::S_DSGUN_READY), // 261: ready
    st!(SPR_SHT2, 1, 3, FIRE_SHOTGUN2, ids::S_DSGUN2), // 262: fire1
    st!(SPR_SHT2, 2, 7, NONE, ids::S_DSGUN3),    // 263: fire2
    st!(SPR_SHT2, 3, 7, NONE, ids::S_DSGUN4),    // 264: fire3
    st!(SPR_SHT2, 4, 7, CHECK_RELOAD, ids::S_DSGUN5), // 265: fire4
    st!(SPR_SHT2, 5, 6, OPEN_SHOTGUN2, ids::S_DSGUN6), // 266: fire5
    st!(SPR_SHT2, 6, 6, LOAD_SHOTGUN2, ids::S_DSGUN7), // 267: fire6
    st!(SPR_SHT2, 7, 5, CLOSE_SHOTGUN2, ids::S_DSGUN9), // 268: fire7
    st!(SPR_SHT2, 1 | FB, 5, LIGHT1, ids::S_DSGUN_FLASH2), // 269: flash1
    st!(SPR_SHT2, 2 | FB, 4, LIGHT2, ids::S_DSGUN_FLASH3), // 270: flash2
    // --- Chaingun (CHGG) 271..277 ---
    st!(SPR_CHGG, 0, 1, RAISE, ids::S_CHAIN_UP), // 271: up
    st!(SPR_CHGG, 0, 1, LOWER, ids::S_CHAIN_DOWN), // 272: down
    st!(SPR_CHGG, 0, 1, WEAPON_READY, ids::S_CHAIN_READY), // 273: ready
    st!(SPR_CHGG, 0, 4, FIRE_CGUN, ids::S_CHAIN2), // 274: fire1
    st!(SPR_CHGG, 1, 4, FIRE_CGUN, ids::S_CHAIN3), // 275: fire2
    st!(SPR_CHGG, 1 | FB, 5, LIGHT1, ids::S_CHAIN_FLASH2), // 276: flash1
    st!(SPR_CHGG, 2 | FB, 5, LIGHT2, ids::S_CHAIN_FLASH3), // 277: flash2
    // --- Rocket launcher (ROCK) 278..285 ---
    st!(SPR_ROCK, 0, 1, RAISE, ids::S_MISSILE_UP), // 278: up
    st!(SPR_ROCK, 0, 1, LOWER, ids::S_MISSILE_DOWN), // 279: down
    st!(SPR_ROCK, 0, 1, WEAPON_READY, ids::S_MISSILE_READY), // 280: ready
    st!(SPR_ROCK, 1, 8, GUN_FLASH, ids::S_MISSILE2), // 281: fire1
    st!(SPR_ROCK, 2, 12, FIRE_MISSILE, ids::S_MISSILE3), // 282: fire2
    st!(SPR_ROCK, 1, 0, REFIRE, ids::S_MISSILE_READY), // 283: fire3 (vanilla A_ReFire)
    st!(SPR_ROCK, 3 | FB, 3, LIGHT1, ids::S_MISSILE_FLASH2), // 284: flash1
    st!(SPR_ROCK, 4 | FB, 4, LIGHT2, ids::S_LIGHTDONE), // 285: flash2
    // --- Plasma gun (PLSG) 286..290 ---
    st!(SPR_PLSG, 0, 1, RAISE, ids::S_PLASMA_UP), // 286: up
    st!(SPR_PLSG, 0, 1, LOWER, ids::S_PLASMA_DOWN), // 287: down
    st!(SPR_PLSG, 0, 1, WEAPON_READY, ids::S_PLASMA_READY), // 288: ready
    st!(SPR_PLSG, 0, 3, FIRE_PLASMA, ids::S_PLASMA2), // 289: fire1
    st!(SPR_PLSG, 1, 3, NONE, ids::S_PLASMA3),    // 290: fire2
    // --- BFG (BFGG) 291..297 ---
    st!(SPR_BFGG, 0, 1, RAISE, ids::S_BFG_UP),   // 291: up
    st!(SPR_BFGG, 0, 1, LOWER, ids::S_BFG_DOWN), // 292: down
    st!(SPR_BFGG, 0, 1, WEAPON_READY, ids::S_BFG_READY), // 293: ready
    st!(SPR_BFGG, 0, 20, BFG_SOUND, ids::S_BFG2), // 294: fire1
    st!(SPR_BFGG, 1, 10, FIRE_BFG, ids::S_BFG_READY), // 295: fire2
    st!(SPR_BFGG, 1 | FB, 11, LIGHT1, ids::S_BFG_FLASH2), // 296: flash1
    st!(SPR_BFGG, 2 | FB, 6, LIGHT2, ids::S_LIGHTDONE), // 297: flash2
    // --- Chainsaw (SAWG) 298..304 ---
    st!(SPR_SAWG, 0, 1, RAISE, ids::S_SAW_UP),   // 298: up
    st!(SPR_SAWG, 0, 1, LOWER, ids::S_SAW_DOWN), // 299: down
    st!(SPR_SAWG, 0, 1, WEAPON_READY, ids::S_SAW_READY2), // 300: ready1
    st!(SPR_SAWG, 1, 1, WEAPON_READY, ids::S_SAW_READY1), // 301: ready2
    st!(SPR_SAWG, 0, 4, SAW, ids::S_SAW2),       // 302: fire1
    st!(SPR_SAWG, 1, 4, SAW, ids::S_SAW3),       // 303: fire2
    st!(SPR_SAWG, 1, 0, REFIRE, ids::S_SAW_READY1), // 304: fire3
    // ===================================================================
    // Fire column states (305..308) — Arch-Vile fire effect
    // ===================================================================
    st!(SPR_FIRE, FB, 2, START_FIRE, ids::S_FIRE2), // 305: S_FIRE1
    st!(SPR_FIRE, 1 | FB, 2, FIRE, ids::S_FIRE3),   // 306: S_FIRE2
    st!(SPR_FIRE, FB, 2, FIRE, ids::S_FIRE4),       // 307: S_FIRE3
    st!(SPR_FIRE, 1 | FB, 2, FIRE, ids::S_FIRE5),   // 308: S_FIRE4
    // ===================================================================
    // Boss Brain states (309..314)
    // ===================================================================
    st!(SPR_BBRN, 0, -1, NONE, ids::S_NULL), // 309: S_BRAIN
    st!(SPR_BBRN, 0, 150, BRAIN_AWAKE, ids::S_BRAIN_SPIT), // 310: BRAIN_SEE
    st!(SPR_BBRN, 1, 10, BRAIN_SPIT, ids::S_BRAIN_SEE), // 311: BRAIN_SPIT
    st!(SPR_BBRN, 0, 100, BRAIN_SCREAM, ids::S_BRAIN_DIE2), // 312: S_BRAIN_DIE1
    st!(SPR_BBRN, 0, 10, NONE, ids::S_BRAIN_DIE3), // 313: S_BRAIN_DIE2
    st!(SPR_BBRN, 0, 10, NONE, ids::S_BRAIN_DIE4), // 314: S_BRAIN_DIE3
    // ===================================================================
    // Extended death frames for original 8 monsters (315..338)
    // ===================================================================
    // Trooper DIE3-5: vanilla 9/5/Fall, 10/5/-, 11/-1
    st!(SPR_POSS, 9, 5, FALL, ids::S_POSS_DIE4), // 315: S_POSS_DIE3
    st!(SPR_POSS, 10, 5, NONE, ids::S_POSS_DIE5), // 316: S_POSS_DIE4
    st!(SPR_POSS, 11, -1, NONE, ids::S_NULL),    // 317: S_POSS_DIE5
    // Sergeant DIE3-5: vanilla 9/5/Fall, 10/5/-, 11/-1
    st!(SPR_SPOS, 9, 5, FALL, ids::S_SPOS_DIE4), // 318: S_SPOS_DIE3
    st!(SPR_SPOS, 10, 5, NONE, ids::S_SPOS_DIE5), // 319: S_SPOS_DIE4
    st!(SPR_SPOS, 11, -1, NONE, ids::S_NULL),    // 320: S_SPOS_DIE5
    // Imp DIE3-5: vanilla 10/6/-, 11/6/Fall, 12/-1
    st!(SPR_TROO, 10, 6, NONE, ids::S_TROO_DIE4), // 321: S_TROO_DIE3
    st!(SPR_TROO, 11, 6, FALL, ids::S_TROO_DIE5), // 322: S_TROO_DIE4
    st!(SPR_TROO, 12, -1, NONE, ids::S_NULL),     // 323: S_TROO_DIE5
    // Demon DIE3-6: vanilla 10/4/-, 11/4/Fall, 12/4/-, 13/-1
    st!(SPR_SARG, 10, 4, NONE, ids::S_SARG_DIE4), // 324: S_SARG_DIE3
    st!(SPR_SARG, 11, 4, FALL, ids::S_SARG_DIE5), // 325: S_SARG_DIE4
    st!(SPR_SARG, 12, 4, NONE, ids::S_SARG_DIE6), // 326: S_SARG_DIE5
    // Cacodemon DIE3-5 (frames G/H/I = 6/7/8)
    st!(SPR_HEAD, 8, 8, NONE, ids::S_HEAD_DIE4), // 327: S_HEAD_DIE3
    st!(SPR_HEAD, 9, 8, NONE, ids::S_HEAD_DIE5), // 328: S_HEAD_DIE4
    st!(SPR_HEAD, 10, 8, FALL, ids::S_HEAD_DIE6), // 329: S_HEAD_DIE5
    // Baron of Hell DIE3-5 (frames I/J/K = 9/10/11)
    st!(SPR_BOSS, 10, 8, NONE, ids::S_BOSS_DIE4), // 330: S_BOSS_DIE3
    st!(SPR_BOSS, 11, 8, FALL, ids::S_BOSS_DIE5), // 331: S_BOSS_DIE4
    st!(SPR_BOSS, 12, 8, NONE, ids::S_BOSS_DIE6), // 332: S_BOSS_DIE5
    // Cyberdemon DIE3-5 (frames I/J/K = 9/10/11)
    st!(SPR_CYBR, 9, 10, NONE, ids::S_CYBER_DIE4), // 333: S_CYBER_DIE3
    st!(SPR_CYBR, 10, 10, NONE, ids::S_CYBER_DIE5), // 334: S_CYBER_DIE4
    st!(SPR_CYBR, 11, 10, NONE, ids::S_CYBER_DIE6), // 335: S_CYBER_DIE5
    // Spider Mastermind DIE3-5 (frames I/J/K = 9/10/11)
    st!(SPR_SPID, 11, 10, NONE, ids::S_SPID_DIE4), // 336: S_SPID_DIE3
    st!(SPR_SPID, 12, 10, NONE, ids::S_SPID_DIE5), // 337: S_SPID_DIE4
    st!(SPR_SPID, 13, 10, NONE, ids::S_SPID_DIE6), // 338: S_SPID_DIE5
    // ===================================================================
    // Extended death frames for Hell Knight BOS2 (339..341)
    // ===================================================================
    st!(SPR_BOS2, 10, 8, NONE, ids::S_BOS2_DIE4), // 339: S_BOS2_DIE3
    st!(SPR_BOS2, 11, 8, FALL, ids::S_BOS2_DIE5), // 340: S_BOS2_DIE4
    st!(SPR_BOS2, 12, 8, NONE, ids::S_BOS2_DIE6), // 341: S_BOS2_DIE5
    // ===================================================================
    // Additional original-monster idle/run states (342..353)
    // ===================================================================
    st!(SPR_POSS, 1, 10, LOOK, ids::S_POSS_STND), // 342: S_POSS_STND2
    st!(SPR_POSS, 1, 4, CHASE, ids::S_POSS_RUN4), // 343: S_POSS_RUN3
    st!(SPR_POSS, 1, 4, CHASE, ids::S_POSS_RUN5), // 344: S_POSS_RUN4
    st!(SPR_SPOS, 1, 10, LOOK, ids::S_SPOS_STND), // 345: S_SPOS_STND2
    st!(SPR_SPOS, 1, 3, CHASE, ids::S_SPOS_RUN4), // 346: S_SPOS_RUN3
    st!(SPR_SPOS, 1, 3, CHASE, ids::S_SPOS_RUN5), // 347: S_SPOS_RUN4
    st!(SPR_TROO, 1, 10, LOOK, ids::S_TROO_STND), // 348: S_TROO_STND2
    st!(SPR_TROO, 1, 3, CHASE, ids::S_TROO_RUN4), // 349: S_TROO_RUN3
    st!(SPR_TROO, 1, 3, CHASE, ids::S_TROO_RUN5), // 350: S_TROO_RUN4
    st!(SPR_SARG, 1, 10, LOOK, ids::S_SARG_STND), // 351: S_SARG_STND2
    st!(SPR_SARG, 1, 2, CHASE, ids::S_SARG_RUN4), // 352: S_SARG_RUN3
    st!(SPR_SARG, 1, 2, CHASE, ids::S_SARG_RUN5), // 353: S_SARG_RUN4
    st!(SPR_PLAS, FB, 4, LIGHT1, ids::S_LIGHTDONE), // 354: plasma flash1
    st!(SPR_PLAS, 1 | FB, 4, LIGHT1, ids::S_LIGHTDONE), // 355: plasma flash2
    // ===================================================================
    // Additional psprite parity states (356..365)
    // ===================================================================
    st!(SPR_PUNG, 0, 5, REFIRE, ids::S_PUNCH_READY), // 356: punch5
    st!(SPR_SHTG, 3, 4, NONE, ids::S_SGUN6),         // 357: fire5 (vanilla SGUN5)
    st!(SPR_CHGG, 0, 0, REFIRE, ids::S_CHAIN_READY), // 358: chain3
    st!(SPR_CHGG, FB, 4, NONE, ids::S_LIGHTDONE),    // 359: chain flash3
    st!(SPR_SHT2, 0, 5, REFIRE, ids::S_DSGUN9),      // 360: dsgun8
    st!(SPR_SHT2, 0, 1, WEAPON_READY, ids::S_DSGUN_READY), // 361: dsgun9
    st!(SPR_SHT2, 3 | FB, 5, NONE, ids::S_LIGHTDONE), // 362: dsgun flash3
    st!(SPR_PLSG, 0, 3, FIRE_PLASMA, ids::S_PLASMA4), // 363: plasma3
    st!(SPR_PLSG, 1, 3, NONE, ids::S_PLASMA5),       // 364: plasma4
    st!(SPR_PLSG, 0, 0, REFIRE, ids::S_PLASMA_READY), // 365: plasma5
    // ===================================================================
    // Player presentation and light cleanup parity states (366..369)
    // ===================================================================
    st!(SPR_PLAY, 0, -1, NONE, ids::S_NULL), // 366: S_PLAY
    st!(SPR_PLAY, 4, 12, NONE, ids::S_PLAY), // 367: S_PLAY_ATK1
    st!(SPR_PLAY, 5 | FB, 6, NONE, ids::S_PLAY_ATK1), // 368: S_PLAY_ATK2
    st!(SPR_NONE, 0, 0, LIGHT0, ids::S_NULL), // 369: lightdone
    // ===================================================================
    // Vanilla-parity states appended for demo-sync timing (370..375)
    // ===================================================================
    st!(SPR_PISG, 1, 5, REFIRE, ids::S_PISTOL_READY), // 370: S_PISTOL4 (A_ReFire)
    st!(SPR_SHTG, 2, 5, NONE, ids::S_SGUN7),          // 371: S_SGUN6
    st!(SPR_SHTG, 1, 5, NONE, ids::S_SGUN8),          // 372: S_SGUN7
    st!(SPR_SHTG, 0, 3, NONE, ids::S_SGUN9),          // 373: S_SGUN8
    st!(SPR_SHTG, 0, 7, REFIRE, ids::S_SGUN_READY),   // 374: S_SGUN9 (A_ReFire)
    st!(SPR_SARG, 13, -1, NONE, ids::S_NULL),         // 375: S_SARG_DIE6
    // --- Exploding barrel idle loop (vanilla S_BAR1/S_BAR2, 6 tics each) ---
    st!(SPR_BAR1, 0, 6, NONE, ids::S_BAR2), // 376: S_BAR1
    st!(SPR_BAR1, 1, 6, NONE, ids::S_BAR1), // 377: S_BAR2
    // --- Exploding-barrel death animation (vanilla S_BEXP..S_BEXP5). Frames
    //     are fullbright (vanilla frame|FF_FULLBRIGHT). A_Explode fires on entry
    //     to S_BEXP4, dealing 128-radius splash damage. ---
    st!(SPR_BEXP, FB, 5, NONE, ids::S_BEXP2), // 378: S_BEXP
    st!(SPR_BEXP, 1 | FB, 5, SCREAM, ids::S_BEXP3), // 379: S_BEXP2 (A_Scream)
    st!(SPR_BEXP, 2 | FB, 5, NONE, ids::S_BEXP4), // 380: S_BEXP3
    st!(SPR_BEXP, 3 | FB, 10, EXPLODE, ids::S_BEXP5), // 381: S_BEXP4 (A_Explode)
    st!(SPR_BEXP, 4 | FB, 10, NONE, ids::S_NULL), // 382: S_BEXP5
    // ===================================================================
    // Over-kill (gib / xdeath) chains, appended for demo-sync fidelity.
    // Vanilla-literal frames/tics/next/action from info.c.  A_XScream plays
    // sfx_slop and draws no P_Random (unlike A_Scream on the normal death
    // chain), so an over-killed monster advances the RNG one draw less.
    // ===================================================================
    // --- Trooper gib (vanilla S_POSS_XDIE1..9, SPR_POSS frames 12..20) ---
    st!(SPR_POSS, 12, 5, NONE, ids::S_POSS_XDIE2), // 383: S_POSS_XDIE1
    st!(SPR_POSS, 13, 5, XSCREAM, ids::S_POSS_XDIE3), // 384: S_POSS_XDIE2
    st!(SPR_POSS, 14, 5, FALL, ids::S_POSS_XDIE4), // 385: S_POSS_XDIE3
    st!(SPR_POSS, 15, 5, NONE, ids::S_POSS_XDIE5), // 386: S_POSS_XDIE4
    st!(SPR_POSS, 16, 5, NONE, ids::S_POSS_XDIE6), // 387: S_POSS_XDIE5
    st!(SPR_POSS, 17, 5, NONE, ids::S_POSS_XDIE7), // 388: S_POSS_XDIE6
    st!(SPR_POSS, 18, 5, NONE, ids::S_POSS_XDIE8), // 389: S_POSS_XDIE7
    st!(SPR_POSS, 19, 5, NONE, ids::S_POSS_XDIE9), // 390: S_POSS_XDIE8
    st!(SPR_POSS, 20, -1, NONE, ids::S_NULL),      // 391: S_POSS_XDIE9
    // --- Sergeant gib (vanilla S_SPOS_XDIE1..9, SPR_SPOS frames 12..20) ---
    st!(SPR_SPOS, 12, 5, NONE, ids::S_SPOS_XDIE2), // 392: S_SPOS_XDIE1
    st!(SPR_SPOS, 13, 5, XSCREAM, ids::S_SPOS_XDIE3), // 393: S_SPOS_XDIE2
    st!(SPR_SPOS, 14, 5, FALL, ids::S_SPOS_XDIE4), // 394: S_SPOS_XDIE3
    st!(SPR_SPOS, 15, 5, NONE, ids::S_SPOS_XDIE5), // 395: S_SPOS_XDIE4
    st!(SPR_SPOS, 16, 5, NONE, ids::S_SPOS_XDIE6), // 396: S_SPOS_XDIE5
    st!(SPR_SPOS, 17, 5, NONE, ids::S_SPOS_XDIE7), // 397: S_SPOS_XDIE6
    st!(SPR_SPOS, 18, 5, NONE, ids::S_SPOS_XDIE8), // 398: S_SPOS_XDIE7
    st!(SPR_SPOS, 19, 5, NONE, ids::S_SPOS_XDIE9), // 399: S_SPOS_XDIE8
    st!(SPR_SPOS, 20, -1, NONE, ids::S_NULL),      // 400: S_SPOS_XDIE9
    // --- Imp gib (vanilla S_TROO_XDIE1..8, SPR_TROO frames 13..20) ---
    st!(SPR_TROO, 13, 5, NONE, ids::S_TROO_XDIE2), // 401: S_TROO_XDIE1
    st!(SPR_TROO, 14, 5, XSCREAM, ids::S_TROO_XDIE3), // 402: S_TROO_XDIE2
    st!(SPR_TROO, 15, 5, NONE, ids::S_TROO_XDIE4), // 403: S_TROO_XDIE3
    st!(SPR_TROO, 16, 5, FALL, ids::S_TROO_XDIE5), // 404: S_TROO_XDIE4
    st!(SPR_TROO, 17, 5, NONE, ids::S_TROO_XDIE6), // 405: S_TROO_XDIE5
    st!(SPR_TROO, 18, 5, NONE, ids::S_TROO_XDIE7), // 406: S_TROO_XDIE6
    st!(SPR_TROO, 19, 5, NONE, ids::S_TROO_XDIE8), // 407: S_TROO_XDIE7
    st!(SPR_TROO, 20, -1, NONE, ids::S_NULL),      // 408: S_TROO_XDIE8
    // --- Crushed-corpse giblets (vanilla S_GIBS, SPR_POL5 frame 0, tics -1,
    //     no action, next S_NULL). A corpse crunched by a moving sector
    //     (P_ChangeSector/PIT_ChangeSector) is set to this permanent frame. ---
    st!(SPR_POL5, 0, -1, NONE, ids::S_NULL), // 409: S_GIBS
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_POSS, 2, 4, CHASE, ids::S_POSS_RUN6), // 410: S_POSS_RUN5
    st!(SPR_POSS, 2, 4, CHASE, ids::S_POSS_RUN7), // 411: S_POSS_RUN6
    st!(SPR_POSS, 3, 4, CHASE, ids::S_POSS_RUN8), // 412: S_POSS_RUN7
    st!(SPR_POSS, 3, 4, CHASE, ids::S_POSS_RUN1), // 413: S_POSS_RUN8
    st!(SPR_POSS, 6, 3, PAIN, ids::S_POSS_RUN1),  // 414: S_POSS_PAIN2
    st!(SPR_POSS, 10, 5, NONE, ids::S_POSS_RAISE2), // 415: S_POSS_RAISE1
    st!(SPR_POSS, 9, 5, NONE, ids::S_POSS_RAISE3), // 416: S_POSS_RAISE2
    st!(SPR_POSS, 8, 5, NONE, ids::S_POSS_RAISE4), // 417: S_POSS_RAISE3
    st!(SPR_POSS, 7, 5, NONE, ids::S_POSS_RUN1),  // 418: S_POSS_RAISE4
    st!(SPR_SPOS, 2, 3, CHASE, ids::S_SPOS_RUN6), // 419: S_SPOS_RUN5
    st!(SPR_SPOS, 2, 3, CHASE, ids::S_SPOS_RUN7), // 420: S_SPOS_RUN6
    st!(SPR_SPOS, 3, 3, CHASE, ids::S_SPOS_RUN8), // 421: S_SPOS_RUN7
    st!(SPR_SPOS, 3, 3, CHASE, ids::S_SPOS_RUN1), // 422: S_SPOS_RUN8
    st!(SPR_SPOS, 6, 3, PAIN, ids::S_SPOS_RUN1),  // 423: S_SPOS_PAIN2
    st!(SPR_SPOS, 11, 5, NONE, ids::S_SPOS_RAISE2), // 424: S_SPOS_RAISE1
    st!(SPR_SPOS, 10, 5, NONE, ids::S_SPOS_RAISE3), // 425: S_SPOS_RAISE2
    st!(SPR_SPOS, 9, 5, NONE, ids::S_SPOS_RAISE4), // 426: S_SPOS_RAISE3
    st!(SPR_SPOS, 8, 5, NONE, ids::S_SPOS_RAISE5), // 427: S_SPOS_RAISE4
    st!(SPR_SPOS, 7, 5, NONE, ids::S_SPOS_RUN1),  // 428: S_SPOS_RAISE5
    st!(SPR_VILE, 2, 2, VILE_CHASE, ids::S_VILE_RUN6), // 429: S_VILE_RUN5
    st!(SPR_VILE, 2, 2, VILE_CHASE, ids::S_VILE_RUN7), // 430: S_VILE_RUN6
    st!(SPR_VILE, 3, 2, VILE_CHASE, ids::S_VILE_RUN8), // 431: S_VILE_RUN7
    st!(SPR_VILE, 3, 2, VILE_CHASE, ids::S_VILE_RUN9), // 432: S_VILE_RUN8
    st!(SPR_VILE, 4, 2, VILE_CHASE, ids::S_VILE_RUN10), // 433: S_VILE_RUN9
    st!(SPR_VILE, 4, 2, VILE_CHASE, ids::S_VILE_RUN11), // 434: S_VILE_RUN10
    st!(SPR_VILE, 5, 2, VILE_CHASE, ids::S_VILE_RUN12), // 435: S_VILE_RUN11
    st!(SPR_VILE, 5, 2, VILE_CHASE, ids::S_VILE_RUN1), // 436: S_VILE_RUN12
    st!(SPR_VILE, 8 | FB, 8, FACE_TARGET, ids::S_VILE_ATK5), // 437: S_VILE_ATK4
    st!(SPR_VILE, 9 | FB, 8, FACE_TARGET, ids::S_VILE_ATK6), // 438: S_VILE_ATK5
    st!(SPR_VILE, 10 | FB, 8, FACE_TARGET, ids::S_VILE_ATK7), // 439: S_VILE_ATK6
    st!(SPR_VILE, 11 | FB, 8, FACE_TARGET, ids::S_VILE_ATK8), // 440: S_VILE_ATK7
    st!(SPR_VILE, 12 | FB, 8, FACE_TARGET, ids::S_VILE_ATK9), // 441: S_VILE_ATK8
    st!(SPR_VILE, 13 | FB, 8, FACE_TARGET, ids::S_VILE_ATK10), // 442: S_VILE_ATK9
    st!(SPR_VILE, 14 | FB, 8, VILE_ATTACK, ids::S_VILE_ATK11), // 443: S_VILE_ATK10
    st!(SPR_VILE, 15 | FB, 20, NONE, ids::S_VILE_RUN1), // 444: S_VILE_ATK11
    st!(SPR_VILE, 16, 5, PAIN, ids::S_VILE_RUN1), // 445: S_VILE_PAIN2
    st!(SPR_VILE, 21, 7, NONE, ids::S_VILE_DIE7), // 446: S_VILE_DIE6
    st!(SPR_VILE, 22, 7, NONE, ids::S_VILE_DIE8), // 447: S_VILE_DIE7
    st!(SPR_VILE, 23, 5, NONE, ids::S_VILE_DIE9), // 448: S_VILE_DIE8
    st!(SPR_VILE, 24, 5, NONE, ids::S_VILE_DIE10), // 449: S_VILE_DIE9
    st!(SPR_VILE, 25, -1, NONE, ids::S_NULL),     // 450: S_VILE_DIE10
    st!(SPR_SKEL, 2, 2, CHASE, ids::S_SKEL_RUN6), // 451: S_SKEL_RUN5
    st!(SPR_SKEL, 2, 2, CHASE, ids::S_SKEL_RUN7), // 452: S_SKEL_RUN6
    st!(SPR_SKEL, 3, 2, CHASE, ids::S_SKEL_RUN8), // 453: S_SKEL_RUN7
    st!(SPR_SKEL, 3, 2, CHASE, ids::S_SKEL_RUN9), // 454: S_SKEL_RUN8
    st!(SPR_SKEL, 4, 2, CHASE, ids::S_SKEL_RUN10), // 455: S_SKEL_RUN9
    st!(SPR_SKEL, 4, 2, CHASE, ids::S_SKEL_RUN11), // 456: S_SKEL_RUN10
    st!(SPR_SKEL, 5, 2, CHASE, ids::S_SKEL_RUN12), // 457: S_SKEL_RUN11
    st!(SPR_SKEL, 5, 2, CHASE, ids::S_SKEL_RUN1), // 458: S_SKEL_RUN12
    st!(SPR_SKEL, 6, 0, FACE_TARGET, ids::S_SKEL_FIST2), // 459: S_SKEL_FIST1
    st!(SPR_SKEL, 6, 6, SKEL_WHOOSH, ids::S_SKEL_FIST3), // 460: S_SKEL_FIST2
    st!(SPR_SKEL, 7, 6, FACE_TARGET, ids::S_SKEL_FIST4), // 461: S_SKEL_FIST3
    st!(SPR_SKEL, 8, 6, SKEL_FIST, ids::S_SKEL_RUN1), // 462: S_SKEL_FIST4
    st!(SPR_SKEL, 9 | FB, 0, FACE_TARGET, ids::S_SKEL_MISS2), // 463: S_SKEL_MISS1
    st!(SPR_SKEL, 9 | FB, 10, FACE_TARGET, ids::S_SKEL_MISS3), // 464: S_SKEL_MISS2
    st!(SPR_SKEL, 10, 10, SKEL_MISSILE, ids::S_SKEL_MISS4), // 465: S_SKEL_MISS3
    st!(SPR_SKEL, 10, 10, FACE_TARGET, ids::S_SKEL_RUN1), // 466: S_SKEL_MISS4
    st!(SPR_SKEL, 11, 5, PAIN, ids::S_SKEL_RUN1), // 467: S_SKEL_PAIN2
    st!(SPR_SKEL, 16, -1, NONE, ids::S_NULL),     // 468: S_SKEL_DIE6
    st!(SPR_SKEL, 16, 5, NONE, ids::S_SKEL_RAISE2), // 469: S_SKEL_RAISE1
    st!(SPR_SKEL, 15, 5, NONE, ids::S_SKEL_RAISE3), // 470: S_SKEL_RAISE2
    st!(SPR_SKEL, 14, 5, NONE, ids::S_SKEL_RAISE4), // 471: S_SKEL_RAISE3
    st!(SPR_SKEL, 13, 5, NONE, ids::S_SKEL_RAISE5), // 472: S_SKEL_RAISE4
    st!(SPR_SKEL, 12, 5, NONE, ids::S_SKEL_RAISE6), // 473: S_SKEL_RAISE5
    st!(SPR_SKEL, 11, 5, NONE, ids::S_SKEL_RUN1), // 474: S_SKEL_RAISE6
    st!(SPR_FATT, 2, 4, CHASE, ids::S_FATT_RUN6), // 475: S_FATT_RUN5
    st!(SPR_FATT, 2, 4, CHASE, ids::S_FATT_RUN7), // 476: S_FATT_RUN6
    st!(SPR_FATT, 3, 4, CHASE, ids::S_FATT_RUN8), // 477: S_FATT_RUN7
    st!(SPR_FATT, 3, 4, CHASE, ids::S_FATT_RUN9), // 478: S_FATT_RUN8
    st!(SPR_FATT, 4, 4, CHASE, ids::S_FATT_RUN10), // 479: S_FATT_RUN9
    st!(SPR_FATT, 4, 4, CHASE, ids::S_FATT_RUN11), // 480: S_FATT_RUN10
    st!(SPR_FATT, 5, 4, CHASE, ids::S_FATT_RUN12), // 481: S_FATT_RUN11
    st!(SPR_FATT, 5, 4, CHASE, ids::S_FATT_RUN1), // 482: S_FATT_RUN12
    st!(SPR_FATT, 6, 5, FACE_TARGET, ids::S_FATT_ATK5), // 483: S_FATT_ATK4
    st!(SPR_FATT, 7 | FB, 10, FAT_ATTACK2, ids::S_FATT_ATK6), // 484: S_FATT_ATK5
    st!(SPR_FATT, 8, 5, FACE_TARGET, ids::S_FATT_ATK7), // 485: S_FATT_ATK6
    st!(SPR_FATT, 6, 5, FACE_TARGET, ids::S_FATT_ATK8), // 486: S_FATT_ATK7
    st!(SPR_FATT, 7 | FB, 10, FAT_ATTACK3, ids::S_FATT_ATK9), // 487: S_FATT_ATK8
    st!(SPR_FATT, 8, 5, FACE_TARGET, ids::S_FATT_ATK10), // 488: S_FATT_ATK9
    st!(SPR_FATT, 6, 5, FACE_TARGET, ids::S_FATT_RUN1), // 489: S_FATT_ATK10
    st!(SPR_FATT, 9, 3, PAIN, ids::S_FATT_RUN1),  // 490: S_FATT_PAIN2
    st!(SPR_FATT, 15, 6, NONE, ids::S_FATT_DIE7), // 491: S_FATT_DIE6
    st!(SPR_FATT, 16, 6, NONE, ids::S_FATT_DIE8), // 492: S_FATT_DIE7
    st!(SPR_FATT, 17, 6, NONE, ids::S_FATT_DIE9), // 493: S_FATT_DIE8
    st!(SPR_FATT, 18, 6, NONE, ids::S_FATT_DIE10), // 494: S_FATT_DIE9
    st!(SPR_FATT, 19, -1, BOSS_DEATH, ids::S_NULL), // 495: S_FATT_DIE10
    st!(SPR_FATT, 17, 5, NONE, ids::S_FATT_RAISE2), // 496: S_FATT_RAISE1
    st!(SPR_FATT, 16, 5, NONE, ids::S_FATT_RAISE3), // 497: S_FATT_RAISE2
    st!(SPR_FATT, 15, 5, NONE, ids::S_FATT_RAISE4), // 498: S_FATT_RAISE3
    st!(SPR_FATT, 14, 5, NONE, ids::S_FATT_RAISE5), // 499: S_FATT_RAISE4
    st!(SPR_FATT, 13, 5, NONE, ids::S_FATT_RAISE6), // 500: S_FATT_RAISE5
    st!(SPR_FATT, 12, 5, NONE, ids::S_FATT_RAISE7), // 501: S_FATT_RAISE6
    st!(SPR_FATT, 11, 5, NONE, ids::S_FATT_RAISE8), // 502: S_FATT_RAISE7
    st!(SPR_FATT, 10, 5, NONE, ids::S_FATT_RUN1), // 503: S_FATT_RAISE8
    st!(SPR_CPOS, 2, 3, CHASE, ids::S_CPOS_RUN6), // 504: S_CPOS_RUN5
    st!(SPR_CPOS, 2, 3, CHASE, ids::S_CPOS_RUN7), // 505: S_CPOS_RUN6
    st!(SPR_CPOS, 3, 3, CHASE, ids::S_CPOS_RUN8), // 506: S_CPOS_RUN7
    st!(SPR_CPOS, 3, 3, CHASE, ids::S_CPOS_RUN1), // 507: S_CPOS_RUN8
    st!(SPR_CPOS, 5, 1, CPOS_REFIRE, ids::S_CPOS_ATK2), // 508: S_CPOS_ATK4
    st!(SPR_CPOS, 6, 3, PAIN, ids::S_CPOS_RUN1),  // 509: S_CPOS_PAIN2
    st!(SPR_CPOS, 12, 5, NONE, ids::S_CPOS_DIE7), // 510: S_CPOS_DIE6
    st!(SPR_CPOS, 13, -1, NONE, ids::S_NULL),     // 511: S_CPOS_DIE7
    st!(SPR_CPOS, 14, 5, NONE, ids::S_CPOS_XDIE2), // 512: S_CPOS_XDIE1
    st!(SPR_CPOS, 15, 5, XSCREAM, ids::S_CPOS_XDIE3), // 513: S_CPOS_XDIE2
    st!(SPR_CPOS, 16, 5, FALL, ids::S_CPOS_XDIE4), // 514: S_CPOS_XDIE3
    st!(SPR_CPOS, 17, 5, NONE, ids::S_CPOS_XDIE5), // 515: S_CPOS_XDIE4
    st!(SPR_CPOS, 18, 5, NONE, ids::S_CPOS_XDIE6), // 516: S_CPOS_XDIE5
    st!(SPR_CPOS, 19, -1, NONE, ids::S_NULL),     // 517: S_CPOS_XDIE6
    st!(SPR_CPOS, 13, 5, NONE, ids::S_CPOS_RAISE2), // 518: S_CPOS_RAISE1
    st!(SPR_CPOS, 12, 5, NONE, ids::S_CPOS_RAISE3), // 519: S_CPOS_RAISE2
    st!(SPR_CPOS, 11, 5, NONE, ids::S_CPOS_RAISE4), // 520: S_CPOS_RAISE3
    st!(SPR_CPOS, 10, 5, NONE, ids::S_CPOS_RAISE5), // 521: S_CPOS_RAISE4
    st!(SPR_CPOS, 9, 5, NONE, ids::S_CPOS_RAISE6), // 522: S_CPOS_RAISE5
    st!(SPR_CPOS, 8, 5, NONE, ids::S_CPOS_RAISE7), // 523: S_CPOS_RAISE6
    st!(SPR_CPOS, 7, 5, NONE, ids::S_CPOS_RUN1),  // 524: S_CPOS_RAISE7
    st!(SPR_TROO, 2, 3, CHASE, ids::S_TROO_RUN6), // 525: S_TROO_RUN5
    st!(SPR_TROO, 2, 3, CHASE, ids::S_TROO_RUN7), // 526: S_TROO_RUN6
    st!(SPR_TROO, 3, 3, CHASE, ids::S_TROO_RUN8), // 527: S_TROO_RUN7
    st!(SPR_TROO, 3, 3, CHASE, ids::S_TROO_RUN1), // 528: S_TROO_RUN8
    st!(SPR_TROO, 7, 2, PAIN, ids::S_TROO_RUN1),  // 529: S_TROO_PAIN2
    st!(SPR_TROO, 12, 8, NONE, ids::S_TROO_RAISE2), // 530: S_TROO_RAISE1
    st!(SPR_TROO, 11, 8, NONE, ids::S_TROO_RAISE3), // 531: S_TROO_RAISE2
    st!(SPR_TROO, 10, 6, NONE, ids::S_TROO_RAISE4), // 532: S_TROO_RAISE3
    st!(SPR_TROO, 9, 6, NONE, ids::S_TROO_RAISE5), // 533: S_TROO_RAISE4
    st!(SPR_TROO, 8, 6, NONE, ids::S_TROO_RUN1),  // 534: S_TROO_RAISE5
    st!(SPR_SARG, 2, 2, CHASE, ids::S_SARG_RUN6), // 535: S_SARG_RUN5
    st!(SPR_SARG, 2, 2, CHASE, ids::S_SARG_RUN7), // 536: S_SARG_RUN6
    st!(SPR_SARG, 3, 2, CHASE, ids::S_SARG_RUN8), // 537: S_SARG_RUN7
    st!(SPR_SARG, 3, 2, CHASE, ids::S_SARG_RUN1), // 538: S_SARG_RUN8
    st!(SPR_SARG, 7, 2, PAIN, ids::S_SARG_RUN1),  // 539: S_SARG_PAIN2
    st!(SPR_SARG, 13, 5, NONE, ids::S_SARG_RAISE2), // 540: S_SARG_RAISE1
    st!(SPR_SARG, 12, 5, NONE, ids::S_SARG_RAISE3), // 541: S_SARG_RAISE2
    st!(SPR_SARG, 11, 5, NONE, ids::S_SARG_RAISE4), // 542: S_SARG_RAISE3
    st!(SPR_SARG, 10, 5, NONE, ids::S_SARG_RAISE5), // 543: S_SARG_RAISE4
    st!(SPR_SARG, 9, 5, NONE, ids::S_SARG_RAISE6), // 544: S_SARG_RAISE5
    st!(SPR_SARG, 8, 5, NONE, ids::S_SARG_RUN1),  // 545: S_SARG_RAISE6
    st!(SPR_HEAD, 1, 5, FACE_TARGET, ids::S_HEAD_ATK2), // 546: S_HEAD_ATK1
    st!(SPR_HEAD, 2, 5, FACE_TARGET, ids::S_HEAD_ATK3), // 547: S_HEAD_ATK2
    st!(SPR_HEAD, 3 | FB, 5, HEAD_ATTACK, ids::S_HEAD_RUN1), // 548: S_HEAD_ATK3
    st!(SPR_HEAD, 4, 3, PAIN, ids::S_HEAD_PAIN3), // 549: S_HEAD_PAIN2
    st!(SPR_HEAD, 5, 6, NONE, ids::S_HEAD_RUN1),  // 550: S_HEAD_PAIN3
    st!(SPR_HEAD, 11, -1, NONE, ids::S_NULL),     // 551: S_HEAD_DIE6
    st!(SPR_HEAD, 11, 8, NONE, ids::S_HEAD_RAISE2), // 552: S_HEAD_RAISE1
    st!(SPR_HEAD, 10, 8, NONE, ids::S_HEAD_RAISE3), // 553: S_HEAD_RAISE2
    st!(SPR_HEAD, 9, 8, NONE, ids::S_HEAD_RAISE4), // 554: S_HEAD_RAISE3
    st!(SPR_HEAD, 8, 8, NONE, ids::S_HEAD_RAISE5), // 555: S_HEAD_RAISE4
    st!(SPR_HEAD, 7, 8, NONE, ids::S_HEAD_RAISE6), // 556: S_HEAD_RAISE5
    st!(SPR_HEAD, 6, 8, NONE, ids::S_HEAD_RUN1),  // 557: S_HEAD_RAISE6
    st!(SPR_BOSS, 1, 10, LOOK, ids::S_BOSS_STND), // 558: S_BOSS_STND2
    st!(SPR_BOSS, 1, 3, CHASE, ids::S_BOSS_RUN4), // 559: S_BOSS_RUN3
    st!(SPR_BOSS, 1, 3, CHASE, ids::S_BOSS_RUN5), // 560: S_BOSS_RUN4
    st!(SPR_BOSS, 2, 3, CHASE, ids::S_BOSS_RUN6), // 561: S_BOSS_RUN5
    st!(SPR_BOSS, 2, 3, CHASE, ids::S_BOSS_RUN7), // 562: S_BOSS_RUN6
    st!(SPR_BOSS, 3, 3, CHASE, ids::S_BOSS_RUN8), // 563: S_BOSS_RUN7
    st!(SPR_BOSS, 3, 3, CHASE, ids::S_BOSS_RUN1), // 564: S_BOSS_RUN8
    st!(SPR_BOSS, 4, 8, FACE_TARGET, ids::S_BOSS_ATK2), // 565: S_BOSS_ATK1
    st!(SPR_BOSS, 5, 8, FACE_TARGET, ids::S_BOSS_ATK3), // 566: S_BOSS_ATK2
    st!(SPR_BOSS, 6, 8, BRUIS_ATTACK, ids::S_BOSS_RUN1), // 567: S_BOSS_ATK3
    st!(SPR_BOSS, 7, 2, PAIN, ids::S_BOSS_RUN1),  // 568: S_BOSS_PAIN2
    st!(SPR_BOSS, 13, 8, NONE, ids::S_BOSS_DIE7), // 569: S_BOSS_DIE6
    st!(SPR_BOSS, 14, -1, BOSS_DEATH, ids::S_NULL), // 570: S_BOSS_DIE7
    st!(SPR_BOSS, 14, 8, NONE, ids::S_BOSS_RAISE2), // 571: S_BOSS_RAISE1
    st!(SPR_BOSS, 13, 8, NONE, ids::S_BOSS_RAISE3), // 572: S_BOSS_RAISE2
    st!(SPR_BOSS, 12, 8, NONE, ids::S_BOSS_RAISE4), // 573: S_BOSS_RAISE3
    st!(SPR_BOSS, 11, 8, NONE, ids::S_BOSS_RAISE5), // 574: S_BOSS_RAISE4
    st!(SPR_BOSS, 10, 8, NONE, ids::S_BOSS_RAISE6), // 575: S_BOSS_RAISE5
    st!(SPR_BOSS, 9, 8, NONE, ids::S_BOSS_RAISE7), // 576: S_BOSS_RAISE6
    st!(SPR_BOSS, 8, 8, NONE, ids::S_BOSS_RUN1),  // 577: S_BOSS_RAISE7
    st!(SPR_BOS2, 1, 10, LOOK, ids::S_BOS2_STND), // 578: S_BOS2_STND2
    st!(SPR_BOS2, 1, 3, CHASE, ids::S_BOS2_RUN4), // 579: S_BOS2_RUN3
    st!(SPR_BOS2, 1, 3, CHASE, ids::S_BOS2_RUN5), // 580: S_BOS2_RUN4
    st!(SPR_BOS2, 2, 3, CHASE, ids::S_BOS2_RUN6), // 581: S_BOS2_RUN5
    st!(SPR_BOS2, 2, 3, CHASE, ids::S_BOS2_RUN7), // 582: S_BOS2_RUN6
    st!(SPR_BOS2, 3, 3, CHASE, ids::S_BOS2_RUN8), // 583: S_BOS2_RUN7
    st!(SPR_BOS2, 3, 3, CHASE, ids::S_BOS2_RUN1), // 584: S_BOS2_RUN8
    st!(SPR_BOS2, 7, 2, PAIN, ids::S_BOS2_RUN1),  // 585: S_BOS2_PAIN2
    st!(SPR_BOS2, 13, 8, NONE, ids::S_BOS2_DIE7), // 586: S_BOS2_DIE6
    st!(SPR_BOS2, 14, -1, NONE, ids::S_NULL),     // 587: S_BOS2_DIE7
    st!(SPR_BOS2, 14, 8, NONE, ids::S_BOS2_RAISE2), // 588: S_BOS2_RAISE1
    st!(SPR_BOS2, 13, 8, NONE, ids::S_BOS2_RAISE3), // 589: S_BOS2_RAISE2
    st!(SPR_BOS2, 12, 8, NONE, ids::S_BOS2_RAISE4), // 590: S_BOS2_RAISE3
    st!(SPR_BOS2, 11, 8, NONE, ids::S_BOS2_RAISE5), // 591: S_BOS2_RAISE4
    st!(SPR_BOS2, 10, 8, NONE, ids::S_BOS2_RAISE6), // 592: S_BOS2_RAISE5
    st!(SPR_BOS2, 9, 8, NONE, ids::S_BOS2_RAISE7), // 593: S_BOS2_RAISE6
    st!(SPR_BOS2, 8, 8, NONE, ids::S_BOS2_RUN1),  // 594: S_BOS2_RAISE7
    st!(SPR_SKUL, 3 | FB, 4, NONE, ids::S_SKULL_ATK3), // 595: S_SKULL_ATK4
    st!(SPR_SKUL, 4 | FB, 3, PAIN, ids::S_SKULL_RUN1), // 596: S_SKULL_PAIN2
    st!(SPR_SKUL, 10, 6, NONE, ids::S_NULL),      // 597: S_SKULL_DIE6
    st!(SPR_SPID, 1, 10, LOOK, ids::S_SPID_STND), // 598: S_SPID_STND2
    st!(SPR_SPID, 1, 3, CHASE, ids::S_SPID_RUN4), // 599: S_SPID_RUN3
    st!(SPR_SPID, 1, 3, CHASE, ids::S_SPID_RUN5), // 600: S_SPID_RUN4
    st!(SPR_SPID, 2, 3, METAL, ids::S_SPID_RUN6), // 601: S_SPID_RUN5
    st!(SPR_SPID, 2, 3, CHASE, ids::S_SPID_RUN7), // 602: S_SPID_RUN6
    st!(SPR_SPID, 3, 3, CHASE, ids::S_SPID_RUN8), // 603: S_SPID_RUN7
    st!(SPR_SPID, 3, 3, CHASE, ids::S_SPID_RUN9), // 604: S_SPID_RUN8
    st!(SPR_SPID, 4, 3, METAL, ids::S_SPID_RUN10), // 605: S_SPID_RUN9
    st!(SPR_SPID, 4, 3, CHASE, ids::S_SPID_RUN11), // 606: S_SPID_RUN10
    st!(SPR_SPID, 5, 3, CHASE, ids::S_SPID_RUN12), // 607: S_SPID_RUN11
    st!(SPR_SPID, 5, 3, CHASE, ids::S_SPID_RUN1), // 608: S_SPID_RUN12
    st!(SPR_SPID, FB, 20, FACE_TARGET, ids::S_SPID_ATK2), // 609: S_SPID_ATK1
    st!(SPR_SPID, 6 | FB, 4, SPOS_ATTACK, ids::S_SPID_ATK3), // 610: S_SPID_ATK2
    st!(SPR_SPID, 7 | FB, 4, SPOS_ATTACK, ids::S_SPID_ATK4), // 611: S_SPID_ATK3
    st!(SPR_SPID, 7 | FB, 1, SPID_REFIRE, ids::S_SPID_ATK2), // 612: S_SPID_ATK4
    st!(SPR_SPID, 8, 3, PAIN, ids::S_SPID_RUN1),  // 613: S_SPID_PAIN2
    st!(SPR_SPID, 14, 10, NONE, ids::S_SPID_DIE7), // 614: S_SPID_DIE6
    st!(SPR_SPID, 15, 10, NONE, ids::S_SPID_DIE8), // 615: S_SPID_DIE7
    st!(SPR_SPID, 16, 10, NONE, ids::S_SPID_DIE9), // 616: S_SPID_DIE8
    st!(SPR_SPID, 17, 10, NONE, ids::S_SPID_DIE10), // 617: S_SPID_DIE9
    st!(SPR_SPID, 18, 30, NONE, ids::S_SPID_DIE11), // 618: S_SPID_DIE10
    st!(SPR_SPID, 18, -1, BOSS_DEATH, ids::S_NULL), // 619: S_SPID_DIE11
    st!(SPR_BSPI, 0, 20, NONE, ids::S_BSPI_RUN1), // 620: S_BSPI_SIGHT
    st!(SPR_BSPI, 2, 3, CHASE, ids::S_BSPI_RUN6), // 621: S_BSPI_RUN5
    st!(SPR_BSPI, 2, 3, CHASE, ids::S_BSPI_RUN7), // 622: S_BSPI_RUN6
    st!(SPR_BSPI, 3, 3, BABY_METAL, ids::S_BSPI_RUN8), // 623: S_BSPI_RUN7
    st!(SPR_BSPI, 3, 3, CHASE, ids::S_BSPI_RUN9), // 624: S_BSPI_RUN8
    st!(SPR_BSPI, 4, 3, CHASE, ids::S_BSPI_RUN10), // 625: S_BSPI_RUN9
    st!(SPR_BSPI, 4, 3, CHASE, ids::S_BSPI_RUN11), // 626: S_BSPI_RUN10
    st!(SPR_BSPI, 5, 3, CHASE, ids::S_BSPI_RUN12), // 627: S_BSPI_RUN11
    st!(SPR_BSPI, 5, 3, CHASE, ids::S_BSPI_RUN1), // 628: S_BSPI_RUN12
    st!(SPR_BSPI, 7 | FB, 1, SPID_REFIRE, ids::S_BSPI_ATK2), // 629: S_BSPI_ATK4
    st!(SPR_BSPI, 8, 3, PAIN, ids::S_BSPI_RUN1),  // 630: S_BSPI_PAIN2
    st!(SPR_BSPI, 14, 7, NONE, ids::S_BSPI_DIE7), // 631: S_BSPI_DIE6
    st!(SPR_BSPI, 15, -1, BOSS_DEATH, ids::S_NULL), // 632: S_BSPI_DIE7
    st!(SPR_BSPI, 15, 5, NONE, ids::S_BSPI_RAISE2), // 633: S_BSPI_RAISE1
    st!(SPR_BSPI, 14, 5, NONE, ids::S_BSPI_RAISE3), // 634: S_BSPI_RAISE2
    st!(SPR_BSPI, 13, 5, NONE, ids::S_BSPI_RAISE4), // 635: S_BSPI_RAISE3
    st!(SPR_BSPI, 12, 5, NONE, ids::S_BSPI_RAISE5), // 636: S_BSPI_RAISE4
    st!(SPR_BSPI, 11, 5, NONE, ids::S_BSPI_RAISE6), // 637: S_BSPI_RAISE5
    st!(SPR_BSPI, 10, 5, NONE, ids::S_BSPI_RAISE7), // 638: S_BSPI_RAISE6
    st!(SPR_BSPI, 9, 5, NONE, ids::S_BSPI_RUN1),  // 639: S_BSPI_RAISE7
    st!(SPR_CYBR, 1, 10, LOOK, ids::S_CYBER_STND), // 640: S_CYBER_STND2
    st!(SPR_CYBR, 1, 3, CHASE, ids::S_CYBER_RUN4), // 641: S_CYBER_RUN3
    st!(SPR_CYBR, 1, 3, CHASE, ids::S_CYBER_RUN5), // 642: S_CYBER_RUN4
    st!(SPR_CYBR, 2, 3, CHASE, ids::S_CYBER_RUN6), // 643: S_CYBER_RUN5
    st!(SPR_CYBR, 2, 3, CHASE, ids::S_CYBER_RUN7), // 644: S_CYBER_RUN6
    st!(SPR_CYBR, 3, 3, METAL, ids::S_CYBER_RUN8), // 645: S_CYBER_RUN7
    st!(SPR_CYBR, 3, 3, CHASE, ids::S_CYBER_RUN1), // 646: S_CYBER_RUN8
    st!(SPR_CYBR, 4, 6, FACE_TARGET, ids::S_CYBER_ATK2), // 647: S_CYBER_ATK1
    st!(SPR_CYBR, 5, 12, CYBER_ATTACK, ids::S_CYBER_ATK3), // 648: S_CYBER_ATK2
    st!(SPR_CYBR, 4, 12, FACE_TARGET, ids::S_CYBER_ATK4), // 649: S_CYBER_ATK3
    st!(SPR_CYBR, 5, 12, CYBER_ATTACK, ids::S_CYBER_ATK5), // 650: S_CYBER_ATK4
    st!(SPR_CYBR, 4, 12, FACE_TARGET, ids::S_CYBER_ATK6), // 651: S_CYBER_ATK5
    st!(SPR_CYBR, 5, 12, CYBER_ATTACK, ids::S_CYBER_RUN1), // 652: S_CYBER_ATK6
    st!(SPR_CYBR, 12, 10, FALL, ids::S_CYBER_DIE7), // 653: S_CYBER_DIE6
    st!(SPR_CYBR, 13, 10, NONE, ids::S_CYBER_DIE8), // 654: S_CYBER_DIE7
    st!(SPR_CYBR, 14, 10, NONE, ids::S_CYBER_DIE9), // 655: S_CYBER_DIE8
    st!(SPR_CYBR, 15, 30, NONE, ids::S_CYBER_DIE10), // 656: S_CYBER_DIE9
    st!(SPR_CYBR, 15, -1, BOSS_DEATH, ids::S_NULL), // 657: S_CYBER_DIE10
    st!(SPR_PAIN, 2, 3, CHASE, ids::S_PAIN_RUN6), // 658: S_PAIN_RUN5
    st!(SPR_PAIN, 2, 3, CHASE, ids::S_PAIN_RUN1), // 659: S_PAIN_RUN6
    st!(SPR_PAIN, 5 | FB, 0, PAIN_ATTACK, ids::S_PAIN_RUN1), // 660: S_PAIN_ATK4
    st!(SPR_PAIN, 6, 6, NONE, ids::S_PAIN_PAIN2), // 661: S_PAIN_PAIN
    st!(SPR_PAIN, 6, 6, PAIN, ids::S_PAIN_RUN1),  // 662: S_PAIN_PAIN2
    st!(SPR_PAIN, 12 | FB, 8, NONE, ids::S_NULL), // 663: S_PAIN_DIE6
    st!(SPR_PAIN, 12, 8, NONE, ids::S_PAIN_RAISE2), // 664: S_PAIN_RAISE1
    st!(SPR_PAIN, 11, 8, NONE, ids::S_PAIN_RAISE3), // 665: S_PAIN_RAISE2
    st!(SPR_PAIN, 10, 8, NONE, ids::S_PAIN_RAISE4), // 666: S_PAIN_RAISE3
    st!(SPR_PAIN, 9, 8, NONE, ids::S_PAIN_RAISE5), // 667: S_PAIN_RAISE4
    st!(SPR_PAIN, 8, 8, NONE, ids::S_PAIN_RAISE6), // 668: S_PAIN_RAISE5
    st!(SPR_PAIN, 7, 8, NONE, ids::S_PAIN_RUN1),  // 669: S_PAIN_RAISE6
    st!(SPR_SSWV, 0, 10, LOOK, ids::S_SSWV_STND2), // 670: S_SSWV_STND
    st!(SPR_SSWV, 1, 10, LOOK, ids::S_SSWV_STND), // 671: S_SSWV_STND2
    st!(SPR_SSWV, 0, 3, CHASE, ids::S_SSWV_RUN2), // 672: S_SSWV_RUN1
    st!(SPR_SSWV, 0, 3, CHASE, ids::S_SSWV_RUN3), // 673: S_SSWV_RUN2
    st!(SPR_SSWV, 1, 3, CHASE, ids::S_SSWV_RUN4), // 674: S_SSWV_RUN3
    st!(SPR_SSWV, 1, 3, CHASE, ids::S_SSWV_RUN5), // 675: S_SSWV_RUN4
    st!(SPR_SSWV, 2, 3, CHASE, ids::S_SSWV_RUN6), // 676: S_SSWV_RUN5
    st!(SPR_SSWV, 2, 3, CHASE, ids::S_SSWV_RUN7), // 677: S_SSWV_RUN6
    st!(SPR_SSWV, 3, 3, CHASE, ids::S_SSWV_RUN8), // 678: S_SSWV_RUN7
    st!(SPR_SSWV, 3, 3, CHASE, ids::S_SSWV_RUN1), // 679: S_SSWV_RUN8
    st!(SPR_SSWV, 4, 10, FACE_TARGET, ids::S_SSWV_ATK2), // 680: S_SSWV_ATK1
    st!(SPR_SSWV, 5, 10, FACE_TARGET, ids::S_SSWV_ATK3), // 681: S_SSWV_ATK2
    st!(SPR_SSWV, 6 | FB, 4, CPOS_ATTACK, ids::S_SSWV_ATK4), // 682: S_SSWV_ATK3
    st!(SPR_SSWV, 5, 6, FACE_TARGET, ids::S_SSWV_ATK5), // 683: S_SSWV_ATK4
    st!(SPR_SSWV, 6 | FB, 4, CPOS_ATTACK, ids::S_SSWV_ATK6), // 684: S_SSWV_ATK5
    st!(SPR_SSWV, 5, 1, CPOS_REFIRE, ids::S_SSWV_ATK2), // 685: S_SSWV_ATK6
    st!(SPR_SSWV, 7, 3, NONE, ids::S_SSWV_PAIN2), // 686: S_SSWV_PAIN
    st!(SPR_SSWV, 7, 3, PAIN, ids::S_SSWV_RUN1),  // 687: S_SSWV_PAIN2
    st!(SPR_SSWV, 8, 5, NONE, ids::S_SSWV_DIE2),  // 688: S_SSWV_DIE1
    st!(SPR_SSWV, 9, 5, SCREAM, ids::S_SSWV_DIE3), // 689: S_SSWV_DIE2
    st!(SPR_SSWV, 10, 5, FALL, ids::S_SSWV_DIE4), // 690: S_SSWV_DIE3
    st!(SPR_SSWV, 11, 5, NONE, ids::S_SSWV_DIE5), // 691: S_SSWV_DIE4
    st!(SPR_SSWV, 12, -1, NONE, ids::S_NULL),     // 692: S_SSWV_DIE5
    st!(SPR_SSWV, 13, 5, NONE, ids::S_SSWV_XDIE2), // 693: S_SSWV_XDIE1
    st!(SPR_SSWV, 14, 5, XSCREAM, ids::S_SSWV_XDIE3), // 694: S_SSWV_XDIE2
    st!(SPR_SSWV, 15, 5, FALL, ids::S_SSWV_XDIE4), // 695: S_SSWV_XDIE3
    st!(SPR_SSWV, 16, 5, NONE, ids::S_SSWV_XDIE5), // 696: S_SSWV_XDIE4
    st!(SPR_SSWV, 17, 5, NONE, ids::S_SSWV_XDIE6), // 697: S_SSWV_XDIE5
    st!(SPR_SSWV, 18, 5, NONE, ids::S_SSWV_XDIE7), // 698: S_SSWV_XDIE6
    st!(SPR_SSWV, 19, 5, NONE, ids::S_SSWV_XDIE8), // 699: S_SSWV_XDIE7
    st!(SPR_SSWV, 20, 5, NONE, ids::S_SSWV_XDIE9), // 700: S_SSWV_XDIE8
    st!(SPR_SSWV, 21, -1, NONE, ids::S_NULL),     // 701: S_SSWV_XDIE9
    st!(SPR_SSWV, 12, 5, NONE, ids::S_SSWV_RAISE2), // 702: S_SSWV_RAISE1
    st!(SPR_SSWV, 11, 5, NONE, ids::S_SSWV_RAISE3), // 703: S_SSWV_RAISE2
    st!(SPR_SSWV, 10, 5, NONE, ids::S_SSWV_RAISE4), // 704: S_SSWV_RAISE3
    st!(SPR_SSWV, 9, 5, NONE, ids::S_SSWV_RAISE5), // 705: S_SSWV_RAISE4
    st!(SPR_SSWV, 8, 5, NONE, ids::S_SSWV_RUN1),  // 706: S_SSWV_RAISE5
    st!(SPR_KEEN, 0, -1, NONE, ids::S_KEENSTND),  // 707: S_KEENSTND
    st!(SPR_KEEN, 0, 6, NONE, ids::S_COMMKEEN2),  // 708: S_COMMKEEN
    st!(SPR_KEEN, 1, 6, NONE, ids::S_COMMKEEN3),  // 709: S_COMMKEEN2
    st!(SPR_KEEN, 2, 6, SCREAM, ids::S_COMMKEEN4), // 710: S_COMMKEEN3
    st!(SPR_KEEN, 3, 6, NONE, ids::S_COMMKEEN5),  // 711: S_COMMKEEN4
    st!(SPR_KEEN, 4, 6, NONE, ids::S_COMMKEEN6),  // 712: S_COMMKEEN5
    st!(SPR_KEEN, 5, 6, NONE, ids::S_COMMKEEN7),  // 713: S_COMMKEEN6
    st!(SPR_KEEN, 6, 6, NONE, ids::S_COMMKEEN8),  // 714: S_COMMKEEN7
    st!(SPR_KEEN, 7, 6, NONE, ids::S_COMMKEEN9),  // 715: S_COMMKEEN8
    st!(SPR_KEEN, 8, 6, NONE, ids::S_COMMKEEN10), // 716: S_COMMKEEN9
    st!(SPR_KEEN, 9, 6, NONE, ids::S_COMMKEEN11), // 717: S_COMMKEEN10
    st!(SPR_KEEN, 10, 6, KEEN_DIE, ids::S_COMMKEEN12), // 718: S_COMMKEEN11
    st!(SPR_KEEN, 11, -1, NONE, ids::S_NULL),     // 719: S_COMMKEEN12
    st!(SPR_KEEN, 12, 4, NONE, ids::S_KEENPAIN2), // 720: S_KEENPAIN
    st!(SPR_KEEN, 12, 8, PAIN, ids::S_KEENSTND),  // 721: S_KEENPAIN2
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_FIRE, 2 | FB, 2, FIRE_CRACKLE, ids::S_FIRE6), // 722: S_FIRE5
    st!(SPR_FIRE, 1 | FB, 2, FIRE, ids::S_FIRE7),         // 723: S_FIRE6
    st!(SPR_FIRE, 2 | FB, 2, FIRE, ids::S_FIRE8),         // 724: S_FIRE7
    st!(SPR_FIRE, 1 | FB, 2, FIRE, ids::S_FIRE9),         // 725: S_FIRE8
    st!(SPR_FIRE, 2 | FB, 2, FIRE, ids::S_FIRE10),        // 726: S_FIRE9
    st!(SPR_FIRE, 3 | FB, 2, FIRE, ids::S_FIRE11),        // 727: S_FIRE10
    st!(SPR_FIRE, 2 | FB, 2, FIRE, ids::S_FIRE12),        // 728: S_FIRE11
    st!(SPR_FIRE, 3 | FB, 2, FIRE, ids::S_FIRE13),        // 729: S_FIRE12
    st!(SPR_FIRE, 2 | FB, 2, FIRE, ids::S_FIRE14),        // 730: S_FIRE13
    st!(SPR_FIRE, 3 | FB, 2, FIRE, ids::S_FIRE15),        // 731: S_FIRE14
    st!(SPR_FIRE, 4 | FB, 2, FIRE, ids::S_FIRE16),        // 732: S_FIRE15
    st!(SPR_FIRE, 3 | FB, 2, FIRE, ids::S_FIRE17),        // 733: S_FIRE16
    st!(SPR_FIRE, 4 | FB, 2, FIRE, ids::S_FIRE18),        // 734: S_FIRE17
    st!(SPR_FIRE, 3 | FB, 2, FIRE, ids::S_FIRE19),        // 735: S_FIRE18
    st!(SPR_FIRE, 4 | FB, 2, FIRE_CRACKLE, ids::S_FIRE20), // 736: S_FIRE19
    st!(SPR_FIRE, 5 | FB, 2, FIRE, ids::S_FIRE21),        // 737: S_FIRE20
    st!(SPR_FIRE, 4 | FB, 2, FIRE, ids::S_FIRE22),        // 738: S_FIRE21
    st!(SPR_FIRE, 5 | FB, 2, FIRE, ids::S_FIRE23),        // 739: S_FIRE22
    st!(SPR_FIRE, 4 | FB, 2, FIRE, ids::S_FIRE24),        // 740: S_FIRE23
    st!(SPR_FIRE, 5 | FB, 2, FIRE, ids::S_FIRE25),        // 741: S_FIRE24
    st!(SPR_FIRE, 6 | FB, 2, FIRE, ids::S_FIRE26),        // 742: S_FIRE25
    st!(SPR_FIRE, 7 | FB, 2, FIRE, ids::S_FIRE27),        // 743: S_FIRE26
    st!(SPR_FIRE, 6 | FB, 2, FIRE, ids::S_FIRE28),        // 744: S_FIRE27
    st!(SPR_FIRE, 7 | FB, 2, FIRE, ids::S_FIRE29),        // 745: S_FIRE28
    st!(SPR_FIRE, 6 | FB, 2, FIRE, ids::S_FIRE30),        // 746: S_FIRE29
    st!(SPR_FIRE, 7 | FB, 2, FIRE, ids::S_NULL),          // 747: S_FIRE30
    st!(SPR_PUFF, 1, 4, NONE, ids::S_SMOKE2),             // 748: S_SMOKE1
    st!(SPR_PUFF, 2, 4, NONE, ids::S_SMOKE3),             // 749: S_SMOKE2
    st!(SPR_PUFF, 1, 4, NONE, ids::S_SMOKE4),             // 750: S_SMOKE3
    st!(SPR_PUFF, 2, 4, NONE, ids::S_SMOKE5),             // 751: S_SMOKE4
    st!(SPR_PUFF, 3, 4, NONE, ids::S_NULL),               // 752: S_SMOKE5
    st!(SPR_FATB, FB, 2, TRACER, ids::S_TRACER2),         // 753: S_TRACER
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_VILE, 26 | FB, 10, NONE, ids::S_VILE_HEAL2), // 754: S_VILE_HEAL1
    st!(SPR_VILE, 27 | FB, 10, NONE, ids::S_VILE_HEAL3), // 755: S_VILE_HEAL2
    st!(SPR_VILE, 28 | FB, 10, NONE, ids::S_VILE_RUN1),  // 756: S_VILE_HEAL3
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_BAL7, FB, 4, NONE, ids::S_BRBALL2), // 757: S_BRBALL1
    st!(SPR_BAL7, 1 | FB, 4, NONE, ids::S_BRBALL1), // 758: S_BRBALL2
    st!(SPR_BAL7, 2 | FB, 6, NONE, ids::S_BRBALLX2), // 759: S_BRBALLX1
    st!(SPR_BAL7, 3 | FB, 6, NONE, ids::S_BRBALLX3), // 760: S_BRBALLX2
    st!(SPR_BAL7, 4 | FB, 6, NONE, ids::S_NULL), // 761: S_BRBALLX3
    st!(SPR_APBX, 3 | FB, 5, NONE, ids::S_ARACH_PLEX5), // 762: S_ARACH_PLEX4
    st!(SPR_APBX, 4 | FB, 5, NONE, ids::S_NULL), // 763: S_ARACH_PLEX5
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_PLSE, 4 | FB, 4, NONE, ids::S_NULL), // 764: S_PLASEXP5
    // ===================================================================
    // Vanilla monster chains appended for info.c parity (M10)
    // ===================================================================
    st!(SPR_BFE2, FB, 8, NONE, ids::S_BFGEXP2), // 765: S_BFGEXP
    st!(SPR_BFE2, 1 | FB, 8, NONE, ids::S_BFGEXP3), // 766: S_BFGEXP2
    st!(SPR_BFE2, 2 | FB, 8, NONE, ids::S_BFGEXP4), // 767: S_BFGEXP3
    st!(SPR_BFE2, 3 | FB, 8, NONE, ids::S_NULL), // 768: S_BFGEXP4
    st!(SPR_BBRN, 1, 36, BRAIN_PAIN, ids::S_BRAIN), // 769: S_BRAIN_PAIN
    st!(SPR_BBRN, 0, -1, BRAIN_DIE, ids::S_NULL), // 770: S_BRAIN_DIE4
    st!(SPR_SSWV, 0, 10, LOOK, ids::S_BRAINEYE), // 771: S_BRAINEYE
    st!(SPR_SSWV, 0, 181, BRAIN_AWAKE, ids::S_BRAINEYE1), // 772: S_BRAINEYESEE
    st!(SPR_SSWV, 0, 150, BRAIN_SPIT, ids::S_BRAINEYE1), // 773: S_BRAINEYE1
    st!(SPR_BOSF, FB, 3, SPAWN_SOUND, ids::S_SPAWN2), // 774: S_SPAWN1
    st!(SPR_BOSF, 1 | FB, 3, SPAWN_FLY, ids::S_SPAWN3), // 775: S_SPAWN2
    st!(SPR_BOSF, 2 | FB, 3, SPAWN_FLY, ids::S_SPAWN4), // 776: S_SPAWN3
    st!(SPR_BOSF, 3 | FB, 3, SPAWN_FLY, ids::S_SPAWN1), // 777: S_SPAWN4
    st!(SPR_FIRE, FB, 4, FIRE, ids::S_SPAWNFIRE2), // 778: S_SPAWNFIRE1
    st!(SPR_FIRE, 1 | FB, 4, FIRE, ids::S_SPAWNFIRE3), // 779: S_SPAWNFIRE2
    st!(SPR_FIRE, 2 | FB, 4, FIRE, ids::S_SPAWNFIRE4), // 780: S_SPAWNFIRE3
    st!(SPR_FIRE, 3 | FB, 4, FIRE, ids::S_SPAWNFIRE5), // 781: S_SPAWNFIRE4
    st!(SPR_FIRE, 4 | FB, 4, FIRE, ids::S_SPAWNFIRE6), // 782: S_SPAWNFIRE5
    st!(SPR_FIRE, 5 | FB, 4, FIRE, ids::S_SPAWNFIRE7), // 783: S_SPAWNFIRE6
    st!(SPR_FIRE, 6 | FB, 4, FIRE, ids::S_SPAWNFIRE8), // 784: S_SPAWNFIRE7
    st!(SPR_FIRE, 7 | FB, 4, FIRE, ids::S_NULL), // 785: S_SPAWNFIRE8
    st!(SPR_MISL, 1 | FB, 10, NONE, ids::S_BRAINEXPLODE2), // 786: S_BRAINEXPLODE1
    st!(SPR_MISL, 2 | FB, 10, NONE, ids::S_BRAINEXPLODE3), // 787: S_BRAINEXPLODE2
    st!(SPR_MISL, 3 | FB, 10, BRAIN_EXPLODE, ids::S_NULL), // 788: S_BRAINEXPLODE3
    // ===================================================================
    // Vanilla player chain from info.c, used by the Doom II cast call (M12)
    // ===================================================================
    st!(SPR_PLAY, 0, 4, NONE, ids::S_PLAY_RUN2), // 789: S_PLAY_RUN1
    st!(SPR_PLAY, 1, 4, NONE, ids::S_PLAY_RUN3), // 790: S_PLAY_RUN2
    st!(SPR_PLAY, 2, 4, NONE, ids::S_PLAY_RUN4), // 791: S_PLAY_RUN3
    st!(SPR_PLAY, 3, 4, NONE, ids::S_PLAY_RUN1), // 792: S_PLAY_RUN4
    st!(SPR_PLAY, 6, 4, NONE, ids::S_PLAY_PAIN2), // 793: S_PLAY_PAIN
    st!(SPR_PLAY, 6, 4, PAIN, ids::S_PLAY),      // 794: S_PLAY_PAIN2
    st!(SPR_PLAY, 7, 10, NONE, ids::S_PLAY_DIE2), // 795: S_PLAY_DIE1
    st!(SPR_PLAY, 8, 10, PLAYER_SCREAM, ids::S_PLAY_DIE3), // 796: S_PLAY_DIE2
    st!(SPR_PLAY, 9, 10, FALL, ids::S_PLAY_DIE4), // 797: S_PLAY_DIE3
    st!(SPR_PLAY, 10, 10, NONE, ids::S_PLAY_DIE5), // 798: S_PLAY_DIE4
    st!(SPR_PLAY, 11, 10, NONE, ids::S_PLAY_DIE6), // 799: S_PLAY_DIE5
    st!(SPR_PLAY, 12, 10, NONE, ids::S_PLAY_DIE7), // 800: S_PLAY_DIE6
    st!(SPR_PLAY, 13, -1, NONE, ids::S_NULL),    // 801: S_PLAY_DIE7
    st!(SPR_PLAY, 14, 5, NONE, ids::S_PLAY_XDIE2), // 802: S_PLAY_XDIE1
    st!(SPR_PLAY, 15, 5, XSCREAM, ids::S_PLAY_XDIE3), // 803: S_PLAY_XDIE2
    st!(SPR_PLAY, 16, 5, FALL, ids::S_PLAY_XDIE4), // 804: S_PLAY_XDIE3
    st!(SPR_PLAY, 17, 5, NONE, ids::S_PLAY_XDIE5), // 805: S_PLAY_XDIE4
    st!(SPR_PLAY, 18, 5, NONE, ids::S_PLAY_XDIE6), // 806: S_PLAY_XDIE5
    st!(SPR_PLAY, 19, 5, NONE, ids::S_PLAY_XDIE7), // 807: S_PLAY_XDIE6
    st!(SPR_PLAY, 20, 5, NONE, ids::S_PLAY_XDIE8), // 808: S_PLAY_XDIE7
    st!(SPR_PLAY, 21, 5, NONE, ids::S_PLAY_XDIE9), // 809: S_PLAY_XDIE8
    st!(SPR_PLAY, 22, -1, NONE, ids::S_NULL),    // 810: S_PLAY_XDIE9
];

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s_null_holds_forever() {
        let e = &STATES[ids::S_NULL as usize];
        assert_eq!(e.tics, -1);
        assert_eq!(e.next_state, StateNum(ids::S_NULL));
        assert_eq!(e.action, crate::actions::Action::NoAction as u8);
        assert_eq!(e.sprite, SPR_NONE);
    }

    #[test]
    fn barrel_death_chain_matches_vanilla_bexp_states() {
        // Vanilla exploding-barrel death: S_BEXP(5) -> S_BEXP2(5, A_Scream) ->
        // S_BEXP3(5) -> S_BEXP4(10, A_Explode) -> S_BEXP5(10) -> S_NULL, all
        // fullbright. `A_Explode` fires on entry to S_BEXP4, 15 tics into the
        // animation — the demo-sync barrel splash timing hinges on this chain.
        let explode = crate::actions::Action::Explode as u8;
        let scream = crate::actions::Action::Scream as u8;
        let none = crate::actions::Action::NoAction as u8;

        let bexp = &STATES[ids::S_BEXP as usize];
        assert_eq!(bexp.tics, 5);
        assert_eq!(bexp.action, none);
        assert_eq!(bexp.next_state, StateNum(ids::S_BEXP2));
        assert_ne!(bexp.frame & 0x80, 0, "S_BEXP must be fullbright");

        let bexp2 = &STATES[ids::S_BEXP2 as usize];
        assert_eq!(bexp2.tics, 5);
        assert_eq!(bexp2.action, scream, "S_BEXP2 runs A_Scream");
        assert_eq!(bexp2.next_state, StateNum(ids::S_BEXP3));

        let bexp3 = &STATES[ids::S_BEXP3 as usize];
        assert_eq!(bexp3.tics, 5);
        assert_eq!(bexp3.action, none);
        assert_eq!(bexp3.next_state, StateNum(ids::S_BEXP4));

        let bexp4 = &STATES[ids::S_BEXP4 as usize];
        assert_eq!(bexp4.tics, 10);
        assert_eq!(bexp4.action, explode, "S_BEXP4 runs A_Explode");
        assert_eq!(bexp4.next_state, StateNum(ids::S_BEXP5));

        let bexp5 = &STATES[ids::S_BEXP5 as usize];
        assert_eq!(bexp5.tics, 10);
        assert_eq!(bexp5.action, none);
        assert_eq!(bexp5.next_state, StateNum(ids::S_NULL));
    }

    #[test]
    fn barrel_mobjinfo_death_state_is_bexp() {
        // The exploding barrel must route its death to the S_BEXP explosion
        // chain — without this it silently vanishes when shot and never deals
        // the splash damage vanilla does (the DEMO1 lt225 desync).
        use doom_types::mobj_kind::MobjKind;
        let info = &crate::mobjinfo::MOBJINFO[MobjKind::Barrel as usize];
        assert_eq!(info.death_state, StateNum(ids::S_BEXP));
        assert_ne!(
            info.flags & crate::mobj::flags::MF_NOBLOOD,
            0,
            "barrel is MF_NOBLOOD in vanilla"
        );
    }

    #[test]
    fn poss_stnd_alternates_with_second_idle_frame() {
        let e = &STATES[ids::S_POSS_STND as usize];
        assert_eq!(e.tics, 10);
        assert_eq!(e.next_state, StateNum(ids::S_POSS_STND2));
        assert_eq!(e.action, crate::actions::Action::Look as u8);
        assert_eq!(e.sprite, SPR_POSS);
        assert_eq!(e.frame, 0);

        let e2 = &STATES[ids::S_POSS_STND2 as usize];
        assert_eq!(e2.tics, 10);
        assert_eq!(e2.next_state, StateNum(ids::S_POSS_STND));
        assert_eq!(e2.action, crate::actions::Action::Look as u8);
        assert_eq!(e2.sprite, SPR_POSS);
        assert_eq!(e2.frame, 1);
    }

    #[test]
    fn table_length_matches_count() {
        assert_eq!(STATES.len(), ids::STATES_COUNT);
    }

    #[test]
    fn all_next_state_indices_in_bounds() {
        for (i, e) in STATES.iter().enumerate() {
            let next = e.next_state.0 as usize;
            assert!(
                next < STATES.len(),
                "state {i} has next_state {next} out of bounds"
            );
        }
    }

    #[test]
    fn trooper_death_state_is_five_frames() {
        // DIE1 → DIE2 → DIE3 → DIE4 → DIE5 → S_NULL
        let die1 = &STATES[ids::S_POSS_DIE1 as usize];
        let die2 = &STATES[ids::S_POSS_DIE2 as usize];
        let die3 = &STATES[ids::S_POSS_DIE3 as usize];
        let die4 = &STATES[ids::S_POSS_DIE4 as usize];
        let die5 = &STATES[ids::S_POSS_DIE5 as usize];
        assert_eq!(die1.next_state, StateNum(ids::S_POSS_DIE2));
        assert_eq!(die2.next_state, StateNum(ids::S_POSS_DIE3));
        assert_eq!(die3.next_state, StateNum(ids::S_POSS_DIE4));
        assert_eq!(die4.next_state, StateNum(ids::S_POSS_DIE5));
        assert_eq!(die5.tics, -1);
        assert_eq!(die5.next_state, StateNum(ids::S_NULL));
    }

    #[test]
    fn attack_states_return_to_run() {
        let atk3 = &STATES[ids::S_POSS_ATK3 as usize];
        assert_eq!(atk3.next_state, StateNum(ids::S_POSS_RUN1));
        assert_eq!(atk3.action, crate::actions::Action::NoAction as u8);

        let spos_atk3 = &STATES[ids::S_SPOS_ATK3 as usize];
        assert_eq!(spos_atk3.next_state, StateNum(ids::S_SPOS_RUN1));

        let troo_atk3 = &STATES[ids::S_TROO_ATK3 as usize];
        assert_eq!(troo_atk3.next_state, StateNum(ids::S_TROO_RUN1));

        let sarg_atk3 = &STATES[ids::S_SARG_ATK3 as usize];
        assert_eq!(sarg_atk3.next_state, StateNum(ids::S_SARG_RUN1));
    }

    #[test]
    fn attack_actions_fire_on_vanilla_state() {
        // Vanilla info.c: hitscan zombies fire on ATK2; imp/demon fire on ATK3.
        assert_eq!(
            STATES[ids::S_POSS_ATK2 as usize].action,
            crate::actions::Action::PosAttack as u8
        );
        assert_eq!(
            STATES[ids::S_SPOS_ATK2 as usize].action,
            crate::actions::Action::SposAttack as u8
        );
        assert_eq!(
            STATES[ids::S_TROO_ATK3 as usize].action,
            crate::actions::Action::TrooAttack as u8
        );
        assert_eq!(
            STATES[ids::S_SARG_ATK3 as usize].action,
            crate::actions::Action::SargAttack as u8
        );
    }

    /// Regression guard: state tics / action placement that gate RNG-draw
    /// timing must match vanilla `info.c` exactly (demo sync).
    #[test]
    fn demo_actor_timing_matches_info_c() {
        use crate::actions::Action;
        let fall = Action::Fall as u8;
        let scream = Action::Scream as u8;
        let refire = Action::Refire as u8;
        // Attack-sequence tics (ATK1/ATK2/ATK3).
        assert_eq!(
            [
                STATES[ids::S_POSS_ATK1 as usize].tics,
                STATES[ids::S_POSS_ATK2 as usize].tics,
                STATES[ids::S_POSS_ATK3 as usize].tics
            ],
            [10, 8, 8]
        );
        assert_eq!(
            [
                STATES[ids::S_SPOS_ATK1 as usize].tics,
                STATES[ids::S_SPOS_ATK2 as usize].tics,
                STATES[ids::S_SPOS_ATK3 as usize].tics
            ],
            [10, 10, 10]
        );
        assert_eq!(
            [
                STATES[ids::S_TROO_ATK1 as usize].tics,
                STATES[ids::S_TROO_ATK2 as usize].tics,
                STATES[ids::S_TROO_ATK3 as usize].tics
            ],
            [8, 8, 6]
        );
        assert_eq!(
            [
                STATES[ids::S_SARG_ATK1 as usize].tics,
                STATES[ids::S_SARG_ATK2 as usize].tics,
                STATES[ids::S_SARG_ATK3 as usize].tics
            ],
            [8, 8, 8]
        );
        // A_Fall must fire on the vanilla death frame (governs corpse solidity).
        assert_eq!(STATES[ids::S_POSS_DIE3 as usize].action, fall);
        assert_eq!(STATES[ids::S_SPOS_DIE3 as usize].action, fall);
        assert_eq!(STATES[ids::S_TROO_DIE4 as usize].action, fall);
        assert_eq!(STATES[ids::S_SARG_DIE4 as usize].action, fall);
        assert_eq!(STATES[ids::S_POSS_DIE2 as usize].action, scream);
        // Player pistol: A_FirePistol on PISTOL2 (t=4), A_ReFire on PISTOL4.
        assert_eq!(STATES[ids::S_PISTOL1 as usize].tics, 4);
        assert_eq!(
            STATES[ids::S_PISTOL2 as usize].action,
            Action::FirePistol as u8
        );
        assert_eq!(STATES[ids::S_PISTOL4 as usize].action, refire);
        // Player shotgun: A_FireShotgun on SGUN2 (t=3), A_ReFire on SGUN9.
        assert_eq!(STATES[ids::S_SGUN1 as usize].tics, 3);
        assert_eq!(
            STATES[ids::S_SGUN2 as usize].action,
            Action::FireShotgun as u8
        );
        assert_eq!(STATES[ids::S_SGUN9 as usize].action, refire);
    }

    /// Regression: RUN/SEE-state tics must match vanilla `info.c` exactly so the
    /// `A_Chase` active-sound RNG draw lands on the same tic as vanilla. Vanilla
    /// cadence: POSS=4, SPOS=3, TROO=3, SARG=2, HEAD=3, BOSS=3, CYBER=3, SPID=3.
    /// (Previously all eight were uniformly 4, making chasing monsters advance
    /// every 4 tics instead of vanilla's 3/2 and desyncing per-tic draw
    /// placement.)
    #[test]
    fn run_state_tics_match_vanilla_info_c() {
        let expect: &[(u16, i16)] = &[
            (ids::S_POSS_RUN1, 4),
            (ids::S_POSS_RUN2, 4),
            (ids::S_POSS_RUN3, 4),
            (ids::S_POSS_RUN4, 4),
            (ids::S_SPOS_RUN1, 3),
            (ids::S_SPOS_RUN2, 3),
            (ids::S_SPOS_RUN3, 3),
            (ids::S_SPOS_RUN4, 3),
            (ids::S_TROO_RUN1, 3),
            (ids::S_TROO_RUN2, 3),
            (ids::S_TROO_RUN3, 3),
            (ids::S_TROO_RUN4, 3),
            (ids::S_SARG_RUN1, 2),
            (ids::S_SARG_RUN2, 2),
            (ids::S_SARG_RUN3, 2),
            (ids::S_SARG_RUN4, 2),
            (ids::S_HEAD_RUN1, 3),
            (ids::S_HEAD_RUN2, 3),
            (ids::S_BOSS_RUN1, 3),
            (ids::S_BOSS_RUN2, 3),
            (ids::S_CYBER_RUN1, 3),
            (ids::S_CYBER_RUN2, 3),
            (ids::S_SPID_RUN1, 3),
            (ids::S_SPID_RUN2, 3),
        ];
        for &(state, tics) in expect {
            assert_eq!(
                STATES[state as usize].tics, tics,
                "state {state} RUN tics must be {tics} (vanilla info.c)"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Sprite field tests
    // -----------------------------------------------------------------------

    #[test]
    fn trooper_spawn_state_sprite_is_poss() {
        assert_eq!(STATES[ids::S_POSS_STND as usize].sprite, SPR_POSS);
    }

    #[test]
    fn sergeant_spawn_state_sprite_is_spos() {
        assert_eq!(STATES[ids::S_SPOS_STND as usize].sprite, SPR_SPOS);
    }

    #[test]
    fn imp_spawn_state_sprite_is_troo() {
        assert_eq!(STATES[ids::S_TROO_STND as usize].sprite, SPR_TROO);
    }

    #[test]
    fn demon_spawn_state_sprite_is_sarg() {
        assert_eq!(STATES[ids::S_SARG_STND as usize].sprite, SPR_SARG);
    }

    #[test]
    fn cacodemon_spawn_state_sprite_is_head() {
        assert_eq!(STATES[ids::S_HEAD_STND as usize].sprite, SPR_HEAD);
    }

    #[test]
    fn baron_spawn_state_sprite_is_boss() {
        assert_eq!(STATES[ids::S_BOSS_STND as usize].sprite, SPR_BOSS);
    }

    #[test]
    fn cyberdemon_spawn_state_sprite_is_cybr() {
        assert_eq!(STATES[ids::S_CYBER_STND as usize].sprite, SPR_CYBR);
    }

    #[test]
    fn spider_spawn_state_sprite_is_spid() {
        assert_eq!(STATES[ids::S_SPID_STND as usize].sprite, SPR_SPID);
    }

    // -----------------------------------------------------------------------
    // Frame field tests
    // -----------------------------------------------------------------------

    #[test]
    fn trooper_idle_frame_is_a() {
        assert_eq!(STATES[ids::S_POSS_STND as usize].frame, 0);
    }

    // -----------------------------------------------------------------------
    // Fullbright tests
    // -----------------------------------------------------------------------

    #[test]
    fn imp_fireball_fly_is_fullbright() {
        let s = &STATES[ids::S_TBALL1 as usize];
        assert_eq!(s.sprite, SPR_BAL1);
        assert_ne!(s.frame & FB, 0, "imp fireball fly must be fullbright");
    }

    #[test]
    fn imp_fireball_death_is_fullbright() {
        let s = &STATES[ids::S_TBALLX1 as usize];
        assert_ne!(s.frame & FB, 0, "imp fireball death must be fullbright");
    }

    #[test]
    fn rocket_fly_is_fullbright() {
        let s = &STATES[ids::S_ROCKET as usize];
        assert_eq!(s.sprite, SPR_MISL);
        assert_ne!(s.frame & FB, 0);
    }

    #[test]
    fn plasma_fly_is_fullbright() {
        let s = &STATES[ids::S_PLASBALL as usize];
        assert_ne!(s.frame & FB, 0);
    }

    #[test]
    fn bfg_fly_is_fullbright() {
        let s = &STATES[ids::S_BFGSHOT as usize];
        assert_ne!(s.frame & FB, 0);
    }

    #[test]
    fn weapon_flash_is_fullbright() {
        assert_ne!(STATES[ids::S_PISTOL_FLASH1 as usize].frame & FB, 0);
        assert_ne!(STATES[ids::S_SGUN_FLASH1 as usize].frame & FB, 0);
        assert_ne!(STATES[ids::S_DSGUN_FLASH1 as usize].frame & FB, 0);
        assert_ne!(STATES[ids::S_CHAIN_FLASH1 as usize].frame & FB, 0);
        assert_ne!(STATES[ids::S_MISSILE_FLASH1 as usize].frame & FB, 0);
        assert_ne!(STATES[ids::S_BFG_FLASH1 as usize].frame & FB, 0);
    }

    #[test]
    fn lost_soul_fly_is_fullbright() {
        assert_ne!(STATES[ids::S_SKULL_STND as usize].frame & FB, 0);
    }

    // -----------------------------------------------------------------------
    // Projectile chain tests
    // -----------------------------------------------------------------------

    #[test]
    fn imp_fireball_fly_loops() {
        let s1 = &STATES[ids::S_TBALL1 as usize];
        let s2 = &STATES[ids::S_TBALL2 as usize];
        assert_eq!(s1.next_state, StateNum(ids::S_TBALL2));
        assert_eq!(s2.next_state, StateNum(ids::S_TBALL1));
    }

    #[test]
    fn imp_fireball_death_terminates() {
        let last = &STATES[ids::S_TBALLX3 as usize];
        assert_eq!(last.next_state, StateNum(ids::S_NULL));
    }

    #[test]
    fn rocket_fly_loops_to_self() {
        let s = &STATES[ids::S_ROCKET as usize];
        assert_eq!(s.next_state, StateNum(ids::S_ROCKET));
    }

    #[test]
    fn rocket_death_terminates() {
        let last = &STATES[ids::S_EXPLODE3 as usize];
        assert_eq!(last.next_state, StateNum(ids::S_NULL));
    }

    #[test]
    fn bfg_explode_terminates() {
        let last = &STATES[ids::S_BFGLAND6 as usize];
        assert_eq!(last.next_state, StateNum(ids::S_NULL));
    }

    #[test]
    fn revenant_tracer_death_terminates() {
        assert_eq!(
            STATES[ids::S_TRACEEXP3 as usize].next_state,
            StateNum(ids::S_NULL)
        );
    }

    #[test]
    fn arachnotron_plasma_fly_loops() {
        let s1 = &STATES[ids::S_ARACH_PLAZ as usize];
        let s2 = &STATES[ids::S_ARACH_PLAZ2 as usize];
        assert_eq!(s1.next_state, StateNum(ids::S_ARACH_PLAZ2));
        assert_eq!(s2.next_state, StateNum(ids::S_ARACH_PLAZ));
    }

    #[test]
    fn mancubus_fireball_fly_loops() {
        let s1 = &STATES[ids::S_FATSHOT1 as usize];
        let s2 = &STATES[ids::S_FATSHOT2 as usize];
        assert_eq!(s1.next_state, StateNum(ids::S_FATSHOT2));
        assert_eq!(s2.next_state, StateNum(ids::S_FATSHOT1));
    }

    // -----------------------------------------------------------------------
    // Effect state tests
    // -----------------------------------------------------------------------

    #[test]
    fn bullet_puff_terminates() {
        assert_eq!(
            STATES[ids::S_PUFF4 as usize].next_state,
            StateNum(ids::S_NULL)
        );
    }

    #[test]
    fn blood_splat_terminates() {
        assert_eq!(
            STATES[ids::S_BLOOD3 as usize].next_state,
            StateNum(ids::S_NULL)
        );
    }

    #[test]
    fn teleport_fog_terminates() {
        assert_eq!(
            STATES[ids::S_TFOG5 as usize].next_state,
            StateNum(ids::S_NULL)
        );
    }

    #[test]
    fn item_fog_terminates() {
        assert_eq!(
            STATES[ids::S_IFOG5 as usize].next_state,
            StateNum(ids::S_NULL)
        );
    }

    #[test]
    fn bullet_puff_first_frame_fullbright() {
        assert_ne!(STATES[ids::S_PUFF1 as usize].frame & FB, 0);
    }

    // -----------------------------------------------------------------------
    // Weapon state chain tests
    // -----------------------------------------------------------------------

    #[test]
    fn fist_ready_loops() {
        let s = &STATES[ids::S_PUNCH_READY as usize];
        assert_eq!(s.next_state, StateNum(ids::S_PUNCH_READY));
    }

    #[test]
    fn pistol_ready_loops() {
        let s = &STATES[ids::S_PISTOL_READY as usize];
        assert_eq!(s.next_state, StateNum(ids::S_PISTOL_READY));
    }

    #[test]
    fn shotgun_ready_loops() {
        let s = &STATES[ids::S_SGUN_READY as usize];
        assert_eq!(s.next_state, StateNum(ids::S_SGUN_READY));
    }

    #[test]
    fn chainsaw_ready_loops() {
        let s = &STATES[ids::S_SAW_READY1 as usize];
        assert_eq!(s.next_state, StateNum(ids::S_SAW_READY2));
        let s2 = &STATES[ids::S_SAW_READY2 as usize];
        assert_eq!(s2.next_state, StateNum(ids::S_SAW_READY1));
    }

    #[test]
    fn fist_fire_returns_to_ready() {
        let last = &STATES[ids::S_PUNCH4 as usize];
        assert_eq!(last.next_state, StateNum(ids::S_PUNCH5));
        assert_eq!(
            STATES[ids::S_PUNCH5 as usize].next_state,
            StateNum(ids::S_PUNCH_READY)
        );
    }

    #[test]
    fn pistol_fire_returns_to_ready() {
        assert_eq!(
            STATES[ids::S_PISTOL3 as usize].next_state,
            StateNum(ids::S_PISTOL4)
        );
        assert_eq!(
            STATES[ids::S_PISTOL4 as usize].next_state,
            StateNum(ids::S_PISTOL_READY)
        );
    }

    #[test]
    fn pistol_flash_terminates() {
        assert_eq!(
            STATES[ids::S_PISTOL_FLASH2 as usize].next_state,
            StateNum(ids::S_LIGHTDONE)
        );
    }

    #[test]
    fn weapon_ready_and_transition_states_use_psprite_actions() {
        assert_eq!(
            STATES[ids::S_PISTOL_UP as usize].action,
            crate::actions::Action::Raise as u8
        );
        assert_eq!(
            STATES[ids::S_PISTOL_DOWN as usize].action,
            crate::actions::Action::Lower as u8
        );
        assert_eq!(
            STATES[ids::S_PISTOL_READY as usize].action,
            crate::actions::Action::WeaponReady as u8
        );
        assert_eq!(
            STATES[ids::S_SAW_READY1 as usize].action,
            crate::actions::Action::WeaponReady as u8
        );
        assert_eq!(
            STATES[ids::S_SAW_READY2 as usize].action,
            crate::actions::Action::WeaponReady as u8
        );
    }

    #[test]
    fn key_weapon_attack_states_fire_psprite_actions() {
        assert_eq!(
            STATES[ids::S_CHAIN2 as usize].action,
            crate::actions::Action::FireCgun as u8
        );
        assert_eq!(
            STATES[ids::S_CHAIN3 as usize].action,
            crate::actions::Action::Refire as u8
        );
        assert_eq!(
            STATES[ids::S_MISSILE1 as usize].action,
            crate::actions::Action::GunFlash as u8
        );
        assert_eq!(
            STATES[ids::S_PISTOL_FLASH1 as usize].action,
            crate::actions::Action::Light1 as u8
        );
        assert_eq!(
            STATES[ids::S_SGUN_FLASH2 as usize].action,
            crate::actions::Action::Light2 as u8
        );
        assert_eq!(
            STATES[ids::S_PLASMA_FLASH1 as usize].action,
            crate::actions::Action::Light1 as u8
        );
        assert_eq!(
            STATES[ids::S_LIGHTDONE as usize].action,
            crate::actions::Action::Light0 as u8
        );
        assert_eq!(
            STATES[ids::S_MISSILE2 as usize].action,
            crate::actions::Action::FireMissile as u8
        );
        assert_eq!(
            STATES[ids::S_PLASMA1 as usize].action,
            crate::actions::Action::FirePlasma as u8
        );
        assert_eq!(
            STATES[ids::S_PLASMA3 as usize].action,
            crate::actions::Action::FirePlasma as u8
        );
        assert_eq!(
            STATES[ids::S_PLASMA5 as usize].action,
            crate::actions::Action::Refire as u8
        );
        assert_eq!(
            STATES[ids::S_BFG1 as usize].action,
            crate::actions::Action::BfgSound as u8
        );
        assert_eq!(
            STATES[ids::S_BFG2 as usize].action,
            crate::actions::Action::FireBfg as u8
        );
        assert_eq!(
            STATES[ids::S_DSGUN4 as usize].action,
            crate::actions::Action::CheckReload as u8
        );
        assert_eq!(
            STATES[ids::S_DSGUN5 as usize].action,
            crate::actions::Action::OpenShotgun2 as u8
        );
        assert_eq!(
            STATES[ids::S_DSGUN6 as usize].action,
            crate::actions::Action::LoadShotgun2 as u8
        );
        assert_eq!(
            STATES[ids::S_DSGUN7 as usize].action,
            crate::actions::Action::CloseShotgun2 as u8
        );
        assert_eq!(
            STATES[ids::S_DSGUN8 as usize].action,
            crate::actions::Action::Refire as u8
        );
    }

    #[test]
    fn plasma_and_ssg_attack_chains_match_doom_psprite_shape() {
        assert_eq!(STATES[ids::S_PLASMA2 as usize].tics, 3);
        assert_eq!(
            STATES[ids::S_PLASMA2 as usize].next_state,
            StateNum(ids::S_PLASMA3)
        );
        assert_eq!(
            STATES[ids::S_PLASMA4 as usize].next_state,
            StateNum(ids::S_PLASMA5)
        );
        assert_eq!(
            STATES[ids::S_CHAIN2 as usize].next_state,
            StateNum(ids::S_CHAIN3)
        );
        assert_eq!(
            STATES[ids::S_CHAIN_FLASH2 as usize].next_state,
            StateNum(ids::S_CHAIN_FLASH3)
        );
        assert_eq!(STATES[ids::S_DSGUN4 as usize].tics, 7);
        assert_eq!(STATES[ids::S_DSGUN5 as usize].tics, 6);
        assert_eq!(STATES[ids::S_DSGUN6 as usize].tics, 6);
        assert_eq!(STATES[ids::S_DSGUN7 as usize].tics, 5);
        assert_eq!(STATES[ids::S_DSGUN8 as usize].tics, 5);
        assert_eq!(
            STATES[ids::S_DSGUN_FLASH2 as usize].next_state,
            StateNum(ids::S_DSGUN_FLASH3)
        );
        assert_eq!(
            STATES[ids::S_PUNCH4 as usize].next_state,
            StateNum(ids::S_PUNCH5)
        );
        assert_eq!(
            STATES[ids::S_PUNCH5 as usize].action,
            crate::actions::Action::Refire as u8
        );
        assert_eq!(
            STATES[ids::S_SGUN9 as usize].action,
            crate::actions::Action::Refire as u8
        );
        assert_eq!(
            STATES[ids::S_SAW3 as usize].action,
            crate::actions::Action::Refire as u8
        );
    }

    // -----------------------------------------------------------------------
    // Doom 2 monster state tests
    // -----------------------------------------------------------------------

    #[test]
    fn lost_soul_states_not_null() {
        assert_ne!(
            STATES[ids::S_SKULL_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_SKULL_STND as usize].sprite, SPR_SKUL);
    }

    #[test]
    fn arachnotron_states_not_null() {
        assert_ne!(
            STATES[ids::S_BSPI_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_BSPI_STND as usize].sprite, SPR_BSPI);
    }

    #[test]
    fn pain_elemental_states_not_null() {
        assert_ne!(
            STATES[ids::S_PAIN_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_PAIN_STND as usize].sprite, SPR_PAIN);
    }

    #[test]
    fn revenant_states_not_null() {
        assert_ne!(
            STATES[ids::S_SKEL_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_SKEL_STND as usize].sprite, SPR_SKEL);
    }

    #[test]
    fn mancubus_states_not_null() {
        assert_ne!(
            STATES[ids::S_FATT_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_FATT_STND as usize].sprite, SPR_FATT);
    }

    #[test]
    fn archvile_states_not_null() {
        assert_ne!(
            STATES[ids::S_VILE_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_VILE_STND as usize].sprite, SPR_VILE);
    }

    #[test]
    fn chaingunner_states_not_null() {
        assert_ne!(
            STATES[ids::S_CPOS_STND as usize].next_state,
            StateNum(ids::S_NULL)
        );
        assert_eq!(STATES[ids::S_CPOS_STND as usize].sprite, SPR_CPOS);
    }

    #[test]
    fn chaingunner_attack_uses_cpos_action() {
        assert_eq!(
            STATES[ids::S_CPOS_ATK2 as usize].action,
            crate::actions::Action::CposAttack as u8
        );
    }

    #[test]
    fn revenant_attack_uses_skel_missile() {
        assert_eq!(
            STATES[ids::S_SKEL_ATK2 as usize].action,
            crate::actions::Action::SkelMissile as u8
        );
    }

    #[test]
    fn mancubus_attack_uses_fat_attack() {
        assert_eq!(
            STATES[ids::S_FATT_ATK2 as usize].action,
            crate::actions::Action::FatAttack1 as u8
        );
    }

    #[test]
    fn arachnotron_attack_uses_bspi_attack() {
        assert_eq!(
            STATES[ids::S_BSPI_ATK2 as usize].action,
            crate::actions::Action::BspiAttack as u8
        );
    }

    #[test]
    fn lost_soul_attack_uses_skull_attack() {
        assert_eq!(
            STATES[ids::S_SKULL_ATK2 as usize].action,
            crate::actions::Action::SkullAttack as u8
        );
    }

    // -----------------------------------------------------------------------
    // SPRITE_NAMES table tests
    // -----------------------------------------------------------------------

    #[test]
    fn sprite_names_len_matches_count() {
        assert_eq!(SPRITE_NAMES.len(), SPRITE_COUNT);
    }

    #[test]
    fn sprite_names_no_duplicates() {
        for (i, name_i) in SPRITE_NAMES.iter().enumerate() {
            for (j, name_j) in SPRITE_NAMES.iter().enumerate().skip(i + 1) {
                assert_ne!(
                    name_i, name_j,
                    "duplicate sprite name at indices {i} and {j}: {name_i}"
                );
            }
        }
    }

    #[test]
    fn sprite_names_all_four_chars() {
        for (i, name) in SPRITE_NAMES.iter().enumerate() {
            assert_eq!(
                name.len(),
                4,
                "sprite name at index {i} ({name}) is not 4 characters"
            );
        }
    }

    // -----------------------------------------------------------------------
    // All state entries have valid sprites
    // -----------------------------------------------------------------------

    #[test]
    fn all_sprites_valid() {
        for (i, e) in STATES.iter().enumerate() {
            assert!(
                (e.sprite as usize) < SPRITE_COUNT || e.sprite == SPR_NONE,
                "state {i} has invalid sprite index {}",
                e.sprite
            );
        }
    }

    // -----------------------------------------------------------------------
    // Hell Knight own states
    // -----------------------------------------------------------------------

    #[test]
    fn hell_knight_has_own_states() {
        let s = &STATES[ids::S_BOS2_STND as usize];
        assert_eq!(s.sprite, SPR_BOS2);
        assert_eq!(s.action, LOOK);
    }
}
