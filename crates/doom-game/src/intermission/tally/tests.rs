use super::*;
use crate::SoundRequest;

const STATS: IntermissionStats = IntermissionStats {
    kills: 3,
    total_kills: 10,
    items: 0,
    total_items: 0,
    secrets: 1,
    total_secrets: 1,
    time_tics: 100 * TICRATE,
    par_time_tics: 30 * TICRATE,
};

fn start(left: MapId, next: MapId) -> (GameState, Intermission) {
    let mut gs = GameState::new(&left.map_name());
    gs.player.attack_down = false;
    let wi = Intermission::new(STATS, left, next, false, &mut gs);
    (gs, wi)
}

/// Run a tic and return the sounds it made.
fn tic(gs: &mut GameState, wi: &mut Intermission, buttons: u8) -> (bool, Vec<SfxId>) {
    gs.sound.sound_queue.clear();
    let done = wi.ticker(buttons, gs);
    let sounds = gs.sound.sound_queue.iter().map(SoundRequest::sfx).collect();
    (done, sounds)
}

#[test]
fn counts_pause_and_shoot_like_vanilla() {
    let (mut gs, mut wi) = start(MapId::new(1, 1), MapId::new(1, 2));
    // One draw for each of episode 1's ten animations.
    assert_eq!(gs.m_random.index(), 10);
    for _ in 0..TICRATE {
        assert_eq!(tic(&mut gs, &mut wi, 0), (false, vec![]));
        assert_eq!(wi.percentages(), [None; 3]);
    }
    // Tic 36: from -1 up by two, with a pistol shot on every fourth tic.
    assert_eq!(tic(&mut gs, &mut wi, 0).1, [SfxId::PISTOL]);
    assert_eq!(wi.percentages(), [Some(1), None, None]);
    let mut shots = 1;
    let mut booms = 0;
    while wi.time().is_none() || booms < 4 {
        for sound in tic(&mut gs, &mut wi, 0).1 {
            match sound {
                SfxId::PISTOL => shots += 1,
                SfxId::BAREXP => booms += 1,
                other => panic!("unexpected {other:?}"),
            }
        }
    }
    // A map without items shows 0%, not 100%.
    assert_eq!(wi.percentages(), [Some(30), Some(0), Some(100)]);
    assert_eq!((wi.time(), wi.par()), (Some(100), Some(30)));
    assert_eq!(gs.m_random.index(), 10 + shots + booms);
    // The tally stays up until a button is pressed.
    for _ in 0..2_000 {
        assert_eq!(tic(&mut gs, &mut wi, 0), (false, vec![]));
    }
    assert_eq!(wi.stage(), IntermissionStage::Tally);
}

#[test]
fn a_button_finishes_the_count_then_shows_the_map() {
    let (mut gs, mut wi) = start(MapId::new(1, 1), MapId::new(1, 2));
    assert_eq!(tic(&mut gs, &mut wi, BT_ATTACK).1, [SfxId::BAREXP]);
    assert_eq!(wi.percentages(), [Some(30), Some(0), Some(100)]);
    // Held: nothing more.
    assert_eq!(tic(&mut gs, &mut wi, BT_ATTACK).1, []);
    // The other button is a new press.
    let draws = gs.m_random.index();
    assert_eq!(tic(&mut gs, &mut wi, BT_ATTACK | BT_USE).1, [SfxId::SGCOCK]);
    assert_eq!(gs.m_random.index(), draws + 1 + 10, "the map restarts");
    assert_eq!(wi.stage(), IntermissionStage::NextLocation);
    assert!(wi.anim_frames().all(|f| f.is_none()));
    // Four seconds, then ten tics, then the next level.
    let mut pointer = 0;
    for _ in 1..SHOW_NEXT_TICS {
        assert!(!tic(&mut gs, &mut wi, 0).0);
        pointer += u32::from(wi.pointer_on());
    }
    assert_eq!(wi.stage(), IntermissionStage::NextLocation);
    // 139 down to 1, on while (n & 31) < 20.
    assert_eq!(
        pointer,
        (1..SHOW_NEXT_TICS).filter(|n| n & 31 < 20).count() as u32
    );
    tic(&mut gs, &mut wi, 0);
    assert_eq!(wi.stage(), IntermissionStage::Leaving);
    assert!(wi.pointer_on());
    for n in 1..=NO_STATE_TICS {
        assert_eq!(tic(&mut gs, &mut wi, 0).0, n == NO_STATE_TICS);
    }
}

#[test]
fn fire_held_from_the_level_skips_nothing() {
    let (mut gs, mut wi) = start(MapId::new(1, 1), MapId::new(1, 2));
    gs.player.attack_down = true;
    for _ in 0..10 {
        assert_eq!(tic(&mut gs, &mut wi, BT_ATTACK).1, []);
    }
    tic(&mut gs, &mut wi, 0);
    assert_eq!(tic(&mut gs, &mut wi, BT_ATTACK).1, [SfxId::BAREXP]);
}

#[test]
fn doom2_goes_straight_on_without_a_map() {
    let (mut gs, mut wi) = start(MapId::doom2(1), MapId::doom2(2));
    assert_eq!(gs.m_random.index(), 0, "no animations");
    assert_eq!(wi.anim_frames().count(), 0);
    tic(&mut gs, &mut wi, BT_USE);
    tic(&mut gs, &mut wi, 0);
    tic(&mut gs, &mut wi, BT_USE);
    assert_eq!(wi.stage(), IntermissionStage::Leaving);
}

#[test]
fn episode_2_only_runs_the_animations_of_the_next_map() {
    let (mut gs, mut wi) = start(MapId::new(2, 5), MapId::new(2, 9));
    assert_eq!(gs.m_random.index(), 0, "ANIM_LEVEL draws nothing");
    for _ in 0..40 {
        tic(&mut gs, &mut wi, 0);
    }
    // The tower (7) waits for the map screen.
    let shown = |wi: &Intermission| -> Vec<usize> {
        let frames = wi.anim_frames().enumerate();
        frames.filter_map(|(i, f)| f.map(|_| i)).collect()
    };
    assert_eq!(shown(&wi), [8]);
    tic(&mut gs, &mut wi, BT_USE);
    tic(&mut gs, &mut wi, 0);
    tic(&mut gs, &mut wi, BT_USE);
    for _ in 0..60 {
        tic(&mut gs, &mut wi, 0);
    }
    assert_eq!(shown(&wi), [7, 8]);
    assert_eq!(wi.anim_frames().nth(7), Some(Some(2)), "stops at the last");
}

#[test]
fn episode_1_animations_loop() {
    let (mut gs, mut wi) = start(MapId::new(1, 1), MapId::new(1, 2));
    let mut seen = [false; 3];
    for _ in 0..12 {
        tic(&mut gs, &mut wi, 0);
    }
    for _ in 0..33 {
        tic(&mut gs, &mut wi, 0);
        let frame = wi.anim_frames().next().flatten().expect("started");
        seen[usize::from(frame)] = true;
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn episode_4_counts_to_the_par_vanilla_misreads() {
    let (mut gs, mut wi) = start(MapId::new(4, 1), MapId::new(4, 2));
    tic(&mut gs, &mut wi, BT_USE);
    assert_eq!(wi.par(), Some(90), "cpars[1]");
}
