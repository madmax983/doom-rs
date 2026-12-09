//! End to end: a `DeHackEd` patch, once installed, changes what the playsim
//! spawns and how it animates. Install is write-once per process, so this
//! file holds a single test.

use doom_game::dehacked::DehPatch;
use doom_game::mobj::StateNum;
use doom_game::mobjinfo::kind_for_doomednum;
use doom_game::state::GameState;
use doom_game::states::ids;
use doom_game::tables::{self, InfoTables, TablesError};
use doom_types::Fixed16_16;
use doom_types::mobj_kind::MobjKind;

#[test]
fn installed_patch_drives_spawns_and_states() {
    // Thing 12 is MT_TROOP (the imp). Frame 442 is S_TROO_STND.
    let patch = DehPatch::parse(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Thing 12 (Imp)\n\
         Hit points = 500\n\
         ID # = 4242\n\
         Width = 2097152\n\
         \n\
         Frame 442\n\
         Duration = 33\n",
    )
    .expect("parse");
    let mut patched = InfoTables::vanilla();
    let report = patch.apply(&mut patched).expect("apply");
    assert_eq!(report.applied, 4);

    // Before install the playsim sees vanilla.
    assert_eq!(tables::mobjinfo()[MobjKind::Imp as usize].spawn_health, 60);
    tables::install(patched.clone()).expect("first install");
    assert_eq!(tables::install(patched), Err(TablesError::AlreadyInstalled));

    // The doomednum scan, spawn defaults and state table are all live.
    assert_eq!(kind_for_doomednum(4242), Some(MobjKind::Imp));
    assert_eq!(kind_for_doomednum(3001), None);
    let mut gs = GameState::new("E1M1");
    let imp = doom_game::spawn::p_spawn_mobj(
        &mut gs,
        None,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        Fixed16_16::ZERO,
        MobjKind::Imp,
    );
    let mo = gs.mobjslab.get(imp).expect("imp spawned");
    assert_eq!(mo.health, 500);
    assert_eq!(mo.radius, Fixed16_16(32 << 16));
    assert_eq!(mo.state, StateNum(ids::S_TROO_STND));
    assert_eq!(mo.tics, 33);
}
