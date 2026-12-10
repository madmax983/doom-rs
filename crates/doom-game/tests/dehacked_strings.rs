//! End to end: `DeHackEd` `Text` and BEX `[STRINGS]` replacements reach the
//! sprite, sound and music names, the pickup and key messages, the finale and
//! the menu once installed. Install is write-once per process, so this file
//! holds a single test.

use doom_game::dehacked::DehPatch;
use doom_game::finale::{Finale, FinaleMission};
use doom_game::mobj::{Mobj, flags};
use doom_game::player::PlayerState;
use doom_game::state::GameState;
use doom_game::states::sprite_names;
use doom_game::tables::{self, InfoTables};
use doom_game::{p_touch_special_thing, strings};
use doom_types::mobj_kind::MobjKind;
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

fn touch(gs: &mut GameState, kind: MobjKind) -> bool {
    let mut mo = Mobj::new(kind, Fixed16_16::ZERO, Fixed16_16::ZERO, Bam::ZERO);
    mo.flags = flags::MF_SPECIAL;
    mo.state = tables::mobjinfo()[kind as usize].spawn_state;
    let item = gs.mobjslab.alloc(mo);
    p_touch_special_thing(gs, item)
}

#[test]
fn installed_text_and_strings_reach_names_messages_finale_and_menu() {
    // Before install: vanilla everywhere.
    assert_eq!(tables::sprite_name(sprite_names::SPR_TROO), Some("TROO"));
    assert_eq!(tables::deh_lump_name("DS", "DSPISTOL"), "DSPISTOL");

    let patch = DehPatch::parse(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Text 4 4\n\
         TROOSARG\n\
         Text 6 6\n\
         pistolshotgn\n\
         Text 4 4\n\
         e1m1e1m9\n\
         Text 8 6\n\
         FLOOR4_8CEIL_1\n\
         \n\
         [STRINGS]\n\
         GOTARMOR = Shiny!\n\
         PD_BLUEK = Blue, please\n\
         E1TEXT = The end.\n\
         CC_ZOMBIE = TROOPER\n\
         QUITMSG = leaving?\n",
    )
    .expect("parse");
    assert_eq!(patch.warnings, Vec::<String>::new());
    let mut t = InfoTables::vanilla();
    let report = patch.apply(&mut t).expect("apply");
    assert_eq!(report.applied, 9);
    assert_eq!(report.not_applied, Vec::new());
    tables::install(t).expect("install");

    // Sprite names (R_InitSprites runs sprnames[] through DEH_String).
    assert_eq!(tables::sprite_name(sprite_names::SPR_TROO), Some("SARG"));
    assert_eq!(tables::sprite_name(sprite_names::SPR_POSS), Some("POSS"));
    assert_eq!(tables::sprite_name(sprite_names::SPR_NONE), None);

    // Sound and music lumps: "ds%s" / "d_%s" over the renamed bare name.
    assert_eq!(tables::deh_lump_name("DS", "DSPISTOL"), "DSSHOTGN");
    assert_eq!(tables::deh_lump_name("DS", "DSSHOTGN"), "DSSHOTGN");
    assert_eq!(tables::deh_lump_name("D_", "D_E1M1"), "D_E1M9");
    assert_eq!(tables::deh_lump_name("D_", "DSPISTOL"), "DSPISTOL");
    assert_eq!(tables::deh_lump_name("DS", "D"), "D");
    assert_eq!(tables::deh_lump_name("DS", "X\u{e9}"), "X\u{e9}");

    // Pickup message through the BEX mnemonic.
    let mut gs = game_with_player();
    assert!(touch(&mut gs, MobjKind::GreenArmor));
    assert_eq!(gs.player.message.as_deref(), Some("Shiny!"));
    assert!(touch(&mut gs, MobjKind::Clip));
    assert_eq!(gs.player.message.as_deref(), Some(strings::GOTCLIP));

    // Finale: the text, and the flat renamed by plain Text.
    let finale = Finale::start(FinaleMission::Doom, 1, 8);
    assert_eq!(finale.text(), "The end.");
    assert_eq!(finale.flat(), "CEIL_1");
    assert_eq!(tables::deh_string(strings::CC_ZOMBIE), "TROOPER");

    // Menu: the quit message keeps the DOSY line.
    assert_eq!(
        doom_game::menu::message::quit_message(false, 0),
        "leaving?\n\n(press y to quit to dos.)"
    );
    assert_eq!(tables::deh_string(strings::PD_BLUEK), "Blue, please");
}
