use super::*;

fn run(finale: &mut Finale, tics: u32, buttons: bool) -> Vec<FinaleAudio> {
    let mut audio = Vec::new();
    for _ in 0..tics {
        assert!(!finale.ticker(buttons));
        audio.extend(finale.take_audio());
    }
    audio
}

#[test]
fn text_screens_pick_the_vanilla_rows() {
    let e1 = text_screen(FinaleMission::Doom, 1, 8).expect("E1M8 has a text");
    assert_eq!((e1.background, e1.text), ("FLOOR4_8", text::E1TEXT));
    let e4 = text_screen(FinaleMission::Doom, 4, 8).expect("E4M8 has a text");
    assert_eq!(e4.background, "MFLR8_3");
    // The Doom II family ignores the episode.
    let c5 = text_screen(FinaleMission::Doom2, 7, 15).expect("MAP15 has a text");
    assert_eq!((c5.background, c5.text), ("RROCK13", text::C5TEXT));
    let t4 = text_screen(FinaleMission::Tnt, 1, 30).expect("TNT MAP30");
    assert_eq!((t4.background, t4.text), ("RROCK17", text::T4TEXT));
    let p6 = text_screen(FinaleMission::Plutonia, 1, 31).expect("Plutonia MAP31");
    assert_eq!((p6.background, p6.text), ("RROCK19", text::P6TEXT));
    assert_eq!(text_screen(FinaleMission::Doom, 1, 7), None);
    assert_eq!(text_screen(FinaleMission::Doom, 5, 8), None);
}

#[test]
fn texts_keep_their_vanilla_lengths() {
    // The Doom 1 text stage lasts strlen * 3 + 250 tics, so a single stray
    // byte changes the timing.
    let lengths = [
        (text::E1TEXT, 440),
        (text::E2TEXT, 466),
        (text::E3TEXT, 492),
        (text::E4TEXT, 503),
        (text::C1TEXT, 405),
        (text::C2TEXT, 617),
        (text::C3TEXT, 312),
        (text::C4TEXT, 494),
        (text::C5TEXT, 164),
        (text::C6TEXT, 92),
        (text::P1TEXT, 433),
        (text::P2TEXT, 193),
        (text::P3TEXT, 328),
        (text::P4TEXT, 460),
        (text::P5TEXT, 159),
        (text::P6TEXT, 106),
        (text::T1TEXT, 389),
        (text::T2TEXT, 310),
        (text::T3TEXT, 309),
        (text::T4TEXT, 385),
        (text::T5TEXT, 173),
        (text::T6TEXT, 353),
    ];
    for (text, len) in lengths {
        assert_eq!(text.len(), len, "{text:?}");
    }
    assert!(text::E1TEXT.starts_with("Once you beat the big badasses"));
    assert!(text::C4TEXT.starts_with("THE HORRENDOUS VISAGE"));
}

#[test]
fn commercial_finale_maps_follow_g_world_done() {
    for map in [6, 11, 20, 30] {
        assert!(commercial_finale_after(map, false));
        assert!(commercial_finale_after(map, true));
    }
    for map in [15, 31] {
        assert!(!commercial_finale_after(map, false));
        assert!(commercial_finale_after(map, true));
    }
    for map in [1, 5, 7, 16, 29, 32] {
        assert!(!commercial_finale_after(map, false));
        assert!(!commercial_finale_after(map, true));
    }
}

#[test]
fn art_screens_match_f_art_screen_drawer() {
    assert_eq!(art_screen(1, false), ArtScreen::Patch("HELP2"));
    assert_eq!(art_screen(1, true), ArtScreen::Patch("CREDIT"));
    assert_eq!(art_screen(2, true), ArtScreen::Patch("VICTORY2"));
    assert_eq!(art_screen(3, true), ArtScreen::Bunny);
    assert_eq!(art_screen(4, true), ArtScreen::Patch("ENDPIC"));
    assert_eq!(art_screen(0, true), ArtScreen::Nothing);
}

#[test]
fn start_queues_the_mission_music() {
    let mut doom = Finale::start(FinaleMission::Doom, 1, 8);
    assert_eq!(doom.take_audio(), vec![FinaleAudio::Music(MUSIC_VICTORY)]);
    assert_eq!(doom.take_audio(), Vec::new());
    let mut plut = Finale::start(FinaleMission::Plutonia, 1, 6);
    assert_eq!(plut.take_audio(), vec![FinaleAudio::Music(MUSIC_READ_M)]);
    assert_eq!(plut.music(), MUSIC_READ_M);
    assert_eq!(
        (plut.mission(), plut.episode(), plut.map()),
        (FinaleMission::Plutonia, 1, 6)
    );
}

#[test]
fn unknown_map_has_an_empty_text() {
    let finale = Finale::start(FinaleMission::Doom, 1, 3);
    assert_eq!((finale.text(), finale.flat()), ("", ""));
    assert_eq!(finale.text_duration(), TEXTWAIT);
}

#[test]
fn text_reveals_one_character_every_three_tics_after_ten() {
    let mut finale = Finale::start(FinaleMission::Doom, 2, 8);
    assert_eq!(finale.text_chars(), 0);
    run(&mut finale, 12, false);
    assert_eq!(finale.text_chars(), 0);
    run(&mut finale, 1, false);
    assert_eq!(finale.count(), 13);
    assert_eq!(finale.text_chars(), 1);
    run(&mut finale, 30, false);
    assert_eq!(finale.text_chars(), 11);
}

#[test]
fn doom_text_gives_way_to_the_art_screen_after_its_wait() {
    let mut finale = Finale::start(FinaleMission::Doom, 1, 8);
    finale.take_audio();
    let duration = finale.text_duration();
    assert_eq!(duration, 440 * 3 + 250);
    // Buttons do nothing in Doom 1.
    let audio = run(&mut finale, duration, true);
    assert_eq!(audio, Vec::new());
    assert_eq!(finale.stage(), FinaleStage::Text);
    assert_eq!(finale.count(), duration);
    run(&mut finale, 1, false);
    assert_eq!(finale.stage(), FinaleStage::ArtScreen);
    assert_eq!(finale.count(), 0);
    // The art screen stays up for good.
    let audio = run(&mut finale, 5000, true);
    assert_eq!(audio, Vec::new());
    assert_eq!(finale.stage(), FinaleStage::ArtScreen);
    assert_eq!(finale.count(), 5000);
}

#[test]
fn episode_three_plays_the_bunny_music_and_six_shots() {
    let mut finale = Finale::start(FinaleMission::Doom, 3, 8);
    finale.take_audio();
    let duration = finale.text_duration();
    run(&mut finale, duration, false);
    let audio = run(&mut finale, 1, false);
    assert_eq!(audio, vec![FinaleAudio::Music(MUSIC_BUNNY)]);
    assert_eq!(finale.stage(), FinaleStage::ArtScreen);

    let audio = run(&mut finale, BUNNY_END_LETTERS + 4, false);
    assert_eq!(audio, Vec::new(), "END0 lands silently");
    let audio = run(&mut finale, 1, false);
    assert_eq!(audio, vec![FinaleAudio::Sfx("DSPISTOL")], "END1 at 1185");
    let audio = run(&mut finale, 1000, false);
    assert_eq!(audio, vec![FinaleAudio::Sfx("DSPISTOL"); 5]);
}

#[test]
fn bunny_scroll_and_end_stamp_follow_finalecount() {
    assert_eq!(bunny_scrolled(0), 320);
    assert_eq!(bunny_scrolled(230), 320);
    assert_eq!(bunny_scrolled(232), 319);
    assert_eq!(bunny_scrolled(550), 160);
    assert_eq!(bunny_scrolled(870), 0);
    assert_eq!(bunny_scrolled(u32::MAX), 0);
    assert_eq!(bunny_end_stage(1129), None);
    assert_eq!(bunny_end_stage(1130), Some(0));
    assert_eq!(bunny_end_stage(1184), Some(0));
    assert_eq!(bunny_end_stage(1185), Some(1));
    assert_eq!(bunny_end_stage(1210), Some(6));
    assert_eq!(bunny_end_stage(99_999), Some(6));
}

#[test]
fn doom2_text_waits_fifty_tics_then_a_button_loads_the_next_map() {
    let mut finale = Finale::start(FinaleMission::Doom2, 1, 6);
    for _ in 0..=COMMERCIAL_SKIP_DELAY {
        assert!(!finale.ticker(true));
    }
    assert_eq!(finale.count(), COMMERCIAL_SKIP_DELAY + 1);
    // No button: the text stays, even long after the Doom 1 wait.
    run(&mut finale, 5000, false);
    assert_eq!(finale.stage(), FinaleStage::Text);
    assert!(finale.ticker(true));
}

#[test]
fn map30_button_starts_the_cast_with_evil_music() {
    let mut finale = Finale::start(FinaleMission::Doom2, 1, 30);
    finale.take_audio();
    run(&mut finale, COMMERCIAL_SKIP_DELAY + 1, false);
    assert!(!finale.ticker(true));
    assert_eq!(finale.stage(), FinaleStage::Cast);
    assert_eq!(finale.take_audio(), vec![FinaleAudio::Music(MUSIC_EVIL)]);
    let cast = finale.cast();
    assert_eq!(cast.member().name, "ZOMBIEMAN");
    assert_eq!(cast.state, ids::S_POSS_RUN1);
    // Holding the button keeps restarting the cast but not the music.
    let audio = run(&mut finale, 100, true);
    assert_eq!(audio, Vec::new());
    assert_eq!(finale.cast().num, 0);
    assert_eq!(finale.cast().frames, 0);
}

fn cast_finale() -> Finale {
    let mut finale = Finale::start(FinaleMission::Doom2, 1, 30);
    finale.start_cast();
    finale.take_audio();
    finale
}

#[test]
fn zombieman_walks_twelve_frames_then_shoots() {
    let mut finale = cast_finale();
    let mut audio = Vec::new();
    while !finale.cast().attacking {
        assert!(!finale.ticker(false));
        audio.extend(finale.take_audio());
    }
    assert_eq!(audio, Vec::new());
    assert_eq!(finale.cast().state, ids::S_POSS_ATK1);
    assert_eq!(finale.cast().frames, 12);
    // The first attack is the missile; the next one tries melee first.
    assert!(finale.cast().on_melee);
    let mut audio = Vec::new();
    while finale.cast().attacking {
        assert!(!finale.ticker(false));
        audio.extend(finale.take_audio());
    }
    assert_eq!(audio, vec![FinaleAudio::Sfx("DSPISTOL")]);
    assert_eq!(finale.cast().state, ids::S_POSS_RUN1);
    assert_eq!(finale.cast().frames, 0);
}

#[test]
fn imp_alternates_melee_and_missile() {
    let mut finale = cast_finale();
    finale.cast.num = 3;
    finale.cast.state = CAST_ORDER[3].see_state;
    finale.cast.tics = 1;
    let mut attacks = Vec::new();
    for _ in 0..2000 {
        let was = finale.cast().attacking;
        finale.ticker(false);
        if finale.cast().attacking && !was {
            attacks.push(finale.cast().on_melee);
        }
    }
    assert!(attacks.len() >= 4);
    // on_melee flips after every attack.
    for pair in attacks.windows(2) {
        assert_ne!(pair[0], pair[1]);
    }
}

#[test]
fn key_down_kills_the_monster_on_stage() {
    let mut finale = Finale::start(FinaleMission::Doom2, 1, 30);
    assert!(!finale.key_down(), "keys only matter in the cast");
    finale.start_cast();
    finale.take_audio();
    assert!(finale.key_down());
    assert_eq!(finale.take_audio(), vec![FinaleAudio::Sfx("DSPODTH1")]);
    assert!(finale.cast().death);
    assert_eq!(finale.cast().state, ids::S_POSS_DIE1);
    assert!(finale.key_down());
    assert_eq!(finale.take_audio(), Vec::new(), "already dying");

    // The death chain ends on a -1 state; then the shotgun guy walks on.
    let mut audio = Vec::new();
    while finale.cast().num == 0 {
        finale.ticker(false);
        audio.extend(finale.take_audio());
    }
    assert_eq!(audio, vec![FinaleAudio::Sfx("DSPOSIT2")]);
    assert_eq!(finale.cast().member().name, "SHOTGUN GUY");
    assert!(!finale.cast().death);
    assert_eq!(finale.cast().state, ids::S_SPOS_RUN1);
}

#[test]
fn hero_shot_ends_the_attack_at_once() {
    let mut finale = cast_finale();
    finale.cast.num = 16;
    finale.cast.state = ids::S_PLAY_ATK1;
    finale.cast.attacking = true;
    finale.cast.frames = 13;
    finale.cast.tics = 1;
    finale.ticker(false);
    assert!(!finale.cast().attacking);
    assert_eq!(finale.cast().frames, 0);
    assert_eq!(finale.cast().state, ids::S_PLAY_RUN1);
    assert_eq!(finale.take_audio(), Vec::new());
}

#[test]
fn cast_loops_through_every_member_and_wraps() {
    let mut finale = cast_finale();
    let mut seen = Vec::new();
    let mut sounds = Vec::new();
    for tic in 0..200_000u32 {
        if tic % 97 == 0 {
            finale.key_down();
        }
        finale.ticker(false);
        sounds.extend(finale.take_audio());
        let cast = finale.cast();
        assert!(usize::from(cast.state) < crate::tables::states().len());
        assert!(cast.tics >= 0, "state {} tics {}", cast.state, cast.tics);
        if seen.last() != Some(&cast.num) {
            seen.push(cast.num);
        }
        if seen.len() > CAST_ORDER.len() + 1 {
            break;
        }
    }
    let expected: Vec<usize> = (0..CAST_ORDER.len()).chain([0, 1]).collect();
    assert_eq!(seen, expected);
    assert!(sounds.contains(&FinaleAudio::Sfx("DSPLDETH")));
    assert!(sounds.contains(&FinaleAudio::Sfx("DSRLAUNC")));
}

#[test]
fn cast_table_matches_mobjinfo() {
    for member in &CAST_ORDER {
        if member.kind == MobjKind::Player {
            continue;
        }
        let info = &crate::tables::mobjinfo()[member.kind as usize];
        assert_eq!(member.see_state, info.see_state.0, "{}", member.name);
        assert_eq!(member.melee_state, info.melee_state.0, "{}", member.name);
        assert_eq!(
            member.missile_state, info.missile_state.0,
            "{}",
            member.name
        );
        assert_eq!(member.death_state, info.death_state.0, "{}", member.name);
    }
}

#[test]
fn cast_attack_sounds_cover_the_vanilla_hacks() {
    assert_eq!(cast_attack_sound(ids::S_PLAY_ATK1), Some("DSDSHTGN"));
    assert_eq!(cast_attack_sound(ids::S_CPOS_ATK3), Some("DSSHOTGN"));
    assert_eq!(cast_attack_sound(ids::S_FATT_ATK5), Some("DSFIRSHT"));
    assert_eq!(cast_attack_sound(ids::S_BSPI_ATK2), Some("DSPLASMA"));
    assert_eq!(cast_attack_sound(ids::S_PAIN_ATK3), Some("DSSKLATK"));
    assert_eq!(cast_attack_sound(ids::S_POSS_RUN1), None);
}
