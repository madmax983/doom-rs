//! End to end: a `DeHackEd` `Cheat` section changes what the player types
//! once installed. Install is write-once per process, so this file holds a
//! single test.

use doom_game::cheats::{CheatEvent, CheatId, CheatState};
use doom_game::dehacked::DehPatch;
use doom_game::mobj::{Mobj, flags};
use doom_game::player::PlayerState;
use doom_game::state::GameState;
use doom_game::tables::{self, InfoTables};
use doom_types::mobj_kind::MobjKind;
use doom_types::{Bam, Fixed16_16};

fn game() -> GameState {
    let mut gs = GameState::new("E1M1");
    let mut mo = Mobj::new(
        MobjKind::Player,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Bam::ZERO,
    );
    mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
    let handle = gs.mobjslab.alloc(mo);
    gs.player = PlayerState::pistol_start(handle);
    gs
}

fn type_keys(c: &mut CheatState, gs: &mut GameState, keys: &[u8]) -> Option<CheatEvent> {
    keys.iter()
        .fold(None, |last, &k| c.st_responder(gs, k).or(last))
}

#[test]
fn installed_cheat_sequences_replace_the_vanilla_ones() {
    let patch = DehPatch::parse(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Cheat 0\n\
         God mode = xyzzy\n\
         Level Warp = wp\n\
         Ammo & Keys = give\n",
    )
    .expect("parse");
    assert_eq!(patch.warnings, Vec::<String>::new());
    let mut t = InfoTables::vanilla();
    let report = patch.apply(&mut t).expect("apply");
    assert_eq!(report.applied, 3);
    tables::install(t).expect("install");

    assert_eq!(tables::cheat_sequence(CheatId::God), b"xyzzy");
    assert_eq!(tables::cheat_sequence(CheatId::Ammo), b"idfa");

    let mut gs = game();
    let mut c = CheatState::new();
    type_keys(&mut c, &mut gs, b"iddqd");
    assert!(!gs.player.god_mode, "the old code is gone");
    type_keys(&mut c, &mut gs, b"xyzzy");
    assert!(gs.player.god_mode);

    type_keys(&mut c, &mut gs, b"give");
    assert_eq!(gs.player.keys, 0x3F);

    // A parameter cheat whose sequence was shortened never fires, as in
    // vanilla.
    assert_eq!(type_keys(&mut c, &mut gs, b"wp12"), None);
    assert_eq!(type_keys(&mut c, &mut gs, b"idclev12"), None);
}
