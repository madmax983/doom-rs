//! End to end: `DeHackEd` `Weapon`, `Ammo` and `Misc` sections, and a frame's
//! `Unknown 1`/`Unknown 2`, change how the playsim plays once installed.
//! Install is write-once per process, so this file holds a single test.

use doom_game::cheats::CheatState;
use doom_game::dehacked::DehPatch;
use doom_game::mobj::{Mobj, flags};
use doom_game::player::{PlayerState, psprite_slots};
use doom_game::state::GameState;
use doom_game::tables::{self, InfoTables};
use doom_game::{has_ammo, setup_psprites, shot_cost, tick_psprites, weapon_ammo};
use doom_types::mobj_kind::MobjKind;
use doom_types::weapons::{AmmoType, WeaponType};
use doom_types::{Bam, Fixed16_16, TicCmd};

/// A game with a live 56-unit-tall player at the origin.
fn game_with_player() -> GameState {
    let mut gs = GameState::new("E1M1");
    let mut mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
    mo.height = Fixed16_16::from_int(56);
    mo.radius = Fixed16_16::from_int(16);
    let handle = gs.mobjslab.alloc(mo);
    gs.player = PlayerState::pistol_start(handle);
    gs.sync_player_mobj_health();
    gs
}

#[test]
fn installed_weapon_ammo_and_misc_sections_drive_play() {
    // Frame 12 is S_PISTOLUP, the pistol's raise frame.
    let patch = DehPatch::parse(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Weapon 1 (Pistol)\n\
         Ammo type = 1\n\
         \n\
         Ammo 0 (Bullets)\n\
         Max ammo = 400\n\
         Per ammo = 7\n\
         \n\
         Misc 0\n\
         Initial Health = 150\n\
         Initial Bullets = 30\n\
         BFG Cells/Shot = 10\n\
         God Mode Health = 250\n\
         Monsters Infight = 202\n\
         \n\
         Frame 12\n\
         Unknown 1 = 5\n\
         Unknown 2 = 40\n",
    )
    .expect("parse");
    let mut patched = InfoTables::vanilla();
    let report = patch.apply(&mut patched).expect("apply");
    assert_eq!(report.applied, 10, "{report:?}");
    tables::install(patched).expect("install");

    // Misc: the player starts with the patched health and bullets, and the
    // patched maximum.
    let mut gs = game_with_player();
    assert_eq!(gs.player.health(), 150);
    assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 30);
    assert_eq!(gs.player.max_ammo[AmmoType::Bullets as usize], 400);
    assert_eq!(shot_cost(WeaponType::Bfg), 10);
    assert!(tables::misc().species_infighting);

    // Weapon: the pistol now draws on shells.
    assert_eq!(weapon_ammo(WeaponType::Pistol), AmmoType::Shells as usize);
    assert!(!has_ammo(&gs.player, WeaponType::Pistol));
    gs.player.give_ammo(AmmoType::Shells as usize, 3);
    assert!(has_ammo(&gs.player, WeaponType::Pistol));

    // Ammo: a placed clip gives one patched clip (7) of bullets.
    let clip = doom_game::spawn::p_spawn_mobj(
        &mut gs,
        None,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        MobjKind::Clip,
    );
    assert!(doom_game::pickups::p_touch_special_thing(&mut gs, clip));
    assert_eq!(gs.player.ammo(AmmoType::Bullets as usize), 37);

    // Frame Unknown 1/2: every entry to the raise frame places the weapon
    // at (5, 40) before `A_Raise` lifts it 6, so it hovers at y = 34.
    // (A ready frame's offsets would be overwritten by `A_WeaponReady`'s bob.)
    setup_psprites(&mut gs.player);
    for _ in 0..24 {
        tick_psprites(&mut gs, TicCmd::default(), None);
    }
    let weapon = gs.player.psprites[psprite_slots::WEAPON];
    assert_eq!((weapon.sx, weapon.sy), (5 << 16, 34 << 16));

    // Misc God Mode Health: IDDQD restores the patched value.
    gs.player.apply_damage(100);
    let mut cheats = CheatState::new();
    for &key in b"iddqd" {
        cheats.st_responder(&mut gs, key);
    }
    assert_eq!(gs.player.health(), 250);
}
