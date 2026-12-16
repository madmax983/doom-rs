//! Tests for [`super`]: vanilla `T_MoveCeiling`, `EV_DoCeiling`,
//! `EV_CeilingCrushStop` and `P_ActivateInStasisCeiling`.
//!
//! The level is the two-sector one from the plane tests: sector [`LIFT`]
//! (x 0..64) is the moving sector, sector 0 is its neighbour. Both start
//! with floor 0 and ceiling 128.

use super::*;
use crate::mobj::flags;
use crate::plane::tests::{LIFT, add_thing, fx, make_corpse, sector_sounds, setup};
use crate::state::{DoorMover, FloorMover, FloorType};
use doom_types::sfx::SfxId;

const TAG: u16 = 7;

/// The plane-test level with the moving sector tagged [`TAG`].
fn tagged() -> (GameState, Level) {
    let (gs, mut level) = setup(0, 0);
    level.sectors[LIFT].tag = TAG;
    (gs, level)
}

/// Start a `kind` ceiling on the tagged sector and return it.
fn start(gs: &mut GameState, level: &Level, kind: CeilingType) -> CeilingMover {
    assert!(ev_do_ceiling(gs, level, TAG, kind), "{kind:?} must start");
    gs.movers.active_ceilings[0].clone()
}

/// One tic of ceilings at `level_time`, then advance `level_time` like
/// `P_Ticker`.
fn tic(gs: &mut GameState, level: &mut Level) {
    tick_ceilings(gs, level);
    gs.stats.level_time += 1;
}

fn ceil(level: &Level) -> Fixed16_16 {
    level.sectors[LIFT].ceil_height
}

fn health(gs: &GameState, h: crate::mobj::MobjHandle) -> i32 {
    gs.mobjslab.get(h).unwrap().health
}

// ---------------------------------------------------------------------------
// EV_DoCeiling: what each kind starts
// ---------------------------------------------------------------------------

#[test]
fn ev_do_ceiling_builds_vanilla_movers() {
    // (kind, speed, crush, direction, bottom, top)
    let cases = [
        (
            CeilingType::FastCrushAndRaise,
            fx(2),
            true,
            MoveDirection::Down,
            8,
            128,
        ),
        (
            CeilingType::CrushAndRaise,
            fx(1),
            true,
            MoveDirection::Down,
            8,
            128,
        ),
        (
            CeilingType::SilentCrush,
            fx(1),
            true,
            MoveDirection::Down,
            8,
            128,
        ),
        (
            CeilingType::LowerAndCrush,
            fx(1),
            false,
            MoveDirection::Down,
            8,
            128,
        ),
        (
            CeilingType::LowerToFloor,
            fx(1),
            false,
            MoveDirection::Down,
            0,
            128,
        ),
    ];
    for (kind, speed, crush, direction, bottom, top) in cases {
        let (mut gs, level) = tagged();
        let c = start(&mut gs, &level, kind);
        assert_eq!(c.speed, speed, "{kind:?} speed");
        assert_eq!(c.crush, crush, "{kind:?} crush");
        assert_eq!(c.direction, direction, "{kind:?} direction");
        assert_eq!(c.bottom_height, fx(bottom), "{kind:?} bottom");
        assert_eq!(c.top_height, fx(top), "{kind:?} top");
        assert_eq!(c.tag, TAG);
        assert!(!c.in_stasis);
    }
}

#[test]
fn raise_to_highest_moves_at_ceilspeed_and_is_removed_on_pastdest() {
    let (mut gs, mut level) = tagged();
    level.sectors[0].ceil_height = fx(132);
    let c = start(&mut gs, &level, CeilingType::RaiseToHighest);
    assert_eq!(c.speed, CEILSPEED, "vanilla raiseToHighest is CEILSPEED");
    assert_eq!(c.top_height, fx(132));
    assert_eq!(c.direction, MoveDirection::Up);
    assert!(!c.crush);

    // 128 -> 132 at 1/tic: four exact steps, the pastdest on the fifth.
    for _ in 0..4 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(132));
    assert_eq!(gs.movers.active_ceilings.len(), 1, "exact landing is ok");
    tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_ceilings, Vec::new());
}

#[test]
fn highest_ceiling_surrounding_never_goes_below_zero() {
    let (_, mut level) = tagged();
    level.sectors[0].ceil_height = fx(-16);
    assert_eq!(highest_ceiling_surrounding(&level, LIFT), Fixed16_16::ZERO);
    level.sectors[0].ceil_height = fx(200);
    assert_eq!(highest_ceiling_surrounding(&level, LIFT), fx(200));
}

#[test]
fn raise_to_highest_below_the_ceiling_snaps_down_in_one_tic() {
    // Vanilla starts the mover anyway: the first `T_MovePlane` step is
    // `pastdest` and puts the ceiling on the lower neighbouring height.
    let (mut gs, mut level) = tagged();
    level.sectors[0].ceil_height = fx(100);
    start(&mut gs, &level, CeilingType::RaiseToHighest);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(100));
    assert_eq!(gs.movers.active_ceilings, Vec::new());
}

#[test]
fn ev_do_ceiling_skips_a_sector_any_mover_owns() {
    let (mut gs, level) = tagged();
    gs.movers.active_doors.push(DoorMover {
        sector: LIFT,
        target_height: fx(124),
        current_height: fx(128),
        speed: fx(2),
        is_ceiling: true,
        wait_tics: 150,
        countdown: -1,
        reopen_height: Fixed16_16::ZERO,
        reopen_countdown: -1,
    });
    assert!(!ev_do_ceiling(
        &mut gs,
        &level,
        TAG,
        CeilingType::CrushAndRaise
    ));
    assert_eq!(gs.movers.active_ceilings, Vec::new());

    let (mut gs, level) = tagged();
    gs.movers.active_floors.push(FloorMover {
        sector_index: LIFT,
        target_height: fx(-8),
        return_height: Fixed16_16::ZERO,
        speed: fx(1),
        direction: MoveDirection::Down,
        wait_tics: -1,
        waiting: false,
        wait_remaining: 0,
        tag: TAG,
        floor_type: FloorType::LowerToLowest,
        crush: crate::state::CrushBehavior::NoCrush,
    });
    assert!(!ev_do_ceiling(
        &mut gs,
        &level,
        TAG,
        CeilingType::LowerToFloor
    ));
    assert_eq!(gs.movers.active_ceilings, Vec::new());
}

#[test]
fn a_second_trigger_does_not_start_a_second_ceiling() {
    let (mut gs, level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    assert!(!ev_do_ceiling(
        &mut gs,
        &level,
        TAG,
        CeilingType::CrushAndRaise
    ));
    assert_eq!(gs.movers.active_ceilings.len(), 1);
}

// ---------------------------------------------------------------------------
// T_MoveCeiling: strokes and arrival timing
// ---------------------------------------------------------------------------

#[test]
fn crusher_reverses_on_the_tic_after_an_exact_landing() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    // 128 -> 8 at 1/tic: 120 exact steps, `pastdest` on step 121.
    for _ in 0..120 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(8));
    assert_eq!(gs.movers.active_ceilings[0].direction, MoveDirection::Down);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(8));
    assert_eq!(gs.movers.active_ceilings[0].direction, MoveDirection::Up);
    // And back up: 120 steps, the turn on step 121.
    for _ in 0..121 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), fx(128));
    assert_eq!(gs.movers.active_ceilings[0].direction, MoveDirection::Down);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(127), "perpetual");
}

#[test]
fn one_shot_ceilings_are_removed_at_the_bottom() {
    for (kind, bottom) in [
        (CeilingType::LowerToFloor, 0),
        (CeilingType::LowerAndCrush, 8),
    ] {
        let (mut gs, mut level) = tagged();
        start(&mut gs, &level, kind);
        let steps = 128 - bottom;
        for _ in 0..steps {
            tic(&mut gs, &mut level);
        }
        assert_eq!(gs.movers.active_ceilings.len(), 1, "{kind:?}");
        tic(&mut gs, &mut level);
        assert_eq!(ceil(&level), fx(bottom), "{kind:?}");
        assert_eq!(gs.movers.active_ceilings, Vec::new(), "{kind:?}");
    }
}

#[test]
fn fast_crusher_moves_two_units_a_tic() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::FastCrushAndRaise);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(126));
}

// ---------------------------------------------------------------------------
// Crushing: slow-down, damage, gibs
// ---------------------------------------------------------------------------

/// A tagged level with the ceiling at 57, just above an imp (height 56).
fn crusher_over_imp(kind: CeilingType) -> (GameState, Level, crate::mobj::MobjHandle) {
    let (mut gs, mut level) = tagged();
    level.sectors[LIFT].ceil_height = fx(57);
    let imp = add_thing(&mut gs, &level, 32, 0, 0);
    start(&mut gs, &level, kind);
    (gs, level, imp)
}

#[test]
fn crush_and_raise_slows_to_an_eighth_and_damages_every_fourth_tic() {
    let (mut gs, mut level, imp) = crusher_over_imp(CeilingType::CrushAndRaise);
    gs.stats.level_time = 1;
    tic(&mut gs, &mut level); // 57 -> 56: still fits.
    assert_eq!(gs.movers.active_ceilings[0].speed, CEILSPEED);
    tic(&mut gs, &mut level); // 56 -> 55: crushed, keeps going (crush).
    assert_eq!(ceil(&level), fx(55));
    assert_eq!(gs.movers.active_ceilings[0].speed, CEILSPEED_CRUSHING);
    assert_eq!(health(&gs, imp), 60, "level_time 2: no damage");

    tic(&mut gs, &mut level); // level_time 3
    assert_eq!(ceil(&level), fx(55) - CEILSPEED_CRUSHING);
    assert_eq!(health(&gs, imp), 60);
    tic(&mut gs, &mut level); // level_time 4: damage.
    assert_eq!(health(&gs, imp), 50);
    for _ in 0..4 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(health(&gs, imp), 40, "10 damage every 4 tics");
    assert_eq!(
        ceil(&level),
        fx(55) - Fixed16_16::from_raw(CEILSPEED_CRUSHING.raw() * 6)
    );
}

#[test]
fn silent_and_lower_and_crush_slow_down_too_but_fast_does_not() {
    for (kind, slows) in [
        (CeilingType::SilentCrush, true),
        (CeilingType::LowerAndCrush, true),
        (CeilingType::FastCrushAndRaise, false),
    ] {
        let (mut gs, mut level, _) = crusher_over_imp(kind);
        for _ in 0..3 {
            tic(&mut gs, &mut level);
        }
        let speed = gs.movers.active_ceilings[0].speed;
        if slows {
            assert_eq!(speed, CEILSPEED_CRUSHING, "{kind:?}");
        } else {
            assert_eq!(speed, fx(2), "{kind:?}");
        }
    }
}

#[test]
fn lower_and_crush_stalls_on_a_live_thing_without_damage() {
    let (mut gs, mut level, imp) = crusher_over_imp(CeilingType::LowerAndCrush);
    for _ in 0..40 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(
        health(&gs, imp),
        60,
        "vanilla lowerAndCrush has crush = false"
    );
    assert!(ceil(&level) >= fx(56), "it stalls above the imp");
    assert_eq!(gs.movers.active_ceilings[0].speed, CEILSPEED_CRUSHING);

    // Once the imp is gone it finishes at an eighth of a unit per tic.
    let h = imp;
    gs.mobjslab.free(h);
    let before = ceil(&level);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), before - CEILSPEED_CRUSHING);
}

#[test]
fn crusher_kills_gibs_and_resets_its_speed_at_the_bottom() {
    let (mut gs, mut level, imp) = crusher_over_imp(CeilingType::CrushAndRaise);
    let mut tics = 0;
    while gs.movers.active_ceilings[0].direction == MoveDirection::Down {
        tic(&mut gs, &mut level);
        tics += 1;
        assert!(tics < 2000, "the crusher must reach the bottom");
    }
    let mo = gs.mobjslab.get(imp).unwrap();
    assert!(mo.health <= 0, "crushed to death");
    assert_eq!(mo.state, crate::mobj::StateNum(crate::states::ids::S_GIBS));
    assert_eq!(mo.height, Fixed16_16::ZERO);
    assert_eq!(mo.flags & flags::MF_SOLID, 0);
    assert_eq!(ceil(&level), fx(8));
    assert_eq!(
        gs.movers.active_ceilings[0].speed, CEILSPEED,
        "vanilla resets crushAndRaise to CEILSPEED at the bottom"
    );
    let blood = gs
        .mobjslab
        .iter_handles()
        .filter(|&h| {
            gs.mobjslab
                .get(h)
                .is_some_and(|m| m.kind == doom_types::mobj_kind::MobjKind::Blood)
        })
        .count();
    assert!(blood >= 6, "a blood spray per hit: {blood}");
}

#[test]
fn crusher_blood_thinks_on_the_tic_it_is_sprayed() {
    // P_ChangeSector's blood is appended to the thinker list after the
    // ceiling, so P_RunThinkers reaches it on the same tic: it counts its
    // first frame down, and its P_TryMove is blocked by the live imp it was
    // sprayed from (PIT_CheckThing finds the solid imp), zeroing the random
    // momentum.
    let (mut gs, mut level, _imp) = crusher_over_imp(CeilingType::CrushAndRaise);
    let blood_of = |gs: &GameState| {
        gs.mobjslab.iter_handles().find(|&h| {
            gs.mobjslab
                .get(h)
                .is_some_and(|m| m.kind == doom_types::mobj_kind::MobjKind::Blood)
        })
    };
    for _ in 0..200 {
        crate::tic::tick_world(&mut gs, Some(&mut level));
        if let Some(b) = blood_of(&gs) {
            let mo = gs.mobjslab.get(b).unwrap();
            let full = crate::tables::states()[crate::states::ids::S_BLOOD1 as usize].tics;
            assert_eq!(mo.tics, full - 1, "thought on its first tic");
            assert_eq!(mo.momx, Fixed16_16::ZERO, "blocked by the imp");
            assert_eq!(mo.momy, Fixed16_16::ZERO, "blocked by the imp");
            return;
        }
    }
    panic!("the crusher must spray blood");
}

#[test]
fn a_crusher_gibs_a_corpse_without_slowing() {
    let (mut gs, mut level) = tagged();
    level.sectors[LIFT].ceil_height = fx(15);
    let body = add_thing(&mut gs, &level, 32, 0, 0);
    make_corpse(&mut gs, body); // height 14
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    tic(&mut gs, &mut level); // 15 -> 14: fits
    tic(&mut gs, &mut level); // 14 -> 13: gibbed, not `crushed`
    let mo = gs.mobjslab.get(body).unwrap();
    assert_eq!(mo.state, crate::mobj::StateNum(crate::states::ids::S_GIBS));
    assert_eq!(gs.movers.active_ceilings[0].speed, CEILSPEED);
    assert_eq!(ceil(&level), fx(13));
}

// ---------------------------------------------------------------------------
// Stasis: EV_CeilingCrushStop / P_ActivateInStasisCeiling
// ---------------------------------------------------------------------------

#[test]
fn crush_stop_freezes_the_ceiling_and_a_crusher_line_restarts_it() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    for _ in 0..10 {
        tic(&mut gs, &mut level);
    }
    assert!(ev_ceiling_crush_stop(&mut gs, TAG));
    let frozen = ceil(&level);
    gs.sound.sound_queue.clear();
    for _ in 0..20 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(ceil(&level), frozen, "a ceiling in stasis does not move");
    assert_eq!(sector_sounds(&gs), Vec::<SfxId>::new(), "nor grind");
    assert_eq!(gs.movers.active_ceilings.len(), 1, "it keeps its sector");

    // Any crusher kind restarts it; no new ceiling is started, so `rtn` is 0.
    assert!(!ev_do_ceiling(
        &mut gs,
        &level,
        TAG,
        CeilingType::FastCrushAndRaise
    ));
    let c = &gs.movers.active_ceilings[0];
    assert!(!c.in_stasis);
    assert_eq!(c.ceiling_type, CeilingType::CrushAndRaise, "same mover");
    assert_eq!(c.direction, MoveDirection::Down);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), frozen - CEILSPEED);
}

#[test]
fn a_restarted_ceiling_resumes_the_direction_it_was_stopped_in() {
    let (mut gs, mut level) = tagged();
    level.sectors[LIFT].ceil_height = fx(10);
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    level.sectors[LIFT].ceil_height = fx(10);
    // 10 -> 8: two steps, the turn on the third, then one step up.
    for _ in 0..4 {
        tic(&mut gs, &mut level);
    }
    assert_eq!(gs.movers.active_ceilings[0].direction, MoveDirection::Up);
    let h = ceil(&level);
    assert!(ev_ceiling_crush_stop(&mut gs, TAG));
    // A second stop changes nothing and reports nothing stopped.
    assert!(!ev_ceiling_crush_stop(&mut gs, TAG));
    assert_eq!(gs.movers.active_ceilings[0].direction, MoveDirection::Up);

    ev_do_ceiling(&mut gs, &level, TAG, CeilingType::SilentCrush);
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), h + CEILSPEED, "still going up");
}

#[test]
fn non_crusher_kinds_do_not_restart_a_stopped_ceiling() {
    let (mut gs, level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    ev_ceiling_crush_stop(&mut gs, TAG);
    for kind in [
        CeilingType::LowerToFloor,
        CeilingType::LowerAndCrush,
        CeilingType::RaiseToHighest,
    ] {
        assert!(!ev_do_ceiling(&mut gs, &level, TAG, kind), "{kind:?}");
        assert!(gs.movers.active_ceilings[0].in_stasis, "{kind:?}");
    }
}

#[test]
fn crush_stop_also_stops_one_shot_ceilings() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::LowerToFloor);
    tic(&mut gs, &mut level);
    assert!(ev_ceiling_crush_stop(&mut gs, TAG));
    tic(&mut gs, &mut level);
    assert_eq!(ceil(&level), fx(127));
}

#[test]
fn crush_stop_with_another_tag_does_nothing() {
    let (mut gs, level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    assert!(!ev_ceiling_crush_stop(&mut gs, TAG + 1));
    assert!(!gs.movers.active_ceilings[0].in_stasis);
}

// ---------------------------------------------------------------------------
// Sounds
// ---------------------------------------------------------------------------

#[test]
fn silent_crusher_plays_pstop_and_resets_speed_at_the_bottom() {
    let (mut gs, mut level) = tagged();
    level.sectors[LIFT].ceil_height = fx(9);
    start(&mut gs, &level, CeilingType::SilentCrush);
    gs.movers.active_ceilings[0].speed = CEILSPEED_CRUSHING;
    gs.stats.level_time = 1;
    // 9 -> 8 in 8 eighth-steps, `pastdest` on the ninth.
    for _ in 0..9 {
        tic(&mut gs, &mut level);
    }
    let c = &gs.movers.active_ceilings[0];
    assert_eq!(c.direction, MoveDirection::Up);
    assert_eq!(c.speed, CEILSPEED);
    assert_eq!(sector_sounds(&gs), vec![SfxId::PSTOP]);
}

// ---------------------------------------------------------------------------
// Line specials
// ---------------------------------------------------------------------------

#[test]
fn line_specials_map_to_vanilla_ceiling_kinds() {
    use CeilingAction::{Start, Stop};
    let expected = [
        (6, Start(CeilingType::FastCrushAndRaise)),
        (77, Start(CeilingType::FastCrushAndRaise)),
        (25, Start(CeilingType::CrushAndRaise)),
        (49, Start(CeilingType::CrushAndRaise)),
        (73, Start(CeilingType::CrushAndRaise)),
        (40, Start(CeilingType::RaiseToHighest)),
        (41, Start(CeilingType::LowerToFloor)),
        (43, Start(CeilingType::LowerToFloor)),
        (44, Start(CeilingType::LowerAndCrush)),
        (72, Start(CeilingType::LowerAndCrush)),
        (141, Start(CeilingType::SilentCrush)),
        (57, Stop),
        (74, Stop),
    ];
    for (special, action) in expected {
        assert_eq!(ceiling_action(special), Some(action), "line {special}");
    }
    assert_eq!(ceiling_action(1), None);
}

/// Dispatch line 0 of `level` as `special` through the live dispatcher.
fn dispatch(gs: &mut GameState, level: &mut Level, special: u16) -> bool {
    use crate::linedef_dispatch::{classify_trigger, dispatch_linedef};
    level.linedefs[0].special = special;
    level.linedefs[0].tag = TAG;
    let trigger = classify_trigger(special).expect("ceiling lines have a trigger");
    dispatch_linedef(
        gs,
        level,
        0,
        special,
        trigger,
        crate::mobj::MobjHandle::NULL,
        0,
    )
}

#[test]
fn live_dispatch_starts_vanilla_kinds() {
    for (special, kind) in [
        (6, CeilingType::FastCrushAndRaise),
        (77, CeilingType::FastCrushAndRaise),
        (25, CeilingType::CrushAndRaise),
        (49, CeilingType::CrushAndRaise),
        (73, CeilingType::CrushAndRaise),
        (41, CeilingType::LowerToFloor),
        (43, CeilingType::LowerToFloor),
        (44, CeilingType::LowerAndCrush),
        (72, CeilingType::LowerAndCrush),
        (141, CeilingType::SilentCrush),
    ] {
        let (mut gs, mut level) = tagged();
        assert!(dispatch(&mut gs, &mut level, special), "line {special}");
        assert_eq!(
            gs.movers.active_ceilings[0].ceiling_type, kind,
            "line {special}"
        );
    }
}

#[test]
fn a_switch_on_a_busy_sector_reports_nothing_and_stays_armed() {
    // Vanilla changes the switch texture (and clears an S1 special) only
    // when `EV_DoCeiling` started something.
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::LowerToFloor);
    assert!(!dispatch(&mut gs, &mut level, 41));
    assert_eq!(level.linedefs[0].special, 41, "S1 stays armed");
}

#[test]
fn a_w1_line_is_used_up_even_when_it_starts_nothing() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::LowerToFloor);
    assert!(!dispatch(&mut gs, &mut level, 44));
    assert_eq!(level.linedefs[0].special, 0, "vanilla clears W1 regardless");
}

#[test]
fn walking_over_57_then_73_stops_and_restarts_the_crusher() {
    let (mut gs, mut level) = tagged();
    assert!(dispatch(&mut gs, &mut level, 25));
    tic(&mut gs, &mut level);
    assert!(dispatch(&mut gs, &mut level, 57));
    assert!(gs.movers.active_ceilings[0].in_stasis);
    assert!(!dispatch(&mut gs, &mut level, 73), "restart alone is rtn 0");
    assert!(!gs.movers.active_ceilings[0].in_stasis);
}

#[test]
fn legacy_activate_linedef_uses_the_same_ceiling_code() {
    let (mut gs, mut level) = tagged();
    level.linedefs[0].special = 6;
    level.linedefs[0].tag = TAG;
    crate::specials::activate_linedef(&mut gs, &mut level, 0);
    let c = &gs.movers.active_ceilings[0];
    assert_eq!(c.ceiling_type, CeilingType::FastCrushAndRaise);
    assert_eq!(c.speed, fx(2));
    assert!(c.crush);
}

#[test]
fn ceilings_run_in_creation_order_and_new_ones_are_kept() {
    let (mut gs, mut level) = tagged();
    level.sectors[0].tag = TAG + 1;
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    assert!(ev_do_ceiling(
        &mut gs,
        &level,
        TAG + 1,
        CeilingType::LowerToFloor
    ));
    tic(&mut gs, &mut level);
    let sectors: Vec<usize> = gs
        .movers
        .active_ceilings
        .iter()
        .map(|c| c.sector_index)
        .collect();
    assert_eq!(sectors, vec![LIFT, 0]);
}

#[test]
fn a_ceiling_on_a_missing_sector_is_dropped() {
    let (mut gs, mut level) = tagged();
    start(&mut gs, &level, CeilingType::CrushAndRaise);
    gs.movers.active_ceilings[0].sector_index = 99;
    tic(&mut gs, &mut level);
    assert_eq!(gs.movers.active_ceilings, Vec::new());
}
