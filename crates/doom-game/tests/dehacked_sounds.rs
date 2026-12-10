//! End to end: `DeHackEd` `Thing` sound keys (`Alert sound`, `Pain sound`,
//! `Death sound`) change what monsters and missiles play once installed,
//! including whether the death and sight sounds draw a variant pick from
//! `P_Random`. Install is write-once per process, so this file holds a
//! single test.

use doom_game::dehacked::DehPatch;
use doom_game::mobj::{Mobj, MobjHandle, flags};
use doom_game::player::PlayerState;
use doom_game::sound_prop::SoundRequest;
use doom_game::state::GameState;
use doom_game::tables::{self, InfoTables};
use doom_game::{Action, dispatch_action};
use doom_types::mobj_kind::MobjKind;
use doom_types::sfx::SfxId;
use doom_types::{Bam, Fixed16_16};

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

/// A monster 100 units west of the player, facing it, in its spawn state.
fn spawn_facing_player(gs: &mut GameState, kind: MobjKind) -> MobjHandle {
    let info = tables::mobjinfo()[kind as usize];
    let mut mo = Mobj::new(
        kind,
        Fixed16_16::from_int(-100),
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    mo.health = info.spawn_health;
    mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
    mo.state = info.spawn_state;
    mo.tics = tables::states()[info.spawn_state.0 as usize].tics;
    gs.mobjslab.alloc(mo)
}

/// The actor sounds `handle` queued.
fn sounds_from(gs: &GameState, handle: MobjHandle) -> Vec<SfxId> {
    gs.sound
        .sound_queue
        .iter()
        .filter_map(|r| match *r {
            SoundRequest::Sfx(sfx, h, ..) if h == handle => Some(sfx),
            _ => None,
        })
        .collect()
}

/// How many `P_Random` draws `action` took.
fn draws(gs: &mut GameState, handle: MobjHandle, action: Action) -> u32 {
    let before = gs.rng.index();
    dispatch_action(gs, handle, action as u8, None);
    gs.rng.index().wrapping_sub(before) & 255
}

#[test]
fn installed_thing_sounds_drive_monster_and_missile_audio() {
    // Thing 2 is the zombieman, 13 the demon, 32 the imp fireball.
    let patch = DehPatch::parse(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Thing 2 (Zombieman)\n\
         Alert sound = 42\n\
         Pain sound = 28\n\
         Death sound = 63\n\
         \n\
         Thing 13 (Demon)\n\
         Death sound = 59\n\
         \n\
         Thing 32 (Imp fireball)\n\
         Alert sound = 1\n",
    )
    .expect("parse");
    let mut patched = InfoTables::vanilla();
    let report = patch.apply(&mut patched).expect("apply");
    assert_eq!(report.applied, 5, "{report:?}");
    tables::install(patched).expect("install");

    // Sight: the zombie now screams like a cacodemon, as is (no variant).
    let mut gs = game_with_player();
    let zombie = spawn_facing_player(&mut gs, MobjKind::Trooper);
    dispatch_action(&mut gs, zombie, Action::Look as u8, None);
    assert_eq!(sounds_from(&gs, zombie).first(), Some(&SfxId::CACSIT));

    // Pain: the arch-vile's pain sound.
    gs.sound.sound_queue.clear();
    dispatch_action(&mut gs, zombie, Action::Pain as u8, None);
    assert_eq!(sounds_from(&gs, zombie), vec![SfxId::VIPAIN]);

    // Death: bgdth2 picks one of the two imp death sounds with one draw.
    gs.sound.sound_queue.clear();
    assert_eq!(draws(&mut gs, zombie, Action::Scream), 1);
    let death = sounds_from(&gs, zombie);
    assert!(
        matches!(death.as_slice(), [SfxId::BGDTH1 | SfxId::BGDTH2]),
        "{death:?}"
    );

    // The demon's patched podth1 death now draws a variant pick too.
    let demon = spawn_facing_player(&mut gs, MobjKind::Demon);
    gs.sound.sound_queue.clear();
    assert_eq!(draws(&mut gs, demon, Action::Scream), 1);
    let death = sounds_from(&gs, demon);
    assert!(
        matches!(
            death.as_slice(),
            [SfxId::PODTH1 | SfxId::PODTH2 | SfxId::PODTH3]
        ),
        "{death:?}"
    );

    // Missile: the imp fireball launches with the pistol's bang.
    let imp = spawn_facing_player(&mut gs, MobjKind::Imp);
    gs.sound.sound_queue.clear();
    let player = gs.player.handle;
    let ball = doom_game::projectile::p_spawn_missile(&mut gs, imp, player, MobjKind::ImpFireball)
        .expect("fireball");
    assert_eq!(sounds_from(&gs, ball), vec![SfxId::PISTOL]);
}
