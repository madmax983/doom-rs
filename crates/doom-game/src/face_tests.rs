use super::*;
use crate::mobj::Mobj;
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, Fixed16_16, TicCmd};
use proptest::prelude::*;

const ANG90: u32 = 0x4000_0000;

fn player() -> PlayerState {
    let mut p = PlayerState::pistol_start(MobjHandle::NULL);
    p.attack_down = false;
    p
}

const fn bearing(to_attacker: u32) -> AttackBearing {
    AttackBearing {
        facing: ANG90,
        to_attacker,
    }
}

/// How many tics `name` stays up with nothing going on.
fn face_for(face: &mut FaceState, p: &PlayerState, name: &str) -> i32 {
    let mut tics = 0;
    while face.patch_name() == name {
        face.tick(p, None, 1);
        tics += 1;
        assert!(tics < 1000, "{name} never ends");
    }
    tics
}

#[test]
fn idle_face_is_picked_at_random_every_17_tics() {
    let mut face = FaceState::new();
    let p = player();
    face.tick(&p, None, 2);
    assert_eq!(face.patch_name(), "STFST02");
    for _ in 0..16 {
        face.tick(&p, None, 1);
        assert_eq!(face.patch_name(), "STFST02");
    }
    face.tick(&p, None, 1);
    assert_eq!(face.patch_name(), "STFST01");
}

#[test]
fn pain_rows_follow_health() {
    for (health, row) in [(200, 0), (100, 0), (80, 0), (79, 1), (60, 1), (59, 2)] {
        assert_eq!(pain_offset(health), row * FACE_STRIDE, "health {health}");
    }
    assert_eq!(pain_offset(1), 32);
    assert_eq!(pain_offset(0), 32);
}

#[test]
fn hurt_face_turns_to_the_attacker() {
    for (to_attacker, name) in [
        (ANG90 + ANG45 - 1, "STFKILL0"),
        (ANG90 + ANG45, "STFTL00"),
        (ANG90 + ANG180 + 1, "STFTR00"),
        (0, "STFTR00"),
        (ANG90 - ANG45 + 1, "STFKILL0"),
    ] {
        let mut p = player();
        let mut face = FaceState::new();
        face.tick(&p, None, 0);
        p.damage_count = 5;
        face.tick(&p, Some(bearing(to_attacker)), 0);
        assert_eq!(face.patch_name(), name, "attacker at {to_attacker:#x}");
    }
}

#[test]
fn damage_without_an_attacker_shows_the_rampage_face() {
    let mut p = player();
    let mut face = FaceState::new();
    face.tick(&p, None, 0);
    p.damage_count = 1;
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFKILL0");
}

/// Vanilla's famous bug: losing a lot of health never shows the ouch face,
/// gaining it while hurt does.
#[test]
fn ouch_face_needs_health_to_rise() {
    let mut p = player();
    let mut face = FaceState::new();
    face.tick(&p, None, 0);
    p.damage_count = 50;
    p.set_health_capped(50, 100);
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFKILL2");
    p.set_health_capped(75, 100);
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFOUCH1");
}

#[test]
fn new_weapon_grins_for_two_seconds() {
    let mut p = player();
    let mut face = FaceState::new();
    p.weapons[WeaponType::Shotgun as usize] = true;
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFST00", "no grin without a pickup");
    p.bonus_count = 6;
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFEVL0");
    assert_eq!(face_for(&mut face, &p, "STFEVL0"), 70);
}

#[test]
fn start_forgets_the_weapons_carried_in() {
    let mut p = player();
    p.weapons[WeaponType::Shotgun as usize] = true;
    p.bonus_count = 6;
    let mut face = FaceState::new();
    face.start(p.weapons);
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFST00");
}

#[test]
fn holding_fire_for_two_seconds_shows_the_rampage_face() {
    let mut p = player();
    p.attack_down = true;
    let mut face = FaceState::new();
    for tic in 0..70 {
        face.tick(&p, None, 0);
        assert_eq!(face.patch_name(), "STFST00", "tic {tic}");
    }
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFKILL0");
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFKILL0", "and keeps it");
    p.attack_down = false;
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFST00");
}

#[test]
fn god_mode_and_invulnerability_show_the_god_face() {
    let mut p = player();
    p.god_mode = true;
    let mut face = FaceState::new();
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFGOD0");
    p.god_mode = false;
    p.powers[PW_INVULNERABILITY] = 1;
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFGOD0");
}

#[test]
fn death_overrides_a_grin() {
    let mut p = player();
    p.bonus_count = 6;
    p.weapons[WeaponType::Shotgun as usize] = true;
    let mut face = FaceState::new();
    face.tick(&p, None, 0);
    p.set_health_capped(0, 100);
    face.tick(&p, None, 0);
    assert_eq!(face.patch_name(), "STFDEAD0");
}

/// A game tic runs `ST_Ticker` on the live player and attacker.
#[test]
fn game_tic_updates_the_face_from_the_attacker_position() {
    let mut gs = GameState::new("E1M1");
    let mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    let handle = gs.mobjslab.alloc(mo);
    gs.player = PlayerState::pistol_start(handle);
    let attacker = gs.mobjslab.alloc(Mobj::new(
        MobjKind::Barrel,
        Fixed16_16::ZERO,
        Fixed16_16::from_int(300),
        Bam::ZERO,
    ));
    gs.tick(TicCmd::default(), None);
    assert_eq!(gs.m_random.index(), 1);
    gs.player.damage_count = 9;
    gs.player.attacker = attacker;
    gs.tick(TicCmd::default(), None);
    assert_eq!(gs.face.patch_name(), "STFTL00");
    assert_eq!(gs.m_random.index(), 2);
}

proptest! {
    /// Whatever happens, the face stays inside `FACE_PATCHES` and an event of
    /// lower priority never replaces it early.
    #[test]
    fn face_index_and_timer_stay_valid(
        tics in prop::collection::vec(
            (0i32..=200, any::<bool>(), 0u32..3, 0u32..3, any::<u32>(), any::<bool>(), any::<u8>()),
            1..200,
        )
    ) {
        let mut face = FaceState::new();
        let mut p = player();
        for (health, fire, hurt, bonus, angle, attacker, random) in tics {
            p.set_health_capped(health, 200);
            p.attack_down = fire;
            p.damage_count = hurt;
            p.bonus_count = bonus;
            p.weapons[WeaponType::Bfg as usize] ^= bonus == 2;
            face.tick(&p, attacker.then(|| bearing(angle)), random);
            prop_assert!(usize::from(face.index) < FACE_PATCHES.len());
            prop_assert!((0..EVIL_GRIN_COUNT).contains(&face.count));
            prop_assert_eq!(face.index == DEAD_FACE, health == 0);
        }
    }
}
