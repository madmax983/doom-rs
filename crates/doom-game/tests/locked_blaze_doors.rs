//! Vanilla locked blazing doors (Doom II / 1.9 line specials 99, 133-137):
//! `EV_DoLockedDoor(line, blazeOpen, thing)` from a switch.
//!
//! | Line | Trigger | Key    |
//! |------|---------|--------|
//! | 99   | SR      | blue   |
//! | 133  | S1      | blue   |
//! | 134  | SR      | red    |
//! | 135  | S1      | red    |
//! | 136  | SR      | yellow |
//! | 137  | S1      | yellow |
//!
//! Without the key the player hears `oof` and reads "You need a <color> key
//! to activate this object" (`PD_*O`); with it, every sector tagged like the
//! line opens at blazing speed (`VDOORSPEED*4`) and stays open, with the
//! blazing-door sound.

use doom_game::doors::manual_door_kind;
use doom_game::linedef_dispatch::{
    LinedefEffect, TriggerType, classify_trigger, dispatch_linedef, linedef_effect,
};
use doom_game::mobj::{Mobj, MobjHandle};
use doom_game::player::{
    KEY_BLUE_CARD, KEY_BLUE_SKULL, KEY_RED_CARD, KEY_RED_SKULL, KEY_YELLOW_CARD, KEY_YELLOW_SKULL,
};
use doom_game::state::{DoorKind, GameState};
use doom_game::{LockedDoorColor, SoundRequest};
use doom_types::mobj_kind::MobjKind;
use doom_types::sfx::SfxId;
use doom_types::{Bam, Fixed16_16};

const TAG: u16 = 9;

struct Case {
    special: u16,
    trigger: TriggerType,
    color: LockedDoorColor,
    keys: [u8; 2],
    message: &'static str,
}

const CASES: [Case; 6] = [
    Case {
        special: 99,
        trigger: TriggerType::SwitchRepeat,
        color: LockedDoorColor::Blue,
        keys: [KEY_BLUE_CARD, KEY_BLUE_SKULL],
        message: doom_game::strings::PD_BLUEO,
    },
    Case {
        special: 133,
        trigger: TriggerType::SwitchOnce,
        color: LockedDoorColor::Blue,
        keys: [KEY_BLUE_CARD, KEY_BLUE_SKULL],
        message: doom_game::strings::PD_BLUEO,
    },
    Case {
        special: 134,
        trigger: TriggerType::SwitchRepeat,
        color: LockedDoorColor::Red,
        keys: [KEY_RED_CARD, KEY_RED_SKULL],
        message: doom_game::strings::PD_REDO,
    },
    Case {
        special: 135,
        trigger: TriggerType::SwitchOnce,
        color: LockedDoorColor::Red,
        keys: [KEY_RED_CARD, KEY_RED_SKULL],
        message: doom_game::strings::PD_REDO,
    },
    Case {
        special: 136,
        trigger: TriggerType::SwitchRepeat,
        color: LockedDoorColor::Yellow,
        keys: [KEY_YELLOW_CARD, KEY_YELLOW_SKULL],
        message: doom_game::strings::PD_YELLOWO,
    },
    Case {
        special: 137,
        trigger: TriggerType::SwitchOnce,
        color: LockedDoorColor::Yellow,
        keys: [KEY_YELLOW_CARD, KEY_YELLOW_SKULL],
        message: doom_game::strings::PD_YELLOWO,
    },
];

const fn sector(ceil: i32, tag: u16) -> doom_map::Sector {
    doom_map::Sector {
        floor_height: Fixed16_16::ZERO,
        ceil_height: Fixed16_16::from_int(ceil),
        floor_flat: *b"FLAT1\0\0\0",
        ceil_flat: *b"FLAT2\0\0\0",
        light_level: 192,
        special: 0,
        tag,
    }
}

const fn sidedef(sector: u16) -> doom_map::Sidedef {
    doom_map::Sidedef {
        x_offset: 0,
        y_offset: 0,
        upper_texture: [0; 8],
        lower_texture: [0; 8],
        middle_texture: [0; 8],
        sector,
    }
}

fn minimal_blockmap() -> doom_map::Blockmap {
    let mut bm = vec![0u8; 14];
    bm[4..6].copy_from_slice(&1u16.to_le_bytes());
    bm[6..8].copy_from_slice(&1u16.to_le_bytes());
    bm[8..10].copy_from_slice(&5u16.to_le_bytes());
    bm[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
    doom_map::Blockmap::parse_lump(&bm).expect("minimal blockmap parses")
}

/// A switch line (special `special`, tag [`TAG`]) in sector 0, and a closed
/// door (sector 1, tagged) next to it.
fn level(special: u16) -> doom_map::Level {
    doom_map::Level {
        name: "MAP01".to_string(),
        things: vec![],
        linedefs: vec![doom_map::Linedef {
            from_vertex: 0,
            to_vertex: 1,
            flags: 0x0004,
            special,
            tag: TAG,
            right_sidedef: 0,
            left_sidedef: 1,
        }],
        sidedefs: vec![sidedef(0), sidedef(1)],
        vertexes: vec![
            doom_map::Vertex { x: 0, y: -10 },
            doom_map::Vertex { x: 0, y: 10 },
        ],
        segs: vec![],
        ssectors: vec![],
        nodes: vec![],
        sectors: vec![sector(128, 0), sector(0, TAG)],
        reject: doom_map::Reject::parse_lump(&[0u8], 2).expect("reject parses"),
        blockmap: minimal_blockmap(),
    }
}

fn player(keys: u8) -> (GameState, MobjHandle) {
    let mut gs = GameState::new("MAP01");
    let mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::from_int(-32),
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    let handle = gs.mobjslab.alloc(mo);
    gs.player.handle = handle;
    gs.player.keys = keys;
    (gs, handle)
}

fn press(gs: &mut GameState, level: &mut doom_map::Level, case: &Case, who: MobjHandle) -> bool {
    dispatch_linedef(gs, level, 0, case.special, case.trigger, who, 0)
}

#[test]
fn triggers_match_vanilla() {
    for case in &CASES {
        assert_eq!(
            classify_trigger(case.special),
            Some(case.trigger),
            "line {}",
            case.special
        );
    }
}

#[test]
fn blaze_lines_are_blazing_and_manual_locked_doors_are_not() {
    use LockedDoorColor::{Blue, Red, Yellow};
    for (special, color) in [
        (99, Blue),
        (133, Blue),
        (134, Red),
        (135, Red),
        (136, Yellow),
        (137, Yellow),
    ] {
        assert_eq!(
            linedef_effect(special),
            Some(LinedefEffect::LockedDoor(color)),
            "line {special}"
        );
    }
    // The manual locked doors open at normal speed.
    for (special, color) in [(32, Blue), (33, Red), (34, Yellow)] {
        assert_eq!(
            linedef_effect(special),
            Some(LinedefEffect::ManualDoor(Some(color))),
            "line {special}"
        );
        assert_eq!(manual_door_kind(special), Some(DoorKind::Open));
    }
}

#[test]
fn without_the_key_the_player_is_told_to_find_it() {
    for case in &CASES {
        let mut level = level(case.special);
        let (mut gs, me) = player(0);
        assert!(
            !press(&mut gs, &mut level, case, me),
            "line {}",
            case.special
        );
        assert_eq!(
            gs.player.message.as_deref(),
            Some(case.message),
            "line {}",
            case.special
        );
        assert_eq!(
            gs.sound.sound_queue,
            vec![SoundRequest::PlayerUseLockedDoor(case.color)]
        );
        assert_eq!(gs.sound.sound_queue[0].sfx(), SfxId::OOF);
        assert_eq!(gs.movers.active_doors.len(), 0, "line {}", case.special);
    }
}

#[test]
fn the_wrong_key_does_not_open_it() {
    let mut level = level(99);
    let (mut gs, me) = player(KEY_RED_CARD | KEY_YELLOW_SKULL);
    assert!(!press(&mut gs, &mut level, &CASES[0], me));
    assert_eq!(gs.movers.active_doors.len(), 0);
}

#[test]
fn card_or_skull_opens_the_tagged_door_fast_and_it_stays_open() {
    for case in &CASES {
        for key in case.keys {
            let mut level = level(case.special);
            let (mut gs, me) = player(key);
            assert!(
                press(&mut gs, &mut level, case, me),
                "line {}",
                case.special
            );
            assert_eq!(gs.player.message, None);

            let door = &gs.movers.active_doors[..];
            assert_eq!(door.len(), 1, "line {}", case.special);
            assert_eq!(door[0].sector_index, 1, "the tagged sector opens");
            assert_eq!(door[0].speed, Fixed16_16::from_int(8), "VDOORSPEED*4");
            assert_eq!(door[0].kind, DoorKind::BlazeOpen, "it stays open");
            let sfx: Vec<SfxId> = gs.sound.sound_queue.iter().map(SoundRequest::sfx).collect();
            assert_eq!(sfx, vec![SfxId::BDOPN], "line {}", case.special);

            // The door opens to the lowest neighbouring ceiling - 4 and the
            // mover finishes there.
            for _ in 0..40 {
                doom_game::thinkers::tick_movers(&mut gs, &mut level);
            }
            assert_eq!(level.sectors[1].ceil_height, Fixed16_16::from_int(124));
            assert_eq!(gs.movers.active_doors, Vec::new());
        }
    }
}
