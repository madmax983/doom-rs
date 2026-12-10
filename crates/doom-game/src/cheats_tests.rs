use super::*;
use crate::mobj::{Mobj, flags};
use crate::player::PlayerState;
use crate::state::Edition;
use doom_types::mobj_kind::MobjKind;
use doom_types::weapons::WeaponType;
use doom_types::{Bam, Fixed16_16};

/// A Hurt Me Plenty game with a live player mobj, on `edition`.
fn game(edition: Edition) -> GameState {
    let mut gs = GameState::new("E1M1");
    let mut mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::from_int(64),
        Fixed16_16::from_int(-32),
        Bam(0x4000_0000),
    );
    mo.health = 100;
    mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
    let handle = gs.mobjslab.alloc(mo);
    gs.player = PlayerState::pistol_start(handle);
    gs.skill = Skill::Medium;
    gs.edition = edition;
    gs
}

/// Type `keys` through `ST_Responder`, returning the last event.
fn type_keys(cheats: &mut CheatState, gs: &mut GameState, keys: &[u8]) -> Option<CheatEvent> {
    let mut last = None;
    for &k in keys {
        if let Some(ev) = cheats.st_responder(gs, k) {
            last = Some(ev);
        }
    }
    last
}

fn message(gs: &GameState) -> Option<&str> {
    gs.player.message.as_deref()
}

#[test]
fn cht_check_cheat_matches_vanilla() {
    let mut c = CheatState::new();
    let feed = |c: &mut CheatState, s: &[u8]| {
        s.iter()
            .map(|&k| c.check(CheatId::God, k))
            .collect::<Vec<_>>()
    };
    assert_eq!(feed(&mut c, b"iddqd"), [false, false, false, false, true]);
    // Noise before is fine.
    assert_eq!(feed(&mut c, b"xxiddqd").last(), Some(&true));
    // A wrong key resets without being retried as a first key: "iiddqd"
    // fails in vanilla.
    assert!(!feed(&mut c, b"iiddqd").contains(&true));
    // And the state carries on: a clean "iddqd" afterwards matches.
    assert_eq!(feed(&mut c, b"iddqd").last(), Some(&true));
}

#[test]
fn parameter_cheats_read_two_more_keys() {
    let mut c = CheatState::new();
    let hits: Vec<_> = b"idclev13"
        .iter()
        .map(|&k| c.check(CheatId::LevelWarp, k))
        .collect();
    assert_eq!(hits.iter().filter(|h| **h).count(), 1);
    assert_eq!(hits.last(), Some(&true));
    assert_eq!(c.params(CheatId::LevelWarp), *b"13");
}

#[test]
fn iddqd_toggles_god_mode_with_vanilla_messages() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    gs.player.apply_damage(70);
    if let Some(mo) = gs.mobjslab.get_mut(gs.player.handle) {
        mo.health = 30;
    }
    assert_eq!(type_keys(&mut c, &mut gs, b"iddqd"), None);
    assert!(gs.player.god_mode);
    assert_eq!(gs.player.health(), 100);
    assert_eq!(
        gs.mobjslab.get(gs.player.handle).map(|m| m.health),
        Some(100)
    );
    assert_eq!(message(&gs), Some(strings::STSTR_DQDON));
    type_keys(&mut c, &mut gs, b"iddqd");
    assert!(!gs.player.god_mode);
    assert_eq!(message(&gs), Some(strings::STSTR_DQDOFF));
}

#[test]
fn idfa_and_idkfa() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"idfa");
    assert!(gs.player.weapons.iter().all(|&w| w));
    assert_eq!(gs.player.keys, 0);
    assert_eq!(gs.player.armor(), 200);
    assert_eq!(message(&gs), Some(strings::STSTR_FAADDED));
    for (i, &max) in gs.player.max_ammo.iter().enumerate() {
        assert_eq!(gs.player.ammo(i), max);
    }
    type_keys(&mut c, &mut gs, b"idkfa");
    assert_eq!(gs.player.keys, 0x3F);
    assert_eq!(message(&gs), Some(strings::STSTR_KFAADDED));
}

#[test]
fn noclip_cheat_depends_on_the_game() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"idclip");
    assert!(!gs.player.noclip, "Doom 1 has no idclip");
    type_keys(&mut c, &mut gs, b"idspispopd");
    assert!(gs.player.noclip);
    assert_eq!(message(&gs), Some(strings::STSTR_NCON));
    type_keys(&mut c, &mut gs, b"idspispopd");
    assert!(!gs.player.noclip);
    assert_eq!(message(&gs), Some(strings::STSTR_NCOFF));

    let mut gs = game(Edition::Commercial);
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"idspispopd");
    assert!(!gs.player.noclip, "Doom II has no idspispopd");
    type_keys(&mut c, &mut gs, b"idclip");
    assert!(gs.player.noclip);
}

#[test]
fn behold_toggles_powers_and_shows_the_menu() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"idbehold");
    assert_eq!(message(&gs), Some(strings::STSTR_BEHOLD));
    // The 'v' completes idbeholdv right after the menu cheat.
    type_keys(&mut c, &mut gs, b"v");
    assert_eq!(gs.player.powers[powers::PW_INVULNERABILITY], 30 * 35);
    assert_eq!(message(&gs), Some(strings::STSTR_BEHOLDX));
    type_keys(&mut c, &mut gs, b"idbeholdv");
    assert_eq!(gs.player.powers[powers::PW_INVULNERABILITY], 1);
    type_keys(&mut c, &mut gs, b"idbeholds");
    assert_eq!(gs.player.powers[powers::PW_STRENGTH], 1);
    type_keys(&mut c, &mut gs, b"idbeholds");
    assert_eq!(gs.player.powers[powers::PW_STRENGTH], 0);
    for (keys, power) in [
        (b"idbeholdi", powers::PW_INVISIBILITY),
        (b"idbeholdr", powers::PW_IRONFEET),
        (b"idbeholda", powers::PW_ALLMAP),
        (b"idbeholdl", powers::PW_INFRARED),
    ] {
        type_keys(&mut c, &mut gs, keys);
        assert!(gs.player.powers[power] > 0, "power {power}");
    }
}

#[test]
fn choppers_and_mypos() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"idchoppers");
    assert!(gs.player.weapons[WeaponType::Chainsaw as usize]);
    assert_eq!(gs.player.powers[powers::PW_INVULNERABILITY], 1);
    assert_eq!(message(&gs), Some(strings::STSTR_CHOPPERS));
    type_keys(&mut c, &mut gs, b"idmypos");
    assert_eq!(
        message(&gs),
        Some("ang=0x40000000;x,y=(0x400000,0xffe00000)")
    );
}

#[test]
fn nightmare_only_allows_idclev() {
    let mut gs = game(Edition::Registered);
    gs.skill = Skill::Nightmare;
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"iddqd");
    assert!(!gs.player.god_mode);
    assert_eq!(message(&gs), None);
    assert_eq!(
        type_keys(&mut c, &mut gs, b"idclev12"),
        Some(CheatEvent::Warp { episode: 1, map: 2 })
    );
    assert_eq!(message(&gs), Some(strings::STSTR_CLEV));
}

#[test]
fn idclev_validates_like_vanilla() {
    let warp = |edition, keys: &[u8]| {
        let mut gs = game(edition);
        type_keys(&mut CheatState::new(), &mut gs, keys)
    };
    let to = |episode, map| Some(CheatEvent::Warp { episode, map });
    assert_eq!(warp(Edition::Registered, b"idclev39"), to(3, 9));
    assert_eq!(
        warp(Edition::Registered, b"idclev41"),
        None,
        "episode 4 needs Ultimate"
    );
    assert_eq!(warp(Edition::Retail, b"idclev41"), to(4, 1));
    assert_eq!(warp(Edition::Retail, b"idclev51"), None);
    assert_eq!(warp(Edition::Registered, b"idclev10"), None);
    assert_eq!(warp(Edition::Commercial, b"idclev07"), to(1, 7));
    assert_eq!(warp(Edition::Commercial, b"idclev40"), to(1, 40));
    assert_eq!(warp(Edition::Commercial, b"idclev41"), None);
    assert_eq!(warp(Edition::Commercial, b"idclev00"), None);
}

#[test]
fn idmus_changes_music_or_says_impossible() {
    let mut gs = game(Edition::Commercial);
    let mut c = CheatState::new();
    assert_eq!(
        type_keys(&mut c, &mut gs, b"idmus01"),
        Some(CheatEvent::ChangeMusic(music::MUS_RUNNIN))
    );
    assert_eq!(message(&gs), Some(strings::STSTR_MUS));
    assert_eq!(type_keys(&mut c, &mut gs, b"idmus99"), None);
    assert_eq!(message(&gs), Some(strings::STSTR_NOMUS));

    let mut gs = game(Edition::Retail);
    assert_eq!(
        type_keys(&mut CheatState::new(), &mut gs, b"idmus21"),
        Some(CheatEvent::ChangeMusic(music::MUS_E2M1))
    );
    // v1.9 (not Ultimate) numbers Doom 1 tunes from mus_runnin.
    let mut gs = game(Edition::Registered);
    assert_eq!(
        type_keys(&mut CheatState::new(), &mut gs, b"idmus01"),
        Some(CheatEvent::ChangeMusic(music::MUS_RUNNIN))
    );
}

#[test]
fn iddt_is_an_automap_cheat() {
    let mut gs = game(Edition::Registered);
    let mut c = CheatState::new();
    assert_eq!(type_keys(&mut c, &mut gs, b"iddt"), None);
    let hits: Vec<_> = b"iddt".iter().filter_map(|&k| c.am_responder(k)).collect();
    assert_eq!(hits, [CheatEvent::AutomapCheat]);
}

#[test]
fn deh_names_and_sequences() {
    assert_eq!(CheatId::from_deh_name("god MODE"), Some(CheatId::God));
    assert_eq!(CheatId::from_deh_name("Ammo"), Some(CheatId::Ammo));
    assert_eq!(CheatId::from_deh_name("Map cheat"), Some(CheatId::Automap));
    assert_eq!(CheatId::from_deh_name("nope"), None);
    for (i, id) in CheatId::ALL.into_iter().enumerate() {
        assert_eq!(id.index(), i);
        assert!(id.vanilla_sequence().len() + id.parameter_chars() < MAX_CHEAT_LEN);
        assert_eq!(tables::cheat_sequence(id), id.vanilla_sequence().as_bytes());
    }
}
