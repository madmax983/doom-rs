//! Switch texture handling and key checking for linedef activation.
//!
//! Manages:
//! - Flipping the switch texture of a used or shot line
//!   (`P_ChangeSwitchTexture`), and flipping a repeatable one back
//!   (`P_StartButton`, `P_UpdateSpecials`).
//! - Clearing linedef specials after one-shot triggers fire.
//! - Key possession checks for locked doors.

use doom_map::{Level, Sidedef};
use doom_types::sfx::SfxId;

use crate::prelude::*;
use crate::sound_prop::{SectorId, SoundRequest, queue_sound};
use crate::state::{Edition, GameState};

// ---------------------------------------------------------------------------
// Key types
// ---------------------------------------------------------------------------

/// The six key types in Doom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyType {
    /// Blue keycard.
    BlueCard,
    /// Red keycard.
    RedCard,
    /// Yellow keycard.
    YellowCard,
    /// Blue skull key.
    BlueSkull,
    /// Red skull key.
    RedSkull,
    /// Yellow skull key.
    YellowSkull,
}

impl KeyType {
    /// Convert to the player key bitmask constant.
    #[must_use]
    pub const fn to_bitmask(self) -> u8 {
        match self {
            Self::BlueCard => crate::player::KEY_BLUE_CARD,
            Self::RedCard => crate::player::KEY_RED_CARD,
            Self::YellowCard => crate::player::KEY_YELLOW_CARD,
            Self::BlueSkull => crate::player::KEY_BLUE_SKULL,
            Self::RedSkull => crate::player::KEY_RED_SKULL,
            Self::YellowSkull => crate::player::KEY_YELLOW_SKULL,
        }
    }

    /// Return all six key types.
    #[must_use]
    pub const fn all() -> [Self; 6] {
        [
            Self::BlueCard,
            Self::RedCard,
            Self::YellowCard,
            Self::BlueSkull,
            Self::RedSkull,
            Self::YellowSkull,
        ]
    }
}

// ---------------------------------------------------------------------------
// Key checking
// ---------------------------------------------------------------------------

/// Check if the player has the required key.
#[must_use]
pub const fn player_has_key(gs: &GameState, key: KeyType) -> bool {
    gs.player.has_key(key.to_bitmask())
}

// ---------------------------------------------------------------------------
// Switch textures and buttons
// ---------------------------------------------------------------------------

/// Vanilla `alphSwitchList`: `(SW1xxx, SW2xxx, episode)`.
///
/// `episode` is the release that brought the pair: 1 shareware, 2 registered,
/// 3 Doom II. `P_InitSwitchList` leaves out the pairs of later releases.
pub const SWITCH_PAIRS: [([u8; 8], [u8; 8], u8); 40] = [
    // Shareware.
    (*b"SW1BRCOM", *b"SW2BRCOM", 1),
    (*b"SW1BRN1\0", *b"SW2BRN1\0", 1),
    (*b"SW1BRN2\0", *b"SW2BRN2\0", 1),
    (*b"SW1BRNGN", *b"SW2BRNGN", 1),
    (*b"SW1BROWN", *b"SW2BROWN", 1),
    (*b"SW1COMM\0", *b"SW2COMM\0", 1),
    (*b"SW1COMP\0", *b"SW2COMP\0", 1),
    (*b"SW1DIRT\0", *b"SW2DIRT\0", 1),
    (*b"SW1EXIT\0", *b"SW2EXIT\0", 1),
    (*b"SW1GRAY\0", *b"SW2GRAY\0", 1),
    (*b"SW1GRAY1", *b"SW2GRAY1", 1),
    (*b"SW1METAL", *b"SW2METAL", 1),
    (*b"SW1PIPE\0", *b"SW2PIPE\0", 1),
    (*b"SW1SLAD\0", *b"SW2SLAD\0", 1),
    (*b"SW1STARG", *b"SW2STARG", 1),
    (*b"SW1STON1", *b"SW2STON1", 1),
    (*b"SW1STON2", *b"SW2STON2", 1),
    (*b"SW1STONE", *b"SW2STONE", 1),
    (*b"SW1STRTN", *b"SW2STRTN", 1),
    // Registered and The Ultimate Doom.
    (*b"SW1BLUE\0", *b"SW2BLUE\0", 2),
    (*b"SW1CMT\0\0", *b"SW2CMT\0\0", 2),
    (*b"SW1GARG\0", *b"SW2GARG\0", 2),
    (*b"SW1GSTON", *b"SW2GSTON", 2),
    (*b"SW1HOT\0\0", *b"SW2HOT\0\0", 2),
    (*b"SW1LION\0", *b"SW2LION\0", 2),
    (*b"SW1SATYR", *b"SW2SATYR", 2),
    (*b"SW1SKIN\0", *b"SW2SKIN\0", 2),
    (*b"SW1VINE\0", *b"SW2VINE\0", 2),
    (*b"SW1WOOD\0", *b"SW2WOOD\0", 2),
    // Doom II.
    (*b"SW1PANEL", *b"SW2PANEL", 3),
    (*b"SW1ROCK\0", *b"SW2ROCK\0", 3),
    (*b"SW1MET2\0", *b"SW2MET2\0", 3),
    (*b"SW1WDMET", *b"SW2WDMET", 3),
    (*b"SW1BRIK\0", *b"SW2BRIK\0", 3),
    (*b"SW1MOD1\0", *b"SW2MOD1\0", 3),
    (*b"SW1ZIM\0\0", *b"SW2ZIM\0\0", 3),
    (*b"SW1STON6", *b"SW2STON6", 3),
    (*b"SW1TEK\0\0", *b"SW2TEK\0\0", 3),
    (*b"SW1MARB\0", *b"SW2MARB\0", 3),
    (*b"SW1SKULL", *b"SW2SKULL", 3),
];

/// `BUTTONTIME`: a repeatable switch flips back after one second.
pub const BUTTONTIME: i32 = 35;

/// `bwhere_e`: which texture of the front side holds the switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTexture {
    /// The upper texture.
    Top,
    /// The middle texture.
    Middle,
    /// The lower texture.
    Bottom,
}

impl ButtonTexture {
    const fn of(self, side: &mut Sidedef) -> &mut [u8; 8] {
        match self {
            Self::Top => &mut side.upper_texture,
            Self::Middle => &mut side.middle_texture,
            Self::Bottom => &mut side.lower_texture,
        }
    }
}

/// Vanilla `button_t`: a repeatable switch that is pressed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// The line in `level.linedefs`.
    pub line: usize,
    /// Where the switch texture is.
    pub place: ButtonTexture,
    /// The texture to put back.
    pub texture: [u8; 8],
    /// Tics left.
    pub timer: i32,
}

/// Whether two texture names are the same to `R_TextureNumForName`: case and
/// anything after a NUL do not count.
fn same_texture(a: [u8; 8], b: [u8; 8]) -> bool {
    let name = |t: [u8; 8]| t.iter().position(|&c| c == 0).unwrap_or(t.len());
    a[..name(a)].eq_ignore_ascii_case(&b[..name(b)])
}

/// The switch texture on `side`: where it is, its name, and its opposite.
///
/// Vanilla walks `switchlist` and tests all three textures against each
/// entry, so with two switches on one side the earlier entry wins.
fn find_switch(side: &Sidedef, edition: Edition) -> Option<(ButtonTexture, [u8; 8], [u8; 8])> {
    let episode = match edition {
        Edition::Shareware => 1,
        Edition::Registered | Edition::Retail => 2,
        Edition::Commercial => 3,
    };
    SWITCH_PAIRS
        .iter()
        .filter(|(_, _, since)| *since <= episode)
        .flat_map(|&(off, on, _)| [(off, on), (on, off)])
        .find_map(|(name, opposite)| {
            [
                (ButtonTexture::Top, side.upper_texture),
                (ButtonTexture::Middle, side.middle_texture),
                (ButtonTexture::Bottom, side.lower_texture),
            ]
            .into_iter()
            .find(|(_, texture)| same_texture(*texture, name))
            .map(|(place, _)| (place, name, opposite))
        })
}

/// Vanilla `P_ChangeSwitchTexture(line, useAgain)`: flip the switch on the
/// front side of `line` with a click, and with `use_again` start the button
/// that flips it back after [`BUTTONTIME`].
///
/// Does nothing on a line without a switch texture. The caller clears the
/// special of a line that works once. Vanilla clears it before it looks for
/// line 11, so its exit switch sound (`swtchx`) never plays.
pub fn change_switch_texture(gs: &mut GameState, level: &mut Level, line: usize, use_again: bool) {
    let Some(side) = level
        .linedefs
        .get(line)
        .and_then(|ld| level.sidedefs.get_mut(usize::from(ld.right_sidedef)))
    else {
        return;
    };
    let Some((place, texture, opposite)) = find_switch(side, gs.edition) else {
        return;
    };
    *place.of(side) = opposite;
    queue_sound(gs, click_sound(gs, level));
    if use_again {
        start_button(
            &mut gs.movers.buttons,
            Button {
                line,
                place,
                texture,
                timer: BUTTONTIME,
            },
        );
    }
}

/// `S_StartSound(buttonlist->soundorg, sfx_swtchn)`: whichever switch is
/// pressed, vanilla passes the sound origin of the *first* button slot. That
/// is null, so heard at full volume, unless a switch there is still pressed in.
fn click_sound(gs: &GameState, level: &Level) -> SoundRequest {
    gs.movers
        .buttons
        .first()
        .and_then(Option::as_ref)
        .and_then(|button| level.linedefs.get(button.line))
        .and_then(|ld| level.sidedefs.get(usize::from(ld.right_sidedef)))
        .map_or(SoundRequest::GlobalSfx(SfxId::SWTCHN), |side| {
            let sector = usize::from(side.sector);
            let (x, y) = crate::specials::sector_sound_origin(level, sector);
            SoundRequest::SectorSfx(SfxId::SWTCHN, SectorId::from_index(sector), x, y)
        })
}

/// Vanilla `P_StartButton`: remember `button` in the first free slot, unless
/// its line is already pressed in.
///
/// Vanilla stops with an error past `MAXBUTTONS` (16); here the list grows.
fn start_button(buttons: &mut Vec<Option<Button>>, button: Button) {
    if buttons.iter().flatten().any(|b| b.line == button.line) {
        return;
    }
    match buttons.iter_mut().find(|slot| slot.is_none()) {
        Some(slot) => *slot = Some(button),
        None => buttons.push(Some(button)),
    }
}

/// The "DO BUTTONS" part of vanilla `P_UpdateSpecials`: count the pressed
/// buttons down and flip back those that run out. Runs after the thinkers.
pub fn tick_buttons(gs: &mut GameState, level: &mut Level) {
    for slot in 0..gs.movers.buttons.len() {
        let Some(button) = &mut gs.movers.buttons[slot] else {
            continue;
        };
        button.timer -= 1;
        if button.timer > 0 {
            continue;
        }
        if let Some(side) = level
            .linedefs
            .get(button.line)
            .and_then(|ld| level.sidedefs.get_mut(usize::from(ld.right_sidedef)))
        {
            *button.place.of(side) = button.texture;
        }
        gs.movers.buttons[slot] = None;
        queue_sound(gs, SoundRequest::ButtonRelease(slot));
    }
}

/// Clear a linedef's special after a once-trigger activates.
pub fn clear_linedef_special(level: &mut doom_map::Level, linedef_index: usize) {
    if let Some(ld) = level.linedefs.get_mut(linedef_index) {
        ld.special = 0;
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobj::Mobj;
    use crate::state::GameState;
    use doom_types::mobj_kind::MobjKind;
    use doom_types::{Bam, Fixed16_16};

    fn make_gs_with_player() -> GameState {
        let mut gs = GameState::new("TEST");
        let mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        let handle = gs.mobjslab.alloc(mo);
        gs.player.handle = handle;
        gs
    }

    // -----------------------------------------------------------------------
    // Tests: player_has_key
    // -----------------------------------------------------------------------

    #[test]
    fn player_has_blue_card() {
        let mut gs = make_gs_with_player();
        gs.player.give_key(crate::player::KEY_BLUE_CARD);
        assert!(player_has_key(&gs, KeyType::BlueCard));
    }

    #[test]
    fn player_missing_red_card() {
        let gs = make_gs_with_player();
        assert!(!player_has_key(&gs, KeyType::RedCard));
    }

    #[test]
    fn player_has_yellow_card() {
        let mut gs = make_gs_with_player();
        gs.player.give_key(crate::player::KEY_YELLOW_CARD);
        assert!(player_has_key(&gs, KeyType::YellowCard));
    }

    #[test]
    fn player_has_blue_skull() {
        let mut gs = make_gs_with_player();
        gs.player.give_key(crate::player::KEY_BLUE_SKULL);
        assert!(player_has_key(&gs, KeyType::BlueSkull));
    }

    #[test]
    fn player_has_red_skull() {
        let mut gs = make_gs_with_player();
        gs.player.give_key(crate::player::KEY_RED_SKULL);
        assert!(player_has_key(&gs, KeyType::RedSkull));
    }

    #[test]
    fn player_has_yellow_skull() {
        let mut gs = make_gs_with_player();
        gs.player.give_key(crate::player::KEY_YELLOW_SKULL);
        assert!(player_has_key(&gs, KeyType::YellowSkull));
    }

    #[test]
    fn all_six_key_types_work() {
        let mut gs = make_gs_with_player();
        for key in KeyType::all() {
            assert!(
                !player_has_key(&gs, key),
                "{key:?} should not be held initially"
            );
            gs.player.give_key(key.to_bitmask());
            assert!(
                player_has_key(&gs, key),
                "{key:?} should be held after giving"
            );
        }
    }

    #[test]
    fn key_type_to_bitmask_distinct() {
        let masks: Vec<u8> = KeyType::all().iter().map(|k| k.to_bitmask()).collect();
        // All masks should be distinct and non-zero.
        for &m in &masks {
            assert_ne!(m, 0);
        }
        for i in 0..masks.len() {
            for j in (i + 1)..masks.len() {
                assert_ne!(masks[i], masks[j], "bitmasks must be distinct");
            }
        }
    }

    // -----------------------------------------------------------------------
    // Tests: change_switch_texture, tick_buttons
    // -----------------------------------------------------------------------

    fn make_switch_level(middle_tex: [u8; 8]) -> doom_map::Level {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let blockmap = doom_map::Blockmap::parse_lump(&bm_data).expect("value must exist in test");

        let reject = doom_map::Reject::parse_lump(&[0u8], 1).expect("value must exist in test");
        doom_map::Level {
            name: "TEST".to_string(),
            things: vec![],
            linedefs: vec![doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0,
                special: 29,
                tag: 0,
                right_sidedef: 0,
                left_sidedef: doom_map::SIDEDEF_NONE,
            }],
            sidedefs: vec![doom_map::Sidedef {
                x_offset: 0,
                y_offset: 0,
                upper_texture: *b"\0\0\0\0\0\0\0\0",
                lower_texture: *b"\0\0\0\0\0\0\0\0",
                middle_texture: middle_tex,
                sector: 0,
            }],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: 0 },
                doom_map::Vertex { x: 64, y: 0 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![doom_map::Sector {
                floor_height: doom_types::Fixed16_16::from_int(0),
                ceil_height: doom_types::Fixed16_16::from_int(128),
                floor_flat: *b"FLAT1\0\0\0",
                ceil_flat: *b"FLAT2\0\0\0",
                light_level: 192,
                special: 0,
                tag: 0,
            }],
            reject,
            blockmap,
        }
    }

    /// A game with the player at the map origin, next to the switch.
    fn game(edition: Edition) -> GameState {
        let mut gs = make_gs_with_player();
        gs.edition = edition;
        gs
    }

    fn middle(level: &Level) -> [u8; 8] {
        level.sidedefs[0].middle_texture
    }

    fn sounds(gs: &mut GameState) -> Vec<SoundRequest> {
        core::mem::take(&mut gs.sound.sound_queue)
    }

    const CLICK: SoundRequest = SoundRequest::GlobalSfx(SfxId::SWTCHN);

    #[test]
    fn every_pair_flips_both_ways() {
        for (off, on, _) in &SWITCH_PAIRS {
            let mut gs = game(Edition::Commercial);
            let mut level = make_switch_level(*off);
            change_switch_texture(&mut gs, &mut level, 0, false);
            assert_eq!(middle(&level), *on);
            change_switch_texture(&mut gs, &mut level, 0, false);
            assert_eq!(middle(&level), *off);
            assert_eq!(sounds(&mut gs), vec![CLICK, CLICK]);
            assert_eq!(gs.movers.buttons, Vec::new());
        }
    }

    #[test]
    fn a_plain_wall_does_not_click() {
        let mut gs = game(Edition::Commercial);
        let mut level = make_switch_level(*b"STARTAN3");
        change_switch_texture(&mut gs, &mut level, 0, true);
        change_switch_texture(&mut gs, &mut level, 9, true); // no such line
        assert_eq!(middle(&level), *b"STARTAN3");
        assert_eq!(sounds(&mut gs), Vec::new());
        assert_eq!(gs.movers.buttons, Vec::new());
    }

    /// `P_InitSwitchList` knows only the switches of the running release.
    #[test]
    fn later_releases_add_switches() {
        let flips = |edition, texture| {
            let mut level = make_switch_level(texture);
            change_switch_texture(&mut game(edition), &mut level, 0, false);
            middle(&level) != texture
        };
        for (edition, registered, doom2) in [
            (Edition::Shareware, false, false),
            (Edition::Registered, true, false),
            (Edition::Retail, true, false),
            (Edition::Commercial, true, true),
        ] {
            assert!(flips(edition, *b"SW1EXIT\0"));
            assert_eq!(flips(edition, *b"SW1GARG\0"), registered, "{edition:?}");
            assert_eq!(flips(edition, *b"SW1SKULL"), doom2, "{edition:?}");
        }
    }

    /// Texture names compare as `R_TextureNumForName` compares them.
    #[test]
    fn case_and_bytes_after_the_name_do_not_count() {
        let mut level = make_switch_level(*b"sw1exit\0");
        change_switch_texture(&mut game(Edition::Shareware), &mut level, 0, false);
        assert_eq!(middle(&level), *b"SW2EXIT\0");
        let mut level = make_switch_level(*b"SW1PIPE\0");
        level.sidedefs[0].upper_texture = *b"SW1CMT\0X";
        change_switch_texture(&mut game(Edition::Commercial), &mut level, 0, false);
        assert_eq!(middle(&level), *b"SW2PIPE\0");
    }

    /// With two switches on one side the earlier `switchlist` entry flips,
    /// whichever texture it is on; for the same entry the upper one goes first.
    #[test]
    fn the_earlier_list_entry_wins() {
        let mut gs = game(Edition::Shareware);
        let mut level = make_switch_level(*b"SW1STRTN");
        level.sidedefs[0].lower_texture = *b"SW1BRCOM";
        change_switch_texture(&mut gs, &mut level, 0, false);
        assert_eq!(middle(&level), *b"SW1STRTN");
        assert_eq!(level.sidedefs[0].lower_texture, *b"SW2BRCOM");
        let mut level = make_switch_level(*b"SW1EXIT\0");
        level.sidedefs[0].upper_texture = *b"SW1EXIT\0";
        change_switch_texture(&mut gs, &mut level, 0, false);
        assert_eq!(level.sidedefs[0].upper_texture, *b"SW2EXIT\0");
        assert_eq!(middle(&level), *b"SW1EXIT\0");
    }

    /// The button flips back on the 35th `P_UpdateSpecials`, and its click
    /// comes from the map origin.
    #[test]
    fn a_button_pops_back_after_a_second() {
        for place in [
            ButtonTexture::Top,
            ButtonTexture::Middle,
            ButtonTexture::Bottom,
        ] {
            let mut gs = game(Edition::Shareware);
            let mut level = make_switch_level(*b"STARTAN3");
            *place.of(&mut level.sidedefs[0]) = *b"SW1EXIT\0";
            change_switch_texture(&mut gs, &mut level, 0, true);
            assert_eq!(sounds(&mut gs), vec![CLICK]);
            for _ in 0..BUTTONTIME - 1 {
                tick_buttons(&mut gs, &mut level);
            }
            assert_eq!(*place.of(&mut level.sidedefs[0]), *b"SW2EXIT\0");
            assert_eq!(sounds(&mut gs), Vec::new());
            tick_buttons(&mut gs, &mut level);
            assert_eq!(*place.of(&mut level.sidedefs[0]), *b"SW1EXIT\0");
            assert_eq!(sounds(&mut gs), vec![SoundRequest::ButtonRelease(0)]);
            tick_buttons(&mut gs, &mut level);
            assert_eq!(sounds(&mut gs), Vec::new());
        }
    }

    /// Pressing a switch that is in flips it out at once. The first press's
    /// timer keeps running and writes the same texture again.
    #[test]
    fn a_second_press_does_not_restart_the_button() {
        let mut gs = game(Edition::Shareware);
        let mut level = make_switch_level(*b"SW1EXIT\0");
        change_switch_texture(&mut gs, &mut level, 0, true);
        for _ in 0..10 {
            tick_buttons(&mut gs, &mut level);
        }
        sounds(&mut gs);
        change_switch_texture(&mut gs, &mut level, 0, true);
        assert_eq!(middle(&level), *b"SW1EXIT\0");
        // Slot 0 is taken, so this click comes from the switch's sector.
        assert!(matches!(
            sounds(&mut gs)[..],
            [SoundRequest::SectorSfx(SfxId::SWTCHN, SectorId(0), ..)]
        ));
        assert_eq!(gs.movers.buttons.iter().flatten().count(), 1);
        for _ in 0..25 {
            tick_buttons(&mut gs, &mut level);
        }
        assert_eq!(middle(&level), *b"SW1EXIT\0");
        assert_eq!(gs.movers.buttons, vec![None]);
    }

    #[test]
    fn a_free_slot_is_used_before_a_new_one() {
        let button = |line| Button {
            line,
            place: ButtonTexture::Middle,
            texture: *b"SW1EXIT\0",
            timer: BUTTONTIME,
        };
        let mut buttons = vec![Some(button(1)), None, Some(button(2))];
        start_button(&mut buttons, button(2)); // already pressed in
        assert_eq!(buttons[1], None);
        start_button(&mut buttons, button(3));
        start_button(&mut buttons, button(4));
        let lines: Vec<_> = buttons.iter().flatten().map(|b| b.line).collect();
        assert_eq!(lines, [1, 3, 2, 4]);
    }

    // -----------------------------------------------------------------------
    // Tests: clear_linedef_special
    // -----------------------------------------------------------------------

    #[test]
    fn clear_linedef_special_zeroes_out() {
        let mut level = make_switch_level(*b"SW1EXIT\0");
        assert_ne!(level.linedefs[0].special, 0);
        clear_linedef_special(&mut level, 0);
        assert_eq!(level.linedefs[0].special, 0);
    }

    #[test]
    fn clear_linedef_special_out_of_bounds_is_safe() {
        let mut level = make_switch_level(*b"SW1EXIT\0");
        // Should not panic.
        clear_linedef_special(&mut level, 999);
    }
}
