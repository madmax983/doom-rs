use super::*;
use crate::mobjinfo::MOBJINFO;
use crate::states::ids;
use doom_types::mobj_kind::MobjKind;

fn parse(text: &str) -> DehPatch {
    DehPatch::parse(text).expect("patch must parse")
}

fn applied(text: &str) -> InfoTables {
    let mut t = InfoTables::vanilla();
    parse(text).apply(&mut t).expect("patch must apply");
    t
}

#[test]
fn atoi_matches_c() {
    assert_eq!(atoi("12"), 12);
    assert_eq!(atoi("  -5"), -5);
    assert_eq!(atoi("+7"), 7);
    assert_eq!(atoi("12abc"), 12);
    assert_eq!(atoi("abc"), 0);
    assert_eq!(atoi(""), 0);
    assert_eq!(to_i32(atoi("99999999999999")), i32::MAX);
    assert_eq!(to_i32(atoi("-99999999999999")), i32::MIN);
}

#[test]
fn thing_n_patches_mobjinfo_n_minus_one_with_every_vanilla_key() {
    // Thing 2 is MT_POSSESSED (vanilla numbering, 1-based).
    let t = applied(
        "Patch File for DeHackEd v3.0\n\
         Doom version = 19\n\
         Patch format = 6\n\
         \n\
         Thing 2 (Trooper)\n\
         ID # = 4000\n\
         Initial frame = 175\n\
         Hit points = 200\n\
         First moving frame = 176\n\
         Alert sound = 37\n\
         Reaction time = 3\n\
         Attack sound = 1\n\
         Injury frame = 187\n\
         Pain chance = 100\n\
         Pain sound = 25\n\
         Close attack frame = 184\n\
         Far attack frame = 184\n\
         Death frame = 189\n\
         Exploding frame = 194\n\
         Death sound = 60\n\
         Speed = 12\n\
         Width = 1310720\n\
         Height = 3670016\n\
         Mass = 400\n\
         Missile damage = 9\n\
         Action sound = 75\n\
         Bits = 4194310\n\
         Respawn frame = 203\n",
    );
    let mi = &t.mobjinfo[MobjKind::Trooper as usize];
    assert_eq!(mi.doomednum, 4000);
    assert_eq!(mi.spawn_state, StateNum(175));
    assert_eq!(mi.spawn_health, 200);
    assert_eq!(mi.see_state, StateNum(176));
    assert_eq!(mi.see_sound, SfxId(37));
    assert_eq!(mi.reaction_time, 3);
    assert_eq!(mi.attack_sound, SfxId(1));
    assert_eq!(mi.pain_state, StateNum(187));
    assert_eq!(mi.pain_chance, 100);
    assert_eq!(mi.pain_sound, SfxId(25));
    assert_eq!(mi.melee_state, StateNum(184));
    assert_eq!(mi.missile_state, StateNum(184));
    assert_eq!(mi.death_state, StateNum(189));
    assert_eq!(mi.xdeath_state, StateNum(194));
    assert_eq!(mi.death_sound, SfxId(60));
    // Raw vanilla units: no shifting.
    assert_eq!(mi.speed, 12);
    assert_eq!(mi.radius, Fixed16_16(20 << 16));
    assert_eq!(mi.height, Fixed16_16(56 << 16));
    assert_eq!(mi.mass, 400);
    assert_eq!(mi.damage, 9);
    assert_eq!(mi.active_sound, SfxId(75));
    assert_eq!(
        mi.flags,
        flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL
    );
    assert_eq!(mi.raise_state, StateNum(203));
    // Nothing else changed.
    assert_eq!(t.mobjinfo[MobjKind::Player as usize], MOBJINFO[0]);
}

#[test]
fn header_lines_are_read() {
    let p = parse("Patch File for DeHackEd v3.0\nDoom version = 19\nPatch format = 6\n");
    assert_eq!(p.doom_version, Some(19));
    assert_eq!(p.patch_format, Some(6));
    assert_eq!(p.warnings, Vec::<String>::new());
}

#[test]
fn keys_and_headers_ignore_case_and_crlf() {
    let t = applied("thing 1\r\nhit POINTS = 250\r\n\r\nFRAME 1\r\nduration = 9\r\n");
    assert_eq!(t.mobjinfo[0].spawn_health, 250);
    assert_eq!(t.states[1].tics, 9);
}

#[test]
fn frame_fields_use_vanilla_units() {
    let t = applied(
        "Frame 174\n\
         Sprite number = 30\n\
         Sprite subnumber = 32771\n\
         Duration = -1\n\
         Next frame = 0\n\
         Unknown 1 = 5\n\
         Unknown 2 = 6\n",
    );
    let st = &t.states[usize::from(ids::S_POSS_STND)];
    assert_eq!(st.sprite, 30);
    // 0x8000 | 3 -> frame D, fullbright.
    assert_eq!(st.frame, 3 | MobjStateEntry::FF_FULLBRIGHT);
    assert_eq!(st.tics, -1);
    assert_eq!(st.next_state, StateNum(0));
}

#[test]
fn pointer_copies_the_original_code_pointer() {
    // Give S_POSS_STND (174) the original pointer of S_POSS_RUN1 (176,
    // A_Chase), after a [CODEPTR] line already changed 176 itself.
    let t = applied(
        "[CODEPTR]\n\
         FRAME 176 = A_Scream\n\
         \n\
         Pointer 64 (Frame 174)\n\
         Codep Frame = 176\n",
    );
    assert_eq!(t.states[174].action, Action::Chase as u8);
    assert_eq!(t.states[176].action, Action::Scream as u8);
}

#[test]
fn bex_codeptr_names_with_or_without_prefix_and_null() {
    let t = applied(
        "[CODEPTR]\n\
         Frame 1 = Chase\n\
         FRAME 2 = a_look\n\
         FRAME 174 = NULL\n",
    );
    assert_eq!(t.states[1].action, Action::Chase as u8);
    assert_eq!(t.states[2].action, Action::Look as u8);
    assert_eq!(t.states[174].action, Action::NoAction as u8);
}

#[test]
fn bad_codeptr_lines_warn() {
    let p = parse("[CODEPTR]\nFRAME 1 = A_NotAThing\nFRAME 9999 = A_Chase\nBOGUS\n");
    assert_eq!(p.ops, Vec::<DehOp>::new());
    assert_eq!(p.warnings.len(), 3);
}

#[test]
fn later_assignments_win() {
    let t = applied("Thing 1\nHit points = 10\nHit points = 20\n\nThing 1\nHit points = 30\n");
    assert_eq!(t.mobjinfo[0].spawn_health, 30);
}

#[test]
fn bits_accept_numbers_and_bex_mnemonics() {
    let t = applied("Thing 1\nBits = SOLID+SHOOTABLE | NOGRAVITY, MISSILE\n");
    assert_eq!(
        t.mobjinfo[0].flags,
        flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_NOGRAVITY | flags::MF_MISSILE
    );
    let t = applied("Thing 1\nBits = 2\n");
    assert_eq!(t.mobjinfo[0].flags, flags::MF_SOLID);
    let p = parse("Thing 1\nBits = SOLID+WINGS\n");
    assert_eq!(p.ops, Vec::<DehOp>::new());
    assert_eq!(p.warnings.len(), 1);
}

#[test]
fn text_sections_read_exact_lengths_across_lines() {
    // CR is dropped, LF counts: 9 characters, then 8.
    let p = parse("Text 9 8\nPISTOL\r\nUZI\nPISTOL\nThing 1\nHit points = 5\n");
    assert_eq!(
        p.ops,
        vec![
            DehOp::Text {
                from: "PISTOL\nUZ".into(),
                to: "I\nPISTOL".into()
            },
            DehOp::Thing {
                index: 0,
                field: ThingField::HitPoints,
                value: 5
            }
        ]
    );
    // Sprite rename: 4 + 4 characters, then the next section.
    let p = parse("Text 4 4\nTROOBOSS\n\nThing 1\nHit points = 5\n");
    assert_eq!(
        p.ops,
        vec![
            DehOp::Text {
                from: "TROO".into(),
                to: "BOSS".into()
            },
            DehOp::Thing {
                index: 0,
                field: ThingField::HitPoints,
                value: 5
            }
        ]
    );
    // Newlines inside the text count as characters.
    let p = parse("Text 3 3\na\nbc\nd\n");
    assert_eq!(
        p.ops,
        vec![DehOp::Text {
            from: "a\nb".into(),
            to: "c\nd".into()
        }]
    );
}

#[test]
fn bad_text_sections_are_errors() {
    assert!(matches!(
        DehPatch::parse("Text 10 10\nshort\n"),
        Err(DehError::BadText { line: 1, .. })
    ));
    assert!(matches!(
        DehPatch::parse("Text 999999 999999\n"),
        Err(DehError::BadText { .. })
    ));
    assert!(matches!(
        DehPatch::parse("Text four 4\nxxxxxxxx\n"),
        Err(DehError::BadText { .. })
    ));
}

#[test]
fn out_of_range_headers_are_errors() {
    for (text, section, number) in [
        ("Thing 0\n", "Thing", -1),
        ("Thing 138\n", "Thing", 137),
        ("Frame 967\n", "Frame", 967),
        ("Frame -1\n", "Frame", -1),
        ("Weapon 9\n", "Weapon", 9),
        ("Ammo 4\n", "Ammo", 4),
        ("Pointer 1 (Frame 2000)\n", "Pointer", 2000),
    ] {
        assert_eq!(
            DehPatch::parse(text),
            Err(DehError::OutOfRange {
                line: 1,
                section,
                number
            }),
            "{text:?}"
        );
    }
    assert!(matches!(
        DehPatch::parse("Thing zombie\n"),
        Err(DehError::BadHeader { line: 1, .. })
    ));
    assert!(matches!(
        DehPatch::parse("Pointer 5 (Frame)\n"),
        Err(DehError::BadHeader { .. })
    ));
}

#[test]
fn out_of_range_values_fail_apply() {
    for (text, field) in [
        ("Thing 1\nInitial frame = 967\n", "Initial frame"),
        ("Thing 1\nAlert sound = 109\n", "Alert sound"),
        ("Thing 1\nDeath frame = -1\n", "Death frame"),
        ("Frame 1\nSprite number = 138\n", "Sprite number"),
        ("Frame 1\nSprite subnumber = 200\n", "Sprite subnumber"),
        ("Frame 1\nDuration = 40000\n", "Duration"),
        ("Frame 1\nNext frame = 967\n", "Next frame"),
    ] {
        let mut t = InfoTables::vanilla();
        let err = parse(text).apply(&mut t).expect_err(text);
        assert!(
            matches!(err, DehError::BadValue { field: f, .. } if f == field),
            "{text:?} -> {err:?}"
        );
    }
}

#[test]
fn unknown_keys_sections_and_stray_text_warn_and_continue() {
    let p = parse(
        "Thing 1\n\
         Wings = 3\n\
         no equals sign\n\
         Hit points = 5\n\
         \n\
         Speed = 3\n\
         [PARS]\n\
         par 1 1 30\n\
         Sprite 3\n\
         Offset = 5\n",
    );
    assert_eq!(
        p.ops,
        vec![DehOp::Thing {
            index: 0,
            field: ThingField::HitPoints,
            value: 5
        }]
    );
    assert_eq!(p.warnings.len(), 5, "{:?}", p.warnings);
}

#[test]
fn a_blank_line_ends_a_section() {
    let p = parse("Thing 1\nHit points = 5\n\nMass = 3\n");
    assert_eq!(p.ops.len(), 1);
    assert_eq!(p.warnings.len(), 1);
}

#[test]
fn comments_are_skipped() {
    let p = parse("# a comment\nThing 1\n# inside\nHit points = 5\n");
    assert_eq!(p.ops.len(), 1);
    assert_eq!(p.warnings, Vec::<String>::new());
}

#[test]
fn weapon_ammo_misc_strings_and_cheats_all_apply() {
    let p = parse(
        "Weapon 1 (Pistol)\n\
         Ammo type = 0\n\
         Deselect frame = 10\n\
         Select frame = 11\n\
         Bobbing frame = 12\n\
         Shooting frame = 13\n\
         Firing frame = 14\n\
         \n\
         Ammo 0 (Bullets)\n\
         Max ammo = 400\n\
         Per ammo = 20\n\
         \n\
         Misc 0\n\
         Initial Health = 150\n\
         BFG Cells/Shot = 30\n\
         Monsters Infight = 202\n\
         \n\
         Cheat 0\n\
         God mode = iddqd\n\
         \n\
         Sound 1\n\
         Zero/One = 0\n\
         \n\
         [STRINGS]\n\
         GOTARMOR = You got the \\\n\
           armor!\n\
         HUSTR_E1M1 = E1M1: Start\\n\n",
    );
    assert_eq!(p.warnings, Vec::<String>::new());
    assert!(p.ops.contains(&DehOp::Weapon {
        index: 1,
        field: WeaponField::DeselectFrame,
        value: 10
    }));
    assert!(p.ops.contains(&DehOp::Ammo {
        index: 0,
        field: AmmoField::PerAmmo,
        value: 20
    }));
    assert!(p.ops.contains(&DehOp::Misc {
        field: MiscField::MonstersInfight,
        value: 202
    }));
    assert!(p.ops.contains(&DehOp::Cheat {
        cheat: CheatId::God,
        sequence: b"iddqd".to_vec()
    }));
    assert!(p.ops.contains(&DehOp::BexString {
        mnemonic: "GOTARMOR".into(),
        value: "You got the armor!".into()
    }));
    assert!(p.ops.contains(&DehOp::BexString {
        mnemonic: "HUSTR_E1M1".into(),
        value: "E1M1: Start\n".into()
    }));

    let mut t = InfoTables::vanilla();
    let report = p.apply(&mut t).expect("apply");
    assert_eq!(report.applied, 14);
    assert_eq!(report.not_applied, Vec::new());
    assert_eq!(
        t.strings.get(crate::strings::GOTARMOR).map(String::as_str),
        Some("You got the armor!")
    );
    assert_eq!(
        t.strings.get("E1M1: Hangar").map(String::as_str),
        Some("E1M1: Start\n")
    );
    // Chocolate Doom's (famously swapped) names: "Deselect frame" is the
    // up state and "Select frame" the down state.
    let w = t.weapons[1];
    assert_eq!(w.ammo, 0);
    assert_eq!(w.upstate, StateNum(10));
    assert_eq!(w.downstate, StateNum(11));
    assert_eq!(w.readystate, StateNum(12));
    assert_eq!(w.atkstate, StateNum(13));
    assert_eq!(w.flashstate, StateNum(14));
    assert_eq!(t.max_ammo[0], 400);
    assert_eq!(t.clip_ammo[0], 20);
    assert_eq!(t.misc.initial_health, 150);
    assert_eq!(t.misc.bfg_cells_per_shot, 30);
    assert!(t.misc.species_infighting);
}

#[test]
fn string_continuation_at_end_of_file() {
    let p = parse("[STRINGS]\nA = one \\\n");
    assert_eq!(
        p.ops,
        vec![DehOp::BexString {
            mnemonic: "A".into(),
            value: "one ".into()
        }]
    );
}

#[test]
fn report_counts_applied_ops() {
    let mut t = InfoTables::vanilla();
    let report = parse("Thing 1\nHit points = 5\nMass = 7\n\nFrame 3\nDuration = 2\n")
        .apply(&mut t)
        .expect("apply");
    assert_eq!(report.applied, 3);
    assert_eq!(report.not_applied, Vec::new());
}

#[test]
fn field_and_section_names() {
    assert_eq!(ThingField::MissileDamage.key(), "Missile damage");
    assert_eq!(FrameField::NextFrame.key(), "Next frame");
    let op = DehOp::Text {
        from: String::new(),
        to: String::new(),
    };
    assert_eq!(op.section(), "Text");
    let cheat = DehOp::Cheat {
        cheat: CheatId::God,
        sequence: Vec::new(),
    };
    assert_eq!(cheat.section(), "Cheat");
}

#[test]
fn patched_tables_still_validate() {
    let t = applied("Thing 1\nInitial frame = 966\n\nFrame 966\nNext frame = 1\n");
    assert_eq!(t.validate(), Ok(()));
}

#[test]
fn weapon_ammo_type_must_be_a_vanilla_reachable_slot() {
    let mut t = InfoTables::vanilla();
    let ok = parse("Weapon 2 (Shotgun)\nAmmo type = 7\n");
    ok.apply(&mut t).expect("7 reads maxammo[3] in vanilla");
    assert_eq!(t.weapons[2].ammo, 7);
    for bad in ["Ammo type = 8", "Ammo type = -1"] {
        let p = parse(&format!("Weapon 2 (Shotgun)\n{bad}\n"));
        assert!(
            matches!(
                p.apply(&mut InfoTables::vanilla()),
                Err(DehError::BadValue { what: "Weapon", .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn weapon_frames_must_name_a_state() {
    let p = parse("Weapon 0 (Fist)\nFiring frame = 967\n");
    assert!(matches!(
        p.apply(&mut InfoTables::vanilla()),
        Err(DehError::BadValue {
            what: "Weapon",
            field: "Firing frame",
            ..
        })
    ));
}

#[test]
fn ammo_section_sets_max_and_clip() {
    let mut t = InfoTables::vanilla();
    parse("Ammo 3 (Rockets)\nMax ammo = 99\nPer ammo = 3\n")
        .apply(&mut t)
        .expect("apply");
    assert_eq!(t.max_ammo[3], 99);
    assert_eq!(t.clip_ammo[3], 3);
}

#[test]
fn monsters_infight_only_understands_202_and_221() {
    let mut t = InfoTables::vanilla();
    parse("Misc 0\nMonsters Infight = 202\n")
        .apply(&mut t)
        .expect("on");
    assert!(t.misc.species_infighting);
    parse("Misc 0\nMonsters Infight = 5\n")
        .apply(&mut t)
        .expect("ignored");
    assert!(t.misc.species_infighting);
    parse("Misc 0\nMonsters Infight = 221\n")
        .apply(&mut t)
        .expect("off");
    assert!(!t.misc.species_infighting);
}

#[test]
fn misc_values_are_plain_assignments() {
    let mut t = InfoTables::vanilla();
    parse(
        "Misc 0\nMax Health = 300\nMax Armor = 250\nGreen Armor Class = 3\n\
         Blue Armor Class = 4\nMax Soulsphere = 333\nSoulsphere Health = 50\n\
         Megasphere Health = 222\nGod Mode Health = 999\nIDFA Armor = 123\n\
         IDFA Armor Class = 1\nIDKFA Armor = 321\nIDKFA Armor Class = 1\n\
         Initial Bullets = 0\n",
    )
    .apply(&mut t)
    .expect("apply");
    let m = t.misc;
    assert_eq!(
        (
            m.max_health,
            m.max_armor,
            m.green_armor_class,
            m.blue_armor_class
        ),
        (300, 250, 3, 4)
    );
    assert_eq!(
        (m.max_soulsphere, m.soulsphere_health, m.megasphere_health),
        (333, 50, 222)
    );
    assert_eq!(m.god_mode_health, 999);
    assert_eq!((m.idfa_armor, m.idfa_armor_class), (123, 1));
    assert_eq!((m.idkfa_armor, m.idkfa_armor_class), (321, 1));
    assert_eq!(m.initial_bullets, 0);
}

#[test]
fn frame_unknown_fields_set_misc1_and_misc2() {
    let mut t = InfoTables::vanilla();
    parse("Frame 10\nUnknown 1 = 5\nUnknown 2 = -40\n")
        .apply(&mut t)
        .expect("apply");
    assert_eq!((t.states[10].misc1, t.states[10].misc2), (5, -40));
}

#[test]
fn text_replacements_fill_the_string_table_and_the_last_one_wins() {
    let mut t = InfoTables::vanilla();
    let report = parse("Text 4 4\nTROOBOSS\nText 6 6\npistolshotgn\nText 4 4\nTROOSARG\n")
        .apply(&mut t)
        .expect("apply");
    assert_eq!(report.applied, 3);
    assert_eq!(t.strings.get("TROO").map(String::as_str), Some("SARG"));
    assert_eq!(t.strings.get("pistol").map(String::as_str), Some("shotgn"));
    assert_eq!(t.strings.len(), 2);
}

#[test]
fn text_replacements_obey_the_doom_exe_length_limit() {
    // "TROO" sits in an 8-byte slot: up to 7 characters fit, 8 do not.
    assert_eq!(parse("Text 4 7\nTROOABCDEFG\n").ops.len(), 1);
    assert!(matches!(
        DehPatch::parse("Text 4 8\nTROOABCDEFGH\n"),
        Err(DehError::BadText { line: 1, .. })
    ));
    // A 3-character string has a 4-byte slot: no room to grow.
    assert_eq!(parse("Text 3 3\nabcxyz\n").ops.len(), 1);
    assert!(matches!(
        DehPatch::parse("Text 3 4\nabcwxyz\n"),
        Err(DehError::BadText { .. })
    ));
}

#[test]
fn allow_long_strings_comment_lifts_the_limit_for_later_text() {
    // Too late: the comment must come first, as Chocolate reads in order.
    assert!(DehPatch::parse("Text 4 8\nTROOABCDEFGH\n# *allow-long-strings*\n").is_err());
    let p = parse("# *allow-long-strings*\nText 4 8\nTROOABCDEFGH\n");
    assert!(p.allow_long_strings);
    assert_eq!(
        p.ops,
        vec![DehOp::Text {
            from: "TROO".into(),
            to: "ABCDEFGH".into()
        }]
    );
}

#[test]
fn bex_mnemonics_are_case_sensitive_and_unknown_ones_are_skipped() {
    let mut t = InfoTables::vanilla();
    let report = parse("[STRINGS]\ngotarmor = lower\nNOSUCHTHING = x\nGOTMEGA = Mega!\n")
        .apply(&mut t)
        .expect("apply");
    assert_eq!(report.applied, 1);
    assert_eq!(report.not_applied, vec![("[STRINGS]", 2)]);
    assert_eq!(
        t.strings.get(crate::strings::GOTMEGA).map(String::as_str),
        Some("Mega!")
    );
    assert!(!t.strings.contains_key(crate::strings::GOTARMOR));
}

#[test]
fn bex_string_table_matches_chocolate_doom() {
    use crate::strings::BEX_STRINGS;
    assert_eq!(BEX_STRINGS.len(), 290);
    assert_eq!(BEX_STRINGS[0], ("D_DEVSTR", "Development mode ON.\n"));
    assert!(BEX_STRINGS.contains(&("HUSTR_E1M1", "E1M1: Hangar")));
    assert!(BEX_STRINGS.contains(&("BGFLATE1", "FLOOR4_8")));
    let mut names: Vec<_> = BEX_STRINGS.iter().map(|(m, _)| *m).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), BEX_STRINGS.len(), "mnemonics are unique");
}

#[test]
fn cheat_lines_follow_chocolate_doom() {
    let p = parse(
        "Cheat 0\n\
         god MODE = xyzzy\n\
         Ammo & Keys = abcdefgh\n\
         Level Warp = wp\n\
         Chainsaw = saw\u{ff}junk\n\
         Nonsense = x\n",
    );
    assert_eq!(p.warnings.len(), 2, "{:?}", p.warnings);
    assert!(p.warnings[0].contains("longer than supported"));
    assert!(p.warnings[1].contains("unknown cheat"));
    assert_eq!(
        p.ops,
        vec![
            DehOp::Cheat {
                cheat: CheatId::God,
                sequence: b"xyzzy".to_vec()
            },
            // "idkfa" is five characters: the rest is cut.
            DehOp::Cheat {
                cheat: CheatId::AmmoAndKeys,
                sequence: b"abcde".to_vec()
            },
            DehOp::Cheat {
                cheat: CheatId::LevelWarp,
                sequence: b"wp".to_vec()
            },
            // 0xff ends the value.
            DehOp::Cheat {
                cheat: CheatId::Choppers,
                sequence: b"saw".to_vec()
            },
        ]
    );
    let mut t = InfoTables::vanilla();
    let report = p.apply(&mut t).expect("apply");
    assert_eq!(report.applied, 4);
    assert_eq!(t.cheats[CheatId::God.index()], b"xyzzy");
    assert_eq!(t.cheats[CheatId::Ammo.index()], b"idfa");
}

#[test]
fn allow_long_cheats_lifts_the_vanilla_length_but_not_max_cheat_len() {
    let p = parse("# *allow-long-cheats*\nCheat 0\nGod mode = abcdefghij\n");
    assert!(p.allow_long_cheats);
    assert_eq!(
        p.ops,
        vec![DehOp::Cheat {
            cheat: CheatId::God,
            sequence: b"abcdefghij".to_vec()
        }]
    );
    // 23 characters plus `idclev`'s two parameters reach MAX_CHEAT_LEN.
    assert!(matches!(
        DehPatch::parse("# *allow-long-cheats*\nCheat 0\nLevel Warp = abcdefghijklmnopqrstuvw\n"),
        Err(DehError::CheatTooLong { line: 3 })
    ));
    assert!(
        DehPatch::parse("# *allow-long-cheats*\nCheat 0\nLevel Warp = abcdefghijklmnopqrstuv\n")
            .is_ok()
    );
}
