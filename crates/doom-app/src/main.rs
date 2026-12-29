//! Doom engine entry point and master orchestrator.
//!
//! # The Grand Assembly
//!
//! While the `doom-*` crates are meticulously decoupled components—`doom-game`
//! simulates the world, `doom-renderer` paints the walls, `doom-audio` mixes the
//! screams, and `doom-tui` maps pixels to the terminal—they cannot play Doom
//! on their own. They need a conductor.
//!
//! `doom-app` is that conductor. It owns the main executable loop and wires
//! the isolated systems together. It parses command-line arguments, loads the
//! `WadFile`s, initializes the `AudioSystem`, sets up the `Terminal`, and
//! pumps the `DoomEventLoop`.
//!
//! # Modes of Play
//!
//! The app can boot into several different modes depending on the arguments:
//! - **Singleplayer**: The default mode. Connects local `TicInput` directly to `doom-game`.
//! - **Demo Playback**: Wraps the game in a [`demo_mode::DemoPlaybackApp`], ignoring
//!   local input and feeding pre-recorded tics from an LMP file.
//! - **Demo Recording**: Wraps the game in a [`demo_mode::DemoRecordingWrapper`], saving
//!   every local input to disk while playing.
//! - **Netplay Client**: Uses [`net_mode::NetGameApp`] to synchronize tics over UDP
//!   with a relay server before feeding them to the local simulation.
//!
//! Usage: doom-app --iwad doom1.wad [--pwad mod.wad] [--warp E1M1]

mod audio_system;
mod cogmind;
mod config;
mod console;
mod demo_mode;
mod iwad;
mod net_mode;
mod options_config;
mod savegame;

use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use doom_demo::{DemoPlayer, DemoRecorder, LmpHeader};
use doom_game::dehacked::DehPatch;
use doom_game::{
    AmKey, AutomapState, GamePhase, GamePhaseController, GameState, Skill, TitleScreen,
    init_conveyors, init_scrolling_walls, init_sector_lights, spawn_door_specials,
    spawn_level_things,
};
use doom_map::Level;
use doom_renderer::view::{PlayerSprite, Scene, ThingSprite, ViewRenderer, Viewer};
use doom_renderer::{
    AnimState, BitmapFont, ColormapCache, FinaleAssets, FlatCache, Framebuffer,
    IntermissionRenderer, PaletteFlash, PaletteLut, PatchCache, SpriteCache, TextureCache, WadFont,
    draw_automap, draw_automap_title, draw_finale, draw_intermission, draw_intermission_wad,
    draw_menu_message, draw_menu_wad, draw_status_bar_wad, draw_title_screen_wad,
};
use doom_tui::{DoomApp, DoomEventLoop, RendererMode, TicInput};
use doom_types::{Bam, CompatibilityProfile, Detail, ViewWindow};
use doom_wad::WadFile;
use doom_wad::WadStack;

#[cfg(test)]
use doom_renderer::SwitchList;

#[cfg(test)]
mod menu_message_tests;
#[cfg(test)]
mod menu_navigation_tests;
#[cfg(test)]
mod menu_saves_tests;

use audio_system::{AudioSystem, music_lump_for_map, sound_request_sfx};
use doom_audio::{GenmidiBank, MidiPlayer, MusScore, SfxEmitter, SfxPriority, compute_spatial};

// ---------------------------------------------------------------------------
// CLI args
// ---------------------------------------------------------------------------

fn cli_styles() -> clap::builder::styling::Styles {
    use clap::builder::styling::{AnsiColor, Effects, Styles};
    Styles::styled()
        .header(AnsiColor::Green.on_default() | Effects::BOLD)
        .usage(AnsiColor::Green.on_default() | Effects::BOLD)
        .literal(AnsiColor::Cyan.on_default() | Effects::BOLD)
        .placeholder(AnsiColor::Cyan.on_default())
        .error(AnsiColor::Yellow.on_default() | Effects::BOLD)
        .valid(AnsiColor::Green.on_default() | Effects::BOLD)
        .invalid(AnsiColor::Yellow.on_default() | Effects::BOLD)
}

fn parse_compatibility_profile(value: &str) -> Result<CompatibilityProfile, &'static str> {
    value.parse()
}

/// Presentation backend selection.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum, Default)]
enum Present {
    /// Render into the terminal via ratatui/crossterm (default).
    #[default]
    Terminal,
    /// Render into a native desktop window (requires the `window` build feature).
    Window,
}

#[derive(Parser, Debug)]
#[command(name = "doom-app", about = "Doom engine (doom-rs)", styles = cli_styles())]
struct Args {
    /// Path to IWAD file (doom1.wad, doom2.wad, freedoom1.wad, etc.).
    #[arg(long, alias = "wad")]
    iwad: std::path::PathBuf,

    /// Optional PWAD overlay(s). Repeat to stack multiple patch WADs.
    #[arg(long)]
    pwad: Vec<std::path::PathBuf>,

    /// Map to load (e.g. E1M1, MAP01). Omit to start at the title screen.
    #[arg(long)]
    warp: Option<String>,

    /// Skill level 1-5 (1=ITYTD, 2=HNTR, 3=HMP, 4=UV, 5=NM). Defaults to 3.
    #[arg(long, default_value = "3")]
    skill: u8,

    /// Path to the vanilla-compatible config file (default: `default.cfg` in
    /// the current working directory). Settings are loaded from here at startup
    /// and written back on normal game exit.
    #[arg(long)]
    config: Option<std::path::PathBuf>,

    /// Screen size (vanilla `screenblocks`, 3-11; 9 = fullscreen without HUD
    /// border, 11 = no status bar). Overrides the config value when set
    /// explicitly; persisted back to the config file on exit.
    #[arg(long, default_value = "9")]
    screenblocks: u8,

    /// Graphic detail (vanilla `detaillevel`): 0 = high, 1 = low (every other
    /// column, doubled). Overrides the config value when set explicitly.
    #[arg(long, default_value = "0", value_parser = clap::value_parser!(u8).range(0..=1))]
    detaillevel: u8,

    /// Compatibility profile for vanilla strictness versus extended behavior.
    #[arg(long, default_value = "extended", value_parser = parse_compatibility_profile)]
    compat: CompatibilityProfile,

    /// Record gameplay to a .lmp demo file (e.g. --record my.lmp)
    #[arg(long)]
    record: Option<std::path::PathBuf>,

    /// Play back a .lmp demo file instead of live input (e.g. --playdemo my.lmp)
    #[arg(long)]
    playdemo: Option<std::path::PathBuf>,

    /// Play back a .lmp demo file as fast as possible to benchmark the engine (e.g. --timedemo my.lmp)
    #[arg(long)]
    timedemo: Option<std::path::PathBuf>,

    /// `DeHackEd` (.deh / .bex) patch files to apply, in order (vanilla
    /// `-deh`). They patch the info tables before anything spawns, so they
    /// apply to demos too.
    #[arg(long, num_args = 1..)]
    deh: Vec<std::path::PathBuf>,

    /// Disable monster spawning (vanilla `-nomonsters`). Defaults off.
    // note: parsed-but-not-yet-applied — doom-rs has no `nomonsters` sink in
    // `spawn_level_things`, so this flag is stored but does not yet suppress
    // monster spawns (see the WARNING in `run_verify_demo`). Kept off by default
    // so demo replays are unaffected.
    #[arg(long)]
    nomonsters: bool,

    /// Respawn monsters (vanilla `-respawn`). Defaults off.
    // note: parsed-but-not-yet-applied — no `respawnparm` sink exists yet.
    #[arg(long)]
    respawn: bool,

    /// Fast monsters (vanilla `-fast`). Defaults off.
    // note: parsed-but-not-yet-applied — no `fastparm` sink exists yet.
    #[arg(long)]
    fast: bool,

    /// Player speed scale in percent (vanilla `-turbo`, 10-400, bare = 200).
    // note: parsed-but-not-yet-applied — doom-rs has no forwardmove/sidemove
    // turbo-scale sink yet; the value is parsed/clamped and stored only.
    #[arg(long)]
    turbo: Option<u16>,

    /// Load savegame slot N at startup (vanilla `-loadgame`).
    // note: parsed-but-not-yet-applied — `savegame::load_game` exists but there
    // is no established per-slot save-path convention to load from at startup,
    // so the slot is parsed/stored only.
    #[arg(long)]
    loadgame: Option<u8>,

    // note: slice 3's vanilla `-config` shim maps onto the single `--config`
    // field declared above (added by slice 2, config subsystem). One field,
    // one `Option<PathBuf>` — the shim and the config loader agree on it.
    /// Run as a relay server on this port (e.g. --server 5029).
    /// Players connect to this address.  Mutually exclusive with --connect,
    /// --record, --playdemo, and --capture.
    #[arg(long)]
    server: Option<u16>,

    /// Connect to a relay server for netplay (e.g. --connect 127.0.0.1:5029).
    /// Mutually exclusive with --server, --record, --playdemo, and --capture.
    #[arg(long)]
    connect: Option<String>,

    /// Player slot for netplay (1-based, e.g. 1 = player 1).  Defaults to 1.
    #[arg(long, default_value = "1")]
    player: u8,

    /// Total number of players in a netplay session (2-4).  Defaults to 2.
    #[arg(long, default_value = "2")]
    num_players: u8,

    /// Headless capture: advance N game tics, render once, save a BMP, then exit.
    /// May be combined with --playdemo to capture deterministic replay frames.
    /// Example: --playdemo repro.lmp --capture screenshot.bmp
    #[arg(long)]
    capture: Option<std::path::PathBuf>,

    /// Number of game tics to advance before capturing (default: 1).
    #[arg(long, default_value = "1")]
    capture_frames: u32,

    /// With --capture, also write every rendered frame to this directory as
    /// `shot_NNNNN.raw` (64,000 palette indices, N = game tics run), the
    /// layout the Chocolate renderer oracle dumps (see tools/oracle).
    #[arg(long)]
    capture_dir: Option<std::path::PathBuf>,

    /// Write a plain-text debug event log to this file while playing.
    /// Each line is prefixed with the game tic number.
    /// Example: --debug-log gameplay.log
    #[arg(long)]
    debug_log: Option<std::path::PathBuf>,

    /// Renderer mode: halfblocks, sixel, kitty, iterm2, ascii, braille, shading, blocks.
    /// Default: auto-detect best graphics protocol, fall back to halfblocks.
    /// Graphics protocols silently fall back to halfblocks if unsupported.
    /// Press F12 at runtime to cycle through all modes.
    #[arg(long, default_value = "auto")]
    renderer: String,

    /// Enable turn-based simulation pacing (single-player only).
    #[arg(long)]
    turn_based: bool,

    /// Presentation backend: `terminal` (default) or `window`.
    /// `window` opens a native desktop window and requires the binary to be
    /// built with `--features window`.
    #[arg(long, value_enum, default_value_t = Present::Terminal)]
    present: Present,

    /// Export the level layout and statistics to a standalone HTML report and exit.
    #[arg(long)]
    export_html: Option<std::path::PathBuf>,

    /// Export the level layout and statistics to a standalone JSON file and exit.
    #[arg(long)]
    export_json: Option<std::path::PathBuf>,

    /// Export the level layout to an SVG file and exit.
    #[arg(long)]
    export_svg: Option<std::path::PathBuf>,

    /// Export the level layout to an OBJ 3D model file and exit.
    #[arg(long)]
    export_obj: Option<std::path::PathBuf>,

    /// Export the level layout to a `GeoJSON` file and exit.
    #[arg(long)]
    export_geojson: Option<std::path::PathBuf>,

    /// Save telemetry data for the session as a `GeoJSON` file upon exit.
    #[cfg(feature = "telemetry")]
    #[arg(long)]
    telemetry_out: Option<std::path::PathBuf>,

    /// Convert a .lmp demo file to a CSV and exit.
    #[arg(long, num_args = 2, value_names = ["INPUT_LMP", "OUTPUT_CSV"])]
    export_demo_csv: Option<Vec<std::path::PathBuf>>,

    /// Export the sector topological graph to a Graphviz DOT file and exit.
    #[arg(long)]
    export_dot: Option<std::path::PathBuf>,

    /// Export map music as a 16-bit PCM WAV file and exit.
    ///
    /// Uses MUS + GENMIDI + OPL synthesis for source-faithful Doom music.
    #[arg(long)]
    export_music_wav: Option<std::path::PathBuf>,

    /// Number of full music loops to render when using --export-music-wav.
    #[arg(long, default_value = "1")]
    music_loops: u32,

    /// Export a specific sound effect lump as a 16-bit PCM WAV file and exit.
    #[arg(long, requires = "sfx_name")]
    export_sfx_wav: Option<std::path::PathBuf>,

    /// The name of the SFX lump to export (e.g. DSPISTOL) when using --export-sfx-wav.
    #[arg(long, requires = "export_sfx_wav")]
    sfx_name: Option<String>,

    /// Compute the total map statistics (kills, items, secrets, par time) and print them to the console.
    #[arg(long)]
    map_stats: bool,

    /// Find the shortest topological path between two sectors. Provide as "START,END" (e.g. "0,5").
    #[arg(long)]
    pathfind: Option<String>,

    /// Run tactical analysis on the map topology and print chokepoints and isolated areas.
    #[arg(long)]
    analyze: bool,

    /// Print the map statistics or tactical analysis as raw JSON. Only valid when combined with --map-stats, --analyze, or --pathfind.
    #[arg(long)]
    json: bool,

    /// Headless demo-verification harness: replay a demo with NO rendering/audio
    /// and write a per-tic determinism log. SOURCE is either a path to an
    /// external .lmp file OR a lump name (DEMO1/DEMO2/DEMO3) resolved from the
    /// loaded IWAD. Level, skill, and game flags are driven from the demo header.
    #[arg(long, value_name = "SOURCE")]
    verify_demo: Option<String>,

    /// Path to write the per-tic verification CSV (used with --verify-demo).
    #[arg(long)]
    verify_log: Option<std::path::PathBuf>,

    /// Number of times to replay the demo from scratch for the cross-run
    /// determinism self-check (used with --verify-demo). Defaults to 2.
    #[arg(long, default_value = "2")]
    verify_runs: u32,

    /// Path to write a per-draw RNG call-trace CSV (`leveltime,seq,retval,caller`)
    /// captured during demo replay (used with --verify-demo).
    #[arg(long)]
    verify_rng_trace: Option<std::path::PathBuf>,

    /// Path to write a per-tic FULL-ACTOR-STATE dump CSV
    /// (`tic,ord,sprite,frame,x,y,z,momx,momy,momz,angle,health,tics`) — one row
    /// per live mobj, in thinker (creation/generation) order — captured during
    /// demo replay (used with --verify-demo). Byte-diffable against the
    /// instrumented oracle's `$CHOCO_ACTORS_CSV` dump. Off (zero-cost) unless set.
    #[arg(long)]
    verify_actors: Option<std::path::PathBuf>,

    /// Path to write a sector dump CSV (`tic,sector,floor,ceiling,floorflat,special`):
    /// one row per sector that changed on a tic, every sector on the first
    /// (used with --verify-demo). Byte-diffable against the instrumented
    /// oracle's `$CHOCO_SECTORS_CSV` dump.
    #[arg(long)]
    verify_sectors: Option<std::path::PathBuf>,
}

// ---------------------------------------------------------------------------
// DoomGame — implements DoomApp
// ---------------------------------------------------------------------------

pub(crate) struct DoomGame {
    pub(crate) gs: GameState,
    pub(crate) level: Level,
    /// Vanilla cheat match state (`cheatseq_t` for every cheat), fed each
    /// typed key during play.
    cheats: doom_game::CheatState,
    /// Timed HUD message queue: (pickup notifications, level names, etc.).
    /// Displayed at the top of the screen and ticks down each frame.
    hud_messages: doom_renderer::HudMessageQueue,
    console: console::Console,
    /// Directory holding the `doom_save_<slot>.bin` files; empty means the
    /// working directory.
    save_dir: std::path::PathBuf,
    /// The vanilla automap (`am_map.c`).
    automap: AutomapState,
    /// Optional audio subsystem.  `None` when no audio device is available.
    audio: Option<AudioSystem>,
    /// Non-player mobjs whose active sounds need per-tic spatial refresh.
    live_sound_origins: Vec<doom_game::MobjHandle>,
    /// WAD music lumps keyed by their canonical `D_*` lump names.
    music_library: std::collections::HashMap<doom_wad::lump::LumpName, std::sync::Arc<[u8]>>,
    /// Flat texture cache (floor/ceiling textures loaded from the WAD).
    flat_cache: Option<FlatCache>,
    /// Wall texture cache (TEXTURE1/TEXTURE2 composed textures from the WAD).
    tex_cache: Option<TextureCache>,
    /// Sprite frame cache (loaded from `S_START..S_END`).
    sprite_cache: Option<SpriteCache>,
    /// Colormap cache (COLORMAP lump, 34 × 256 bytes for light-level shading).
    colormap_cache: Option<ColormapCache>,
    /// Compatibility profile selected at startup.
    compat: CompatibilityProfile,
    /// Animated texture state (flat + wall animation sequences, ticked per tic).
    anim_state: AnimState,
    /// Palette flash controller (pain/pickup/rad-suit full-screen tints).
    palette_flash: PaletteFlash,
    /// Switch texture pair lookup (`SW1xxx` <-> `SW2xxx` bidirectional).
    #[cfg(test)]
    switch_list: SwitchList,
    /// Player health from the previous tic — used to detect damage for pain flash.
    prev_health: i32,
    /// In-game menu (Esc toggles it).
    menu: doom_game::menu::GameMenu,
    /// Bitmap font for menu/console text rendering.
    bitmap_font: BitmapFont,
    /// WAD patch cache for menu/HUD graphics.
    patch_cache: PatchCache,
    /// Scratch frame the 3D view renders into, in view-local coordinates,
    /// before [`doom_renderer::blit_view`] copies it into the view window.
    /// `Option` only so `render` can take it out while `self` is borrowed;
    /// it is always `Some` between frames.
    view_fb: Option<Framebuffer>,
    /// The vanilla 3D view renderer (`R_RenderPlayerView`), kept across
    /// frames for its view-size tables and scratch buffers.
    view_renderer: ViewRenderer,
    /// Scratch list of the things handed to the view each frame.
    view_things: Vec<ThingSprite>,
    /// Scratch for [`doom_game::mobj::MobjSlab::sector_link_order`].
    view_handles: Vec<doom_game::mobj::MobjHandle>,
    /// WAD-based HU font (STCFN patches). `None` until WAD is attached.
    wad_font: Option<WadFont>,
    /// WAD stack for patch lookups and stacked map loads.
    wad_stack: WadStack,
    /// Whether the current level has been drawn. Vanilla melts to a level's
    /// first frame, which moves the `M_Random` stream the face reads.
    level_shown: bool,
    /// The player's weapons when the whole status bar was last redrawn
    /// (`ST_doRefresh`), `None` while the bar is off screen.
    bar_weapons: Option<[bool; doom_types::limits::NUM_WEAPONS]>,
    /// Title screen state. `Some` = still on title screen, `None` = in gameplay.
    title_screen: Option<TitleScreen>,
    /// Optional plain-text debug event log (opened with --debug-log).
    debug_log: Option<std::fs::File>,
    /// SFX ID for the player pain sound (DSPLPAIN), resolved at startup.
    pain_sfx_id: Option<u16>,
    /// Name → SFX ID lookup built from the WAD at startup (same ordering as
    /// `SfxCache`).  Used to play monster wake/attack/death sounds by lump name.
    sfx_lookup: std::collections::HashMap<doom_wad::lump::LumpName, u16>,
    /// Current skill used when spawning the next map.
    skill: Skill,
    /// Top-level playing/intermission/finale controller.
    phase_controller: GamePhaseController,
    /// Animated intermission tally renderer, active only during intermission.
    intermission_renderer: Option<IntermissionRenderer>,
    /// Previous tic's held attack/use mask for transition skip edge detection.
    transition_buttons_down: u8,
    /// Cogmind-mode rendering state (tile grid + visibility cache).
    cogmind_state: cogmind::CogmindState,
    /// The Ultimate Doom shows `CREDIT` after episode 1 instead of `HELP2`.
    finale_ultimate: bool,
    /// Tics left before exiting after the player confirmed Quit (vanilla
    /// plays the quit sound, then `I_WaitVBL(105)`).
    quit_countdown: Option<u32>,
    /// Set once the quit countdown runs out; the event loop then exits.
    quit_requested: bool,
    /// A Messages ON/OFF or detail note is showing even though messages
    /// are off (vanilla `message_dontfuckwithme`).
    hud_message_forced: bool,
}

/// The key a message box sees this tic: Escape, a typed character (`y`,
/// `n`, space or anything else), or any other menu key as "other".
const fn menu_message_key(input: &TicInput) -> Option<doom_game::menu::MenuKey> {
    use doom_game::menu::MenuKey;
    if input.escape_pressed {
        return Some(MenuKey::Escape);
    }
    if let Some(ch) = input.console_char {
        return Some(MenuKey::from_char(ch));
    }
    if input.menu_select
        || input.menu_left
        || input.menu_right
        || input.menu_up
        || input.menu_down
        || input.tab_pressed
        || input.function_key.is_some()
    {
        return Some(MenuKey::Other);
    }
    None
}

/// Whether to start on the title screen (`D_DoomMain`): not with a map on
/// the command line, nor in a netgame, whose menu refuses New Game.
const fn starts_at_title(args: &Args) -> bool {
    args.warp.is_none() && args.connect.is_none()
}

/// The first map of a new game (`G_InitNew`): MAP01 for Doom II, otherwise
/// the chosen episode's first map.
const fn new_game_map(doom2: bool, episode: u8) -> doom_game::MapId {
    if doom2 {
        doom_game::MapId::doom2(1)
    } else if episode == 0 {
        doom_game::MapId::new(1, 1)
    } else {
        doom_game::MapId::new(episode, 1)
    }
}

/// The finale texts for the IWAD's game (Chocolate's `logical_gamemission`:
/// Chex Quest reads as Doom, HACX as Doom II).
const fn finale_mission_for(mission: iwad::GameMission) -> doom_game::finale::FinaleMission {
    use doom_game::finale::FinaleMission;
    match mission {
        iwad::GameMission::Doom2 | iwad::GameMission::PackHacx => FinaleMission::Doom2,
        iwad::GameMission::PackTnt => FinaleMission::Tnt,
        iwad::GameMission::PackPlutonia => FinaleMission::Plutonia,
        iwad::GameMission::Doom | iwad::GameMission::PackChex | iwad::GameMission::None => {
            FinaleMission::Doom
        }
    }
}

/// The player's `fixedcolormap` (`P_PlayerThink`): the inverse map while
/// invulnerable and row 1 with light amplification, each blinking off
/// during its last 4 seconds (on only while the counter has bit 3 set).
fn fixed_colormap<'c>(
    player: &doom_game::player::PlayerState,
    cache: Option<&'c ColormapCache>,
    compat: CompatibilityProfile,
) -> Option<&'c [u8; 256]> {
    use doom_game::player::powers::{PW_INFRARED, PW_INVULNERABILITY};
    let lit = |tics: u32| tics > 4 * 32 || tics & 8 != 0;
    let cache = cache?;
    let invulnerability = player.powers[PW_INVULNERABILITY];
    if invulnerability != 0 {
        return lit(invulnerability).then(|| cache.invulnerability_row(compat));
    }
    let infrared = player.powers[PW_INFRARED];
    (infrared != 0 && lit(infrared)).then(|| cache.get(1))
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[allow(dead_code)]
pub(crate) enum PlayerStateCarry {
    Carry,
    Reset,
}

impl DoomGame {
    #[allow(dead_code)]
    #[allow(clippy::too_many_arguments)]
    fn new(
        gs: GameState,
        level: Level,
        audio: Option<AudioSystem>,
        music_library: std::collections::HashMap<doom_wad::lump::LumpName, std::sync::Arc<[u8]>>,
        flat_cache: Option<FlatCache>,
        tex_cache: Option<TextureCache>,
        sprite_cache: Option<SpriteCache>,
        colormap_cache: Option<ColormapCache>,
        show_title: bool,
        debug_log: Option<std::fs::File>,
        pain_sfx_id: Option<u16>,
        sfx_lookup: std::collections::HashMap<doom_wad::lump::LumpName, u16>,
    ) -> Self {
        Self::new_with_compat(
            gs,
            level,
            audio,
            music_library,
            flat_cache,
            tex_cache,
            sprite_cache,
            colormap_cache,
            show_title,
            debug_log,
            pain_sfx_id,
            sfx_lookup,
            CompatibilityProfile::Extended,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_with_compat(
        mut gs: GameState,
        mut level: Level,
        audio: Option<AudioSystem>,
        music_library: std::collections::HashMap<doom_wad::lump::LumpName, std::sync::Arc<[u8]>>,
        flat_cache: Option<FlatCache>,
        tex_cache: Option<TextureCache>,
        sprite_cache: Option<SpriteCache>,
        colormap_cache: Option<ColormapCache>,
        show_title: bool,
        debug_log: Option<std::fs::File>,
        pain_sfx_id: Option<u16>,
        sfx_lookup: std::collections::HashMap<doom_wad::lump::LumpName, u16>,
        compat: CompatibilityProfile,
    ) -> Self {
        // Initialize scrolling wall and conveyor belt specials from level linedefs.
        init_scrolling_walls(&mut gs, &level);
        init_conveyors(&mut gs, &level);

        // Initialize dynamic sector lighting (blinking, strobe, fireflicker).
        init_sector_lights(&mut gs, &mut level);
        spawn_door_specials(&mut gs, &mut level);
        // Freeze the setup/gameplay actor-generation boundary (vanilla thinker
        // order for the sector-light pass; see `GameState::tick_world`).
        gs.freeze_thinker_setup_boundary();

        // Capture initial player health for pain-flash delta detection.
        let initial_health = gs.player.health();

        let mut menu = doom_game::menu::GameMenu::new(doom_game::menu::GameVersion::Doom1); // false = Doom 1 mode
        let title_screen = if show_title {
            menu.open();
            Some(TitleScreen::new())
        } else {
            None
        };
        let start_map = Self::map_id_from_level_name(gs.level_name.as_str());
        let phase_controller = if show_title {
            GamePhaseController::new_at_title()
        } else {
            GamePhaseController::new(start_map)
        };

        let mut game = Self {
            gs,
            level,
            cheats: doom_game::CheatState::new(),
            hud_messages: doom_renderer::HudMessageQueue::new(4),
            console: console::Console::new(),
            save_dir: std::path::PathBuf::new(),
            automap: AutomapState::new(),
            audio,
            live_sound_origins: Vec::new(),
            music_library,
            flat_cache,
            tex_cache,
            sprite_cache,
            colormap_cache,
            compat,
            anim_state: AnimState::new(),
            palette_flash: PaletteFlash::new(),
            #[cfg(test)]
            switch_list: SwitchList::new(),
            prev_health: initial_health,
            menu,
            bitmap_font: BitmapFont::new(),
            patch_cache: PatchCache::new(),
            view_fb: Some(Framebuffer::new()),
            wad_font: None,
            wad_stack: WadStack::new(),
            level_shown: false,
            bar_weapons: None,
            title_screen,
            debug_log,
            pain_sfx_id,
            sfx_lookup,
            skill: Skill::Medium,
            phase_controller,
            intermission_renderer: None,
            transition_buttons_down: 0,
            view_renderer: ViewRenderer::new(),
            view_things: Vec::new(),
            view_handles: Vec::new(),
            cogmind_state: cogmind::CogmindState::new(),
            finale_ultimate: false,
            quit_countdown: None,
            quit_requested: false,
            hud_message_forced: false,
        };

        game.ensure_player_psprites_initialized();

        if game.title_screen.is_none() {
            game.start_level_music();
        } else {
            game.start_title_music();
        }

        game
    }

    #[cfg(test)]
    fn current_fixed_colormap(&self) -> Option<&[u8; 256]> {
        fixed_colormap(&self.gs.player, self.colormap_cache.as_ref(), self.compat)
    }

    fn start_music_lump(&self, lump_name: &str) -> bool {
        let Some(audio) = &self.audio else {
            return false;
        };
        let Some(music) = self
            .music_library
            .get(&doom_wad::lump::LumpName::from_str(lump_name))
        else {
            return false;
        };
        audio.start_music(std::sync::Arc::clone(music));
        true
    }

    fn start_level_music(&self) {
        let Some(music_lump) = music_lump_for_map(self.gs.level_name.as_str()) else {
            return;
        };
        let _ = self.start_music_lump(&music_lump);
    }

    /// `WI_Start`: `D_DM2INT` for Doom II, else `D_INTER`.
    fn start_intermission_music(&self, next_map: doom_game::MapId) {
        let tune = doom_game::music::intermission_music(next_map.is_doom2());
        let _ = self.start_tune(tune);
    }

    /// Start tune `tune` (an index into `S_music[]`).
    fn start_tune(&self, tune: usize) -> bool {
        doom_game::music::MUSIC_NAMES
            .get(tune)
            .is_some_and(|name| self.start_music_lump(&doom_game::music::vanilla_lump_name(name)))
    }

    fn map_id_from_level_name(level_name: &str) -> doom_game::MapId {
        doom_game::MapId::from_name(level_name).unwrap_or_else(|| doom_game::MapId::new(1, 1))
    }

    fn attach_wad_for_transitions(&mut self, skill: Skill, wad_stack: WadStack) {
        self.skill = skill;
        self.wad_stack = wad_stack;
        // Preload menu and status bar patches now that we have a WAD stack.
        self.patch_cache.preload_menu_patches(&self.wad_stack);
        self.patch_cache.preload_statusbar_patches(&self.wad_stack);
        self.wad_font = Some(WadFont::load(&mut self.patch_cache, &self.wad_stack));
    }

    /// `M_Responder`: offer this tic's keys to the menu and play the sound
    /// they make. Returns whether the menu used them, in which case nothing
    /// else may.
    fn menu_responder(&mut self, input: &TicInput) -> bool {
        let used = self.route_menu_keys(input);
        // Only the last of a tic's menu sounds is heard (see
        // `doom_game::menu::sound`).
        let sounds = self.menu.take_sounds();
        for _ in &sounds {
            self.draw_ui_sound_pitch();
        }
        if let Some(sound) = sounds.last() {
            self.play_ui_sound(sound);
        }
        used
    }

    fn route_menu_keys(&mut self, input: &TicInput) -> bool {
        if self.menu.naming_slot().is_some() {
            self.type_save_name(input);
            return true;
        }
        if self.menu.message().is_some() {
            if let Some(key) = menu_message_key(input)
                && let doom_game::menu::MessageKeyOutcome::Dismissed(Some(result)) =
                    self.menu.message_key(key)
            {
                self.handle_menu_result(result);
            }
            return true;
        }
        if self.menu.is_active() {
            self.navigate_open_menu(input);
            return true;
        }
        // The console has the keyboard while it is open.
        if self.console.visible {
            return false;
        }
        if let Some(hotkey) = input
            .function_key
            .and_then(doom_game::menu::MenuHotkey::from_function_key)
        {
            if let Some(result) = self.menu.hotkey(hotkey) {
                self.handle_menu_result(result);
            }
            return true;
        }
        if input.escape_pressed {
            self.menu.toggle();
            return true;
        }
        false
    }

    /// Edge-triggered navigation of the open menu.
    fn navigate_open_menu(&mut self, input: &TicInput) {
        if input.escape_pressed {
            self.menu.toggle();
            return;
        }
        if input.menu_up {
            self.menu.move_up();
        } else if input.menu_down {
            self.menu.move_down();
        }
        // A letter and Enter can share a tic, so the letter goes first.
        if let Some(ch) = input.console_char {
            self.menu.shortcut(ch);
        }
        let result = if input.menu_left {
            self.menu.adjust(-1)
        } else if input.menu_right {
            self.menu.adjust(1)
        } else {
            None
        };
        if let Some(result) = result {
            self.handle_menu_result(result);
        }
        if input.menu_select {
            if let Some(result) = self.menu.select() {
                self.handle_menu_result(result);
            }
        } else if input.console_char == Some('\x08') {
            self.menu.back();
        }
    }

    /// Feed this tic's keys to the save name being typed. A letter and Enter
    /// can share a tic, so the letter goes first.
    fn type_save_name(&mut self, input: &TicInput) {
        use doom_game::menu::SaveNameKey;
        let typed = match input.console_char {
            Some('\x08') => Some(SaveNameKey::Backspace),
            Some('\n') | None => None,
            Some(ch) => Some(SaveNameKey::Char(ch)),
        };
        let keys = [
            typed,
            input.menu_select.then_some(SaveNameKey::Enter),
            input.escape_pressed.then_some(SaveNameKey::Escape),
        ];
        for key in keys.into_iter().flatten() {
            let Some(slot) = self.menu.naming_slot() else {
                return;
            };
            let name = self.menu.save_name(usize::from(slot));
            let width = self
                .wad_font
                .as_ref()
                .map_or(0, |font| doom_renderer::finale::hu_text_width(font, name));
            if let Some(result) = self.menu.save_name_key(key, width) {
                self.handle_menu_result(result);
            }
        }
    }

    fn save_slot_path(&self, slot: u8) -> std::path::PathBuf {
        self.save_dir.join(format!("doom_save_{slot}.bin"))
    }

    /// `M_ReadSaveStrings`: tell the menu what is in each slot.
    fn read_save_names(&mut self) {
        let mut slot = 0;
        let names = [(); doom_game::menu::SAVE_SLOTS].map(|()| {
            let name = savegame::save_description(&self.save_slot_path(slot));
            slot += 1;
            name
        });
        self.menu.set_save_names(names);
    }

    /// `G_DoSaveGame`, under the name the menu holds for the slot.
    fn save_slot(&mut self, slot: u8) {
        let saved = savegame::save_game(
            &self.save_slot_path(slot),
            &self.gs,
            &self.level,
            self.menu.save_name(usize::from(slot)),
            self.compat,
        );
        match saved {
            Ok(()) => {
                self.gs.player.message =
                    Some(doom_game::tables::deh_string(doom_game::strings::GGSAVED).into());
            }
            Err(e) => self.report_save_error(&format!("Save failed: {e}")),
        }
    }

    /// `M_LoadSelect`: load a slot, from the title screen or any map.
    fn load_slot(&mut self, slot: u8) {
        self.menu.close();
        if let Err(e) = self.try_load_slot(slot) {
            self.report_save_error(&format!("Load failed: {e}"));
        }
    }

    /// Shown even with messages off, or a lost save would go unnoticed.
    fn report_save_error(&mut self, text: &str) {
        self.console.print(text.to_string());
        self.show_forced_hud_message(text);
    }

    /// `G_DoLoadGame`: set up the save's level, then put the saved game into
    /// it. Nothing changes if any step fails.
    fn try_load_slot(&mut self, slot: u8) -> Result<()> {
        let (_header, payload) = savegame::load_game(&self.save_slot_path(slot), self.compat)?;
        let map_name = payload.state.level_name.clone();
        // No WAD attached (tests): reuse the loaded level.
        let mut level = if self.wad_stack.has_iwad() {
            Level::from_wad_stack(&self.wad_stack, &map_name)?
        } else {
            self.level.clone()
        };
        savegame::apply_save(&mut self.gs, &mut level, &payload)?;
        self.level = level;
        self.skill = self.gs.skill;
        self.title_screen = None;
        self.intermission_renderer = None;
        self.phase_controller
            .start_new_game(Self::map_id_from_level_name(&map_name));
        self.phase_controller.clear_load_request();
        self.automap.stop();
        self.live_sound_origins.clear();
        self.level_shown = false;
        self.prev_health = self.gs.player.health();
        self.ensure_player_psprites_initialized();
        self.start_level_music();
        Ok(())
    }

    /// One finale tic: the menu takes input first (`M_Responder`), then the
    /// cast call (`F_Responder`), then `F_Ticker` runs. The open menu pauses
    /// the finale, as it pauses single-player games.
    fn tick_finale(&mut self, input: &TicInput, transition_pressed: bool) {
        self.menu.tick();
        let used = self.menu_responder(input);
        // A new or loaded game, or End Game, may have ended the finale.
        if self.menu.is_active()
            || !matches!(self.phase_controller.phase(), GamePhase::Finale { .. })
        {
            return;
        }
        let key_down = transition_pressed
            || input.menu_select
            || input.console_char.is_some()
            || input.tab_pressed
            || input.menu_up
            || input.menu_down
            || input.menu_left
            || input.menu_right;
        if key_down && !used {
            self.phase_controller.finale_key_down();
        }
        self.phase_controller
            .set_finale_buttons(input.buttons != 0 && !used);
        self.phase_controller.tick(&mut self.gs);
        self.play_finale_audio();
        if let Some(map_id) = self.phase_controller.should_load_map() {
            self.load_map_after_intermission(map_id, PlayerStateCarry::Carry);
        }
    }

    /// Record which game the IWAD holds: the finale texts and pictures, and
    /// the new-game menu (Doom II skips the episode page; shareware lists
    /// three episodes but starts only the first; Ultimate lists four).
    fn set_game_identity(&mut self, mode: iwad::GameMode, mission: iwad::GameMission) {
        self.finale_ultimate = matches!(mode, iwad::GameMode::Retail);
        self.phase_controller
            .set_mission(finale_mission_for(mission));
        let commercial = matches!(mode, iwad::GameMode::Commercial);
        if commercial != self.menu.is_doom2() {
            let version = if commercial {
                doom_game::menu::GameVersion::Doom2
            } else {
                doom_game::menu::GameVersion::Doom1
            };
            let (sfx_volume, music_volume) = (self.menu.sfx_volume(), self.menu.music_volume());
            let active = self.menu.is_active();
            self.menu = doom_game::menu::GameMenu::new(version);
            self.menu.set_volumes(sfx_volume, music_volume);
            if active {
                self.menu.open();
            }
        }
        self.menu.set_episodes(mode.max_episode().unwrap_or(1));
    }

    /// Play a finale sound (no origin, full volume) or switch the music.
    fn play_finale_audio(&mut self) {
        for event in self.phase_controller.take_finale_audio() {
            match event {
                doom_game::finale::FinaleAudio::Music(lump) => {
                    let _ = self.start_music_lump(lump);
                }
                doom_game::finale::FinaleAudio::Sfx(lump) => self.play_ui_sound(lump),
            }
        }
    }

    /// Start the title-screen music (`D_DoAdvanceDemo`): `D_DM2TTL` for
    /// Doom II, `D_INTRO` otherwise.
    fn start_title_music(&self) {
        let tune = doom_game::music::title_music(self.gs.edition.is_commercial());
        let _ = self.start_tune(tune);
    }

    fn handle_menu_result(&mut self, result: doom_game::menu::MenuResult) {
        match result {
            doom_game::menu::MenuResult::StartGame { episode, skill } => {
                // Map skill index to Skill enum (0=Baby..4=Nightmare).
                let sk = Skill::from_num(skill).unwrap_or(Skill::Medium);
                self.skill = sk;
                self.intermission_renderer = None;
                self.menu.close();
                self.title_screen = None;
                let map = new_game_map(self.menu.is_doom2(), episode);
                if self.wad_stack.has_iwad() {
                    self.phase_controller.start_new_game(map);
                    self.load_map_after_intermission(map, PlayerStateCarry::Reset);
                    return;
                }
                // No WAD attached (tests): re-spawn the loaded level in place.
                let ultimate_boss_rules = self.gs.ultimate_boss_rules;
                let edition = self.gs.edition;
                self.gs = GameState::new(&self.gs.level_name.clone());
                self.automap.stop();
                self.gs.ultimate_boss_rules = ultimate_boss_rules;
                self.gs.edition = edition;
                spawn_level_things(
                    &mut self.gs,
                    &self.level,
                    sk,
                    doom_game::GameMode::SinglePlayer,
                );
                init_scrolling_walls(&mut self.gs, &self.level);
                init_conveyors(&mut self.gs, &self.level);
                init_sector_lights(&mut self.gs, &mut self.level);
                spawn_door_specials(&mut self.gs, &mut self.level);
                self.gs.freeze_thinker_setup_boundary();
                self.prev_health = self.gs.player.health();
                self.phase_controller
                    .start_new_game(Self::map_id_from_level_name(self.gs.level_name.as_str()));
                self.start_level_music();
            }
            doom_game::menu::MenuResult::Quit { sound } => {
                // `M_QuitResponse`: quit sound, a short wait, then `I_Quit`.
                self.play_ui_sound(sound);
                self.quit_countdown = Some(doom_game::menu::message::QUIT_DELAY_TICS);
            }
            doom_game::menu::MenuResult::EndGame => self.start_title(),
            doom_game::menu::MenuResult::LoadGame(slot) => self.load_slot(slot),
            doom_game::menu::MenuResult::SaveGame(slot) => self.save_slot(slot),
            doom_game::menu::MenuResult::SfxVolumeChanged(v) => {
                if let Some(audio) = self.audio.as_ref() {
                    audio.set_sfx_volume(v);
                }
            }
            doom_game::menu::MenuResult::MusicVolumeChanged(v) => {
                if let Some(audio) = self.audio.as_ref() {
                    audio.set_music_volume(v);
                }
            }
            doom_game::menu::MenuResult::MessagesToggled(on) => {
                // `M_ChangeMessages`: MSGON/MSGOFF shows even when turning
                // messages off.
                let note = if on {
                    doom_game::strings::MSGON
                } else {
                    doom_game::strings::MSGOFF
                };
                self.show_forced_hud_message(doom_game::tables::deh_string(note));
            }
            doom_game::menu::MenuResult::DetailToggled(low) => {
                // `M_ChangeDetail` (DETAILLO/DETAILHI).
                let note = if low {
                    doom_game::strings::DETAILLO
                } else {
                    doom_game::strings::DETAILHI
                };
                self.show_forced_hud_message(doom_game::tables::deh_string(note));
            }
            // Kept in the menu's settings and saved to `default.cfg`.
            doom_game::menu::MenuResult::ScreenSizeChanged(_)
            | doom_game::menu::MenuResult::MouseSensitivityChanged(_)
            | doom_game::menu::MenuResult::MessageShown => {}
            doom_game::menu::MenuResult::PageChange => {
                use doom_game::menu::MenuPage;
                if matches!(self.menu.page(), MenuPage::Load | MenuPage::Save) {
                    self.read_save_names();
                }
            }
        }
    }

    /// The 3D view window for the current Options settings (vanilla
    /// `R_SetViewSize(screenblocks, detailLevel)`, applied every frame).
    const fn view_window(&self) -> ViewWindow {
        let options = self.menu.options();
        ViewWindow::new(options.screenblocks, Detail::from_low(options.low_detail))
    }

    /// `R_FillBackScreen`: border flat and bevel around a small view window.
    fn draw_view_border(&mut self, fb: &mut Framebuffer, view: &ViewWindow) {
        let flat_name = doom_renderer::border_flat_name(self.menu.is_doom2());
        let mut flat_key = [0u8; 8];
        flat_key[..flat_name.len()].copy_from_slice(flat_name.as_bytes());
        let flat = self
            .flat_cache
            .as_ref()
            .map(|c| c.get(&flat_key).as_slice());
        for name in doom_renderer::BORDER_PATCHES {
            let _ = self.patch_cache.get(name, &self.wad_stack);
        }
        let cache = &self.patch_cache;
        let patch = |i: usize| cache.peek(doom_renderer::BORDER_PATCHES[i]);
        let border = doom_renderer::ViewBorder {
            flat,
            edges: [patch(0), patch(1), patch(2), patch(3)],
            corners: [patch(4), patch(5), patch(6), patch(7)],
        };
        doom_renderer::draw_view_border(fb, view, &border);
    }

    /// Show a menu note on the HUD even when messages are off.
    fn show_forced_hud_message(&mut self, text: &str) {
        self.hud_messages.clear();
        self.hud_messages.push(text.to_string(), 105);
        self.hud_message_forced = true;
    }

    /// Whether HUD messages are drawn this frame: messages on, or a forced
    /// menu note is up.
    const fn hud_messages_visible(&self) -> bool {
        self.menu.options().show_messages || self.hud_message_forced
    }

    /// Tick HUD messages. With messages off, everything but a forced note
    /// is dropped, so nothing pops up later.
    fn tick_hud_messages(&mut self) {
        self.hud_messages.tick();
        if self.hud_messages.is_empty() {
            self.hud_message_forced = false;
        }
        if !self.hud_messages_visible() {
            self.hud_messages.clear();
        }
    }

    /// Draw the `M_Random` byte `S_StartSound` spends on a menu sound's
    /// pitch, because the face reads the same stream. A sound that started or
    /// loaded a game came before `G_InitNew` restarted the stream, so the new
    /// level, not drawn yet, owes nothing for it.
    const fn draw_ui_sound_pitch(&mut self) {
        if self.level_shown {
            let _pitch = self.gs.m_random.next_byte();
        }
    }

    /// Play a menu sound (no origin, full volume) by lump name.
    fn play_ui_sound(&self, lump: &str) {
        let lump = doom_game::tables::deh_lump_name("DS", lump);
        if let (Some(audio), Some(&id)) = (
            &self.audio,
            self.sfx_lookup
                .get(&doom_wad::lump::LumpName::from_str(&lump)),
        ) {
            audio.play_sfx(id, SfxPriority::High, 1.0, 0.0, None);
        }
    }

    /// `D_StartTitle` after End Game: drop the game and show the title
    /// screen with the menu closed (any key opens it again).
    fn start_title(&mut self) {
        self.menu.close();
        self.intermission_renderer = None;
        self.title_screen = Some(TitleScreen::new());
        self.phase_controller = GamePhaseController::new_at_title();
        self.start_title_music();
    }

    /// Tell the menu whether Save Game and End Game apply: a game the
    /// player started (`usergame`) and whether it is in a level.
    const fn update_menu_game_status(&mut self) {
        let usergame = self.title_screen.is_none();
        let in_level = usergame && matches!(self.phase_controller.phase(), GamePhase::Playing);
        self.menu.set_game_status(usergame, in_level);
    }

    /// Count down to exit after a confirmed Quit.
    const fn tick_quit_countdown(&mut self) {
        match self.quit_countdown {
            Some(0) => self.quit_requested = true,
            Some(n) => self.quit_countdown = Some(n - 1),
            None => {}
        }
    }

    /// Draw the menu, or the message box that replaces it.
    fn draw_menu_overlay(&mut self, fb: &mut Framebuffer) {
        if let Some(font) = self.wad_font.as_ref() {
            if draw_menu_message(fb, &self.menu, font) {
                return;
            }
        }
        draw_menu_wad(
            fb,
            &self.menu,
            &mut self.patch_cache,
            &self.wad_stack,
            self.wad_font.as_ref(),
            &self.bitmap_font,
        );
    }

    /// Apply config-file volumes (0–15) to the menu state and audio system.
    ///
    /// Called once at startup from the interactive path after the config
    /// file is loaded; menu adjustments afterwards flow back out through
    /// [`DoomGame::volumes`] so the caller can persist them on exit.
    pub fn apply_volumes(&mut self, sfx_volume: u8, music_volume: u8) {
        self.menu.set_volumes(sfx_volume, music_volume);
        if let Some(audio) = self.audio.as_ref() {
            audio.set_sfx_volume(sfx_volume.min(15));
            audio.set_music_volume(music_volume.min(15));
        }
    }

    /// Current (sfx, music) volumes on the 0–15 vanilla scale.
    pub const fn volumes(&self) -> (u8, u8) {
        (self.menu.sfx_volume(), self.menu.music_volume())
    }

    fn update_intermission_renderer(&mut self) {
        match self.phase_controller.phase() {
            GamePhase::Intermission {
                stats, next_map, ..
            } => {
                if self.intermission_renderer.is_none() {
                    self.intermission_renderer = Some(IntermissionRenderer::new(
                        stats,
                        self.gs.level_name.as_str(),
                    ));
                    self.start_intermission_music(*next_map);
                }
            }
            _ => {
                self.intermission_renderer = None;
            }
        }
    }

    fn load_map_after_intermission(
        &mut self,
        map_id: doom_game::MapId,
        carry_player_state: PlayerStateCarry,
    ) {
        if !self.wad_stack.has_iwad() {
            self.console
                .print("Cannot load next level: no WAD attached for transitions.".to_string());
            self.phase_controller.clear_load_request();
            return;
        }

        let map_name = map_id.map_name();
        let mut level = match Level::from_wad_stack(&self.wad_stack, &map_name) {
            Ok(level) => level,
            Err(e) => {
                self.console
                    .print(format!("Failed to load next map {map_name}: {e}"));
                self.phase_controller.clear_load_request();
                return;
            }
        };

        let carried_player =
            (carry_player_state == PlayerStateCarry::Carry).then(|| self.gs.player.clone());
        let mut gs = GameState::new(&map_name);
        gs.ultimate_boss_rules = self.gs.ultimate_boss_rules;
        gs.edition = self.gs.edition;
        let player_handle = spawn_level_things(
            &mut gs,
            &level,
            self.skill,
            doom_game::GameMode::SinglePlayer,
        );

        if let (Some(mut player), Some(handle)) = (carried_player, player_handle) {
            player.handle = handle;
            player.pending_weapon = None;
            player.attack_down = false;
            player.attack_cooldown = 0;
            player.refire = 0;
            player.use_down = false;
            player.bonus_count = 0;
            player.damage_count = 0;
            player.kill_count = 0;
            player.item_count = 0;
            player.secret_count = 0;
            doom_game::weapons::setup_psprites(&mut player);
            gs.player = player;
            gs.sync_player_mobj_health();
            let z = gs.mobjslab.get(handle).map(|mo| mo.z).unwrap_or_default();
            doom_game::player_view::reset_view(&mut gs, z);
        }

        // The face keeps its timers from level to level (`ST_Start`), and
        // `M_Random` only restarts with a new game (`G_InitNew`).
        gs.face = self.gs.face.clone();
        gs.face.start(gs.player.weapons);
        if carry_player_state == PlayerStateCarry::Carry {
            gs.m_random = self.gs.m_random;
        }
        self.level_shown = false;

        init_scrolling_walls(&mut gs, &level);
        init_conveyors(&mut gs, &level);
        init_sector_lights(&mut gs, &mut level);
        spawn_door_specials(&mut gs, &mut level);
        gs.freeze_thinker_setup_boundary();

        self.gs = gs;
        self.level = level;
        // `G_DoCompleted` stops the automap and `G_InitNew` clears it.
        self.automap.stop();
        self.prev_health = self.gs.player.health();
        self.phase_controller.clear_load_request();
        self.intermission_renderer = None;
        self.ensure_player_psprites_initialized();
        self.start_level_music();
    }

    fn ensure_player_psprites_initialized(&mut self) {
        use doom_game::player::psprite_slots;

        let weapon = self.gs.player.psprites[psprite_slots::WEAPON].state;
        let flash = self.gs.player.psprites[psprite_slots::FLASH].state;
        if weapon == doom_game::StateNum::NULL && flash == doom_game::StateNum::NULL {
            doom_game::weapons::setup_psprites(&mut self.gs.player);
        }
    }

    /// The player's active psprites (`ps_weapon`, then `ps_flash`) with the
    /// sprite and frame of their states, for `R_DrawPlayerSprites`.
    fn player_sprites(&self) -> Vec<PlayerSprite> {
        self.gs
            .player
            .psprites
            .iter()
            .filter(|psp| psp.state != doom_game::StateNum::NULL)
            .filter_map(|psp| {
                let state = doom_game::tables::states().get(psp.state.0 as usize)?;
                Some(PlayerSprite {
                    sprite: state.sprite,
                    frame: state.frame,
                    sx: psp.sx,
                    sy: psp.sy,
                })
            })
            .collect()
    }

    const fn transition_input_pressed(&mut self, input: &TicInput) -> bool {
        let button_mask = input.buttons & (doom_types::bt::BT_ATTACK | doom_types::bt::BT_USE);
        let button_pressed = button_mask != 0 && self.transition_buttons_down == 0;
        self.transition_buttons_down = button_mask;
        input.menu_select || input.escape_pressed || button_pressed
    }
}

impl DoomGame {
    /// Offer one typed key to the cheats in `cheats` (`ST_Responder`, then
    /// `AM_Responder` while the automap is up) and carry out what they ask.
    /// Returns whether a cheat fired.
    fn cheat_key(&mut self, cheats: &mut doom_game::CheatState, key: u8) -> bool {
        let key = key.to_ascii_lowercase();
        let message_before = self.gs.player.message.clone();
        let mut events = Vec::with_capacity(2);
        events.extend(cheats.st_responder(&mut self.gs, key));
        if self.automap.active {
            events.extend(cheats.am_responder(key));
        }
        let fired = !events.is_empty() || self.gs.player.message != message_before;
        for event in events {
            match event {
                doom_game::CheatEvent::ChangeMusic(tune) => {
                    let _ = self.start_tune(tune);
                }
                doom_game::CheatEvent::Warp { episode, map } => self.cheat_warp(episode, map),
                doom_game::CheatEvent::AutomapCheat => self.automap.cycle_cheat(),
            }
        }
        fired
    }

    /// A console line typed as a cheat: its keys go through a fresh cheat
    /// state, so half-typed cheats in play are not disturbed. Returns the
    /// message to print, or `None` when no cheat fired.
    fn console_cheat(&mut self, line: &str) -> Option<String> {
        self.gs.player.message = None;
        let mut cheats = doom_game::CheatState::new();
        let mut fired = false;
        for key in line.bytes() {
            fired |= self.cheat_key(&mut cheats, key);
        }
        fired.then(|| {
            self.gs
                .player
                .message
                .as_deref()
                .unwrap_or("done")
                .to_owned()
        })
    }

    /// The console player's position in map units (fixed point), for the
    /// automap; the origin when there is no player mobj.
    fn player_map_pos(&self) -> (i32, i32) {
        self.gs
            .mobjslab
            .get(self.gs.player.handle)
            .map_or((0, 0), |mo| (mo.x.0, mo.y.0))
    }

    /// `HU_Start`'s automap title for the current level.
    fn level_title(&self) -> &'static str {
        doom_game::MapId::from_name(self.gs.level_name.as_str()).map_or("", |map| {
            doom_game::automap::level_title(self.phase_controller.mission(), map)
        })
    }

    /// `idclev`: `G_DeferedInitNew` on the same skill, if the map exists.
    fn cheat_warp(&mut self, episode: u8, map: u8) {
        let id = if self.gs.edition.is_commercial() {
            doom_game::MapId::doom2(map)
        } else {
            doom_game::MapId::new(episode, map)
        };
        if !self.wad_stack.has_iwad()
            || self.wad_stack.find_map_lump_group(&id.map_name()).is_none()
        {
            return;
        }
        // Show "Changing Level..." before the new game replaces the player.
        self.show_player_message();
        self.menu.close();
        self.title_screen = None;
        self.intermission_renderer = None;
        self.phase_controller.start_new_game(id);
        self.load_map_after_intermission(id, PlayerStateCarry::Reset);
    }

    /// Vanilla `HU_Ticker`: move `player->message` onto the HUD for
    /// `HU_MSGTIMEOUT` (4 seconds) and clear it.
    fn show_player_message(&mut self) {
        const HU_MSGTIMEOUT: u32 = 4 * 35;
        if let Some(msg) = self.gs.player.message.take() {
            self.hud_messages.push(msg.into_owned(), HU_MSGTIMEOUT);
        }
    }

    fn handle_sound_events(&mut self, events: impl IntoIterator<Item = doom_game::SoundRequest>) {
        let Some(ref audio) = self.audio else {
            return;
        };

        let (pl_x, pl_y, pl_angle) = self
            .gs
            .mobjslab
            .get(self.gs.player.handle)
            .map(|mo| (mo.x, mo.y, mo.angle))
            .unwrap_or_default();
        for ev in events {
            let Some((sfx, priority)) = sound_request_sfx(ev) else {
                continue;
            };
            let Some(vanilla_lump) = sfx.lump() else {
                continue;
            };

            let emitter = ev.emitter();
            let origin = ev.origin();

            let lump = doom_game::tables::deh_lump_name("DS", vanilla_lump.as_str());
            if let Some(&id) = self
                .sfx_lookup
                .get(&doom_wad::lump::LumpName::from_str(&lump))
            {
                if let Some((emitter_x, emitter_y)) = emitter {
                    let spatial = compute_spatial(
                        &SfxEmitter {
                            x: emitter_x,
                            y: emitter_y,
                        },
                        pl_x,
                        pl_y,
                        pl_angle,
                    );

                    if spatial.volume < 0.01 {
                        continue;
                    }

                    if let Some(origin_handle) = ev.origin_handle()
                        && origin_handle != self.gs.player.handle
                        && !self.live_sound_origins.contains(&origin_handle)
                        && self.live_sound_origins.len() < 32
                    {
                        self.live_sound_origins.push(origin_handle);
                    }

                    audio.play_sfx(id, priority, spatial.volume, spatial.pan, origin);
                } else {
                    audio.play_sfx(id, priority, 1.0, 0.0, origin);
                }
            }
        }
    }

    /// Refresh volume/pan for sounds whose originating mobj has moved.
    ///
    /// Registered origins are pruned once their mobj leaves the slab.  The
    /// audio command thread resolves each origin to its currently assigned
    /// mixer channel, so stale registrations for finished sounds are inert.
    fn refresh_sound_spatial(&mut self) {
        if self.live_sound_origins.is_empty() {
            return;
        }

        let origins = std::mem::take(&mut self.live_sound_origins);
        let Some(audio) = self.audio.as_ref() else {
            return;
        };

        let Some((pl_x, pl_y, pl_angle)) = self
            .gs
            .mobjslab
            .get(self.gs.player.handle)
            .map(|mo| (mo.x, mo.y, mo.angle))
        else {
            return;
        };

        let mut live = Vec::with_capacity(origins.len());
        for origin in origins {
            let Some(mo) = self.gs.mobjslab.get(origin) else {
                continue;
            };
            let spatial = compute_spatial(&SfxEmitter { x: mo.x, y: mo.y }, pl_x, pl_y, pl_angle);
            audio.update_spatial(origin, spatial.volume, spatial.pan);
            live.push(origin);
        }
        self.live_sound_origins = live;
    }

    /// Write a plain-text event line to the debug log (if active).
    ///
    /// Format: `tic=<N> <msg>\n`  — no ANSI codes, no box drawing.
    fn dlog(&mut self, msg: &str) {
        if let Some(ref mut f) = self.debug_log {
            use std::io::Write;
            let _ = writeln!(f, "tic={} {}", self.gs.tic_num, msg);
        }
    }

    /// Snapshot player state to the log (position, health, armor, ammo, weapon).
    fn dlog_player_snapshot(&mut self) {
        if self.debug_log.is_none() {
            return;
        }
        let (px, py, pa) = self
            .gs
            .mobjslab
            .get(self.gs.player.handle)
            .map_or((0, 0, 0), |mo| (mo.x.to_int(), mo.y.to_int(), mo.angle.0));
        let hp = self.gs.player.health();
        let arm = self.gs.player.armor();
        let kills = self.gs.player.kill_count;
        let weapon = self.gs.player.weapon;
        use doom_types::weapons::{AmmoType, WEAPON_AMMO};
        let cur_ammo_type = WEAPON_AMMO[weapon as usize];
        let cur_ammo = if cur_ammo_type == AmmoType::None {
            u32::MAX
        } else {
            self.gs.player.ammo(cur_ammo_type as usize)
        };
        let ammo_str = if cur_ammo == u32::MAX {
            "inf".to_owned()
        } else {
            cur_ammo.to_string()
        };
        let msg = format!(
            "player pos=({px},{py}) angle={pa:#010x} health={hp} armor={arm} kills={kills} weapon={weapon:?} ammo={ammo_str}"
        );
        self.dlog(&msg);
    }

    /// Log the state of all live enemies.
    ///
    /// Include enough AI state to distinguish "never woke up" from
    /// "woke up but got stuck on movement/pathing".
    fn dlog_live_enemies(&mut self) {
        if self.debug_log.is_none() {
            return;
        }

        // Iterate by index to avoid allocating a vector while still dropping
        // the immutable borrow of `self.gs` before calling `self.dlog`.
        let slot_count = self.gs.mobjslab.slot_count();
        for i in 0..slot_count {
            let msg = {
                let Some(h) = self.gs.mobjslab.handle_at(i) else {
                    continue;
                };
                let Some(mo) = self.gs.mobjslab.get(h) else {
                    continue;
                };
                if mo.flags & doom_game::mobj::flags::MF_COUNTKILL == 0 {
                    continue;
                }
                let ex = mo.x.to_int();
                let ey = mo.y.to_int();
                let state_idx = mo.state.0;
                let flags = mo.flags;
                let is_dead = mo.health <= 0;
                let target = mo.target;
                format!(
                    "enemy idx={} gen={} {:?} pos=({},{}) health={} state={} tics={} dead={} flags={:#010x} target=({}, {}) threshold={} reaction={} movecount={} subsector={}",
                    h.index,
                    h.generation,
                    mo.kind,
                    ex,
                    ey,
                    mo.health,
                    state_idx,
                    mo.tics,
                    is_dead,
                    flags,
                    target.index,
                    target.generation,
                    mo.threshold,
                    mo.reactiontime,
                    mo.movecount,
                    mo.subsector,
                )
            };
            self.dlog(&msg);
        }
    }

    /// Log death events — enemies that fired `A_Scream` this tic (SCREAMED flag set).
    /// Clears the flag after logging so each death is logged exactly once.
    fn dlog_death_events(&mut self) {
        if self.debug_log.is_none() {
            return;
        }

        // Iterate by index to avoid allocating a vector while still dropping
        // the borrow of `self.gs` before calling `self.dlog`.
        let slot_count = self.gs.mobjslab.slot_count();
        for i in 0..slot_count {
            let msg = {
                let Some(h) = self.gs.mobjslab.handle_at(i) else {
                    continue;
                };
                let Some(mo) = self.gs.mobjslab.get_mut(h) else {
                    continue;
                };
                if mo.flags & doom_game::mobj::flags::MF_SCREAMED != 0 {
                    // Clear the flag so we only log once.
                    mo.flags &= !doom_game::mobj::flags::MF_SCREAMED;
                    let kind = mo.kind;
                    let x = mo.x.to_int();
                    let y = mo.y.to_int();
                    let state_idx = mo.state.0;
                    Some(format!(
                        "enemy_died {kind:?} pos=({x},{y}) death_state={state_idx}"
                    ))
                } else {
                    None
                }
            };
            if let Some(m) = msg {
                self.dlog(&m);
            }
        }
    }
}

impl DoomApp for DoomGame {
    fn wants_quit(&self) -> bool {
        self.quit_requested
    }

    fn captures_text(&self) -> bool {
        self.menu.is_active()
    }

    fn tick(&mut self, mut input: TicInput) {
        let transition_pressed = self.transition_input_pressed(&input);
        self.tick_quit_countdown();
        self.update_menu_game_status();

        // --- Title screen mode ---
        // While the title screen is showing, route input to the menu and skip
        // all game simulation.  StartGame dismisses the title screen.
        if let Some(ref mut ts) = self.title_screen {
            ts.tick();
            self.menu.tick();
            // Vanilla `G_Responder`: on the title screen any key opens the menu.
            if !self.menu_responder(&input) && menu_message_key(&input).is_some() {
                self.menu.open();
            }
            return;
        }

        match self.phase_controller.phase() {
            GamePhase::Intermission { .. } => {
                self.menu.tick();
                let used = self.menu_responder(&input) || self.menu.is_active();
                // A new or loaded game, or End Game, ends the tally.
                if !matches!(
                    self.phase_controller.phase(),
                    GamePhase::Intermission { .. }
                ) {
                    return;
                }
                if let Some(renderer) = self.intermission_renderer.as_mut() {
                    if transition_pressed && !used {
                        if renderer.is_done() {
                            self.phase_controller.request_skip();
                        } else {
                            renderer.skip();
                        }
                    } else {
                        renderer.tick();
                    }
                }

                self.phase_controller.tick(&mut self.gs);
                if let Some(map_id) = self.phase_controller.should_load_map() {
                    self.load_map_after_intermission(map_id, PlayerStateCarry::Carry);
                }
                self.update_intermission_renderer();
                return;
            }
            GamePhase::Finale { .. } => {
                self.tick_finale(&input, transition_pressed);
                return;
            }
            GamePhase::TitleScreen | GamePhase::Playing => {}
        }

        // Tick menu skull animation each tic regardless of menu state.
        self.menu.tick();
        // A key the menu used reaches nothing else; held movement keys do.
        if self.menu_responder(&input) {
            if self.title_screen.is_some() {
                return;
            }
            input = TicInput {
                forward_move: input.forward_move,
                side_move: input.side_move,
                angle_turn: input.angle_turn,
                ..TicInput::default()
            };
        }

        // Handle console / cheat input before forwarding movement to the
        // game simulation.
        if let Some(ch) = input.console_char {
            if ch == '`' || ch == '~' {
                // Toggle the console overlay on backtick/tilde.
                self.console.toggle();
            } else if self.console.visible {
                // Console is open: feed characters to the input line.
                if ch == '\n' {
                    // Enter: submit the line, try to apply as a cheat.
                    let line = self.console.submit();
                    if !line.is_empty() {
                        let display = self.console_cheat(&line).map_or_else(
                            || format!("(ERR) UNKNOWN COMMAND {line}"),
                            |msg| format!("(OK) {msg}"),
                        );
                        self.console.print(display);
                    }
                } else {
                    self.console.type_char(ch);
                }
            }
        }

        // `AM_Responder`: Tab opens the automap or closes it.
        if input.tab_pressed {
            if self.automap.active {
                self.automap.responder(AmKey::Toggle, self.player_map_pos());
            } else if matches!(self.phase_controller.phase(), GamePhase::Playing)
                && self.title_screen.is_none()
            {
                let pos = self.player_map_pos();
                self.automap
                    .start(self.gs.level_name.as_str(), &self.level, pos);
            }
        }

        // `M_Responder`: `-` / `=` shrink / grow the view outside the automap
        // (where they zoom instead), with the `sfx_stnmov` click.
        if !self.automap.active {
            let delta = match input.chatchar {
                b'-' => -1,
                b'=' => 1,
                _ => 0,
            };
            if delta != 0 {
                let _ = self.menu.size_display(delta);
                self.draw_ui_sound_pitch();
                self.play_ui_sound("DSSTNMOV");
            }
        }

        // `ST_Responder` / `AM_Responder`: every key typed during play is
        // offered to the vanilla cheats (one detector, one state).
        if input.chatchar != 0
            && !self.console.visible
            && self.title_screen.is_none()
            && matches!(self.phase_controller.phase(), GamePhase::Playing)
        {
            let mut cheats = std::mem::take(&mut self.cheats);
            self.cheat_key(&mut cheats, input.chatchar);
            self.cheats = cheats;
        }

        // `AM_Responder`'s map keys while the automap is up. Pan keys are
        // used up outside follow mode, so the player does not walk.
        if self.automap.active && !self.console.visible && !self.menu.is_active() {
            let pan = [
                (input.menu_right, AmKey::PanEast),
                (input.menu_left, AmKey::PanWest),
                (input.menu_up, AmKey::PanNorth),
                (input.menu_down, AmKey::PanSouth),
            ];
            let keys = AmKey::from_char(input.chatchar).into_iter().chain(
                pan.into_iter()
                    .filter_map(|(down, key)| down.then_some(key)),
            );
            let pos = self.player_map_pos();
            for key in keys {
                let response = self.automap.responder(key, pos);
                if let Some(message) = response.message {
                    self.gs.player.message = Some(message);
                }
            }
            if !self.automap.follow {
                input.forward_move = 0;
                input.angle_turn = 0;
            }
        }

        // Tick down HUD messages (and drop them while messages are off).
        self.tick_hud_messages();

        let cmd = crate::net_mode::ticinput_to_ticcmd(input);

        // Pause the game simulation while the menu is open during gameplay.
        // Title screen and intermission handle their own timing; only Playing
        // needs the pause.
        let paused =
            self.menu.is_active() && matches!(self.phase_controller.phase(), GamePhase::Playing);

        // Snapshot kill/item counts before the tick to detect changes.
        let pre_kills = self.gs.player.kill_count;
        let pre_items = self.gs.player.item_count;

        if paused {
            // The menu stops `P_Ticker` but not `ST_Ticker`.
            self.gs.st_ticker();
        } else {
            self.gs.tick(cmd, Some(&mut self.level));
            self.ensure_player_psprites_initialized();
            self.phase_controller.tick(&mut self.gs);
        }
        self.show_player_message();
        self.update_intermission_renderer();
        if let Some(map_id) = self.phase_controller.should_load_map() {
            self.load_map_after_intermission(map_id, PlayerStateCarry::Carry);
        }

        // Drain the game's sound event queue.  Each event maps to a DS* lump
        // name and a priority.  The SfxMixer's 8-channel priority system handles
        // contention — weapon-priority sounds always win; monster sounds compete
        // with each other, matching Doom's original S_StartSound behaviour.
        {
            let events = std::mem::take(&mut self.gs.sound.sound_queue);

            #[cfg(feature = "sound_ripples")]
            if self.title_screen.is_none() {
                self.cogmind_state
                    .effects
                    .spawn_sound_ripples(&events, &self.gs);
            }
            self.handle_sound_events(events);
            self.refresh_sound_spatial();
        }

        // Log kill and item events.
        if self.debug_log.is_some() {
            if self.gs.player.kill_count > pre_kills {
                let msg = format!("kill count={}", self.gs.player.kill_count);
                self.dlog(&msg);
            }
            if self.gs.player.item_count > pre_items {
                let msg = format!("pickup items={}", self.gs.player.item_count);
                self.dlog(&msg);
            }
        }

        // Advance animated texture state (flat and wall animations).
        self.anim_state.tick();

        // Advance palette flash timer (pain/pickup/rad-suit tints).
        self.palette_flash.tick();

        // Detect player damage and trigger a pain flash + hurt sound.
        {
            let cur_health = self.gs.player.health();
            if cur_health < self.prev_health {
                let damage = self.prev_health - cur_health;
                // Pain palette indices 1-8 (increasing red tint).
                // Simple formula: one palette step per 8 HP lost, clamped.
                let palette = ((damage / 8) as usize).clamp(1, 8);
                self.palette_flash.trigger(palette, 12);
                // Play DSPLPAIN on any damage taken.
                if let (Some(audio), Some(sfx_id)) = (&self.audio, self.pain_sfx_id) {
                    audio.play_sfx(
                        sfx_id,
                        SfxPriority::High,
                        1.0,
                        0.0,
                        Some(doom_game::SoundOrigin::Mobj(self.gs.player.handle)),
                    );
                }
                if self.debug_log.is_some() {
                    let msg = format!("damage -{damage} health={cur_health}");
                    self.dlog(&msg);
                }
            }
            if self.debug_log.is_some() {
                // Log player snapshot every 35 tics (once per second of gametime).
                if self.gs.tic_num.is_multiple_of(35) {
                    self.dlog_player_snapshot();
                    self.dlog_live_enemies();
                }
                // Log any deaths that fired A_Scream this tic.
                self.dlog_death_events();
            }
            self.prev_health = cur_health;
        }

        // `AM_Ticker`: follow the player, zoom and pan.
        let pos = self.player_map_pos();
        self.automap.ticker(pos);
    }

    fn render(&mut self, fb: &mut Framebuffer) {
        // Title screen mode: draw the title/credits screen + menu overlay.
        if let Some(ref ts) = self.title_screen {
            draw_title_screen_wad(
                fb,
                ts,
                &mut self.patch_cache,
                &self.wad_stack,
                &self.bitmap_font,
            );
            self.draw_menu_overlay(fb);
            return;
        }

        match self.phase_controller.phase() {
            GamePhase::Intermission { .. } => {
                if let Some(renderer) = self.intermission_renderer.as_ref() {
                    if self.wad_stack.lump_data("WIOSTK").is_some() {
                        draw_intermission_wad(fb, &mut self.patch_cache, &self.wad_stack, renderer);
                    } else {
                        fb.clear(0);
                        draw_intermission(fb, renderer);
                    }
                } else {
                    fb.clear(0);
                }
                self.draw_menu_overlay(fb);
                return;
            }
            GamePhase::Finale { finale, .. } => {
                let fallback_font;
                let font = if let Some(font) = self.wad_font.as_ref() {
                    font
                } else {
                    fallback_font = WadFont::load(&mut self.patch_cache, &self.wad_stack);
                    &fallback_font
                };
                let mut assets = FinaleAssets {
                    cache: &mut self.patch_cache,
                    wad: &self.wad_stack,
                    font,
                    sprites: self.sprite_cache.as_ref(),
                    ultimate: self.finale_ultimate,
                };
                draw_finale(fb, &mut assets, finale);
                self.draw_menu_overlay(fb);
                return;
            }
            GamePhase::TitleScreen => {
                fb.clear(0);
                return;
            }
            GamePhase::Playing => {}
        }

        if !self.level_shown {
            // doom-app has no melt, but the face must stay on vanilla's bytes.
            self.level_shown = true;
            self.bar_weapons = None;
            self.gs.m_random.skip_melt();
        }

        let handle = self.gs.player.handle;
        let (px, py, angle) = self
            .gs
            .mobjslab
            .get(handle)
            .map_or((0, 0, Bam::ZERO), |mo| {
                (mo.x.to_int(), mo.y.to_int(), mo.angle)
            });

        // `R_ExecuteSetViewSize`: the window for the Options settings. The
        // frame is drawn view-local into `view_fb`, then copied into the
        // window (columns doubled in low detail).
        let view = self.view_window();
        if !self.automap.active && view.has_border() {
            self.draw_view_border(fb, &view);
        }
        let mut view_fb = self.view_fb.take().unwrap_or_default();

        let colormap_cache = self.colormap_cache.as_ref();
        let fixed_colormap =
            fixed_colormap(&self.gs.player, self.colormap_cache.as_ref(), self.compat);

        let mut frame_mapped = Vec::new();
        if self.automap.active {
            // `AM_Drawer`, then `HU_Drawer`'s level title.
            draw_automap(
                fb,
                &self.automap,
                &self.level,
                &self.gs,
                &mut self.patch_cache,
                &self.wad_stack,
            );
            if let Some(font) = self.wad_font.as_ref() {
                draw_automap_title(fb, font, self.level_title());
            }
        } else {
            // Draw the first-person 3D view (`R_RenderPlayerView`).
            let (vx, vy) = self
                .gs
                .mobjslab
                .get(handle)
                .map_or((px << 16, py << 16), |mo| (mo.x.raw(), mo.y.raw()));
            self.view_things.clear();
            // Vanilla never links MF_NOSECTOR things into a sector's thing
            // list, so they are never drawn (the Icon of Sin's shooter and
            // spawn spots). S_NULL (SPR_NONE) has nothing to draw. Things go
            // to the renderer oldest link first, so its head-inserted sector
            // lists match `sector->thinglist` (equal-scale sprite overlap).
            self.gs.mobjslab.sector_link_order(&mut self.view_handles);
            self.view_things
                .extend(self.view_handles.iter().filter_map(|&h| {
                    let mo = self.gs.mobjslab.get(h)?;
                    let state = doom_game::tables::states().get(mo.state.0 as usize)?;
                    (state.sprite != doom_game::states::sprite_names::SPR_NONE).then_some(
                        ThingSprite {
                            x: mo.x.raw(),
                            y: mo.y.raw(),
                            z: mo.z.raw(),
                            angle: mo.angle.0,
                            sprite: state.sprite,
                            frame: state.frame,
                            flags: mo.flags,
                        },
                    )
                }));
            let psprites = self.player_sprites();
            let invisibility = self.gs.player.powers[doom_game::player::powers::PW_INVISIBILITY];
            let scene = Scene {
                level: &self.level,
                viewer: Viewer {
                    x: vx,
                    y: vy,
                    z: self.gs.player.viewz.raw(),
                    angle: angle.0,
                    extralight: i32::from(self.gs.player.extra_light),
                    fixed_colormap,
                    shadow_weapon: invisibility > 4 * 32 || invisibility & 8 != 0,
                },
                textures: self.tex_cache.as_ref(),
                flats: self.flat_cache.as_ref(),
                colormaps: colormap_cache,
                sprites: self.sprite_cache.as_ref(),
                anim: Some(&self.anim_state),
                anim_time: self.gs.stats.level_time.saturating_sub(1),
                sky_texture: doom_renderer::sky::sky_texture_name(&self.level.name),
                things: &self.view_things,
                psprites: &psprites,
            };
            let out = self.view_renderer.render(&mut view_fb, &scene, &view);
            frame_mapped = out.mapped_lines;

            doom_renderer::blit_view(fb, &view_fb, &view);
        }
        self.view_fb = Some(view_fb);
        // `R_StoreWallRange` sets `ML_MAPPED` on every wall it draws.
        self.gs.map_lines(frame_mapped, self.level.linedefs.len());
        // `ST_Drawer`: the status bar is off only for a full-screen view
        // (`screenblocks` 11) outside the automap.
        if self.automap.active || view.has_status_bar() {
            let mut data = doom_renderer::StatusBarData::from_player(&self.gs.player);
            data.weapons_at_refresh = *self.bar_weapons.get_or_insert(data.weapons);
            draw_status_bar_wad(
                fb,
                &mut self.patch_cache,
                &self.wad_stack,
                &data,
                &self.gs.face,
            );
        } else {
            self.bar_weapons = None;
        }

        // Draw cheat message overlay at the top of the screen (if active).
        if !self.hud_messages.is_empty() && self.hud_messages_visible() {
            draw_cheat_message_overlay(fb, &self.hud_messages);
        }

        // Draw menu overlay on top of the game view (no-op when menu is not active).
        self.draw_menu_overlay(fb);

        // Draw console overlay on top of everything (highest priority).
        if self.console.visible {
            draw_console_overlay(fb, &self.console);
        }
    }

    fn active_palette(&self) -> usize {
        self.palette_flash.active_palette()
    }

    fn render_cogmind(&mut self, term_w: u16, term_h: u16) -> Option<doom_tui::CogmindFrame> {
        // Not available on the title screen.
        if self.title_screen.is_some() {
            return None;
        }

        // Ensure grid is built for the current level.
        self.cogmind_state.ensure_grid(&self.level);

        // Find the player's sector via BSP lookup.
        let player_mobj = self.gs.mobjslab.get(self.gs.player.handle)?;
        let px = player_mobj.x.to_int();
        let py = player_mobj.y.to_int();

        if let Some(sector_idx) = self.level.sector_index_at(px, py) {
            self.cogmind_state
                .update_visibility(sector_idx, &self.level);
        }

        Some(
            self.cogmind_state
                .render_frame(&self.gs, &self.level, term_w, term_h),
        )
    }

    fn cogmind_hud(&self) -> Option<doom_tui::CogmindHud> {
        if self.title_screen.is_some() {
            return None;
        }
        use doom_game::player::{
            KEY_BLUE_CARD, KEY_BLUE_SKULL, KEY_RED_CARD, KEY_RED_SKULL, KEY_YELLOW_CARD,
            KEY_YELLOW_SKULL,
        };
        use doom_types::weapons::{AmmoType, WEAPON_AMMO};

        let p = &self.gs.player;
        let ammo_type = WEAPON_AMMO[p.weapon as usize];
        let (ammo, max_ammo) = if ammo_type == AmmoType::None {
            (None, None)
        } else {
            (
                Some(p.ammo(ammo_type as usize)),
                Some(p.max_ammo[ammo_type as usize]),
            )
        };

        let weapon_name = match p.weapon {
            doom_types::weapons::WeaponType::Fist => "FIST",
            doom_types::weapons::WeaponType::Pistol => "PIST",
            doom_types::weapons::WeaponType::Shotgun => "SG",
            doom_types::weapons::WeaponType::Chaingun => "CG",
            doom_types::weapons::WeaponType::RocketLauncher => "RL",
            doom_types::weapons::WeaponType::PlasmaRifle => "PLAS",
            doom_types::weapons::WeaponType::Bfg => "BFG",
            doom_types::weapons::WeaponType::Chainsaw => "SAW",
            doom_types::weapons::WeaponType::SuperShotgun => "SSG",
        };

        Some(doom_tui::CogmindHud {
            health: p.health(),
            max_health: 100,
            armor: p.armor(),
            ammo,
            max_ammo,
            weapon_name,
            keys: [
                p.keys & KEY_BLUE_CARD != 0,
                p.keys & KEY_YELLOW_CARD != 0,
                p.keys & KEY_RED_CARD != 0,
                p.keys & KEY_BLUE_SKULL != 0,
                p.keys & KEY_YELLOW_SKULL != 0,
                p.keys & KEY_RED_SKULL != 0,
            ],
            kill_count: p.kill_count,
            total_monsters: self.gs.stats.total_kills,
            level_name: self.gs.level_name.clone(),
            #[cfg(feature = "style_meter")]
            style_rank: Some(self.gs.style.rank()),
        })
    }
}

// ---------------------------------------------------------------------------
// Console overlay
// ---------------------------------------------------------------------------

/// Draw the console overlay onto the top ~80 rows of the framebuffer.
///
/// The console is drawn on top of everything else (highest priority).
/// Layout:
///   - Rows 0..80: darkened background panel
///   - Row 2:      "--- CONSOLE ---" header (yellow)
///   - Rows 10+:   recent messages (newest first, white)
///   - Row 70:     "> input_" prompt line (green)
fn draw_console_overlay(fb: &mut Framebuffer, console: &console::Console) {
    const FB_W: usize = 320;
    const PANEL_H: usize = 80; // console panel height in pixels
    const CHAR_H: usize = 7; // 6px glyph + 1px gap
    const COLOR_HEADER: u8 = 231; // yellow — "--- CONSOLE ---"
    const COLOR_MSG: u8 = 200; // light — message lines
    const COLOR_PROMPT: u8 = 112; // green-ish — "> input_"
    const COLOR_BG: u8 = 4; // dark blue-gray panel

    // Darken the top PANEL_H rows to form the console background.
    for y in 0..PANEL_H {
        let row_start = y * FB_W;
        let row_end = row_start + FB_W;
        if row_end <= fb.data.len() {
            for px in &mut fb.data[row_start..row_end] {
                *px = px.wrapping_shr(1).saturating_add(COLOR_BG / 4);
            }
        }
    }

    // Draw "--- CONSOLE ---" header at the top.
    draw_mini_string(fb, 2, "--- CONSOLE ---", COLOR_HEADER);

    // Draw recent messages (up to 8), newest first.
    // Iterating directly avoids a `.collect::<Vec<_>>()` allocation per frame.
    for (i, msg) in console
        .messages
        .iter()
        .rev()
        .take(8)
        .map(std::string::String::as_str)
        .enumerate()
    {
        let y = 10 + i * CHAR_H;
        if y + CHAR_H > PANEL_H {
            break;
        }
        draw_mini_string(fb, y, msg, COLOR_MSG);
    }

    // Draw "> input_" prompt at the bottom of the panel.
    let prompt_y = PANEL_H.saturating_sub(CHAR_H + 2);
    // ⚡ Bolt Optimization:
    // Avoids an unnecessary `format!` string allocation per frame by
    // chaining iterators and drawing the characters directly.
    draw_mini_string_chained(
        fb,
        prompt_y,
        "> ".chars()
            .chain(console.input.chars())
            .chain(std::iter::once('_')),
        COLOR_PROMPT,
    );
}

fn draw_mini_string_chained(
    fb: &mut Framebuffer,
    y: usize,
    chars: impl Iterator<Item = char>,
    color: u8,
) {
    const FB_W: usize = 320;
    const CHAR_W: usize = 5;
    const GLYPH_ROWS: usize = 6;

    for (ci, ch) in chars.enumerate() {
        let glyph = mini_glyph(ch);
        let cx = 2 + ci * CHAR_W;
        for (row, &bits) in glyph.iter().enumerate().take(GLYPH_ROWS) {
            let sy = y + row;
            if sy >= 200 {
                break;
            }
            for col in 0..4 {
                if bits & (1 << (3 - col)) != 0 {
                    let sx = cx + col;
                    if sx < FB_W {
                        fb.set_pixel(sx, sy, color);
                    }
                }
            }
        }
    }
}

/// Draw a string using the mini 4x6 glyph font at `(2, y)`.
///
/// Characters that overflow the 320-pixel width are clipped.
fn draw_mini_string(fb: &mut Framebuffer, y: usize, text: &str, color: u8) {
    draw_mini_string_chained(fb, y, text.chars(), color);
}

// ---------------------------------------------------------------------------
// Cheat message overlay
// ---------------------------------------------------------------------------

/// Draw the HUD messages overlay at the top of the framebuffer.
///
/// Uses a minimal 4x6 bitmap font to render ASCII text. Each character cell
/// is 5 pixels wide (4px glyph + 1px spacing). The messages are rendered in
/// yellow (palette index 231) on a black (palette index 0) background bar.
fn draw_cheat_message_overlay(fb: &mut Framebuffer, msgs: &doom_renderer::HudMessageQueue) {
    const FB_W: usize = 320;
    const CHAR_W: usize = 5; // 4px glyph + 1px gap
    const CHAR_H: usize = 7; // 6px glyph + 1px gap
    const TOP_Y: usize = 2;
    const COLOR_MSG: u8 = 231; // yellow
    const COLOR_MSG_BG: u8 = 0; // black

    let active_msgs = msgs.active_messages();
    if active_msgs.is_empty() {
        return;
    }

    // Draw a background bar across the top of the screen that covers all active messages.
    let bar_h = (active_msgs.len() * CHAR_H) + 2; // 1px padding top+bottom
    for y in 0..bar_h {
        let row_start = y * FB_W;
        let row_end = row_start + FB_W;
        if row_end <= fb.data.len() {
            fb.data[row_start..row_end].fill(COLOR_MSG_BG);
        }
    }

    // Render each message vertically.
    for (i, msg) in active_msgs.iter().enumerate() {
        let text = msg.text();
        // Center the message horizontally.
        let msg_width_px = text.len() * CHAR_W;
        let start_x = if msg_width_px < FB_W {
            (FB_W - msg_width_px) / 2
        } else {
            0
        };

        for (ci, ch) in text.chars().enumerate() {
            let glyph = mini_glyph(ch);
            let cx = start_x + ci * CHAR_W;
            for (row, &bits) in glyph.iter().enumerate() {
                let sy = TOP_Y + (i * CHAR_H) + row;
                if sy >= 200 {
                    break;
                }
                for col in 0..4 {
                    if bits & (1 << (3 - col)) != 0 {
                        let sx = cx + col;
                        if sx < FB_W {
                            fb.set_pixel(sx, sy, COLOR_MSG);
                        }
                    }
                }
            }
        }
    }
}

/// Return a 4-wide, 6-tall bitmap for an ASCII character.
///
/// Each entry is a row; bits 3..0 map to columns left-to-right.
/// Only uppercase letters, digits, spaces, and a few punctuation marks
/// are defined; everything else maps to a solid block.
const fn mini_glyph(ch: char) -> [u8; 6] {
    match ch.to_ascii_uppercase() {
        'A' => [0b0110, 0b1001, 0b1111, 0b1001, 0b1001, 0b0000],
        'B' => [0b1110, 0b1001, 0b1110, 0b1001, 0b1110, 0b0000],
        'C' => [0b0111, 0b1000, 0b1000, 0b1000, 0b0111, 0b0000],
        'D' => [0b1110, 0b1001, 0b1001, 0b1001, 0b1110, 0b0000],
        'E' => [0b1111, 0b1000, 0b1110, 0b1000, 0b1111, 0b0000],
        'F' => [0b1111, 0b1000, 0b1110, 0b1000, 0b1000, 0b0000],
        'G' => [0b0111, 0b1000, 0b1011, 0b1001, 0b0111, 0b0000],
        'H' => [0b1001, 0b1001, 0b1111, 0b1001, 0b1001, 0b0000],
        'I' => [0b1110, 0b0100, 0b0100, 0b0100, 0b1110, 0b0000],
        'J' => [0b0001, 0b0001, 0b0001, 0b1001, 0b0110, 0b0000],
        'K' => [0b1001, 0b1010, 0b1100, 0b1010, 0b1001, 0b0000],
        'L' => [0b1000, 0b1000, 0b1000, 0b1000, 0b1111, 0b0000],
        'M' => [0b1001, 0b1111, 0b1111, 0b1001, 0b1001, 0b0000],
        'N' => [0b1001, 0b1101, 0b1011, 0b1001, 0b1001, 0b0000],
        'O' => [0b0110, 0b1001, 0b1001, 0b1001, 0b0110, 0b0000],
        'P' => [0b1110, 0b1001, 0b1110, 0b1000, 0b1000, 0b0000],
        'Q' => [0b0110, 0b1001, 0b1001, 0b1010, 0b0101, 0b0000],
        'R' => [0b1110, 0b1001, 0b1110, 0b1010, 0b1001, 0b0000],
        'S' => [0b0111, 0b1000, 0b0110, 0b0001, 0b1110, 0b0000],
        'T' => [0b1110, 0b0100, 0b0100, 0b0100, 0b0100, 0b0000],
        'U' => [0b1001, 0b1001, 0b1001, 0b1001, 0b0110, 0b0000],
        'V' => [0b1001, 0b1001, 0b1001, 0b0110, 0b0110, 0b0000],
        'W' => [0b1001, 0b1001, 0b1111, 0b1111, 0b1001, 0b0000],
        'X' => [0b1001, 0b0110, 0b0110, 0b0110, 0b1001, 0b0000],
        'Y' => [0b1001, 0b1001, 0b0110, 0b0100, 0b0100, 0b0000],
        'Z' => [0b1111, 0b0010, 0b0100, 0b1000, 0b1111, 0b0000],
        '0' => [0b0110, 0b1001, 0b1001, 0b1001, 0b0110, 0b0000],
        '1' => [0b0100, 0b1100, 0b0100, 0b0100, 0b1110, 0b0000],
        '2' => [0b0110, 0b1001, 0b0010, 0b0100, 0b1111, 0b0000],
        '3' => [0b1110, 0b0001, 0b0110, 0b0001, 0b1110, 0b0000],
        '4' => [0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0000],
        '5' => [0b1111, 0b1000, 0b1110, 0b0001, 0b1110, 0b0000],
        '6' => [0b0110, 0b1000, 0b1110, 0b1001, 0b0110, 0b0000],
        '7' => [0b1111, 0b0001, 0b0010, 0b0100, 0b0100, 0b0000],
        '8' => [0b0110, 0b1001, 0b0110, 0b1001, 0b0110, 0b0000],
        '9' => [0b0110, 0b1001, 0b0111, 0b0001, 0b0110, 0b0000],
        ' ' => [0b0000, 0b0000, 0b0000, 0b0000, 0b0000, 0b0000],
        '!' => [0b0100, 0b0100, 0b0100, 0b0000, 0b0100, 0b0000],
        '.' => [0b0000, 0b0000, 0b0000, 0b0000, 0b0100, 0b0000],
        '(' => [0b0010, 0b0100, 0b0100, 0b0100, 0b0010, 0b0000],
        ')' => [0b0100, 0b0010, 0b0010, 0b0010, 0b0100, 0b0000],
        _ => [0b1111, 0b1111, 0b1111, 0b1111, 0b1111, 0b0000],
    }
}

// ---------------------------------------------------------------------------
// Input conversion

/// Load every music lump a game can start, keyed by its vanilla name
/// (`D_E1M1`). The data comes from the lump a `DeHackEd` `Text` patch renamed
/// it to, so install the info tables first.
fn load_music_library(
    wad: &WadStack,
) -> std::collections::HashMap<doom_wad::lump::LumpName, std::sync::Arc<[u8]>> {
    let mut music_library = std::collections::HashMap::new();
    // Every tune in `S_music[]`, as vanilla can reach any of them (`idmus`
    // included).
    for name in doom_game::music::MUSIC_NAMES.iter().skip(1) {
        if let Some(mus_data) = wad.lump_data(&doom_game::music::lump_name(name)) {
            music_library.insert(
                doom_wad::lump::LumpName::from_str(&doom_game::music::vanilla_lump_name(name)),
                std::sync::Arc::<[u8]>::from(mus_data),
            );
        }
    }
    music_library
}

fn default_warp_map(wad_stack: &WadStack) -> String {
    for map in 1..=32 {
        let name = format!("MAP{map:02}");
        if wad_stack.find_map_lump_group(&name).is_some() {
            return name;
        }
    }

    for episode in 1..=4 {
        for map in 1..=9 {
            let name = format!("E{episode}M{map}");
            if wad_stack.find_map_lump_group(&name).is_some() {
                return name;
            }
        }
    }

    "E1M1".to_string()
}

fn score_total_ticks(score: &MusScore) -> u64 {
    score
        .events
        .iter()
        .map(|(delta, _)| u64::from(*delta))
        .sum()
}

fn wav_from_f32_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let bits_per_sample: u16 = 16;
    let channels: u16 = 1;
    let block_align: u16 = channels * (bits_per_sample / 8);
    let byte_rate: u32 = sample_rate * u32::from(block_align);
    let data_bytes_len = (samples.len() * usize::from(block_align)) as u32;

    let mut out = Vec::with_capacity(44 + data_bytes_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + data_bytes_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes_len.to_le_bytes());

    for s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * f32::from(i16::MAX)).round() as i16;
        out.extend_from_slice(&pcm.to_le_bytes());
    }

    out
}

fn export_sfx_wav_for_name(
    wad_stack: &WadStack,
    sfx_name: &str,
    out_path: &std::path::Path,
) -> Result<()> {
    let sfx_lump = wad_stack
        .lump_data(sfx_name)
        .ok_or_else(|| anyhow::anyhow!("SFX lump {sfx_name} not found in WAD stack"))?;

    let sfx_sample = doom_audio::PcmSample::parse_sfx_lump(sfx_lump)
        .map_err(|e| anyhow::anyhow!("Failed to parse SFX lump {sfx_name}: {e}"))?;

    let mut samples_i16 = Vec::with_capacity(sfx_sample.data.len());
    for &byte in sfx_sample.data.iter() {
        // Convert 8-bit unsigned DOOM PCM (128 = silence) to normalized 32-bit float, then 16-bit signed
        let s = (i32::from(byte) - 128) as f32 / 127.0;
        let s_clamped = s.clamp(-1.0, 1.0);
        let pcm = (s_clamped * f32::from(i16::MAX)).round() as i16;
        samples_i16.push(pcm);
    }

    let wav_bytes = doom_audio::wav::encode_pcm16_wav_mono(sfx_sample.sample_rate, &samples_i16);
    std::fs::write(out_path, wav_bytes).with_context(|| {
        format!(
            "Could not save the WAV file to '{}'. Please check your permissions.",
            out_path.display()
        )
    })?;
    Ok(())
}

fn export_music_wav_for_map(
    wad_stack: &WadStack,
    map_name: &str,
    loops: u32,
    out_path: &std::path::Path,
) -> Result<()> {
    let loops = loops.max(1);
    let sample_rate: u32 = 44_100;

    let music_lump = music_lump_for_map(map_name)
        .ok_or_else(|| anyhow::anyhow!("No music lump mapping for map {map_name}"))?;
    let mus_data = wad_stack
        .lump_data(&music_lump)
        .ok_or_else(|| anyhow::anyhow!("Music lump {music_lump} not found in WAD stack"))?;
    let score = MusScore::parse(mus_data)
        .map_err(|e| anyhow::anyhow!("Failed to parse MUS lump {music_lump}: {e}"))?;

    let mut player = MidiPlayer::new();
    if let Some(genmidi_data) = wad_stack.lump_data("GENMIDI") {
        if let Ok(bank) = GenmidiBank::parse(genmidi_data) {
            player.load_genmidi(bank);
        }
    }

    let total_ticks = score_total_ticks(&score).max(1);
    let total_samples = ((total_ticks * u64::from(loops)) * u64::from(sample_rate)
        / u64::from(player.ticks_per_sec)) as usize;

    let mut rendered = vec![0.0f32; total_samples];
    player.load_score(score);
    player.advance_samples(total_samples, sample_rate, &mut rendered);

    let wav_bytes = wav_from_f32_mono(&rendered, sample_rate);
    std::fs::write(out_path, wav_bytes).with_context(|| {
        format!(
            "Could not save the WAV file to '{}'. Please check your permissions.",
            out_path.display()
        )
    })?;
    Ok(())
}

const fn validate_mode_args(args: &Args) -> std::result::Result<(), &'static str> {
    if args.server.is_some() && args.connect.is_some() {
        return Err("--server and --connect are mutually exclusive");
    }
    if args.record.is_some() && args.playdemo.is_some() {
        return Err("--record and --playdemo are mutually exclusive");
    }
    if args.capture.is_some() && args.record.is_some() {
        return Err("--capture cannot be combined with --record");
    }
    if args.capture.is_some() && args.server.is_some() {
        return Err("--capture cannot be combined with --server");
    }
    if args.capture.is_some() && args.connect.is_some() {
        return Err("--capture cannot be combined with --connect");
    }
    if args.server.is_some() && args.record.is_some() {
        return Err("--server and --record are mutually exclusive");
    }
    if args.server.is_some() && args.playdemo.is_some() {
        return Err("--server and --playdemo are mutually exclusive");
    }
    if args.connect.is_some() && args.record.is_some() {
        return Err("--connect and --record are mutually exclusive");
    }
    if args.connect.is_some() && args.playdemo.is_some() {
        return Err("--connect and --playdemo are mutually exclusive");
    }
    if args.turn_based && (args.server.is_some() || args.connect.is_some()) {
        return Err("--turn-based is only supported in single-player mode");
    }

    Ok(())
}

struct HeadlessCapture {
    framebuffer: Framebuffer,
    active_palette: usize,
}

fn capture_headless_frame(
    app: &mut impl DoomApp,
    capture_frames: u32,
    frame_dir: Option<&std::path::Path>,
) -> Result<HeadlessCapture> {
    let mut framebuffer = Framebuffer::new();
    // Draw every tic, as a real run (and `-timedemo`) does: frame-to-frame
    // renderer state such as the fuzz position and the automap's mapped
    // lines then match vanilla at the captured tic.
    for tic in 1..=capture_frames {
        app.tick(TicInput::default());
        app.render(&mut framebuffer);
        if let Some(dir) = frame_dir {
            let path = dir.join(format!("shot_{tic:05}.raw"));
            std::fs::write(&path, framebuffer.as_slice())
                .with_context(|| format!("Failed to write frame: {}", path.display()))?;
        }
    }
    if capture_frames == 0 {
        app.render(&mut framebuffer);
    }

    Ok(HeadlessCapture {
        framebuffer,
        active_palette: app.active_palette(),
    })
}

fn load_demo_player(path: &std::path::Path) -> Result<DemoPlayer> {
    let demo_bytes =
        std::fs::read(path).with_context(|| format!("Failed to read demo: {}", path.display()))?;
    DemoPlayer::parse(&demo_bytes).with_context(|| "Failed to parse demo")
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn handle_export(
    export_path: Option<&std::path::Path>,
    generate_data: impl FnOnce() -> String,
    success_icon: &str,
    success_verb: &str,
    success_noun: &str,
    error_noun: &str,
    is_json: bool,
) -> Result<bool> {
    let Some(path) = export_path else {
        return Ok(false);
    };

    let data = generate_data();
    std::fs::write(path, data).with_context(|| {
        format!(
            "Could not save the {} to '{}'. Please check your permissions.",
            error_noun,
            path.display()
        )
    })?;

    if is_json {
        let json_data = format!(
            r#"{{"status":"success","action":"export","type":"{}","file":{:?}}}"#,
            success_noun,
            path.display().to_string()
        );
        println!("{json_data}");
    } else {
        use crossterm::style::Stylize;
        if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
            println!(
                "{} {} {} to {}",
                success_icon.green(),
                success_verb.green().bold(),
                success_noun,
                path.display().to_string().cyan()
            );
        } else {
            println!("{} {} to {}", success_verb, success_noun, path.display());
        }
    }

    Ok(true)
}

// ---------------------------------------------------------------------------
// Headless demo-verification harness (--verify-demo)
// ---------------------------------------------------------------------------

/// Why a single verification replay stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerifyEndReason {
    /// The demo tic stream was fully consumed.
    DemoConsumed,
    /// The level signalled an exit (`gs.exit_request` became `Some`).
    LevelExit,
    /// The replay stopped early (e.g. the player mobj disappeared).
    EarlyStop,
}

impl VerifyEndReason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::DemoConsumed => "demo-stream-fully-consumed",
            Self::LevelExit => "level-exit",
            Self::EarlyStop => "early-stop",
        }
    }
}

/// Result of a single verification replay run.
struct VerifyRun {
    /// Per-tic CSV (including the header line), terminated by a trailing newline.
    csv: String,
    /// Number of demo ticcmds actually applied.
    total_tics: usize,
    /// Why the replay stopped.
    reason: VerifyEndReason,
    // Final player-0 state (captured after the last applied tic).
    final_px_raw: i32,
    final_py_raw: i32,
    final_pz_raw: i32,
    final_px_int: i32,
    final_py_int: i32,
    final_pz_int: i32,
    final_angle: u32,
    final_health: i32,
    final_kills: u32,
    final_items: u32,
    final_secrets: u32,
    final_rndindex: u32,
    /// Optional RNG call-trace CSV (`leveltime,seq,retval,caller`), populated
    /// only when `--verify-rng-trace` requested it for this run.
    rng_trace_csv: Option<String>,
    /// Optional full-actor-state dump CSV, populated only when `--verify-actors`
    /// requested it for this run.
    actors_csv: Option<String>,
    /// Optional sector dump CSV, populated only when `--verify-sectors`
    /// requested it for this run.
    sectors_csv: Option<String>,
}

/// Header line for the sector dump, shared byte-for-byte with the instrumented
/// oracle's `$CHOCO_SECTORS_CSV` output.
const VERIFY_SECTORS_HEADER: &str = "tic,sector,floor,ceiling,floorflat,special";

/// The sector dump of a replay: what each sector looked like when it was last
/// written.
struct SectorDump {
    csv: String,
    last: Vec<doom_map::Sector>,
}

impl SectorDump {
    fn new() -> Self {
        Self {
            csv: format!("{VERIFY_SECTORS_HEADER}\n"),
            last: Vec::new(),
        }
    }

    /// Append a row for every sector whose heights, floor flat or special
    /// changed since the last call; the first call writes them all.
    fn tic(&mut self, tic: usize, level: &Level) {
        use std::fmt::Write as _;
        for (i, now) in level.sectors.iter().enumerate() {
            let same = self.last.get(i).is_some_and(|old| {
                (
                    old.floor_height,
                    old.ceil_height,
                    old.floor_flat,
                    old.special,
                ) == (
                    now.floor_height,
                    now.ceil_height,
                    now.floor_flat,
                    now.special,
                )
            });
            if same {
                continue;
            }
            let end = now.floor_flat.iter().position(|&b| b == 0).unwrap_or(8);
            let _ = writeln!(
                self.csv,
                "{tic},{i},{},{},{},{}",
                now.floor_height.raw(),
                now.ceil_height.raw(),
                String::from_utf8_lossy(&now.floor_flat[..end]).to_ascii_uppercase(),
                now.special,
            );
        }
        self.last.clone_from(&level.sectors);
    }
}

/// Header line for the full-actor-state dump, shared byte-for-byte with the
/// instrumented oracle's `$CHOCO_ACTORS_CSV` output.
const VERIFY_ACTORS_HEADER: &str = "tic,ord,sprite,frame,x,y,z,momx,momy,momz,angle,health,tics";

/// Walk every live actor in vanilla thinker (creation) order and append one CSV
/// row per mobj to `out`. Ordering mirrors `tic::actors_by_generation`: the
/// slab's monotonic `generation` counter is each actor's global creation index,
/// so sorting live handles by ascending generation reproduces vanilla's
/// `P_AddThinker` tail-append thinker-list order. Fields are raw fixed-point /
/// raw ints (no truncation); `sprite` is the 4-char `sprnames[]` name and
/// `frame` strips the fullbright bit — both cross-comparable with the oracle.
fn dump_actors_for_tic(out: &mut String, tic: usize, gs: &doom_game::GameState) {
    use std::fmt::Write as _;
    let slab = &gs.mobjslab;
    let mut handles: Vec<doom_game::MobjHandle> = (0..slab.slot_count())
        .filter_map(|i| slab.handle_at(i))
        .collect();
    handles.sort_unstable_by_key(|h| h.generation);
    for (ord, h) in handles.iter().enumerate() {
        let Some(mo) = slab.get(*h) else { continue };
        // Derive sprite/frame from the actor's current state (vanilla sets
        // mobj->sprite/frame from the state on every P_SetMobjState).
        let (sprite, frame) =
            doom_game::tables::states()
                .get(mo.state.0 as usize)
                .map_or(("NONE", 0), |st| {
                    let name = doom_game::states::sprite_names::SPRITE_NAMES
                        .get(st.sprite as usize)
                        .copied()
                        .unwrap_or("NONE");
                    (name, i32::from(st.frame & 0x7f))
                });
        let _ = writeln!(
            out,
            "{tic},{ord},{sprite},{frame},{x},{y},{z},{momx},{momy},{momz},{angle},{health},{tics}",
            x = mo.x.raw(),
            y = mo.y.raw(),
            z = mo.z.raw(),
            momx = mo.momx.raw(),
            momy = mo.momy.raw(),
            momz = mo.momz.raw(),
            angle = mo.angle.raw(),
            health = mo.health,
            tics = mo.tics,
        );
    }
}

/// Header line shared byte-for-byte with the reference oracle.
const VERIFY_CSV_HEADER: &str = "i,rndindex,px,py,pz,angle,health,kills,items,secrets,leveltime";

/// Build a fresh level for `warp_str`, spawn things from the demo header, and
/// replay the demo, emitting one CSV row per applied ticcmd.
fn verify_replay_once(
    wad_stack: &WadStack,
    warp_str: &str,
    header: &doom_demo::LmpHeader,
    demo_bytes: &[u8],
    rng_trace: bool,
    actor_dump: bool,
    sector_dump: bool,
    game_mode: iwad::GameMode,
) -> Result<VerifyRun> {
    if rng_trace {
        doom_game::rng_trace_enable();
    }
    // A fresh, mutable level per run: gs.tick mutates sector heights, etc.
    let mut level = Level::from_wad_stack(wad_stack, warp_str)
        .with_context(|| format!("Could not load map '{warp_str}' for demo verification."))?;

    // Fresh game state: RNG index starts at 0. No title/menu code runs, so the
    // only RNG advancement before the first tic comes from monster-spawn tic
    // randomization inside `spawn_level_things`, exactly as in vanilla.
    let mut gs = GameState::new(warp_str);
    gs.ultimate_boss_rules = game_mode.uses_ultimate_boss_rules();
    gs.edition = game_mode.edition();

    // Skill is driven by the demo header (0-based: 0=ITYTD .. 4=Nightmare).
    let skill = Skill::from_num(header.skill).unwrap_or(Skill::Medium);
    spawn_level_things(&mut gs, &level, skill, doom_game::GameMode::SinglePlayer);

    // Mirror the level-setup specials that the real playback pipeline
    // (`DoomGame::new_with_compat`) initializes, so the simulation matches a
    // normal playthrough as closely as possible.
    init_scrolling_walls(&mut gs, &level);
    init_conveyors(&mut gs, &level);
    init_sector_lights(&mut gs, &mut level);
    spawn_door_specials(&mut gs, &mut level);

    // Freeze the setup/gameplay actor-generation boundary now that all map
    // things and sector specials exist. `tick_world` uses it to run the
    // sector-light thinker pass at vanilla's creation-order position (after
    // setup monsters, before gameplay-spawned actors).
    gs.freeze_thinker_setup_boundary();

    let mut player = DemoPlayer::from_lmp(demo_bytes)
        .ok_or_else(|| anyhow::anyhow!("Failed to parse demo LMP data"))?;

    let mut csv = String::with_capacity(64 * player.total_tics().max(1) + 64);
    csv.push_str(VERIFY_CSV_HEADER);
    csv.push('\n');

    let mut actors_csv: Option<String> = if actor_dump {
        let mut s = String::with_capacity(1 << 20);
        s.push_str(VERIFY_ACTORS_HEADER);
        s.push('\n');
        Some(s)
    } else {
        None
    };

    let mut sectors = sector_dump.then(SectorDump::new);

    let mut i: usize = 0;
    let reason = loop {
        let Some(cmd) = player.next_tic() else {
            break VerifyEndReason::DemoConsumed;
        };
        if rng_trace {
            // Stamp draws with the pre-increment leveltime, matching vanilla
            // P_Ticker order (thinkers run, then leveltime++).
            doom_game::rng_trace_set_leveltime(gs.stats.level_time);
        }
        gs.tick(cmd, Some(&mut level));

        // Read player-0 mobj state AFTER simulating this tic.
        let Some(mo) = gs.mobjslab.get(gs.player.handle) else {
            break VerifyEndReason::EarlyStop;
        };
        let px = mo.x.raw();
        let py = mo.y.raw();
        let pz = mo.z.raw();
        let angle = mo.angle.raw();

        let rndindex = gs.rng.index();
        let health = gs.player.health();
        let kills = gs.player.kill_count;
        let items = gs.player.item_count;
        let secrets = gs.player.secret_count;
        let leveltime = gs.stats.level_time;

        use std::fmt::Write as _;
        let _ = writeln!(
            csv,
            "{i},{rndindex},{px},{py},{pz},{angle},{health},{kills},{items},{secrets},{leveltime}"
        );

        // Full-actor-state dump for this tic (same sampling point as the player
        // CSV row above), if requested. `i` is the 0-based tic index == the
        // oracle's `leveltime - 1`.
        if let Some(ref mut acsv) = actors_csv {
            dump_actors_for_tic(acsv, i, &gs);
        }
        if let Some(ref mut dump) = sectors {
            dump.tic(i, &level);
        }

        i += 1;

        // Stop once the level signals an exit (the row for the exiting tic has
        // already been emitted above).
        if gs.exit_request.is_some() {
            break VerifyEndReason::LevelExit;
        }
    };

    // Capture final player-0 state for the console summary.
    let (
        final_px_raw,
        final_py_raw,
        final_pz_raw,
        final_px_int,
        final_py_int,
        final_pz_int,
        final_angle,
    ) = gs
        .mobjslab
        .get(gs.player.handle)
        .map_or((0, 0, 0, 0, 0, 0, 0), |mo| {
            (
                mo.x.raw(),
                mo.y.raw(),
                mo.z.raw(),
                mo.x.to_int(),
                mo.y.to_int(),
                mo.z.to_int(),
                mo.angle.raw(),
            )
        });

    Ok(VerifyRun {
        csv,
        total_tics: i,
        reason,
        final_px_raw,
        final_py_raw,
        final_pz_raw,
        final_px_int,
        final_py_int,
        final_pz_int,
        final_angle,
        final_health: gs.player.health(),
        final_kills: gs.player.kill_count,
        final_items: gs.player.item_count,
        final_secrets: gs.player.secret_count,
        final_rndindex: gs.rng.index(),
        rng_trace_csv: if rng_trace {
            let entries = doom_game::rng_trace_take();
            let mut s = String::with_capacity(48 * entries.len() + 32);
            s.push_str("leveltime,seq,retval,caller\n");
            use std::fmt::Write as _;
            for e in &entries {
                let _ = writeln!(s, "{},{},{},{}", e.leveltime, e.seq, e.retval, e.caller);
            }
            Some(s)
        } else {
            None
        },
        actors_csv,
        sectors_csv: sectors.map(|dump| dump.csv),
    })
}

/// Derive the warp string (e.g. `E1M5` or `MAP03`) from the demo header,
/// preferring whichever candidate actually loads from the WAD stack.
fn verify_warp_from_header(wad_stack: &WadStack, header: &doom_demo::LmpHeader) -> String {
    let episode = header.episode.max(1);
    let map = header.map.max(1);
    let candidates = [format!("E{episode}M{map}"), format!("MAP{map:02}")];
    for cand in &candidates {
        if Level::from_wad_stack(wad_stack, cand).is_ok() {
            return cand.clone();
        }
    }
    // Fall back to the Doom 1 form even if it did not load, so the caller
    // surfaces a clear load error.
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| "E1M1".to_owned())
}

/// Resolve demo bytes from `source`: a filesystem path if it exists, otherwise
/// a WAD lump name (DEMO1/DEMO2/DEMO3) pulled from the loaded IWAD.
fn verify_resolve_demo_bytes(wad_stack: &WadStack, source: &str) -> Result<(Vec<u8>, String)> {
    let path = std::path::Path::new(source);
    if path.is_file() {
        let bytes =
            std::fs::read(path).with_context(|| format!("Failed to read demo file '{source}'"))?;
        return Ok((bytes, format!("file:{source}")));
    }
    wad_stack.lump_data(source).map_or_else(|| Err(anyhow::anyhow!(
            "Demo source '{source}' is neither an existing file nor a lump present in the loaded WAD(s)"
        )), |data| Ok((data.to_vec(), format!("lump:{source}"))))
}

fn run_verify_demo(
    args: &Args,
    wad_stack: &WadStack,
    source: &str,
    game_mode: iwad::GameMode,
) -> Result<()> {
    let (demo_bytes, source_label) = verify_resolve_demo_bytes(wad_stack, source)?;

    let header = doom_demo::LmpHeader::from_bytes(&demo_bytes).ok_or_else(|| {
        anyhow::anyhow!("Demo source '{source}' is too short to contain a 13-byte v1.9 header")
    })?;

    let warp_str = verify_warp_from_header(wad_stack, &header);

    let runs = args.verify_runs.max(1);
    let mut results: Vec<VerifyRun> = Vec::with_capacity(runs as usize);
    for run_idx in 0..runs {
        // Only trace/dump the first run to avoid overhead on the rest.
        let trace = args.verify_rng_trace.is_some() && run_idx == 0;
        let actor_dump = args.verify_actors.is_some() && run_idx == 0;
        let sector_dump = args.verify_sectors.is_some() && run_idx == 0;
        results.push(verify_replay_once(
            wad_stack,
            &warp_str,
            &header,
            &demo_bytes,
            trace,
            actor_dump,
            sector_dump,
            game_mode,
        )?);
    }

    if let Some(ref trace_path) = args.verify_rng_trace {
        if let Some(csv) = results[0].rng_trace_csv.as_ref() {
            std::fs::write(trace_path, csv.as_bytes()).with_context(|| {
                format!("Could not write RNG trace to '{}'", trace_path.display())
            })?;
            println!("rng trace         : {}", trace_path.display());
        }
    }

    if let Some(ref actors_path) = args.verify_actors {
        if let Some(csv) = results[0].actors_csv.as_ref() {
            std::fs::write(actors_path, csv.as_bytes()).with_context(|| {
                format!("Could not write actor dump to '{}'", actors_path.display())
            })?;
            println!("actor dump        : {}", actors_path.display());
        }
    }

    if let Some(ref sectors_path) = args.verify_sectors {
        if let Some(csv) = results[0].sectors_csv.as_ref() {
            std::fs::write(sectors_path, csv.as_bytes()).with_context(|| {
                format!(
                    "Could not write sector dump to '{}'",
                    sectors_path.display()
                )
            })?;
            println!("sector dump       : {}", sectors_path.display());
        }
    }

    // Cross-run determinism check: every CSV must be byte-identical.
    let first_csv = &results[0].csv;
    let mut determinism_pass = true;
    let mut first_diff_row: Option<usize> = None;
    let mut diff_run: Option<usize> = None;
    for (run_idx, r) in results.iter().enumerate().skip(1) {
        if r.csv.as_bytes() != first_csv.as_bytes() {
            determinism_pass = false;
            diff_run = Some(run_idx);
            // Locate the first differing row (0-based data-row index, i.e. the
            // header line is row index -1 and is skipped from the count).
            let base_lines: Vec<&str> = first_csv.lines().collect();
            let this_lines: Vec<&str> = r.csv.lines().collect();
            let max = base_lines.len().max(this_lines.len());
            for li in 0..max {
                let a = base_lines.get(li).copied().unwrap_or("");
                let b = this_lines.get(li).copied().unwrap_or("");
                if a != b {
                    // li == 0 is the header line; data rows start at li == 1.
                    first_diff_row = Some(li.saturating_sub(1));
                    break;
                }
            }
            break;
        }
    }

    // Write the per-tic CSV (all runs are identical when determinism passes;
    // we always write run 0's log).
    if let Some(ref log_path) = args.verify_log {
        std::fs::write(log_path, first_csv.as_bytes()).with_context(|| {
            format!(
                "Could not write verification log to '{}'",
                log_path.display()
            )
        })?;
    }

    // --- Console summary ---
    let r0 = &results[0];
    let flags_set = header.deathmatch != 0 || header.respawn || header.fast || header.nomonsters;

    println!("=== doom-rs demo verification ===");
    println!("demo source       : {source_label}");
    println!(
        "header            : version={} skill={} episode={} map={} -> warp={warp_str}",
        header.version, header.skill, header.episode, header.map
    );
    println!(
        "header flags       : deathmatch={} respawn={} fast={} nomonsters={}",
        header.deathmatch,
        u8::from(header.respawn),
        u8::from(header.fast),
        u8::from(header.nomonsters),
    );
    if header.nomonsters || header.fast || header.respawn {
        println!(
            "WARNING           : nomonsters/fast/respawn are NOT wired into spawn_level_things; \
             this replay ignores them and may desync from vanilla."
        );
    }
    let _ = flags_set;
    println!("demo tics in file : {}", {
        // Reconstruct the parsed tic count for reporting.
        DemoPlayer::from_lmp(&demo_bytes).map_or(0, |p| p.total_tics())
    });
    println!("total tics played : {}", r0.total_tics);
    println!("stop reason       : {}", r0.reason.as_str());
    println!(
        "final player pos  : raw=({},{},{})  int=({},{},{}) map units",
        r0.final_px_raw,
        r0.final_py_raw,
        r0.final_pz_raw,
        r0.final_px_int,
        r0.final_py_int,
        r0.final_pz_int
    );
    println!("final angle (BAM) : {}", r0.final_angle);
    println!("final health      : {}", r0.final_health);
    println!(
        "final k/i/s       : kills={} items={} secrets={}",
        r0.final_kills, r0.final_items, r0.final_secrets
    );
    println!("final rndindex    : {}", r0.final_rndindex);
    if determinism_pass {
        println!("determinism ({runs}x): PASS");
    } else {
        println!(
            "determinism ({runs}x): FAIL (run {} differs; first differing row index {})",
            diff_run.unwrap_or(0),
            first_diff_row.map_or_else(|| "unknown".to_owned(), |r| r.to_string()),
        );
    }
    if let Some(ref log_path) = args.verify_log {
        println!("per-tic log       : {}", log_path.display());
    }

    Ok(())
}

/// Parse and apply the `-deh` patches in order, then install the patched info
/// tables. Prints what was applied, Chocolate Doom style warnings for skipped
/// lines, and the sections doom-rs cannot apply yet.
fn install_dehacked(paths: &[std::path::PathBuf]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut tables = doom_game::tables::InfoTables::vanilla();
    for path in paths {
        let summary = apply_dehacked_file(path, &mut tables)?;
        println!("{summary}");
    }
    doom_game::tables::install(tables).context("DeHackEd: could not install the patched tables")
}

/// Apply one `.deh` file to `tables` and describe the result in one line.
/// Skipped lines and not-yet-supported sections go to stderr.
fn apply_dehacked_file(
    path: &std::path::Path,
    tables: &mut doom_game::tables::InfoTables,
) -> Result<String> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read DeHackEd file: {}", path.display()))?;
    // Patches are DOS-era 8-bit text; read them byte-for-char.
    let text: String = bytes.iter().map(|&b| char::from(b)).collect();
    let patch = DehPatch::parse(&text)
        .with_context(|| format!("DeHackEd parse error in {}", path.display()))?;
    for warning in &patch.warnings {
        eprintln!("DeHackEd {}: {warning}", path.display());
    }
    let report = patch
        .apply(tables)
        .with_context(|| format!("DeHackEd apply error in {}", path.display()))?;
    for (section, count) in &report.not_applied {
        eprintln!(
            "DeHackEd {}: {count} {section} change(s) not applied (not supported yet)",
            path.display()
        );
    }
    Ok(format!(
        "DeHackEd: applied {} change(s) from {}",
        report.applied,
        path.display()
    ))
}

fn run_doom(args: Args, overrides: CliOverrides) -> Result<()> {
    // Initialize trig tables (required for sin/cos in the game simulation).
    // SAFETY: called exactly once at startup, single-threaded, before any
    // Bam::sin() or Bam::cos() calls.
    doom_types::Bam::init_trig_tables();

    // Vanilla D_DoomMain loads `-deh` patches before any level, demo or
    // net game starts, so every later spawn sees the patched tables.
    install_dehacked(&args.deh)?;

    let compat = args.compat;

    let iwad_bytes = std::fs::read(&args.iwad).with_context(|| {
        format!(
            "Could not locate the IWAD file '{}'. Please check the path and try again.",
            args.iwad.display()
        )
    })?;

    // Build a WadStack for patch/lump lookups (menu graphics, HUD sprites).
    let mut wad_stack = WadStack::new();
    wad_stack.push_iwad(iwad_bytes).with_context(|| {
        format!(
            "The IWAD file '{}' could not be parsed. It may be corrupted.",
            args.iwad.display()
        )
    })?;

    // Identify the vanilla game version from the IWAD *before* any PWADs are
    // merged, matching vanilla/Chocolate (D_IdentifyVersion runs before the
    // `-file` merge). `game_mode`/`game_mission` are then read by the vanilla
    // gates below and stay in scope for downstream (warp validation, etc.).
    let (game_mode, game_mission) = iwad::identify_version(&wad_stack, &args.iwad);
    eprintln!("game detected     : mode={game_mode:?} mission={game_mission:?}");

    // Vanilla gate: the shareware IWAD refuses external files.
    check_pwads_allowed(game_mode, args.pwad.len())?;

    for pwad_path in &args.pwad {
        let pwad_bytes = std::fs::read(pwad_path).with_context(|| {
            format!(
                "Could not locate the PWAD file '{}'. Please check the path and try again.",
                pwad_path.display()
            )
        })?;
        wad_stack.push_pwad(pwad_bytes).with_context(|| {
            format!(
                "The PWAD file '{}' could not be parsed. It may be corrupted.",
                pwad_path.display()
            )
        })?;
    }

    // Headless demo-verification harness. Runs a fully self-contained replay
    // (no rendering, no audio, no title/menu) driven entirely by the demo
    // header, and writes a per-tic determinism log. Trig tables were already
    // initialized at the top of `run_doom`.
    if let Some(ref source) = args.verify_demo {
        return run_verify_demo(&args, &wad_stack, source, game_mode);
    }

    // Build the PLAYPAL blit palette (for terminal RGB conversion).
    let blit_palette = wad_stack
        .lump_data("PLAYPAL")
        .map_or_else(PaletteLut::grayscale, |data| {
            PaletteLut::from_playpal(data).unwrap_or_else(|_| PaletteLut::grayscale())
        });

    // Determine which map to load — default to the first canonical map present.
    let default_warp = default_warp_map(&wad_stack);
    // Vanilla gate: an explicitly requested warp must be valid for the detected
    // game mode (shareware = E1 only; registered = E1-E3; retail = E1-E4;
    // commercial = MAPxx). The auto-detected default is always in range.
    if let Some(ref requested_warp) = args.warp {
        validate_warp_for_mode(requested_warp, game_mode)?;
    }
    let warp_str = args.warp.as_deref().unwrap_or(&default_warp);
    let show_title = starts_at_title(&args);

    // Parse the requested level.
    let level = Level::from_wad_stack(&wad_stack, warp_str).with_context(|| {
        format!(
            "Could not load the map '{warp_str}'. Please ensure it exists in the provided WADs."
        )
    })?;

    if handle_export(
        args.export_html.as_deref(),
        || doom_map::export_map_to_html(&level),
        "🌟",
        "Exported",
        "HTML report",
        "HTML report",
        args.json,
    )? {
        return Ok(());
    }

    if handle_export(
        args.export_json.as_deref(),
        || doom_map::export_map_to_json(&level),
        "🌟",
        "Exported",
        "JSON report",
        "JSON report",
        args.json,
    )? {
        return Ok(());
    }

    if handle_export(
        args.export_svg.as_deref(),
        || doom_map::export_map_to_svg(&level),
        "🌟",
        "Exported",
        "layout",
        "SVG layout",
        args.json,
    )? {
        return Ok(());
    }

    if handle_export(
        args.export_geojson.as_deref(),
        || doom_map::export_map_to_geojson(&level),
        "🌟",
        "Exported",
        "GeoJSON",
        "GeoJSON file",
        args.json,
    )? {
        return Ok(());
    }

    if handle_export(
        args.export_dot.as_deref(),
        || doom_map::SectorGraph::build(&level).to_dot(),
        "🌟",
        "Exported",
        "Graphviz DOT",
        "Graphviz DOT file",
        args.json,
    )? {
        return Ok(());
    }

    if handle_export(
        args.export_obj.as_deref(),
        || doom_map::obj::export_map_to_obj(&level),
        "🌟",
        "Exported",
        "3D model",
        "3D model",
        args.json,
    )? {
        return Ok(());
    }

    if let Some(ref paths) = args.export_demo_csv {
        let input_path = &paths[0];
        let output_path = &paths[1];
        let mut player = load_demo_player(input_path)?;
        let csv_data = doom_demo::export_demo_to_csv(&mut player);
        std::fs::write(output_path, csv_data).with_context(|| {
            format!(
                "Could not save demo CSV to '{}'. Please check your permissions.",
                output_path.display()
            )
        })?;
        if args.json {
            let json_data = format!(
                r#"{{"status":"success","action":"export","type":"demo CSV","file":{:?}}}"#,
                output_path.display().to_string()
            );
            println!("{json_data}");
        } else {
            use crossterm::style::Stylize;
            if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
                println!(
                    "{} {} demo CSV to {}",
                    "🌟".green(),
                    "Exported".green().bold(),
                    output_path.display().to_string().cyan()
                );
            } else {
                println!("Exported demo CSV to {}", output_path.display());
            }
        }
        return Ok(());
    }

    if let Some(ref wav_path) = args.export_music_wav {
        export_music_wav_for_map(&wad_stack, warp_str, args.music_loops, wav_path)?;
        if args.json {
            let json_data = format!(
                r#"{{"status":"success","action":"export","type":"music WAV","file":{:?}}}"#,
                wav_path.display().to_string()
            );
            println!("{json_data}");
        } else {
            use crossterm::style::Stylize;
            if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
                println!(
                    "{} {} music WAV to {}",
                    "🎵".green(),
                    "Exported".green().bold(),
                    wav_path.display().to_string().cyan()
                );
            } else {
                println!("Exported music WAV to {}", wav_path.display());
            }
        }
        return Ok(());
    }

    if let Some(ref sfx_wav_path) = args.export_sfx_wav {
        let sfx_name = args
            .sfx_name
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("--sfx-name is required when using --export-sfx-wav"))?;
        export_sfx_wav_for_name(&wad_stack, sfx_name, sfx_wav_path)?;
        if args.json {
            let json_data = format!(
                r#"{{"status":"success","action":"export","type":"SFX WAV","file":{:?}}}"#,
                sfx_wav_path.display().to_string()
            );
            println!("{json_data}");
        } else {
            use crossterm::style::Stylize;
            if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
                println!(
                    "{} {} SFX WAV to {}",
                    "🔊".green(),
                    "Exported".green().bold(),
                    sfx_wav_path.display().to_string().cyan()
                );
            } else {
                println!("Exported SFX WAV to {}", sfx_wav_path.display());
            }
        }
        return Ok(());
    }

    if args.analyze {
        let graph = doom_map::SectorGraph::build(&level);
        let analyzer = doom_map::MapAnalyzer::new(&graph);
        let chokepoints = analyzer.chokepoints();
        let areas = analyzer.isolated_areas();

        if args.json {
            // ⚡ Bolt Optimization:
            // Formats the JSON array inline directly into a single `String` buffer.
            // This completely eliminates intermediate `.collect::<Vec<_>>()` chains
            // and intermediate inner string allocations that previously happened per-area,
            // saving ~3 heap allocations per JSON generation loop.
            let mut chokepoints_json = String::new();
            chokepoints_json.push('[');
            for (i, s) in chokepoints.iter().enumerate() {
                if i > 0 {
                    chokepoints_json.push_str(", ");
                }
                chokepoints_json.push_str(&s.to_string());
            }
            chokepoints_json.push(']');
            let mut areas_json = String::new();
            areas_json.push('[');
            for (i, a) in areas.iter().enumerate() {
                if i > 0 {
                    areas_json.push_str(", ");
                }
                areas_json.push('[');
                for (j, s) in a.iter().enumerate() {
                    if j > 0 {
                        areas_json.push_str(", ");
                    }
                    areas_json.push_str(&s.to_string());
                }
                areas_json.push(']');
            }
            areas_json.push(']');

            let json_data = format!(
                r#"{{
  "map": "{warp_str}",
  "chokepoints": {chokepoints_json},
  "isolated_areas": {areas_json}
}}"#
            );
            println!("{json_data}");
        } else {
            use crossterm::style::Stylize;
            let is_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());
            if is_tty {
                println!(
                    "{} {} tactical analysis for {}",
                    "🌟".green(),
                    "Completed".green().bold(),
                    warp_str.cyan()
                );
            } else {
                println!("Completed tactical analysis for {warp_str}");
            }

            let mut chokepoints_str = String::new();
            if chokepoints.is_empty() {
                chokepoints_str.push_str("None");
            } else {
                for (i, s) in chokepoints.iter().enumerate() {
                    if i > 0 {
                        chokepoints_str.push_str(", ");
                    }
                    chokepoints_str.push_str(&s.to_string());
                }
            }

            let mut table = comfy_table::Table::new();
            table.set_content_arrangement(comfy_table::ContentArrangement::Dynamic);
            table
                .load_preset(comfy_table::presets::UTF8_FULL)
                .apply_modifier(comfy_table::modifiers::UTF8_ROUND_CORNERS)
                .set_content_arrangement(comfy_table::ContentArrangement::Dynamic);

            if is_tty {
                table.set_header(vec![
                    comfy_table::Cell::new("Feature")
                        .fg(comfy_table::Color::Cyan)
                        .add_attribute(comfy_table::Attribute::Bold),
                    comfy_table::Cell::new("Data")
                        .fg(comfy_table::Color::Cyan)
                        .add_attribute(comfy_table::Attribute::Bold),
                ]);
                table.add_row(vec![
                    comfy_table::Cell::new("🗺️  Chokepoints"),
                    comfy_table::Cell::new(&chokepoints_str).fg(comfy_table::Color::Yellow),
                ]);
                for (i, area) in areas.iter().enumerate() {
                    let mut area_str = String::new();
                    for (j, s) in area.iter().enumerate() {
                        if j > 0 {
                            area_str.push_str(", ");
                        }
                        area_str.push_str(&s.to_string());
                    }
                    table.add_row(vec![
                        comfy_table::Cell::new(format!("🏝️  Isolated Area {}", i + 1)),
                        comfy_table::Cell::new(area_str).fg(comfy_table::Color::Magenta),
                    ]);
                }
            } else {
                table.set_header(vec![
                    comfy_table::Cell::new("Feature"),
                    comfy_table::Cell::new("Data"),
                ]);
                table.add_row(vec![
                    comfy_table::Cell::new("🗺️  Chokepoints"),
                    comfy_table::Cell::new(&chokepoints_str),
                ]);
                for (i, area) in areas.iter().enumerate() {
                    let mut area_str = String::new();
                    for (j, s) in area.iter().enumerate() {
                        if j > 0 {
                            area_str.push_str(", ");
                        }
                        area_str.push_str(&s.to_string());
                    }
                    table.add_row(vec![
                        comfy_table::Cell::new(format!("Isolated Area {}", i + 1)),
                        comfy_table::Cell::new(area_str),
                    ]);
                }
            }
            println!("{table}");
        }
        return Ok(());
    }

    if let Some(path_str) = &args.pathfind {
        use crossterm::style::Stylize;
        let is_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());
        // Avoids an unnecessary heap allocation from .collect::<Vec<_>>()
        if let Some((start_str, end_str)) = path_str.split_once(',') {
            if let (Ok(start), Ok(end)) = (start_str.parse::<usize>(), end_str.parse::<usize>()) {
                let graph = doom_map::SectorGraph::build(&level);
                if let Some(path) = graph.shortest_path(start, end) {
                    if args.json {
                        let mut path_inner = String::new();
                        for (j, s) in path.iter().enumerate() {
                            if j > 0 {
                                path_inner.push_str(", ");
                            }
                            path_inner.push_str(&s.to_string());
                        }
                        let path_json = format!("[{path_inner}]");
                        let json_data = format!(r#"{{ "path": {path_json} }}"#);
                        println!("{json_data}");
                    } else {
                        let mut path_str = String::new();
                        for (j, s) in path.iter().enumerate() {
                            if j > 0 {
                                path_str.push_str(" ➔ ");
                            }
                            path_str.push_str(&s.to_string());
                        }
                        if is_tty {
                            println!(
                                "{} {} {}",
                                "🗺️ ".green(),
                                "Path found:".green().bold(),
                                path_str.cyan()
                            );
                        } else {
                            println!("Path found: {path_str}");
                        }
                    }
                } else {
                    if args.json {
                        let msg = format!("No path found between sector {start} and sector {end}");
                        let json_data = format!(r#"{{ "error": "{msg}" }}"#);
                        println!("{json_data}");
                    } else if is_tty {
                        println!(
                            "{} {}",
                            "❌".yellow(),
                            format!("No path found between sector {start} and sector {end}")
                                .yellow()
                                .bold()
                        );
                    } else {
                        println!("No path found between sector {start} and sector {end}");
                    }
                }
            } else {
                let msg =
                    "Invalid sector indices. Please provide two integers separated by a comma.";
                if args.json {
                    let json_data = format!(r#"{{ "error": "{msg}" }}"#);
                    println!("{json_data}");
                } else if is_tty {
                    println!("{} {}", "❌".yellow(), msg.yellow().bold());
                } else {
                    println!("{msg}");
                }
            }
        } else {
            let msg = "Invalid format. Please use START,END (e.g. 0,5).";
            if args.json {
                let json_data = format!(r#"{{ "error": "{msg}" }}"#);
                println!("{json_data}");
            } else if is_tty {
                println!("{} {}", "❌".yellow(), msg.yellow().bold());
            } else {
                println!("{msg}");
            }
        }
        return Ok(());
    }

    if args.map_stats {
        let mut gs = GameState::new(warp_str);
        doom_game::spawn_level_things(
            &mut gs,
            &level,
            Skill::Medium,
            doom_game::GameMode::SinglePlayer,
        );
        let stats = gs.compute_intermission_stats();

        if args.json {
            let json_data = format!(
                r#"{{
  "map": "{}",
  "total_kills": {},
  "total_items": {},
  "total_secrets": {},
  "par_time_tics": {}
}}"#,
                warp_str,
                stats.total_kills,
                stats.total_items,
                stats.total_secrets,
                stats.par_time_tics
            );
            println!("{json_data}");
        } else {
            let par_time_mins = stats.par_time_tics / 35 / 60;
            let par_time_secs = (stats.par_time_tics / 35) % 60;
            let par_time_formatted = format!(
                "{:02}:{:02} ({} tics)",
                par_time_mins, par_time_secs, stats.par_time_tics
            );

            let is_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());
            let mut table = comfy_table::Table::new();
            table.set_content_arrangement(comfy_table::ContentArrangement::Dynamic);
            table
                .load_preset(comfy_table::presets::UTF8_FULL)
                .apply_modifier(comfy_table::modifiers::UTF8_ROUND_CORNERS)
                .set_content_arrangement(comfy_table::ContentArrangement::Dynamic);

            if is_tty {
                table
                    .set_header(vec![
                        comfy_table::Cell::new("Statistic")
                            .fg(comfy_table::Color::Cyan)
                            .add_attribute(comfy_table::Attribute::Bold),
                        comfy_table::Cell::new("Value")
                            .fg(comfy_table::Color::Cyan)
                            .add_attribute(comfy_table::Attribute::Bold),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("🗺️  Map"),
                        comfy_table::Cell::new(warp_str.to_string()).fg(comfy_table::Color::Yellow),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("💀 Total Kills"),
                        comfy_table::Cell::new(stats.total_kills.to_string())
                            .fg(comfy_table::Color::Yellow),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("📦 Total Items"),
                        comfy_table::Cell::new(stats.total_items.to_string())
                            .fg(comfy_table::Color::Green),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("🕵️  Total Secrets"),
                        comfy_table::Cell::new(stats.total_secrets.to_string())
                            .fg(comfy_table::Color::Magenta),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("⏱️  Par Time"),
                        comfy_table::Cell::new(par_time_formatted).fg(comfy_table::Color::Cyan),
                    ]);
            } else {
                table
                    .set_header(vec![
                        comfy_table::Cell::new("Statistic"),
                        comfy_table::Cell::new("Value"),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("Map"),
                        comfy_table::Cell::new(warp_str.to_string()),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("Total Kills"),
                        comfy_table::Cell::new(stats.total_kills.to_string()),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("Total Items"),
                        comfy_table::Cell::new(stats.total_items.to_string()),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("Total Secrets"),
                        comfy_table::Cell::new(stats.total_secrets.to_string()),
                    ])
                    .add_row(vec![
                        comfy_table::Cell::new("Par Time"),
                        comfy_table::Cell::new(par_time_formatted),
                    ]);
            }
            println!("{table}");
        }
        return Ok(());
    }

    // Create game state and spawn ALL level things (player, monsters, items, keys).
    let mut gs = GameState::new(warp_str);
    gs.ultimate_boss_rules = game_mode.uses_ultimate_boss_rules();
    gs.edition = game_mode.edition();
    let skill = args
        .skill
        .checked_sub(1)
        .and_then(Skill::from_num)
        .unwrap_or(Skill::Medium);
    spawn_level_things(&mut gs, &level, skill, doom_game::GameMode::SinglePlayer);

    // Load flat texture cache (floor/ceiling textures between F_START and F_END).
    let flat_cache = FlatCache::load_from_stack_with_profile(&wad_stack, compat);
    let flat_cache = if flat_cache.is_empty() {
        None
    } else {
        Some(flat_cache)
    };

    // Load wall texture cache (TEXTURE1/TEXTURE2 composed textures).
    let tex_cache = {
        let cache = TextureCache::load_from_stack(&wad_stack);
        if cache.is_empty() { None } else { Some(cache) }
    };

    // Load sprite cache (sprite frames between S_START and S_END).
    let sprite_cache = {
        let cache = SpriteCache::load_from_stack_with_profile(&wad_stack, compat);
        if cache.is_empty() { None } else { Some(cache) }
    };

    // Load colormap cache (COLORMAP lump: 34 × 256 bytes, light-level shading).
    let colormap_cache = Some(ColormapCache::load_with_profile(&wad_stack, compat));

    // Try to open the audio subsystem.  Returns None in headless/CI environments.
    let audio = AudioSystem::try_open(&wad_stack);

    let music_library = load_music_library(&wad_stack);

    if let Err(message) = validate_mode_args(&args) {
        return Err(anyhow::anyhow!("Invalid arguments: {message}"));
    }

    // Server mode: spin up a relay server that forwards tic packets between
    // connected clients. No WAD-based game loop is required on the server.
    if let Some(port) = args.server {
        return net_mode::run_server(port);
    }

    // Build the app.
    let debug_log = args
        .debug_log
        .as_ref()
        .and_then(|p| match std::fs::File::create(p) {
            Ok(f) => Some(f),
            Err(e) => {
                use crossterm::style::Stylize;
                if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
                    eprintln!(
                        "⚠️ {}: could not open debug log '{}': {}",
                        "Warning".yellow().bold(),
                        p.display(),
                        e
                    );
                } else {
                    eprintln!("Warning: could not open debug log '{}': {}", p.display(), e);
                }
                None
            }
        });

    // Build a name→ID map for all DS* lumps so monster sounds can be resolved
    // by lump name at play time without additional WAD scans.
    let sfx_lookup = audio_system::build_sfx_lookup(&wad_stack);

    // Resolve player pain SFX (DSPLPAIN) once at startup so we can fire it cheaply.
    let pain_sfx_id = sfx_lookup
        .get(&doom_wad::lump::LumpName::from_str("DSPLPAIN"))
        .copied();

    let mut app = DoomGame::new_with_compat(
        gs,
        level,
        audio,
        music_library,
        flat_cache,
        tex_cache,
        sprite_cache,
        colormap_cache,
        show_title,
        debug_log,
        pain_sfx_id,
        sfx_lookup,
        compat,
    );
    app.attach_wad_for_transitions(skill, wad_stack);
    app.set_game_identity(game_mode, game_mission);
    // Headless runs (capture, timedemo, demo verify) read no config, so an
    // explicit `--screenblocks` / `--detaillevel` picks their view window.
    // Interactive runs resolve the same flags against `default.cfg` below.
    app.menu
        .set_options(view_options_from_cli(app.menu.options(), &args, overrides));

    // Timedemo mode: play back a demo as fast as possible, then print FPS and exit.
    if let Some(ref timedemo_path) = args.timedemo {
        use crossterm::style::Stylize;
        use std::time::Instant;

        let player = load_demo_player(timedemo_path)?;
        let mut playback_app = demo_mode::DemoPlaybackApp::new_with_compat(app, player, compat);
        let mut framebuffer = Framebuffer::new();

        if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
            println!(
                "{} {} timedemo from {}",
                "🚀".cyan(),
                "Starting".cyan().bold(),
                timedemo_path.display().to_string().cyan()
            );
        } else {
            println!("Starting timedemo from {}", timedemo_path.display());
        }

        let start = Instant::now();
        let mut actual_tics = 0;

        while !playback_app.is_finished() {
            playback_app.tick(TicInput::default());
            playback_app.render(&mut framebuffer);
            actual_tics += 1;
        }

        let duration = start.elapsed();
        let fps = f64::from(actual_tics) / duration.as_secs_f64();

        if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
            println!(
                "{} {} timedemo: {} tics in {:.2} seconds ({:.2} fps)",
                "✅".green(),
                "Finished".green().bold(),
                actual_tics.to_string().yellow(),
                duration.as_secs_f64(),
                fps.to_string().green().bold()
            );
        } else {
            println!(
                "Finished timedemo: {} tics in {:.2} seconds ({:.2} fps)",
                actual_tics,
                duration.as_secs_f64(),
                fps
            );
        }

        return Ok(());
    }

    // Headless capture mode: tick N frames, render, save BMP, exit.
    if let Some(ref capture_path) = args.capture {
        let frame_dir = args.capture_dir.as_deref();
        if let Some(dir) = frame_dir {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Failed to create {}", dir.display()))?;
        }
        let capture = if let Some(ref demo_path) = args.playdemo {
            let player = load_demo_player(demo_path)?;
            let mut playback_app = demo_mode::DemoPlaybackApp::new_with_compat(app, player, compat);
            capture_headless_frame(&mut playback_app, args.capture_frames, frame_dir)?
        } else {
            let mut app = app;
            capture_headless_frame(&mut app, args.capture_frames, frame_dir)?
        };

        // A `.raw` path gets the 64,000 palette indices as they are (the
        // format the Chocolate oracle dumps, see tools/oracle); anything
        // else is written as a 24-bit BMP.
        let is_raw = capture_path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("raw"));
        if is_raw {
            std::fs::write(capture_path, capture.framebuffer.as_slice())
        } else {
            write_bmp(
                capture_path,
                &capture.framebuffer,
                &blit_palette,
                capture.active_palette,
            )
        }
        .with_context(|| format!("Failed to write capture: {}", capture_path.display()))?;
        use crossterm::style::Stylize;
        if std::io::IsTerminal::is_terminal(&std::io::stdout()) {
            println!(
                "{} {} frame {} to {}",
                "✅".green(),
                "Captured".green().bold(),
                args.capture_frames.to_string().cyan(),
                capture_path.display().to_string().yellow()
            );
        } else {
            println!(
                "Captured frame {} to {}",
                args.capture_frames,
                capture_path.display()
            );
        }
        return Ok(());
    }

    // Client (netplay) mode: wrap DoomGame in a NetGameApp for network-aware input.
    if let Some(ref addr_str) = args.connect {
        let client = doom_net::NetClient::connect(addr_str, 0).map_err(|e| match e.kind() {
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::ConnectionReset => {
                anyhow::anyhow!(
                    "Connection Failed: The relay server at {addr_str} is not responding."
                )
            }
            _ => anyhow::anyhow!("Connection Failed: {e}"),
        })?;
        let mut net_app = net_mode::NetGameApp::new(app, client);

        let mut event_loop = DoomEventLoop::new()
            .map_err(|e| anyhow::anyhow!("Terminal Initialization Failed: {e}"))?;
        event_loop.set_turn_based_mode(args.turn_based);
        event_loop
            .run(&mut net_app, &blit_palette)
            .map_err(|e| anyhow::anyhow!("Terminal Display Failed: {e}"))?;
        return Ok(());
    }

    // Windowed presentation backend: hand the same DoomGame + palette to the
    // native windowed host instead of the terminal event loop. The default
    // terminal path below is left entirely unchanged.
    if args.present == Present::Window {
        #[cfg(feature = "window")]
        {
            return doom_present::run_windowed(app, blit_palette)
                .map_err(|e| anyhow::anyhow!("Windowed presenter failed: {e}"));
        }
        #[cfg(not(feature = "window"))]
        {
            anyhow::bail!("windowed presenter not compiled in; rebuild with `--features window`");
        }
    }

    // Start the terminal event loop and run until the user quits (Q or Esc).
    let mut event_loop =
        DoomEventLoop::new().map_err(|e| anyhow::anyhow!("Terminal Initialization Failed: {e}"))?;
    event_loop.set_turn_based_mode(args.turn_based);

    // Set renderer mode from --renderer flag.
    // "auto" = detect best graphics protocol; named modes set explicitly (with silent fallback).
    if args.renderer == "auto" {
        if args.turn_based {
            event_loop.set_renderer_mode(RendererMode::Cogmind);
        } else {
            event_loop.set_graphics_protocol(true);
        }
    } else if let Some(mode) = RendererMode::from_str_loose(&args.renderer) {
        event_loop.set_renderer_mode(mode);
    } else {
        use crossterm::style::Stylize;
        if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
            eprintln!(
                "⚠️ {}: unknown --renderer {:?}, using auto-detect",
                "Warning".yellow().bold(),
                args.renderer
            );
        } else {
            eprintln!(
                "Warning: unknown --renderer {:?}, using auto-detect",
                args.renderer
            );
        }
        event_loop.set_graphics_protocol(true);
    }

    if let Some(demo_path) = args.playdemo {
        // Load and parse the demo file.
        let player = load_demo_player(&demo_path)?;
        let mut playback_app = demo_mode::DemoPlaybackApp::new_with_compat(app, player, compat);
        event_loop
            .run(&mut playback_app, &blit_palette)
            .map_err(|e| anyhow::anyhow!("Terminal Display Failed: {e}"))?;

        #[cfg(feature = "telemetry")]
        if let Some(path) = args.telemetry_out.as_deref() {
            if let Err(e) =
                std::fs::write(path, playback_app.inner().gs.telemetry.export_to_geojson())
            {
                log::error!("Failed to write telemetry: {e}");
            } else {
                println!("Telemetry written to {}", path.display());
            }
        }
    } else if let Some(record_path) = args.record {
        // Parse episode/map from the --warp argument.
        let (episode, map) = parse_warp_episode_map(warp_str);
        // Clamp skill to 0-4 (LMP uses 0-based skill internally).
        let skill = args.skill.saturating_sub(1).min(4);
        let header = LmpHeader::new_singleplayer(skill, episode, map);
        let recorder = DemoRecorder::new(header);
        let mut recording_app =
            demo_mode::DemoRecordingWrapper::new_with_compat(app, recorder, record_path, compat);
        event_loop
            .run(&mut recording_app, &blit_palette)
            .map_err(|e| anyhow::anyhow!("Terminal Display Failed: {e}"))?;

        #[cfg(feature = "telemetry")]
        if let Some(path) = args.telemetry_out.as_deref() {
            if let Err(e) =
                std::fs::write(path, recording_app.inner().gs.telemetry.export_to_geojson())
            {
                log::error!("Failed to write telemetry: {e}");
            } else {
                println!("Telemetry written to {}", path.display());
            }
        }
    } else {
        // Normal interactive game path — the ONLY path that touches the config
        // file. Config load/save is deliberately kept out of the demo-verify,
        // timedemo, playdemo, capture, and export early-return paths above so
        // those runs stay pure and bit-exact (no config read, no config write).
        let config_path = resolve_config_path(&args);
        let mut cfg = config::Config::load_or_defaults(&config_path).unwrap_or_else(|e| {
            eprintln!(
                "Warning: could not read config '{}': {e}; using defaults",
                config_path.display()
            );
            config::Config::with_defaults()
        });
        // Resolve settings with config as the baseline and an explicit CLI flag
        // taking precedence (a default-valued flag does not clobber the config).
        apply_config_settings(&mut cfg, &args, overrides);

        let mut app = app;
        let (sfx_volume, music_volume) = config_volumes(&cfg);
        app.apply_volumes(sfx_volume, music_volume);
        app.menu.set_options(options_config::config_options(&cfg));
        event_loop
            .run(&mut app, &blit_palette)
            .map_err(|e| anyhow::anyhow!("Terminal Display Failed: {e}"))?;

        // Persist settings back to the config file on normal exit.
        let (sfx_volume, music_volume) = app.volumes();
        store_config_volumes(&mut cfg, sfx_volume, music_volume);
        options_config::store_config_options(&mut cfg, app.menu.options());
        if let Err(e) = cfg.save(&config_path) {
            eprintln!(
                "Warning: could not write config '{}': {e}",
                config_path.display()
            );
        }

        #[cfg(feature = "telemetry")]
        if let Some(path) = args.telemetry_out.as_deref() {
            if let Err(e) = std::fs::write(path, app.gs.telemetry.export_to_geojson()) {
                log::error!("Failed to write telemetry: {e}");
            } else {
                println!("Telemetry written to {}", path.display());
            }
        }
    }

    Ok(())
}

/// Vanilla default for `sfx_volume` / `music_volume` when the key is missing.
const DEFAULT_VOLUME: u8 = 8;

/// Read `(sfx_volume, music_volume)` from the config, clamped to vanilla's
/// 0–15 scale. A missing or non-integer key falls back to [`DEFAULT_VOLUME`].
fn config_volumes(cfg: &config::Config) -> (u8, u8) {
    let read = |key: &str| {
        cfg.get_int(key).map_or(DEFAULT_VOLUME, |v| {
            u8::try_from(v.clamp(0, 15)).unwrap_or(DEFAULT_VOLUME)
        })
    };
    (read("sfx_volume"), read("music_volume"))
}

/// Write the in-game `(sfx, music)` volumes back to the config for saving.
fn store_config_volumes(cfg: &mut config::Config, sfx_volume: u8, music_volume: u8) {
    cfg.set(
        "sfx_volume",
        config::Value::Int(i64::from(sfx_volume.min(15))),
    );
    cfg.set(
        "music_volume",
        config::Value::Int(i64::from(music_volume.min(15))),
    );
}

/// Resolve the config-file path: `--config PATH` if given, else `default.cfg`
/// in the current working directory (vanilla DOS behavior).
fn resolve_config_path(args: &Args) -> std::path::PathBuf {
    args.config
        .clone()
        .unwrap_or_else(|| std::path::PathBuf::from("default.cfg"))
}

/// Merge config-backed settings with explicit CLI overrides and fold the
/// resolved values back into the store so they persist on save.
///
/// Precedence: config value is the baseline; an explicitly-provided CLI flag
/// wins; a default-valued flag leaves the config value intact. Values with a
/// live engine binding would be applied to the running game here — the current
/// engine has no global sink for screen size / gamma / master volume, so those
/// keys are round-tripped and persisted for vanilla compatibility (see
/// `config.rs` `// note:` annotations) while `screenblocks` demonstrates the
/// CLI-override precedence end to end.
fn apply_config_settings(cfg: &mut config::Config, args: &Args, overrides: CliOverrides) {
    let effective_screenblocks = config::resolve_int(
        cfg.get_int("screenblocks"),
        i64::from(args.screenblocks),
        overrides.screenblocks_explicit,
        9,
    );
    cfg.set("screenblocks", config::Value::Int(effective_screenblocks));
    let effective_detail = config::resolve_int(
        cfg.get_int("detaillevel"),
        i64::from(args.detaillevel),
        overrides.detail_explicit,
        0,
    );
    cfg.set("detaillevel", config::Value::Int(effective_detail));
}

/// The Options settings with explicit `--screenblocks` / `--detaillevel`
/// flags applied on top of `options`.
fn view_options_from_cli(
    mut options: doom_game::menu::OptionSettings,
    args: &Args,
    overrides: CliOverrides,
) -> doom_game::menu::OptionSettings {
    if overrides.screenblocks_explicit {
        options.screenblocks = args.screenblocks;
    }
    if overrides.detail_explicit {
        options.low_detail = args.detaillevel != 0;
    }
    options.clamped()
}

/// Which config-backed settings were provided explicitly on the command line
/// (as opposed to sitting at their clap default). Derived from
/// `ArgMatches::value_source` so a default-valued flag does not clobber a value
/// loaded from the config file.
#[derive(Debug, Default, Clone, Copy)]
struct CliOverrides {
    /// True when `--screenblocks` was passed explicitly.
    screenblocks_explicit: bool,
    /// True when `--detaillevel` was passed explicitly.
    detail_explicit: bool,
}

// ---------------------------------------------------------------------------
// Vanilla CLI parity: response-file (`@file`) expansion + single-dash arg shim
//
// Vanilla/Chocolate Doom accepts single-dash long-style args (`-warp 1 1`,
// `-file a.wad b.wad`) and `@response` files (m_argv.c `M_FindResponseFile`).
// clap can't parse those natively, so before handing argv to clap we:
//   1. expand any `@file` token into its whitespace/quote-tokenized contents
//      (matching Chocolate's `LoadResponseFile` tokenizer), then
//   2. translate the vanilla single-dash forms into the canonical `--long`
//      forms clap already understands. The GNU `--long` flags remain
//      first-class and pass through untouched.
// ---------------------------------------------------------------------------

/// The set of vanilla single-dash args this shim recognizes and translates.
/// A token is only treated as a vanilla flag if it matches one of these
/// exactly, so a value that merely looks like a flag is not mis-translated.
const VANILLA_FLAGS: &[&str] = &[
    "-file",
    "-deh",
    "-warp",
    "-episode",
    "-skill",
    "-nomonsters",
    "-respawn",
    "-fast",
    "-turbo",
    "-timedemo",
    "-playdemo",
    "-record",
    "-loadgame",
    "-config",
];

/// Tokenize the contents of a response file exactly like Chocolate Doom's
/// `LoadResponseFile` (`m_argv.c)`: skip whitespace, and either extract a
/// double-quoted token (stopping at `"` or newline, quotes stripped) or an
/// unquoted token (stopping at the next whitespace).
fn tokenize_response_file(content: &str) -> Vec<String> {
    let bytes: Vec<char> = content.chars().collect();
    let size = bytes.len();
    let mut out = Vec::new();
    let mut k = 0usize;
    while k < size {
        while k < size && bytes[k].is_whitespace() {
            k += 1;
        }
        if k >= size {
            break;
        }
        if bytes[k] == '"' {
            k += 1;
            let start = k;
            while k < size && bytes[k] != '"' && bytes[k] != '\n' {
                k += 1;
            }
            out.push(bytes[start..k].iter().collect());
            k += 1; // consume closing quote (or run past end)
        } else {
            let start = k;
            while k < size && !bytes[k].is_whitespace() {
                k += 1;
            }
            out.push(bytes[start..k].iter().collect());
        }
        k += 1;
    }
    out
}

/// Expand any argv token beginning with `@` by splicing in the tokenized
/// contents of the named response file, in place of the `@file` token.
/// Errors if a referenced file cannot be read (matching vanilla's fatal
/// behavior). argv[0] (the program name) is never treated as a response file.
fn expand_response_files(argv: Vec<String>) -> Result<Vec<String>> {
    let mut out = Vec::with_capacity(argv.len());
    for (i, token) in argv.into_iter().enumerate() {
        if i > 0 && token.starts_with('@') && token.len() > 1 {
            let path = &token[1..];
            let content = std::fs::read_to_string(path).with_context(|| {
                format!("Could not read response file '{path}' (from '{token}')")
            })?;
            out.extend(tokenize_response_file(&content));
        } else {
            out.push(token);
        }
    }
    Ok(out)
}

/// Probe the IWAD named in argv (via `--iwad`/`--wad`/`-iwad`) to decide
/// whether it is a commercial (Doom II) IWAD. Commercial IWADs contain `MAP01`
/// map markers; Doom 1 IWADs contain `E1M1`. Returns `false` (Doom 1) if the
/// IWAD cannot be located or read — the probe is only consulted for `-warp`,
/// and a wrong guess there simply reproduces vanilla's own gamemode ambiguity.
/// This is a self-contained local lump probe (no dependency on other slices).
fn iwad_is_commercial(argv: &[String]) -> bool {
    let mut iwad_path: Option<&str> = None;
    let mut i = 0;
    while i < argv.len() {
        let t = argv[i].as_str();
        if (t == "--iwad" || t == "--wad" || t == "-iwad") && i + 1 < argv.len() {
            iwad_path = Some(argv[i + 1].as_str());
            // last one wins, keep scanning
        }
        i += 1;
    }
    let Some(path) = iwad_path else {
        return false;
    };
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    WadFile::parse(bytes).is_ok_and(|wad| {
        if wad.find_lump("MAP01").is_some() {
            true
        } else {
            // Neither strictly needed, but be explicit: commercial iff a
            // MAPxx marker exists and no ExMy does.
            false
        }
    })
}

/// Returns true if `tok` looks like a numeric argument (used to decide whether
/// a bare `-turbo` consumes a following value).
fn looks_numeric(tok: &str) -> bool {
    !tok.is_empty() && tok.chars().all(|c| c.is_ascii_digit())
}

/// Translate vanilla single-dash args in `argv` into the canonical `--long`
/// forms clap parses. `is_commercial` governs `-warp`'s arg count (Doom II =
/// one map arg; Doom 1 = episode + optional map). Canonical `--long` args and
/// all other tokens pass through unchanged.
#[allow(
    clippy::needless_pass_by_value,
    reason = "takes ownership of argv from env::args"
)]
fn translate_vanilla_args(argv: Vec<String>, is_commercial: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(argv.len() + 4);
    if let Some(prog) = argv.first() {
        out.push(prog.clone());
    }
    let mut i = 1usize;
    // Helper: is the token at `idx` a value (not the start of another arg)?
    let is_value =
        |toks: &[String], idx: usize| -> bool { idx < toks.len() && !toks[idx].starts_with('-') };
    while i < argv.len() {
        let tok = argv[i].as_str();
        if !VANILLA_FLAGS.contains(&tok) {
            // Canonical `--long`, its values, or anything else: pass through.
            out.push(argv[i].clone());
            i += 1;
            continue;
        }
        match tok {
            "-file" => {
                // Consume all following non-dash tokens as PWADs.
                i += 1;
                while is_value(&argv, i) {
                    out.push("--pwad".to_string());
                    out.push(argv[i].clone());
                    i += 1;
                }
            }
            "-deh" => {
                // Consume all following non-dash tokens as patch files.
                i += 1;
                while is_value(&argv, i) {
                    out.push("--deh".to_string());
                    out.push(argv[i].clone());
                    i += 1;
                }
            }
            "-warp" => {
                if is_commercial {
                    // One arg: map number -> MAPxx.
                    if is_value(&argv, i + 1) {
                        let n: u32 = argv[i + 1].parse().unwrap_or(1);
                        out.push("--warp".to_string());
                        out.push(format!("MAP{n:02}"));
                        i += 2;
                    } else {
                        i += 1;
                    }
                } else {
                    // Doom 1: episode + optional map -> E#M# (map defaults 1).
                    if is_value(&argv, i + 1) {
                        let ep: u32 = argv[i + 1].parse().unwrap_or(1);
                        let (map, consumed) = if is_value(&argv, i + 2) {
                            (argv[i + 2].parse().unwrap_or(1), 3)
                        } else {
                            (1u32, 2)
                        };
                        out.push("--warp".to_string());
                        out.push(format!("E{ep}M{map}"));
                        i += consumed;
                    } else {
                        i += 1;
                    }
                }
            }
            "-episode" => {
                // Doom 1 only: episode n, map 1 -> E{n}M1.
                if is_value(&argv, i + 1) {
                    let ep: u32 = argv[i + 1].parse().unwrap_or(1);
                    out.push("--warp".to_string());
                    out.push(format!("E{ep}M1"));
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-skill" => {
                // note: vanilla `-skill n` sets startskill = argv[p+1][0]-'1'
                // (n-1 internal). doom-rs `--skill n` takes 1..5 and does
                // checked_sub(1) internally, an identical mapping, so `-skill n`
                // translates straight to `--skill n` with matching effective skill.
                if is_value(&argv, i + 1) {
                    out.push("--skill".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-nomonsters" => {
                out.push("--nomonsters".to_string());
                i += 1;
            }
            "-respawn" => {
                out.push("--respawn".to_string());
                i += 1;
            }
            "-fast" => {
                out.push("--fast".to_string());
                i += 1;
            }
            "-turbo" => {
                // Optional numeric arg; bare = 200; clamp 10..=400 (vanilla).
                let (scale, consumed) = if i + 1 < argv.len() && looks_numeric(&argv[i + 1]) {
                    (argv[i + 1].parse::<i64>().unwrap_or(200), 2)
                } else {
                    (200i64, 1)
                };
                let scale = scale.clamp(10, 400) as u16;
                out.push("--turbo".to_string());
                out.push(scale.to_string());
                i += consumed;
            }
            "-timedemo" => {
                if is_value(&argv, i + 1) {
                    out.push("--timedemo".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-playdemo" => {
                if is_value(&argv, i + 1) {
                    out.push("--playdemo".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-record" => {
                if is_value(&argv, i + 1) {
                    out.push("--record".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-loadgame" => {
                if is_value(&argv, i + 1) {
                    out.push("--loadgame".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            "-config" => {
                if is_value(&argv, i + 1) {
                    out.push("--config".to_string());
                    out.push(argv[i + 1].clone());
                    i += 2;
                } else {
                    i += 1;
                }
            }
            _ => unreachable!("VANILLA_FLAGS and match arms are in sync"),
        }
    }
    out
}

/// Run the full vanilla-parity preprocessing pipeline over a raw argv:
/// `@file` expansion, then single-dash -> `--long` translation. The IWAD
/// gamemode probe (for `-warp` arg count) is only performed if a vanilla
/// `-warp` token is actually present, to avoid reading the WAD needlessly.
fn preprocess_argv(raw: Vec<String>) -> Result<Vec<String>> {
    let expanded = expand_response_files(raw)?;
    let commercial = if expanded.iter().any(|t| t == "-warp") {
        iwad_is_commercial(&expanded)
    } else {
        false
    };
    Ok(translate_vanilla_args(expanded, commercial))
}

// mimalloc replaces the system allocator: the renderer clones and drops many
// small per-patch buffers every frame, and glibc malloc dominated that cost.
// See docs/adr/0007-mimalloc-allocator.md.
#[cfg(feature = "mimalloc")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    use clap::CommandFactory;
    use clap::FromArgMatches;
    use clap::parser::ValueSource;

    // Vanilla CLI parity (slice 3): expand `@response` files and translate
    // single-dash vanilla args into canonical `--long` forms BEFORE handing
    // argv to clap.
    let raw: Vec<String> = std::env::args().collect();
    let translated = match preprocess_argv(raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("❌ Argument Error: {e}");
            std::process::exit(2);
        }
    };

    // Parse the preprocessed argv through the clap `Command` so we retain the
    // `ArgMatches` needed to compute CLI overrides (slice 2) via `value_source`.
    let matches = match Args::command().try_get_matches_from(translated) {
        Ok(m) => m,
        Err(e) => e.exit(),
    };
    let overrides = CliOverrides {
        screenblocks_explicit: matches.value_source("screenblocks")
            == Some(ValueSource::CommandLine),
        detail_explicit: matches.value_source("detaillevel") == Some(ValueSource::CommandLine),
    };
    let args = match Args::from_arg_matches(&matches) {
        Ok(a) => a,
        Err(e) => e.exit(),
    };
    let is_json = args.json;

    if let Err(err) = run_doom(args, overrides) {
        if is_json {
            // Memory: manually serialize without serde using format!("{:?}", ...) for escaping
            use std::fmt::Write as _;
            let mut error_msg = format!("{err}");
            let mut causes = err.chain().skip(1).peekable();
            if causes.peek().is_some() {
                error_msg.push_str(" \nReason:\n");
                for cause in causes {
                    let _ = writeln!(error_msg, "    {cause}");
                }
            }
            let json_data = format!(r#"{{"error": {:?}}}"#, error_msg.trim_end());
            println!("{json_data}");
        } else {
            use crossterm::style::Stylize;
            if std::io::IsTerminal::is_terminal(&std::io::stderr()) {
                eprintln!("\n❌ {}: {}", "Engine Failure".red().bold(), err);

                let mut causes = err.chain().skip(1).peekable();
                if causes.peek().is_some() {
                    eprintln!("\n↳ {}:", "Reason".red().bold());
                    for cause in causes {
                        eprintln!("    {cause}");
                    }
                }
                eprintln!();
            } else {
                eprintln!("❌ Engine Failure: {err}");

                let mut causes = err.chain().skip(1).peekable();
                if causes.peek().is_some() {
                    eprintln!("↳ Reason:");
                    for cause in causes {
                        eprintln!("    {cause}");
                    }
                }
            }
            eprintln!();
        }
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// BMP frame capture (zero extra dependencies)
// ---------------------------------------------------------------------------

/// Write a 320x200 palette-indexed framebuffer as a 24-bit BMP file.
fn write_bmp(
    path: &std::path::Path,
    fb: &Framebuffer,
    palette: &PaletteLut,
    active_palette: usize,
) -> std::io::Result<()> {
    use std::io::Write;

    const W: usize = 320;
    const H: usize = 200;
    // Each row: W * 3 bytes BGR. Row stride must be 4-byte aligned.
    let row_bytes = W * 3;
    let row_stride = (row_bytes + 3) & !3;
    let pixel_data_size = row_stride * H;
    let file_size = 14 + 40 + pixel_data_size;

    let mut out = std::fs::File::create(path)?;

    // -- BMP file header (14 bytes) --
    out.write_all(b"BM")?;
    out.write_all(&(file_size as u32).to_le_bytes())?;
    out.write_all(&0u32.to_le_bytes())?; // reserved
    out.write_all(&54u32.to_le_bytes())?; // pixel data offset

    // -- DIB header (BITMAPINFOHEADER, 40 bytes) --
    out.write_all(&40u32.to_le_bytes())?;
    out.write_all(&(W as i32).to_le_bytes())?;
    out.write_all(&(H as i32).to_le_bytes())?; // positive = bottom-up
    out.write_all(&1u16.to_le_bytes())?; // planes
    out.write_all(&24u16.to_le_bytes())?; // bits per pixel
    out.write_all(&0u32.to_le_bytes())?; // compression (none)
    out.write_all(&(pixel_data_size as u32).to_le_bytes())?;
    out.write_all(&0u32.to_le_bytes())?; // x ppm
    out.write_all(&0u32.to_le_bytes())?; // y ppm
    out.write_all(&0u32.to_le_bytes())?; // colors used
    out.write_all(&0u32.to_le_bytes())?; // important colors

    // -- Pixel data (bottom-up rows, BGR) --
    let pad = [0u8; 3];
    let pad_len = row_stride - row_bytes;
    for y in (0..H).rev() {
        for x in 0..W {
            let idx = fb.data[y * W + x];
            let rgb = palette.get(active_palette, idx);
            out.write_all(&[rgb.b, rgb.g, rgb.r])?;
        }
        if pad_len > 0 {
            out.write_all(&pad[..pad_len])?;
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Warp string parsing
// ---------------------------------------------------------------------------

/// Vanilla gate: the shareware IWAD refuses external `-file`/`--pwad` merges.
/// Mirrors Chocolate's message ("You cannot -file with the shareware version.
/// Register!"). Any non-shareware mode permits PWADs.
fn check_pwads_allowed(mode: iwad::GameMode, pwad_count: usize) -> Result<()> {
    if mode == iwad::GameMode::Shareware && pwad_count > 0 {
        anyhow::bail!("You cannot -file with the shareware version. Register!");
    }
    Ok(())
}

/// Reject a user-requested `--warp` that is out of range for the detected
/// vanilla game mode, mirroring vanilla/Chocolate episode gating.
///
/// * Commercial (Doom II / Final Doom) uses `MAPxx`; an `E#M#` warp is refused.
/// * Doom-1 family (shareware/registered/retail) uses `E#M#`; a `MAPxx` warp is
///   refused, and the episode number must be within the mode's range
///   (shareware=1, registered=1-3, retail=1-4).
/// * `Indetermined` is not gated (we could not identify the IWAD).
fn validate_warp_for_mode(warp: &str, mode: iwad::GameMode) -> Result<()> {
    let upper = warp.to_uppercase();
    let is_map = upper.starts_with("MAP");
    let is_episode = !is_map && upper.starts_with('E') && upper.contains('M');

    match mode {
        iwad::GameMode::Commercial => {
            if is_episode {
                anyhow::bail!(
                    "This IWAD uses MAPxx levels (Doom II / Final Doom); \
                     '{warp}' is not a valid map. Try e.g. --warp MAP01."
                );
            }
        }
        iwad::GameMode::Shareware | iwad::GameMode::Registered | iwad::GameMode::Retail => {
            if is_map {
                anyhow::bail!(
                    "This IWAD uses episode maps (E#M#); '{warp}' is not a valid \
                     map. Try e.g. --warp E1M1."
                );
            }
            if is_episode {
                let (episode, _map) = parse_warp_episode_map(warp);
                if let Some(max) = mode.max_episode() {
                    if episode < 1 || episode > max {
                        anyhow::bail!(
                            "Episode {episode} is out of range for this IWAD \
                             (valid episodes are 1-{max}). Register the full \
                             version for more episodes."
                        );
                    }
                }
            }
        }
        iwad::GameMode::Indetermined => {}
    }
    Ok(())
}

/// Parse a warp string (e.g. `"E1M1"` or `"MAP03"`) into `(episode, map)`.
///
/// For `E{e}M{m}` format: returns `(e, m)`.
/// For `MAP{xx}` format: returns `(1, xx)`.
/// Falls back to `(1, 1)` on parse failure.
fn parse_warp_episode_map(warp: &str) -> (u8, u8) {
    let upper = warp.to_uppercase();
    if let Some(rest) = upper.strip_prefix('E') {
        // E{e}M{m}
        if let Some(mid) = rest.find('M') {
            let ep_str = &rest[..mid];
            let map_str = &rest[mid + 1..];
            if let (Ok(ep), Ok(map)) = (ep_str.parse::<u8>(), map_str.parse::<u8>()) {
                return (ep, map);
            }
        }
    } else if let Some(rest) = upper.strip_prefix("MAP") {
        if let Ok(map) = rest.parse::<u8>() {
            return (1, map);
        }
    }
    // Fallback
    (1, 1)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use doom_game::{GameState, Mobj, PlayerState, flags};
    use doom_map::{Blockmap, Level, Reject, Sector};
    use doom_types::mobj_kind::MobjKind;

    /// Unique temp path for config-file tests (mirrors `unique_temp_log_path`).
    fn unique_temp_cfg_path(name: &str) -> std::path::PathBuf {
        let mut path = std::env::temp_dir();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time must be after unix epoch")
            .as_nanos();
        path.push(format!("doom-rs-cfg-{name}-{nanos}.cfg"));
        path
    }

    /// The first tic lists every sector; later ones only what changed.
    #[test]
    fn sector_dump_lists_changes_only() {
        let mut level = make_test_level();
        assert!(!level.sectors.is_empty());
        let mut dump = SectorDump::new();
        dump.tic(0, &level);
        assert_eq!(dump.csv.lines().count(), 1 + level.sectors.len());
        dump.tic(1, &level);
        assert_eq!(dump.csv.lines().count(), 1 + level.sectors.len());
        level.sectors[0].floor_height = Fixed16_16::from_int(-8);
        level.sectors[0].floor_flat = *b"nukage1\0";
        level.sectors[0].special = 7;
        dump.tic(2, &level);
        let ceiling = level.sectors[0].ceil_height.raw();
        assert_eq!(
            dump.csv.lines().last(),
            Some(format!("2,0,-524288,{ceiling},NUKAGE1,7").as_str())
        );
    }

    #[test]
    fn config_arg_points_loader_at_custom_path() {
        // Write a config at a custom path, then verify `--config PATH` resolves
        // to it and the loader reads its values.
        let path = unique_temp_cfg_path("custom-path");
        std::fs::write(&path, "screenblocks 4\nsfx_volume 3\n").expect("write cfg");

        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--config",
            path.to_str().unwrap(),
        ])
        .expect("args parse");

        assert_eq!(resolve_config_path(&args), path);
        let cfg = config::Config::load_or_defaults(&resolve_config_path(&args)).expect("load");
        assert_eq!(cfg.get_int("screenblocks"), Some(4));
        assert_eq!(cfg.get_int("sfx_volume"), Some(3));
        // Unset keys still fall back to vanilla defaults.
        assert_eq!(cfg.get_int("music_volume"), Some(8));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn config_default_path_is_default_cfg() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad"]).expect("args parse");
        assert_eq!(
            resolve_config_path(&args),
            std::path::PathBuf::from("default.cfg")
        );
    }

    #[test]
    fn cli_precedence_uses_value_source() {
        use clap::CommandFactory;
        use clap::FromArgMatches;
        use clap::parser::ValueSource;

        // No explicit --screenblocks: value_source is DefaultValue, so a config
        // value must survive.
        let m = Args::command()
            .try_get_matches_from(["doom-app", "--wad", "doom1.wad"])
            .expect("parse");
        let explicit = m.value_source("screenblocks") == Some(ValueSource::CommandLine);
        assert!(!explicit, "unset flag must not read as CommandLine");
        let overrides = CliOverrides {
            screenblocks_explicit: explicit,
            detail_explicit: false,
        };
        let args = Args::from_arg_matches(&m).expect("from matches");
        let mut cfg = config::Config::parse_with_defaults("screenblocks 6\n");
        apply_config_settings(&mut cfg, &args, overrides);
        assert_eq!(
            cfg.get_int("screenblocks"),
            Some(6),
            "default-valued CLI flag must not clobber config"
        );

        // Explicit --screenblocks 4: CLI wins over the config value.
        let m = Args::command()
            .try_get_matches_from(["doom-app", "--wad", "doom1.wad", "--screenblocks", "4"])
            .expect("parse");
        let explicit = m.value_source("screenblocks") == Some(ValueSource::CommandLine);
        assert!(explicit, "explicit flag must read as CommandLine");
        let overrides = CliOverrides {
            screenblocks_explicit: explicit,
            detail_explicit: false,
        };
        let args = Args::from_arg_matches(&m).expect("from matches");
        let mut cfg = config::Config::parse_with_defaults("screenblocks 6\n");
        apply_config_settings(&mut cfg, &args, overrides);
        assert_eq!(
            cfg.get_int("screenblocks"),
            Some(4),
            "explicit CLI value must win over config"
        );
    }

    #[test]
    fn config_save_load_roundtrip_via_disk() {
        let path = unique_temp_cfg_path("disk-roundtrip");
        let mut cfg = config::Config::with_defaults();
        cfg.set("screenblocks", config::Value::Int(7));
        cfg.set("chatmacro0", config::Value::Str("Custom line".to_string()));
        cfg.save(&path).expect("save");

        let reloaded = config::Config::load_or_defaults(&path).expect("load");
        assert_eq!(reloaded.get_int("screenblocks"), Some(7));
        assert_eq!(reloaded.get_str("chatmacro0"), Some("Custom line"));

        let _ = std::fs::remove_file(&path);
    }

    #[derive(Default)]
    struct FakeCaptureApp {
        ticks: u32,
        renders: u32,
        active_palette: usize,
        fill_color: u8,
    }

    impl DoomApp for FakeCaptureApp {
        fn tick(&mut self, _input: TicInput) {
            self.ticks += 1;
            self.fill_color = self.fill_color.wrapping_add(1);
        }

        fn render(&mut self, fb: &mut Framebuffer) {
            self.renders += 1;
            fb.clear(self.fill_color);
        }

        fn active_palette(&self) -> usize {
            self.active_palette
        }
    }
    use doom_renderer::{Framebuffer, StatusBarData};
    use doom_types::weapons::WeaponType;
    use doom_types::{Bam, CompatibilityProfile, Fixed16_16};
    use std::path::PathBuf;

    // -----------------------------------------------------------------------
    // Test helpers
    // -----------------------------------------------------------------------

    /// Build a minimal `Level` suitable for unit tests.
    pub fn make_test_level() -> Level {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let blockmap = Blockmap::parse_lump(&bm_data).expect("blockmap parse");
        let reject = Reject::parse_lump(&[0u8], 1).expect("reject parse");

        Level {
            name: "TEST".to_owned(),
            things: vec![],
            linedefs: vec![],
            sidedefs: vec![],
            vertexes: vec![],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![Sector {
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

    pub fn make_game_state_with_level(level_name: &str) -> GameState {
        let mut gs = GameState::new(level_name);
        let mut mo = Mobj::new(
            MobjKind::Player,
            Fixed16_16::ZERO,
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        mo.health = 100;
        mo.flags = flags::MF_SOLID | flags::MF_SHOOTABLE;
        mo.radius = Fixed16_16::from_int(16);
        mo.height = Fixed16_16::from_int(56);
        let handle = gs.mobjslab.alloc(mo);
        gs.player = PlayerState::pistol_start(handle);
        gs
    }

    pub fn make_game_state() -> GameState {
        make_game_state_with_level("E1M1")
    }

    #[test]
    fn wav_from_f32_mono_writes_valid_header_and_payload_len() {
        let samples = [0.0_f32, 0.5_f32, -0.5_f32, 1.0_f32];
        let wav = wav_from_f32_mono(&samples, 44_100);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]);
        assert_eq!(data_len, 8, "4 mono i16 samples should be 8 bytes");
        assert_eq!(wav.len(), 44 + data_len as usize);
    }

    #[test]
    fn score_total_ticks_sums_all_event_deltas() {
        let score = MusScore {
            header: doom_audio::mus::MusHeader {
                score_length: 0,
                score_start: 0,
                primary_channels: 0,
                secondary_channels: 0,
                instrument_count: 0,
            },
            instruments: Vec::new(),
            events: vec![
                (0, doom_audio::MusEvent::MeasureEnd),
                (7, doom_audio::MusEvent::MeasureEnd),
                (9, doom_audio::MusEvent::ScoreEnd),
            ],
        };
        assert_eq!(score_total_ticks(&score), 16);
    }

    #[test]
    fn config_volumes_reads_and_clamps() {
        let cfg = config::Config::parse_with_defaults("sfx_volume 3\nmusic_volume 99\n");
        assert_eq!(config_volumes(&cfg), (3, 15));
        let cfg = config::Config::parse_with_defaults("sfx_volume -4\n");
        assert_eq!(config_volumes(&cfg), (0, DEFAULT_VOLUME));
        let cfg = config::Config::parse_raw("");
        assert_eq!(config_volumes(&cfg), (DEFAULT_VOLUME, DEFAULT_VOLUME));
    }

    #[test]
    fn config_volumes_round_trip_through_game() {
        // Regression: config volumes were loaded but never applied to the
        // game, and in-game slider changes were never written back.
        let mut cfg = config::Config::parse_with_defaults("sfx_volume 11\nmusic_volume 2\n");
        let mut game = make_doom_game();
        let (sfx, music) = config_volumes(&cfg);
        game.apply_volumes(sfx, music);
        assert_eq!(game.volumes(), (11, 2));

        game.menu.set_volumes(5, 14);
        let (sfx, music) = game.volumes();
        store_config_volumes(&mut cfg, sfx, music);
        assert_eq!(cfg.get_int("sfx_volume"), Some(5));
        assert_eq!(cfg.get_int("music_volume"), Some(14));
    }

    pub fn make_doom_game() -> DoomGame {
        DoomGame::new(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        )
    }

    fn make_test_colormap_with_special_row_32(value: u8) -> ColormapCache {
        let mut data = vec![
            0u8;
            doom_renderer::colormap::COLORMAP_ROWS
                * doom_renderer::colormap::COLORMAP_SIZE
        ];
        for row in 0..doom_renderer::colormap::COLORMAP_ROWS {
            let start = row * doom_renderer::colormap::COLORMAP_SIZE;
            data[start..start + doom_renderer::colormap::COLORMAP_SIZE].fill(row as u8);
        }
        let row_32 = 32 * doom_renderer::colormap::COLORMAP_SIZE;
        data[row_32..row_32 + doom_renderer::colormap::COLORMAP_SIZE].fill(value);
        ColormapCache::from_test_data(data)
    }

    #[test]
    fn current_fixed_colormap_returns_none_without_invulnerability() {
        let game = DoomGame::new_with_compat(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            Some(make_test_colormap_with_special_row_32(0xA5)),
            false,
            None,
            None,
            std::collections::HashMap::new(),
            CompatibilityProfile::VanillaStrict,
        );

        assert!(
            game.current_fixed_colormap().is_none(),
            "no fixed colormap should be selected when invulnerability is inactive"
        );
    }

    #[test]
    fn current_fixed_colormap_uses_row_32_in_vanilla_strict() {
        let mut game = DoomGame::new_with_compat(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            Some(make_test_colormap_with_special_row_32(0xA5)),
            false,
            None,
            None,
            std::collections::HashMap::new(),
            CompatibilityProfile::VanillaStrict,
        );
        game.gs.player.powers[doom_game::player::powers::PW_INVULNERABILITY] = 4 * 32 + 1;

        let row = game
            .current_fixed_colormap()
            .expect("invulnerability should select a fixed colormap");
        assert_eq!(row[0], 0xA5, "strict mode must use COLORMAP row 32");
    }

    #[test]
    fn current_fixed_colormap_keeps_extended_fallback() {
        let mut game = DoomGame::new_with_compat(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            Some(make_test_colormap_with_special_row_32(0xA5)),
            false,
            None,
            None,
            std::collections::HashMap::new(),
            CompatibilityProfile::Extended,
        );
        game.gs.player.powers[doom_game::player::powers::PW_INVULNERABILITY] = 4 * 32 + 1;

        let row = game
            .current_fixed_colormap()
            .expect("invulnerability should select a fixed colormap");
        assert_eq!(
            row[0],
            doom_renderer::INVULN_COLORMAP[0],
            "extended mode should keep the synthetic fallback"
        );
        assert_ne!(
            row[0], 0xA5,
            "extended mode must not use WAD row 32 directly"
        );
    }

    fn make_minimal_blockmap() -> Blockmap {
        let mut bm_data = vec![0u8; 14];
        bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
        bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
        bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
        bm_data[10..12].copy_from_slice(&0x0000u16.to_le_bytes());
        bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        Blockmap::parse_lump(&bm_data).expect("blockmap parse")
    }

    fn make_walk_exit_level_named(level_name: &str) -> Level {
        let reject = Reject::parse_lump(&[0u8], 2).expect("reject parse");
        Level {
            name: level_name.to_string(),
            things: vec![],
            linedefs: vec![doom_map::Linedef {
                from_vertex: 0,
                to_vertex: 1,
                flags: 0x0004,
                special: 52, // W1 exit
                tag: 0,
                right_sidedef: 0,
                left_sidedef: 1,
            }],
            sidedefs: vec![
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"\0\0\0\0\0\0\0\0",
                    lower_texture: *b"\0\0\0\0\0\0\0\0",
                    middle_texture: *b"\0\0\0\0\0\0\0\0",
                    sector: 0,
                },
                doom_map::Sidedef {
                    x_offset: 0,
                    y_offset: 0,
                    upper_texture: *b"\0\0\0\0\0\0\0\0",
                    lower_texture: *b"\0\0\0\0\0\0\0\0",
                    middle_texture: *b"\0\0\0\0\0\0\0\0",
                    sector: 1,
                },
            ],
            vertexes: vec![
                doom_map::Vertex { x: 0, y: -10 },
                doom_map::Vertex { x: 0, y: 10 },
            ],
            segs: vec![],
            ssectors: vec![],
            nodes: vec![],
            sectors: vec![
                Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
                Sector {
                    floor_height: doom_types::Fixed16_16::from_int(0),
                    ceil_height: doom_types::Fixed16_16::from_int(128),
                    floor_flat: *b"FLAT1\0\0\0",
                    ceil_flat: *b"FLAT2\0\0\0",
                    light_level: 192,
                    special: 0,
                    tag: 0,
                },
            ],
            reject,
            blockmap: make_minimal_blockmap(),
        }
    }

    fn make_walk_exit_level() -> Level {
        make_walk_exit_level_named("E1M1")
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "test helper; call sites build the vec inline"
    )]
    fn build_test_wad_bytes_from_lumps(
        kind: [u8; 4],
        lump_payloads: Vec<([u8; 8], Vec<u8>)>,
    ) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&kind);
        data.extend_from_slice(&(lump_payloads.len() as i32).to_le_bytes());
        data.extend_from_slice(&0i32.to_le_bytes());

        let mut offsets = Vec::new();
        for (_, payload) in &lump_payloads {
            let pos = data.len();
            data.extend_from_slice(payload);
            offsets.push((pos, payload.len()));
        }

        let dir_offset = data.len() as i32;
        data[8..12].copy_from_slice(&dir_offset.to_le_bytes());
        for (i, (name, _)) in lump_payloads.iter().enumerate() {
            let (filepos, size) = offsets[i];
            data.extend_from_slice(&(filepos as i32).to_le_bytes());
            data.extend_from_slice(&(size as i32).to_le_bytes());
            data.extend_from_slice(name);
        }

        data
    }

    fn build_test_wad_from_lumps(lump_payloads: Vec<([u8; 8], Vec<u8>)>) -> WadFile {
        let data = build_test_wad_bytes_from_lumps(*b"IWAD", lump_payloads);
        WadFile::parse(data).expect("test WAD parse")
    }

    fn build_test_wad_stack_from_lumps(
        iwad_lumps: Vec<([u8; 8], Vec<u8>)>,
        pwad_lumps: Vec<([u8; 8], Vec<u8>)>,
    ) -> WadStack {
        let mut stack = WadStack::new();
        stack
            .push_iwad(build_test_wad_bytes_from_lumps(*b"IWAD", iwad_lumps))
            .expect("IWAD test stack push");
        if !pwad_lumps.is_empty() {
            stack
                .push_pwad(build_test_wad_bytes_from_lumps(*b"PWAD", pwad_lumps))
                .expect("PWAD test stack push");
        }
        stack
    }

    fn build_minimal_wad_for_maps(map_names: &[&str]) -> WadFile {
        let mut lump_payloads: Vec<([u8; 8], Vec<u8>)> = Vec::new();

        for &map_name in map_names {
            let mut marker = [0u8; 8];
            for (i, &b) in map_name.as_bytes().iter().take(8).enumerate() {
                marker[i] = b.to_ascii_uppercase();
            }

            let mut sector_data = vec![0u8; 26];
            sector_data[0..2].copy_from_slice(&0i16.to_le_bytes());
            sector_data[2..4].copy_from_slice(&128i16.to_le_bytes());
            sector_data[4..12].copy_from_slice(b"FLAT1\0\0\0");
            sector_data[12..20].copy_from_slice(b"FLAT2\0\0\0");
            sector_data[20..22].copy_from_slice(&192i16.to_le_bytes());

            let mut vert_data = vec![0u8; 16];
            let verts = [(0i16, 0i16), (64, 0), (64, 64), (0, 64)];
            for (i, (x, y)) in verts.iter().enumerate() {
                vert_data[i * 4..i * 4 + 2].copy_from_slice(&x.to_le_bytes());
                vert_data[i * 4 + 2..i * 4 + 4].copy_from_slice(&y.to_le_bytes());
            }

            let mut sd_data = vec![0u8; 120];
            for i in 0..4 {
                sd_data[i * 30 + 20..i * 30 + 28].copy_from_slice(b"WALL1\0\0\0");
                sd_data[i * 30 + 28..i * 30 + 30].copy_from_slice(&0u16.to_le_bytes());
            }

            let mut ld_data = vec![0u8; 56];
            let edges = [(0u16, 1u16), (1, 2), (2, 3), (3, 0)];
            for (i, (from, to)) in edges.iter().enumerate() {
                let b = &mut ld_data[i * 14..i * 14 + 14];
                b[0..2].copy_from_slice(&from.to_le_bytes());
                b[2..4].copy_from_slice(&to.to_le_bytes());
                b[10..12].copy_from_slice(&(i as u16).to_le_bytes());
                b[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
            }

            let mut seg_data = vec![0u8; 12];
            seg_data[2..4].copy_from_slice(&1u16.to_le_bytes());

            let mut ss_data = vec![0u8; 4];
            ss_data[0..2].copy_from_slice(&1u16.to_le_bytes());

            let node_data = vec![];

            let mut thing_data = vec![0u8; 10];
            thing_data[6..8].copy_from_slice(&1u16.to_le_bytes());
            thing_data[8..10].copy_from_slice(&7u16.to_le_bytes());

            let reject_data = vec![0u8; 1];

            let mut bm_data = vec![0u8; 14];
            bm_data[4..6].copy_from_slice(&1u16.to_le_bytes());
            bm_data[6..8].copy_from_slice(&1u16.to_le_bytes());
            bm_data[8..10].copy_from_slice(&5u16.to_le_bytes());
            bm_data[10..12].copy_from_slice(&0u16.to_le_bytes());
            bm_data[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());

            lump_payloads.push((marker, Vec::new()));
            lump_payloads.push((*b"THINGS\0\0", thing_data));
            lump_payloads.push((*b"LINEDEFS", ld_data));
            lump_payloads.push((*b"SIDEDEFS", sd_data));
            lump_payloads.push((*b"VERTEXES", vert_data));
            lump_payloads.push((*b"SEGS\0\0\0\0", seg_data));
            lump_payloads.push((*b"SSECTORS", ss_data));
            lump_payloads.push((*b"NODES\0\0\0", node_data));
            lump_payloads.push((*b"SECTORS\0", sector_data));
            lump_payloads.push((*b"REJECT\0\0", reject_data));
            lump_payloads.push((*b"BLOCKMAP", bm_data));
        }

        build_test_wad_from_lumps(lump_payloads)
    }

    fn build_minimal_wad_stack_for_maps(map_names: &[&str]) -> WadStack {
        let wad = build_minimal_wad_for_maps(map_names);
        let mut stack = WadStack::new();
        // Rebuild from bytes so the stack owns the same map data in IWAD position.
        let mut lump_payloads: Vec<([u8; 8], Vec<u8>)> = Vec::new();
        for lump in wad.lumps() {
            let mut name = [0u8; 8];
            let raw = lump.name.as_str().as_bytes();
            for (idx, &byte) in raw.iter().take(8).enumerate() {
                name[idx] = byte;
            }
            lump_payloads.push((name, wad.lump_data(lump).to_vec()));
        }
        stack
            .push_iwad(build_test_wad_bytes_from_lumps(*b"IWAD", lump_payloads))
            .expect("IWAD test stack push");
        stack
    }

    fn unique_temp_log_path(name: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time must be after unix epoch")
            .as_nanos();
        path.push(format!("doom-rs-{name}-{nanos}.log"));
        path
    }

    // -----------------------------------------------------------------------
    // IWAD / game-mode auto-detection (crate::iwad + vanilla gates)
    // -----------------------------------------------------------------------

    use iwad::{GameMission, GameMode, identify_version};
    use std::path::Path;

    /// Neutral path whose filename is not in Chocolate's `iwads[]` table, so
    /// detection is forced to rely purely on lump content.
    fn neutral_iwad_path() -> &'static Path {
        Path::new("/somewhere/unknown.wad")
    }

    #[test]
    fn detect_shareware_from_e1m1_only() {
        let stack = build_minimal_wad_stack_for_maps(&["E1M1", "E1M2"]);
        assert_eq!(
            identify_version(&stack, neutral_iwad_path()),
            (GameMode::Shareware, GameMission::Doom)
        );
    }

    #[test]
    fn detect_registered_from_e1_through_e3() {
        let stack = build_minimal_wad_stack_for_maps(&["E1M1", "E2M1", "E3M1"]);
        assert_eq!(
            identify_version(&stack, neutral_iwad_path()),
            (GameMode::Registered, GameMission::Doom)
        );
    }

    #[test]
    fn detect_retail_when_e4m1_present() {
        let stack = build_minimal_wad_stack_for_maps(&["E1M1", "E2M1", "E3M1", "E4M1"]);
        assert_eq!(
            identify_version(&stack, neutral_iwad_path()),
            (GameMode::Retail, GameMission::Doom)
        );
    }

    #[test]
    fn detect_commercial_from_map01_no_e1m1() {
        let stack = build_minimal_wad_stack_for_maps(&["MAP01", "MAP02"]);
        assert_eq!(
            identify_version(&stack, neutral_iwad_path()),
            (GameMode::Commercial, GameMission::Doom2)
        );
    }

    #[test]
    fn detect_tnt_mission_from_filename() {
        let stack = build_minimal_wad_stack_for_maps(&["MAP01"]);
        assert_eq!(
            identify_version(&stack, Path::new("/wads/tnt.wad")),
            (GameMode::Commercial, GameMission::PackTnt)
        );
    }

    #[test]
    fn detect_plutonia_mission_from_filename() {
        let stack = build_minimal_wad_stack_for_maps(&["MAP01"]);
        assert_eq!(
            identify_version(&stack, Path::new("/wads/plutonia.wad")),
            (GameMode::Commercial, GameMission::PackPlutonia)
        );
    }

    #[test]
    fn detect_chex_from_filename_is_retail() {
        // chex.wad ships only E1M1..E1M5; the filename pins it to retail/chex.
        let stack = build_minimal_wad_stack_for_maps(&["E1M1"]);
        assert_eq!(
            identify_version(&stack, Path::new("/wads/CHEX.WAD")),
            (GameMode::Retail, GameMission::PackChex)
        );
    }

    #[test]
    fn detect_hacx_from_filename_is_commercial() {
        let stack = build_minimal_wad_stack_for_maps(&["MAP01"]);
        assert_eq!(
            identify_version(&stack, Path::new("/wads/hacx.wad")),
            (GameMode::Commercial, GameMission::PackHacx)
        );
    }

    #[test]
    fn shareware_refuses_pwads() {
        // Gate: shareware + any PWAD is an error; other modes permit PWADs.
        assert!(check_pwads_allowed(GameMode::Shareware, 1).is_err());
        assert!(check_pwads_allowed(GameMode::Shareware, 0).is_ok());
        assert!(check_pwads_allowed(GameMode::Registered, 2).is_ok());
        assert!(check_pwads_allowed(GameMode::Commercial, 1).is_ok());
    }

    #[test]
    fn shareware_warp_to_episode_two_is_rejected() {
        assert!(validate_warp_for_mode("E2M1", GameMode::Shareware).is_err());
        // Episode 1 is fine on shareware.
        assert!(validate_warp_for_mode("E1M9", GameMode::Shareware).is_ok());
    }

    #[test]
    fn retail_warp_to_episode_four_is_allowed() {
        assert!(validate_warp_for_mode("E4M1", GameMode::Retail).is_ok());
        // Registered stops at episode 3.
        assert!(validate_warp_for_mode("E4M1", GameMode::Registered).is_err());
        assert!(validate_warp_for_mode("E3M1", GameMode::Registered).is_ok());
    }

    #[test]
    fn warp_format_must_match_family() {
        // Commercial rejects episode-format warps; doom-family rejects MAPxx.
        assert!(validate_warp_for_mode("E1M1", GameMode::Commercial).is_err());
        assert!(validate_warp_for_mode("MAP05", GameMode::Commercial).is_ok());
        assert!(validate_warp_for_mode("MAP01", GameMode::Shareware).is_err());
    }

    #[allow(dead_code)]
    fn music_library_for(
        level_name: &str,
        data: Vec<u8>,
    ) -> std::collections::HashMap<doom_wad::lump::LumpName, std::sync::Arc<[u8]>> {
        let mut library = std::collections::HashMap::new();
        if let Some(lump) = music_lump_for_map(level_name) {
            library.insert(
                doom_wad::lump::LumpName::from_str(&lump),
                std::sync::Arc::<[u8]>::from(data),
            );
        }
        library
    }

    #[allow(dead_code)]
    fn wait_for_music_requests(audio: &AudioSystem, expected: usize) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(100);
        while std::time::Instant::now() < deadline {
            if audio.debug_music_start_count() >= expected {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    // -----------------------------------------------------------------------
    // Finale routing (f_finale.c)
    // -----------------------------------------------------------------------

    #[test]
    fn new_game_starts_the_chosen_episode() {
        assert_eq!(new_game_map(false, 1), doom_game::MapId::new(1, 1));
        assert_eq!(new_game_map(false, 4), doom_game::MapId::new(4, 1));
        assert_eq!(new_game_map(false, 0), doom_game::MapId::new(1, 1));
        assert_eq!(new_game_map(true, 3), doom_game::MapId::doom2(1));
    }

    #[test]
    fn game_identity_sets_up_the_new_game_menu() {
        use doom_game::menu::{MenuPage, MenuResult};
        let mut game = make_doom_game();
        game.menu.set_volumes(3, 9);
        game.menu.open();
        game.set_game_identity(iwad::GameMode::Commercial, iwad::GameMission::Doom2);
        assert!(game.menu.is_doom2());
        assert!(game.menu.is_active(), "an open menu stays open");
        assert_eq!(game.volumes(), (3, 9));

        game.set_game_identity(iwad::GameMode::Retail, iwad::GameMission::Doom);
        assert!(!game.menu.is_doom2());
        game.menu.select(); // New Game -> Episode
        assert_eq!(game.menu.page(), MenuPage::Episode);
        assert_eq!(game.menu.items().len(), 4);

        // Shareware lists three episodes but only starts the first.
        game.set_game_identity(iwad::GameMode::Shareware, iwad::GameMission::Doom);
        assert_eq!(game.menu.items().len(), 3);
        game.menu.move_down();
        let result = game.menu.select();
        assert_eq!(result, Some(MenuResult::MessageShown));
        assert_eq!(
            game.menu.message(),
            Some(doom_game::menu::SHAREWARE_EPISODE_MESSAGE)
        );
    }

    #[test]
    fn finale_mission_follows_logical_gamemission() {
        use doom_game::finale::FinaleMission;
        assert_eq!(
            finale_mission_for(iwad::GameMission::Doom),
            FinaleMission::Doom
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::PackChex),
            FinaleMission::Doom
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::None),
            FinaleMission::Doom
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::Doom2),
            FinaleMission::Doom2
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::PackHacx),
            FinaleMission::Doom2
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::PackTnt),
            FinaleMission::Tnt
        );
        assert_eq!(
            finale_mission_for(iwad::GameMission::PackPlutonia),
            FinaleMission::Plutonia
        );
    }

    #[test]
    fn doom1_finale_runs_and_the_menu_pauses_it() {
        let mut game = make_doom_game();
        game.set_game_identity(iwad::GameMode::Retail, iwad::GameMission::Doom);
        assert!(game.finale_ultimate);
        game.phase_controller = doom_game::GamePhaseController::new(doom_game::MapId::new(1, 8));
        game.gs.exit_request = Some(doom_game::ExitRequest::Normal);
        game.phase_controller.tick(&mut game.gs);
        assert!(matches!(
            game.phase_controller.phase(),
            GamePhase::Finale { .. }
        ));

        for _ in 0..20 {
            game.tick(TicInput::default());
        }
        let count = |g: &DoomGame| {
            g.phase_controller
                .finale()
                .map(doom_game::finale::Finale::count)
        };
        assert_eq!(count(&game), Some(20));

        // Escape opens the menu, which pauses the finale.
        game.tick(TicInput {
            escape_pressed: true,
            ..TicInput::default()
        });
        assert!(game.menu.is_active());
        game.tick(TicInput::default());
        assert_eq!(count(&game), Some(20));
        // Escape again closes it and the finale runs on.
        game.tick(TicInput {
            escape_pressed: true,
            ..TicInput::default()
        });
        assert!(!game.menu.is_active());
        assert_eq!(count(&game), Some(21));

        let mut fb = Framebuffer::new();
        fb.clear(7);
        game.render(&mut fb);
        assert_eq!(fb.get_pixel(0, 0), Some(0), "no flat lump: black");
    }

    #[test]
    fn view_window_follows_the_options_settings() {
        let mut game = make_doom_game();
        assert_eq!(game.view_window(), ViewWindow::new(9, Detail::High));
        let mut options = game.menu.options();
        options.screenblocks = 10;
        options.low_detail = true;
        game.menu.set_options(options);
        assert_eq!(game.view_window(), ViewWindow::new(10, Detail::Low));
    }

    #[test]
    fn minus_and_equals_resize_the_view_outside_the_automap() {
        let mut game = make_doom_game();
        let key = |c: u8| TicInput {
            chatchar: c,
            ..TicInput::default()
        };
        game.tick(key(b'-'));
        assert_eq!(game.menu.options().screenblocks, 8);
        game.tick(key(b'='));
        game.tick(key(b'='));
        assert_eq!(game.menu.options().screenblocks, 10);
        open_automap(&mut game);
        let scale = game.automap.scale();
        game.tick(key(b'-'));
        assert!(game.automap.scale() < scale, "- zooms the automap out");
        assert_eq!(
            game.menu.options().screenblocks,
            10,
            "automap keeps -/= for zoom"
        );
    }

    #[test]
    fn full_screen_view_drops_the_status_bar_and_small_views_get_a_border() {
        let mut game = make_doom_game();
        let mut options = game.menu.options();
        let render_with = |game: &mut DoomGame, blocks: u8| {
            let mut opts = game.menu.options();
            opts.screenblocks = blocks;
            game.menu.set_options(opts);
            let mut fb = Framebuffer::new();
            fb.clear(251);
            game.render(&mut fb);
            fb
        };
        options.screenblocks = 9;
        game.menu.set_options(options);
        // Blocks 9: 288x144 window at (16, 12); border area is repainted
        // (no flat in the test WAD: black), the window holds the view.
        let fb = render_with(&mut game, 9);
        assert_eq!(fb.get_pixel(0, 0), Some(0), "border fill");
        assert_ne!(fb.get_pixel(160, 80), Some(251), "view drawn in the window");
        // Blocks 11: the 3D view covers the whole screen, status bar rows included.
        let fb = render_with(&mut game, 11);
        assert!((0..320).all(|x| fb.get_pixel(x, 199) != Some(251)));
    }

    #[test]
    fn cli_view_flags_override_only_when_explicit() {
        let args = Args::try_parse_from([
            "doom-app",
            "--iwad",
            "doom1.wad",
            "--screenblocks",
            "4",
            "--detaillevel",
            "1",
        ])
        .expect("args parse");
        let base = doom_game::menu::OptionSettings::default();
        let none = CliOverrides::default();
        assert_eq!(view_options_from_cli(base, &args, none), base);
        let both = CliOverrides {
            screenblocks_explicit: true,
            detail_explicit: true,
        };
        let got = view_options_from_cli(base, &args, both);
        assert_eq!((got.screenblocks, got.low_detail), (4, true));
    }

    #[test]
    fn doom2_cast_call_starts_on_a_button_and_keys_kill() {
        let mut game = make_doom_game();
        game.phase_controller
            .start_new_game(doom_game::MapId::doom2(30));
        game.phase_controller.clear_load_request();
        game.set_game_identity(iwad::GameMode::Commercial, iwad::GameMission::Doom2);
        assert!(!game.finale_ultimate);
        game.gs.exit_request = Some(doom_game::ExitRequest::Normal);
        game.phase_controller.tick(&mut game.gs);
        game.phase_controller.advance_to_playing();
        let finale = game.phase_controller.finale().expect("MAP30 text");
        assert_eq!(finale.mission(), doom_game::finale::FinaleMission::Doom2);

        for _ in 0..60 {
            game.tick(TicInput::default());
        }
        game.tick(TicInput {
            buttons: doom_types::bt::BT_ATTACK,
            ..TicInput::default()
        });
        let stage = |g: &DoomGame| {
            g.phase_controller
                .finale()
                .map(doom_game::finale::Finale::stage)
        };
        assert_eq!(stage(&game), Some(doom_game::finale::FinaleStage::Cast));

        game.tick(TicInput {
            console_char: Some(' '),
            ..TicInput::default()
        });
        let cast = *game.phase_controller.finale().expect("cast").cast();
        assert!(cast.death);

        let mut fb = Framebuffer::new();
        fb.clear(7);
        game.render(&mut fb);
        assert_eq!(fb.get_pixel(0, 0), Some(0), "no BOSSBACK: black");
    }

    // -----------------------------------------------------------------------
    // Test 1: AutomapState toggle works through DoomGame
    // -----------------------------------------------------------------------

    #[test]
    fn automap_toggle_via_tab_pressed() {
        let mut game = make_doom_game();
        assert!(!game.automap.active, "automap must start inactive");

        // Simulate Tab press.
        let input = TicInput {
            tab_pressed: true,
            ..TicInput::default()
        };
        game.tick(input);
        assert!(
            game.automap.active,
            "automap must be active after first Tab"
        );

        // Tab again.
        let input2 = TicInput {
            tab_pressed: true,
            ..TicInput::default()
        };
        game.tick(input2);
        assert!(
            !game.automap.active,
            "automap must be inactive after second Tab"
        );
    }

    // -----------------------------------------------------------------------
    // Test 2: AutomapState follows player position
    // -----------------------------------------------------------------------

    #[test]
    fn automap_follows_player_position() {
        let mut game = make_doom_game();

        // Open the automap.
        let input = TicInput {
            tab_pressed: true,
            ..TicInput::default()
        };
        game.tick(input);

        // The player was spawned at (0, 0), so the automap centres there
        // (to the nearest pixel).
        let (cx, cy) = game.automap.center();
        assert!(cx.abs() < 8 << 16, "automap x should track the player");
        assert!(cy.abs() < 8 << 16, "automap y should track the player");
    }

    // -----------------------------------------------------------------------
    // Test 5: StatusBarData from default PlayerState
    // -----------------------------------------------------------------------

    #[test]
    fn statusbar_data_from_default_player() {
        let gs = make_game_state();
        let data = StatusBarData::from_player(&gs.player);

        // Pistol start: health 100, armor 0, weapon = pistol (1).
        assert_eq!(data.health, 100, "pistol start health must be 100");
        assert_eq!(data.armor, 0, "pistol start armor must be 0");
        assert_eq!(data.keys, 0, "pistol start keys must be 0");
        // Weapon 1 = pistol (bullet ammo).
        assert_eq!(
            data.ready_weapon, 1,
            "pistol start weapon must be 1 (pistol)"
        );
    }

    // -----------------------------------------------------------------------
    // Test 6: Cheat message appears and expires
    // -----------------------------------------------------------------------

    #[test]
    fn cheat_message_expires_after_ticking() {
        let mut game = make_doom_game();
        // Manually set a cheat message.
        game.hud_messages.push("Test message".to_string(), 3);

        // Tick 3 times to expire the message.
        for _ in 0..3 {
            game.tick(TicInput::default());
        }
        // After 3 ticks the tics should have reached 0 and on the next tick
        // it should be cleared.
        game.tick(TicInput::default());
        assert!(
            game.hud_messages.is_empty(),
            "cheat message must be None after expiring"
        );
    }

    // -----------------------------------------------------------------------
    // Test 7: DoomGame starts with correct defaults
    // -----------------------------------------------------------------------

    #[test]
    fn doom_game_new_defaults() {
        let game = make_doom_game();
        assert!(!game.automap.active, "automap must start inactive");
        assert!(
            game.automap.cheating == 0,
            "the automap cheat must start off"
        );
        assert!(
            game.hud_messages.is_empty(),
            "cheat_message must start None"
        );
        assert_eq!(
            game.gs.player.viewheight,
            doom_game::player_view::VIEWHEIGHT,
            "player view height must start at the normal standing height"
        );
    }

    #[test]
    fn doom_game_new_syncs_weapon_anim_to_player_weapon() {
        let mut gs = make_game_state();
        gs.player.weapons[WeaponType::Shotgun as usize] = true;
        gs.player.weapon = WeaponType::Shotgun;
        let game = DoomGame::new(
            gs,
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );

        let psp = game.player_sprites();
        assert_eq!(
            (doom_game::tables::sprite_name(psp[0].sprite), psp[0].frame),
            (Some("SHTG"), 0),
            "the weapon sprite must come from the player's psprite state, not always pistol"
        );
    }

    #[test]
    fn player_attack_tick_triggers_weapon_flash_from_psprites() {
        let mut game = make_doom_game();
        for _ in 0..24 {
            game.tick(TicInput::default());
        }

        // Vanilla A_FirePistol runs on PISTOL2 (4 tics into the fire animation)
        // and is what starts the muzzle-flash overlay.
        for _ in 0..5 {
            game.tick(TicInput {
                buttons: doom_types::bt::BT_ATTACK,
                ..TicInput::default()
            });
        }

        let psp = game.player_sprites();
        assert_eq!(psp.len(), 2, "player attack should start the flash psprite");
        assert_eq!(
            (
                doom_game::tables::sprite_name(psp[1].sprite),
                psp[1].frame & 0x7F
            ),
            (Some("PISF"), 0),
            "pistol flash should be vanilla S_PISTOLFLASH (SPR_PISF frame A)"
        );
    }

    #[test]
    fn weapon_sways_when_player_has_momentum() {
        let mut game = make_doom_game();
        // Let the weapon come up into its ready state (A_WeaponReady).
        for _ in 0..24 {
            game.tick(TicInput::default());
        }
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj must exist")
            .momx = Fixed16_16::from_int(4);

        game.tick(TicInput::default());

        let psp = game.gs.player.psprites[doom_game::player::psprite_slots::WEAPON];
        assert!(
            psp.sx != 1 << 16 || psp.sy != doom_game::weapons::WEAPON_TOP,
            "moving player momentum must sway the weapon psprite (sx {:#x}, sy {:#x})",
            psp.sx,
            psp.sy
        );
    }

    #[test]
    fn weapon_switch_lowers_then_raises_new_weapon() {
        let mut game = make_doom_game();
        game.gs.player.weapons[WeaponType::Shotgun as usize] = true;
        for _ in 0..24 {
            game.tick(TicInput::default());
        }

        game.tick(TicInput {
            buttons: doom_types::bt::BT_CHANGE | (2u8 << 3),
            ..TicInput::default()
        });

        assert_eq!(
            game.gs.player.pending_weapon,
            Some(WeaponType::Shotgun),
            "weapon switch should stage the new weapon in the gameplay psprite state"
        );
        assert_eq!(
            game.gs.player.psprites[doom_game::player::psprite_slots::WEAPON].state,
            doom_game::StateNum(doom_game::states::ids::S_PISTOLDOWN),
            "weapon switch should start by lowering the current weapon psprite"
        );

        for _ in 0..80 {
            game.tick(TicInput::default());
        }

        let psp = game.player_sprites();
        assert_eq!(
            doom_game::tables::sprite_name(psp[0].sprite),
            Some("SHTG"),
            "after the transition finishes the weapon sprite must be the new weapon"
        );
        assert!(
            game.gs.player.pending_weapon.is_none(),
            "pending weapon must clear once the new weapon is raised"
        );
    }

    #[test]
    fn dead_player_view_height_lowers_toward_floor() {
        use doom_game::player_view::{DEAD_VIEWHEIGHT, VIEWHEIGHT};
        let mut game = make_doom_game();
        game.gs.player.apply_damage(200);
        assert!(
            game.gs.player.is_dead(),
            "player must be dead for death view test"
        );

        game.tick(TicInput::default());
        assert_eq!(
            game.gs.player.viewheight,
            VIEWHEIGHT - Fixed16_16::from_int(1),
            "dead player view height must start lowering one unit per tic"
        );

        for _ in 0..128 {
            game.tick(TicInput::default());
        }

        assert_eq!(
            game.gs.player.viewheight, DEAD_VIEWHEIGHT,
            "dead player view height must clamp to the low vanilla death view"
        );
    }

    #[test]
    fn debug_log_includes_far_enemy_ai_state() {
        let log_path = unique_temp_log_path("far-enemy");
        let log_file = std::fs::File::create(&log_path).expect("temp debug log must open");
        let mut game = DoomGame::new(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            Some(log_file),
            None,
            std::collections::HashMap::new(),
        );

        let mut imp = Mobj::new(
            MobjKind::Imp,
            Fixed16_16::from_int(5000),
            Fixed16_16::ZERO,
            Bam::ZERO,
        );
        imp.health = 60;
        imp.flags = flags::MF_SOLID | flags::MF_SHOOTABLE | flags::MF_COUNTKILL;
        imp.state = doom_game::tables::mobjinfo()[MobjKind::Imp as usize].spawn_state;
        imp.tics = 10;
        imp.threshold = 60;
        imp.reactiontime = 18;
        imp.movecount = 7;
        imp.subsector = 3;
        let imp_handle = game.gs.mobjslab.alloc(imp);

        game.dlog_live_enemies();
        game.debug_log
            .as_ref()
            .expect("debug log should still be present")
            .sync_all()
            .expect("debug log should flush");
        drop(game);

        let log_text = std::fs::read_to_string(&log_path).expect("debug log should be readable");
        let _ = std::fs::remove_file(&log_path);

        assert!(
            log_text.contains("enemy idx="),
            "debug log should include enemy handle identity, got: {log_text}"
        );
        assert!(
            log_text.contains("Imp"),
            "debug log should include the far enemy kind, got: {log_text}"
        );
        assert!(
            log_text.contains(&format!("idx={}", imp_handle.index)),
            "debug log should include the far enemy handle index, got: {log_text}"
        );
        assert!(
            log_text.contains("threshold=60")
                && log_text.contains("reaction=18")
                && log_text.contains("movecount=7")
                && log_text.contains("subsector=3"),
            "debug log should include AI state fields for diagnosis, got: {log_text}"
        );
    }

    #[test]
    fn debug_log_ignores_frame_timing_diagnostics() {
        let log_path = unique_temp_log_path("frame-timing-ignored");
        let log_file = std::fs::File::create(&log_path).expect("temp debug log must open");
        let mut game = DoomGame::new(
            make_game_state(),
            make_test_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            Some(log_file),
            None,
            std::collections::HashMap::new(),
        );

        <DoomGame as DoomApp>::on_frame_timings(&mut game, 5_000, 18_000, 2_000);
        game.debug_log
            .as_ref()
            .expect("debug log should still be present")
            .sync_all()
            .expect("debug log should flush");
        drop(game);

        let log_text = std::fs::read_to_string(&log_path).expect("debug log should be readable");
        let _ = std::fs::remove_file(&log_path);

        assert!(
            !log_text.contains("slow-frame"),
            "frame timing diagnostics should not be written to the debug log, got: {log_text}"
        );
    }

    // -----------------------------------------------------------------------
    // Test 8: draw_cheat_message_overlay does not panic
    // -----------------------------------------------------------------------

    #[test]
    fn draw_cheat_message_overlay_does_not_panic() {
        let mut fb = Framebuffer::new();
        let mut queue = doom_renderer::HudMessageQueue::new(4);
        queue.push("Degreelessness Mode On".to_string(), 100);
        draw_cheat_message_overlay(&mut fb, &queue);
        // Verify something was drawn (the background bar at minimum).
        let has_non_zero = fb.data[..320 * 9].iter().any(|&b| b != 0);
        assert!(
            has_non_zero,
            "cheat overlay must draw visible pixels in the top rows"
        );
    }

    // -----------------------------------------------------------------------
    // Test 9: draw_cheat_message_overlay with empty string
    // -----------------------------------------------------------------------

    #[test]
    fn draw_cheat_message_overlay_empty_string_no_panic() {
        let mut fb = Framebuffer::new();
        let mut queue = doom_renderer::HudMessageQueue::new(4);
        queue.push(String::new(), 100);
        draw_cheat_message_overlay(&mut fb, &queue);
        // Empty message: only background bar drawn (all black), no crash.
    }

    // -----------------------------------------------------------------------
    // Test 10: mini_glyph returns expected patterns
    // -----------------------------------------------------------------------

    #[test]
    fn mini_glyph_space_is_blank() {
        let glyph = mini_glyph(' ');
        assert!(
            glyph.iter().all(|&row| row == 0),
            "space glyph must be all zeros"
        );
    }

    // -----------------------------------------------------------------------
    // Test 11: mini_glyph letter has non-zero rows
    // -----------------------------------------------------------------------

    #[test]
    fn mini_glyph_letter_a_has_pixels() {
        let glyph = mini_glyph('A');
        let non_zero_rows = glyph.iter().filter(|&&row| row != 0).count();
        assert!(
            non_zero_rows >= 4,
            "letter A glyph must have at least 4 non-zero rows, got {non_zero_rows}"
        );
    }

    // -----------------------------------------------------------------------
    // Test 12: chatchar-based cheat integration via DoomGame tick
    // -----------------------------------------------------------------------

    #[test]
    fn a_typed_cheat_fires_once_through_the_single_detector() {
        // Real key input fills both `console_char` and `chatchar`; before
        // M12f two detectors both applied the cheat.
        let mut game = make_doom_game();
        for ch in "iddqd".chars() {
            game.tick(TicInput {
                console_char: Some(ch),
                chatchar: u8::try_from(ch).unwrap_or(0),
                ..TicInput::default()
            });
        }
        assert!(game.gs.player.god_mode, "one toggle, not two");
        let shown: Vec<_> = game
            .hud_messages
            .active_messages()
            .iter()
            .map(doom_renderer::HudMessage::text)
            .collect();
        assert_eq!(shown, [doom_game::strings::STSTR_DQDON]);
    }

    #[test]
    fn console_lines_run_vanilla_cheats() {
        let mut game = make_doom_game();
        assert_eq!(
            game.console_cheat("IDDQD").as_deref(),
            Some(doom_game::strings::STSTR_DQDON)
        );
        assert!(game.gs.player.god_mode);
        assert_eq!(game.console_cheat("hello"), None);
        // A warp to a map the WAD lacks changes nothing.
        assert_eq!(
            game.console_cheat("idclev19").as_deref(),
            Some(doom_game::strings::STSTR_CLEV)
        );
        assert_eq!(game.gs.level_name, make_doom_game().gs.level_name);
    }

    #[test]
    fn iddt_only_works_with_the_automap_up() {
        let mut game = make_doom_game();
        let type_iddt = |game: &mut DoomGame| {
            for &ch in b"iddt" {
                game.tick(TicInput {
                    chatchar: ch,
                    ..TicInput::default()
                });
            }
        };
        type_iddt(&mut game);
        assert_eq!(game.automap.cheating, 0);
        game.automap.active = true;
        type_iddt(&mut game);
        assert_eq!(game.automap.cheating, 1);
        type_iddt(&mut game);
        assert_eq!(game.automap.cheating, 2);
        type_iddt(&mut game);
        assert_eq!(game.automap.cheating, 0);
    }

    fn open_automap(game: &mut DoomGame) {
        // The test level has no geometry: give the automap bounds to work in.
        game.level.vertexes = vec![
            doom_map::lumps::Vertex { x: -512, y: -512 },
            doom_map::lumps::Vertex { x: 512, y: 512 },
        ];
        game.tick(TicInput {
            tab_pressed: true,
            ..TicInput::default()
        });
        assert!(game.automap.active);
    }

    #[test]
    fn automap_keys_toggle_grid_and_follow_with_messages() {
        let mut game = make_doom_game();
        open_automap(&mut game);
        game.tick(TicInput {
            chatchar: b'g',
            ..TicInput::default()
        });
        assert!(game.automap.grid);
        assert!(
            game.hud_messages
                .active_messages()
                .iter()
                .any(|m| m.text() == "Grid ON")
        );
        game.tick(TicInput {
            chatchar: b'm',
            ..TicInput::default()
        });
        assert!(game.automap.marks()[0].is_some());
        // Map keys do nothing with the automap closed.
        game.tick(TicInput {
            tab_pressed: true,
            ..TicInput::default()
        });
        game.tick(TicInput {
            chatchar: b'g',
            ..TicInput::default()
        });
        assert!(
            game.automap.grid,
            "g is not an automap key while it is closed"
        );
    }

    #[test]
    fn arrows_pan_the_automap_instead_of_moving_outside_follow_mode() {
        let mut game = make_doom_game();
        open_automap(&mut game);
        game.tick(TicInput {
            chatchar: b'f',
            ..TicInput::default()
        });
        assert!(!game.automap.follow);
        let start = game.automap.center();
        let player = game.player_map_pos();
        game.tick(TicInput {
            forward_move: 50,
            menu_up: true,
            ..TicInput::default()
        });
        assert!(game.automap.center().1 > start.1, "up pans north");
        assert_eq!(game.player_map_pos(), player, "the player stays put");
    }

    #[test]
    fn rendering_the_automap_draws_the_map_not_the_3d_view() {
        let mut game = make_doom_game();
        open_automap(&mut game);
        let mut fb = Framebuffer::new();
        fb.clear(7);
        game.render(&mut fb);
        // AM_Drawer clears the 320x168 map area to black.
        assert!(fb.data[..320 * 168].iter().all(|&c| c != 7));
    }

    #[test]
    fn a_new_level_closes_the_automap() {
        let mut game = make_doom_game();
        open_automap(&mut game);
        game.handle_menu_result(doom_game::menu::MenuResult::StartGame {
            episode: 1,
            skill: 2,
        });
        assert!(!game.automap.active);
    }

    #[test]
    fn level_title_uses_the_mission_and_map() {
        let mut game = make_doom_game();
        game.gs.level_name = "E1M1".into();
        assert_eq!(game.level_title(), "E1M1: Hangar");
        game.gs.level_name = "MAP01".into();
        game.phase_controller
            .set_mission(doom_game::finale::FinaleMission::Plutonia);
        assert_eq!(game.level_title(), "level 1: congo");
        game.gs.level_name = "NOTAMAP".into();
        assert_eq!(game.level_title(), "");
    }

    #[test]
    fn chatchar_cheat_sets_god_mode() {
        let mut game = make_doom_game();
        assert!(!game.gs.player.god_mode, "god_mode must start false");

        // Feed "iddqd" via chatchar one character per tic.
        for &ch in b"iddqd" {
            let input = TicInput {
                chatchar: ch,
                ..TicInput::default()
            };
            game.tick(input);
        }

        assert!(
            game.gs.player.god_mode,
            "god_mode must be true after typing iddqd via chatchar"
        );
        assert!(
            !game.hud_messages.is_empty(),
            "cheat_message must be set after cheat activation"
        );
    }

    #[test]
    fn player_message_moves_onto_the_hud_once() {
        let mut game = make_doom_game();

        game.gs.player.message = Some(doom_game::strings::PD_BLUEK.into());
        game.show_player_message();
        game.show_player_message();

        assert_eq!(
            game.hud_messages
                .active_messages()
                .first()
                .map(doom_renderer::HudMessage::text),
            Some("You need a blue key to open this door"),
            "locked door feedback should surface the classic Doom HUD message"
        );
        assert_eq!(game.hud_messages.active_messages().len(), 1);
        assert_eq!(game.gs.player.message.as_deref(), None);
    }

    #[test]
    #[cfg(not(feature = "loom"))]
    fn game_without_title_starts_level_music_immediately() {
        let audio = AudioSystem::try_open_null().expect("null audio must succeed");
        let game = DoomGame::new(
            make_game_state(),
            make_test_level(),
            Some(audio),
            music_library_for("E1M1", vec![1, 2, 3, 4]),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );

        let audio = game.audio.as_ref().expect("audio must be present");
        wait_for_music_requests(audio, 1);
        assert_eq!(audio.debug_music_start_count(), 1);
    }

    #[test]
    #[cfg(not(feature = "loom"))]
    fn starting_game_from_title_starts_level_music() {
        let audio = AudioSystem::try_open_null().expect("null audio must succeed");
        let mut game = DoomGame::new(
            make_game_state(),
            make_test_level(),
            Some(audio),
            music_library_for("E1M1", vec![1, 2, 3, 4]),
            None,
            None,
            None,
            None,
            true,
            None,
            None,
            std::collections::HashMap::new(),
        );

        for _ in 0..3 {
            let input = TicInput {
                menu_select: true,
                ..TicInput::default()
            };
            game.tick(input);
        }

        assert!(
            game.title_screen.is_none(),
            "title screen should be dismissed"
        );
        let audio = game.audio.as_ref().expect("audio must be present");
        wait_for_music_requests(audio, 1);
        assert_eq!(audio.debug_music_start_count(), 1);
    }

    #[test]
    #[cfg(not(feature = "loom"))]
    fn start_level_music_resolves_from_current_level_name() {
        let audio = AudioSystem::try_open_null().expect("null audio must succeed");
        let mut music_library = music_library_for("E1M1", vec![1, 2, 3, 4]);
        music_library.extend(music_library_for("MAP01", vec![5, 6, 7, 8]));
        let mut game = DoomGame::new(
            make_game_state(),
            make_test_level(),
            Some(audio),
            music_library,
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );

        let audio = game.audio.as_ref().expect("audio must be present");
        wait_for_music_requests(audio, 1);
        assert_eq!(audio.debug_music_start_count(), 1);

        game.gs.level_name = "MAP01".to_string();
        game.start_level_music();

        wait_for_music_requests(audio, 2);
        assert_eq!(audio.debug_music_start_count(), 2);
    }

    #[test]
    fn load_music_library_includes_intermission_lumps() {
        let wad = build_test_wad_stack_from_lumps(
            vec![
                (*b"D_INTER\0", vec![1, 2, 3, 4]),
                (*b"D_DM2INT", vec![5, 6, 7, 8]),
                (*b"D_VICTOR", vec![9]),
                (*b"D_BUNNY\0", vec![10]),
            ],
            Vec::new(),
        );

        let library = load_music_library(&wad);

        assert_eq!(
            library.get(&doom_wad::lump::LumpName::from_str("D_INTER")),
            Some(&std::sync::Arc::<[u8]>::from(vec![1, 2, 3, 4]))
        );
        assert_eq!(
            library.get(&doom_wad::lump::LumpName::from_str("D_DM2INT")),
            Some(&std::sync::Arc::<[u8]>::from(vec![5, 6, 7, 8]))
        );
        // The finale tunes too, so `F_StartFinale` and the bunny scroll play.
        assert_eq!(
            library.get(&doom_wad::lump::LumpName::from_str("D_VICTOR")),
            Some(&std::sync::Arc::<[u8]>::from(vec![9]))
        );
        assert_eq!(
            library.get(&doom_wad::lump::LumpName::from_str("D_BUNNY")),
            Some(&std::sync::Arc::<[u8]>::from(vec![10]))
        );
    }

    #[test]
    fn held_attack_on_exit_does_not_skip_intermission_summary() {
        let mut game = DoomGame::new(
            make_game_state(),
            make_walk_exit_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj should exist")
            .momx = Fixed16_16::from_int(40);

        game.tick(TicInput {
            buttons: doom_types::bt::BT_ATTACK,
            ..TicInput::default()
        });
        game.tick(TicInput {
            buttons: doom_types::bt::BT_ATTACK,
            ..TicInput::default()
        });

        let renderer = game
            .intermission_renderer
            .as_ref()
            .expect("intermission renderer should exist after level exit");
        assert!(
            !renderer.is_done(),
            "held attack from gameplay must not auto-skip the intermission summary on entry"
        );
    }

    #[test]
    #[cfg(not(feature = "loom"))]
    fn level_exit_starts_intermission_music_then_next_level_music() {
        let audio = AudioSystem::try_open_null().expect("null audio must succeed");
        let mut music_library = music_library_for("E1M1", vec![1, 2, 3, 4]);
        music_library.extend(music_library_for("E1M2", vec![5, 6, 7, 8]));
        music_library.insert(
            doom_wad::lump::LumpName::from_str("D_INTER"),
            std::sync::Arc::<[u8]>::from(vec![9, 10, 11, 12]),
        );
        let mut game = DoomGame::new(
            make_game_state(),
            make_walk_exit_level(),
            Some(audio),
            music_library,
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );
        game.attach_wad_for_transitions(
            Skill::Medium,
            build_minimal_wad_stack_for_maps(&["E1M1", "E1M2"]),
        );
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj should exist")
            .momx = Fixed16_16::from_int(40);

        wait_for_music_requests(game.audio.as_ref().expect("audio must be present"), 1);

        game.tick(TicInput::default());
        wait_for_music_requests(game.audio.as_ref().expect("audio must be present"), 2);
        assert_eq!(
            game.audio
                .as_ref()
                .expect("audio must be present")
                .debug_music_start_count(),
            2,
            "entering intermission should start the intermission track"
        );

        for _ in 0..350 {
            game.tick(TicInput::default());
        }

        wait_for_music_requests(game.audio.as_ref().expect("audio must be present"), 3);
        assert_eq!(
            game.audio
                .as_ref()
                .expect("audio must be present")
                .debug_music_start_count(),
            3,
            "loading the next level should start its map music after intermission"
        );
        assert_eq!(game.gs.level_name, "E1M2");
    }

    #[test]
    fn level_exit_renders_intermission_summary() {
        let mut game = DoomGame::new(
            make_game_state(),
            make_walk_exit_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj should exist")
            .momx = Fixed16_16::from_int(40);

        game.tick(TicInput::default());

        let mut fb = Framebuffer::new();
        game.render(&mut fb);
        assert!(
            fb.get_pixel(160, 199) == Some(0),
            "level exit should replace the gameplay HUD with the intermission screen"
        );
    }

    #[test]
    fn level_exit_advances_to_next_level_after_intermission() {
        let mut game = DoomGame::new(
            make_game_state(),
            make_walk_exit_level(),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );
        game.attach_wad_for_transitions(
            Skill::Medium,
            build_minimal_wad_stack_for_maps(&["E1M1", "E1M2"]),
        );
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj should exist")
            .momx = Fixed16_16::from_int(40);

        game.tick(TicInput::default());
        for _ in 0..350 {
            game.tick(TicInput::default());
        }

        assert_eq!(
            game.gs.level_name, "E1M2",
            "after finishing E1M1 and waiting through intermission, the next level should load"
        );
    }

    #[test]
    fn doom2_level_exit_advances_to_map02_after_intermission() {
        let mut game = DoomGame::new(
            make_game_state_with_level("MAP01"),
            make_walk_exit_level_named("MAP01"),
            None,
            std::collections::HashMap::new(),
            None,
            None,
            None,
            None,
            false,
            None,
            None,
            std::collections::HashMap::new(),
        );
        game.attach_wad_for_transitions(
            Skill::Medium,
            build_minimal_wad_stack_for_maps(&["MAP01", "MAP02"]),
        );
        game.gs
            .mobjslab
            .get_mut(game.gs.player.handle)
            .expect("player mobj should exist")
            .momx = Fixed16_16::from_int(40);

        game.tick(TicInput::default());
        for _ in 0..350 {
            game.tick(TicInput::default());
        }

        assert_eq!(
            game.gs.level_name, "MAP02",
            "after finishing MAP01 and waiting through intermission, the next level should load"
        );
    }

    // ===================================================================
    // Tests for AnimState, PaletteFlash, SwitchList, scrolling walls
    // ===================================================================

    // -----------------------------------------------------------------------
    // Test 13: DoomGame creates with AnimState initialized
    // -----------------------------------------------------------------------

    #[test]
    fn doom_game_creates_with_anim_state_initialized() {
        let game = make_doom_game();
        // AnimState should start at tic 0 with all standard sequences loaded.
        assert_eq!(
            game.anim_state.tic_count(),
            0,
            "AnimState tic_count must start at 0"
        );
        assert!(
            !game.anim_state.sequences().is_empty(),
            "AnimState must have animation sequences loaded"
        );
    }

    // -----------------------------------------------------------------------
    // Test 14: DoomGame creates with PaletteFlash initialized
    // -----------------------------------------------------------------------

    #[test]
    fn doom_game_creates_with_palette_flash_initialized() {
        let game = make_doom_game();
        assert_eq!(
            game.palette_flash.active_palette(),
            0,
            "PaletteFlash must start at palette 0 (no flash)"
        );
        assert_eq!(
            game.palette_flash.remaining(),
            0,
            "PaletteFlash remaining must be 0 at creation"
        );
    }

    // -----------------------------------------------------------------------
    // Test 15: active_palette returns 0 by default (no flash)
    // -----------------------------------------------------------------------

    #[test]
    fn active_palette_returns_zero_by_default() {
        let game = make_doom_game();
        assert_eq!(
            game.active_palette(),
            0,
            "active_palette() must return 0 when no flash is active"
        );
    }

    // -----------------------------------------------------------------------
    // Test 16: PaletteFlash tick integration (trigger -> non-zero -> decays)
    // -----------------------------------------------------------------------

    #[test]
    fn palette_flash_tick_integration() {
        let mut game = make_doom_game();

        // Manually trigger a pain flash (palette 4, 3 tics duration).
        game.palette_flash.trigger(4, 3);
        assert_eq!(
            game.active_palette(),
            4,
            "active_palette must be 4 after trigger"
        );

        // Tick 3 times (palette_flash.tick is called inside game.tick).
        for _ in 0..3 {
            game.tick(TicInput::default());
        }

        // After 3 tics the flash should have expired back to 0.
        assert_eq!(
            game.active_palette(),
            0,
            "active_palette must return to 0 after flash duration expires"
        );
    }

    // -----------------------------------------------------------------------
    // Test 17: AnimState tick integration (tic count advances)
    // -----------------------------------------------------------------------

    #[test]
    fn anim_state_tick_integration() {
        let mut game = make_doom_game();
        assert_eq!(game.anim_state.tic_count(), 0);

        // Each game.tick() should advance anim_state by one.
        game.tick(TicInput::default());
        assert_eq!(
            game.anim_state.tic_count(),
            1,
            "AnimState tic_count must advance by 1 after one tick"
        );

        for _ in 0..9 {
            game.tick(TicInput::default());
        }
        assert_eq!(
            game.anim_state.tic_count(),
            10,
            "AnimState tic_count must be 10 after 10 ticks"
        );
    }

    // -----------------------------------------------------------------------
    // Test 18: Scrolling walls initialized during DoomGame::new
    // -----------------------------------------------------------------------

    #[test]
    fn scrolling_walls_initialized_during_new() {
        // Our test level has no linedefs with special 48/85, so scrolling_walls
        // should be empty. The important thing is that init_scrolling_walls ran
        // without panicking.
        let game = make_doom_game();
        let offset = game.gs.get_scroll_offset(0);
        assert_eq!(
            offset,
            (0, 0),
            "get_scroll_offset must return (0, 0) for a level with no scrolling walls"
        );
    }

    #[test]
    fn face_keeps_moving_while_the_menu_pauses_the_game() {
        let mut game = make_doom_game();
        game.menu.open();
        let before = (game.gs.tic_num, game.gs.m_random.index());
        game.tick(TicInput::default());
        assert_eq!(game.gs.tic_num, before.0, "the playsim is paused");
        assert_eq!(game.gs.m_random.index(), before.1 + 1);
    }

    /// The melt to a level's first frame draws 320 bytes, once.
    #[test]
    fn first_frame_of_a_level_skips_the_melt_bytes() {
        let mut game = make_doom_game();
        let mut fb = Framebuffer::new();
        let start = game.gs.m_random.index();
        game.render(&mut fb);
        game.render(&mut fb);
        assert_eq!(game.gs.m_random.index(), start.wrapping_add(64));
    }

    // -----------------------------------------------------------------------
    // Test 19: Pain flash triggers on health decrease
    // -----------------------------------------------------------------------

    #[test]
    fn pain_flash_triggers_on_health_decrease() {
        let mut game = make_doom_game();
        assert_eq!(game.active_palette(), 0, "no flash initially");

        // Simulate damage by directly reducing the mobj's health and the
        // player's health (mirroring what damage_mobj does in the game).
        let handle = game.gs.player.handle;
        if let Some(mo) = game.gs.mobjslab.get_mut(handle) {
            mo.health = 70; // was 100, so 30 damage
        }
        game.gs.player.set_health_capped(70, 100);

        // prev_health is 100 (captured at creation). After tick, the game
        // should detect health dropped 100 -> 70 = 30 damage.
        game.tick(TicInput::default());

        // The flash should now be active. 30 / 8 = 3, clamped to [1,8] = 3.
        assert_eq!(
            game.palette_flash.active_palette(),
            3,
            "pain flash palette should be 3 for 30 damage (30/8 = 3)"
        );
        assert!(
            game.palette_flash.remaining() > 0,
            "pain flash should have remaining tics"
        );
    }

    // -----------------------------------------------------------------------
    // Test 20: SwitchList initialized with pairs
    // -----------------------------------------------------------------------

    #[test]
    fn switch_list_initialized_with_pairs() {
        let game = make_doom_game();
        assert_eq!(
            game.switch_list.len(),
            29,
            "SwitchList must have 29 standard Doom switch pairs"
        );
        assert!(!game.switch_list.is_empty(), "SwitchList must not be empty");
        // Verify bidirectional lookup works.
        assert!(
            game.switch_list.get_opposite(b"SW1EXIT\0").is_some(),
            "SW1EXIT should have an opposite in the switch list"
        );
    }

    // -----------------------------------------------------------------------
    // Test 21: Pain flash does NOT trigger when health stays the same
    // -----------------------------------------------------------------------

    #[test]
    fn no_pain_flash_when_health_unchanged() {
        let mut game = make_doom_game();

        // Tick without any damage.
        game.tick(TicInput::default());

        assert_eq!(
            game.active_palette(),
            0,
            "active_palette must remain 0 when player takes no damage"
        );
    }

    // -----------------------------------------------------------------------
    // Test 22: Pain flash palette scales with damage amount
    // -----------------------------------------------------------------------

    #[test]
    fn pain_flash_palette_scales_with_damage() {
        // Small damage (7 HP): palette = max(7/8, 1) = 1
        {
            let mut game = make_doom_game();
            let handle = game.gs.player.handle;
            if let Some(mo) = game.gs.mobjslab.get_mut(handle) {
                mo.health = 93;
            }
            game.gs.player.set_health_capped(93, 100);
            game.tick(TicInput::default());
            assert_eq!(
                game.palette_flash.active_palette(),
                1,
                "7 damage should give palette 1 (7/8=0, clamped to 1)"
            );
        }

        // Large damage (80 HP): palette = min(80/8, 8) = 8
        {
            let mut game = make_doom_game();
            let handle = game.gs.player.handle;
            if let Some(mo) = game.gs.mobjslab.get_mut(handle) {
                mo.health = 20;
            }
            game.gs.player.set_health_capped(20, 100);
            game.tick(TicInput::default());
            assert_eq!(
                game.palette_flash.active_palette(),
                8,
                "80 damage should give palette 8 (80/8=10, clamped to 8)"
            );
        }
    }

    // -----------------------------------------------------------------------
    // Test 23: prev_health tracks across multiple ticks
    // -----------------------------------------------------------------------

    #[test]
    fn prev_health_tracks_across_ticks() {
        let mut game = make_doom_game();
        assert_eq!(game.prev_health, 100, "prev_health starts at 100");

        // First tick with no damage: prev_health should update to current.
        game.tick(TicInput::default());
        assert_eq!(
            game.prev_health, 100,
            "prev_health still 100 after no-damage tick"
        );

        // Simulate damage between ticks.
        let handle = game.gs.player.handle;
        if let Some(mo) = game.gs.mobjslab.get_mut(handle) {
            mo.health = 80;
        }
        game.gs.player.set_health_capped(80, 100);
        game.tick(TicInput::default());
        assert_eq!(
            game.prev_health, 80,
            "prev_health updated to 80 after damage"
        );

        // Second damage event.
        if let Some(mo) = game.gs.mobjslab.get_mut(handle) {
            mo.health = 50;
        }
        game.gs.player.set_health_capped(50, 100);
        game.tick(TicInput::default());
        assert_eq!(
            game.prev_health, 50,
            "prev_health updated to 50 after second damage"
        );
    }

    // -----------------------------------------------------------------------
    // Test 24: CLI args parse --deh flag correctly
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_parse_deh_flag() {
        let args =
            Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--deh", "my_patch.deh"]);
        assert!(args.is_ok(), "args with --deh must parse successfully");
        let args = args.expect("args parse must succeed");
        assert_eq!(args.deh, vec![std::path::PathBuf::from("my_patch.deh")]);

        let args =
            Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--deh", "a.deh", "b.bex"])
                .expect("several patches must parse");
        assert_eq!(
            args.deh,
            vec![
                std::path::PathBuf::from("a.deh"),
                std::path::PathBuf::from("b.bex")
            ]
        );
    }

    #[test]
    fn vanilla_deh_flag_takes_every_following_file() {
        let out =
            translate_vanilla_args(sv(&["doom-app", "-deh", "a.deh", "b.deh", "-fast"]), false);
        assert_eq!(
            out[..5],
            sv(&["doom-app", "--deh", "a.deh", "--deh", "b.deh"])[..]
        );
    }

    // -----------------------------------------------------------------------
    // Vanilla CLI parity: response-file expansion + single-dash arg shim
    // -----------------------------------------------------------------------

    fn sv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    /// Build IWAD bytes on disk containing exactly the given map markers so the
    /// gamemode probe (`iwad_is_commercial`) can be exercised end-to-end.
    fn write_temp_iwad_with_maps(map_markers: &[&str], tag: &str) -> PathBuf {
        let mut lumps: Vec<([u8; 8], Vec<u8>)> = Vec::new();
        for &m in map_markers {
            let mut name = [0u8; 8];
            for (i, &b) in m.as_bytes().iter().take(8).enumerate() {
                name[i] = b.to_ascii_uppercase();
            }
            lumps.push((name, Vec::new()));
        }
        let bytes = build_test_wad_bytes_from_lumps(*b"IWAD", lumps);
        let path = unique_temp_log_path(tag);
        std::fs::write(&path, &bytes).expect("write temp IWAD");
        path
    }

    #[test]
    fn tokenize_response_file_splits_whitespace_and_quotes() {
        let content = "-warp 1 3\n-file  \"my patch.wad\"  other.wad\n";
        let toks = tokenize_response_file(content);
        assert_eq!(
            toks,
            sv(&["-warp", "1", "3", "-file", "my patch.wad", "other.wad"]),
            "quoted token with spaces must stay together; runs of whitespace collapse"
        );
    }

    #[test]
    fn expand_response_files_splices_tokens_in_place() {
        let path = unique_temp_log_path("respfile");
        std::fs::write(&path, "--warp E1M3 --pwad \"a b.wad\"").expect("write response file");
        let raw = sv(&[
            "doom-app",
            "--iwad",
            "doom1.wad",
            &format!("@{}", path.display()),
        ]);
        let expanded = expand_response_files(raw).expect("response expansion must succeed");
        assert_eq!(
            expanded,
            sv(&[
                "doom-app",
                "--iwad",
                "doom1.wad",
                "--warp",
                "E1M3",
                "--pwad",
                "a b.wad",
            ]),
        );
        // And the expanded tokens must then parse as normal args.
        let args = Args::try_parse_from(expanded).expect("expanded args must parse");
        assert_eq!(args.warp.as_deref(), Some("E1M3"));
        assert_eq!(args.pwad, vec![std::path::PathBuf::from("a b.wad")]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn expand_response_files_errors_on_missing_file() {
        let raw = sv(&["doom-app", "@/definitely/not/a/real/response/file.rsp"]);
        assert!(
            expand_response_files(raw).is_err(),
            "a missing response file must be a hard error (vanilla-fatal)"
        );
    }

    #[test]
    fn shim_file_maps_to_repeated_pwad() {
        let out = translate_vanilla_args(sv(&["doom-app", "-file", "a.wad", "b.wad"]), false);
        assert_eq!(out, sv(&["doom-app", "--pwad", "a.wad", "--pwad", "b.wad"]),);
        // Stops consuming at the next dash-arg.
        let out = translate_vanilla_args(sv(&["doom-app", "-file", "a.wad", "-nomonsters"]), false);
        assert_eq!(out, sv(&["doom-app", "--pwad", "a.wad", "--nomonsters"]));
    }

    #[test]
    fn shim_warp_doom1_takes_two_args() {
        let out = translate_vanilla_args(sv(&["doom-app", "-warp", "1", "3"]), false);
        assert_eq!(out, sv(&["doom-app", "--warp", "E1M3"]));
        // Single arg on Doom 1 defaults map to 1.
        let out = translate_vanilla_args(sv(&["doom-app", "-warp", "2"]), false);
        assert_eq!(out, sv(&["doom-app", "--warp", "E2M1"]));
    }

    #[test]
    fn shim_warp_commercial_takes_one_arg() {
        let out = translate_vanilla_args(sv(&["doom-app", "-warp", "5"]), true);
        assert_eq!(out, sv(&["doom-app", "--warp", "MAP05"]));
    }

    #[test]
    fn shim_warp_arg_count_uses_real_iwad_probe() {
        // Doom 1 IWAD (E1M1 markers): `-warp 1 3` consumes two args -> E1M3.
        let doom1 = write_temp_iwad_with_maps(&["E1M1", "E1M2"], "iwad-doom1");
        let raw = sv(&[
            "doom-app",
            "--iwad",
            doom1.to_str().unwrap(),
            "-warp",
            "1",
            "3",
        ]);
        let out = preprocess_argv(raw).expect("preprocess must succeed");
        let args = Args::try_parse_from(out).expect("parse");
        assert_eq!(args.warp.as_deref(), Some("E1M3"));

        // Commercial IWAD (MAP01 markers): `-warp 5` consumes one arg -> MAP05.
        let doom2 = write_temp_iwad_with_maps(&["MAP01", "MAP02"], "iwad-doom2");
        let raw = sv(&["doom-app", "--iwad", doom2.to_str().unwrap(), "-warp", "5"]);
        let out = preprocess_argv(raw).expect("preprocess must succeed");
        let args = Args::try_parse_from(out).expect("parse");
        assert_eq!(args.warp.as_deref(), Some("MAP05"));

        assert!(iwad_is_commercial(&sv(&[
            "doom-app",
            "--iwad",
            doom2.to_str().unwrap()
        ])));
        assert!(!iwad_is_commercial(&sv(&[
            "doom-app",
            "--iwad",
            doom1.to_str().unwrap()
        ])));

        let _ = std::fs::remove_file(&doom1);
        let _ = std::fs::remove_file(&doom2);
    }

    #[test]
    fn shim_episode_maps_to_e_n_m1() {
        let out = translate_vanilla_args(sv(&["doom-app", "-episode", "2"]), false);
        assert_eq!(out, sv(&["doom-app", "--warp", "E2M1"]));
    }

    #[test]
    fn shim_skill_matches_vanilla_offset() {
        // `-skill 1` -> `--skill 1`; doom-rs internal skill = 1-1 = 0 (ITYTD),
        // exactly vanilla's startskill = argv[p+1][0]-'1'.
        let out = translate_vanilla_args(sv(&["doom-app", "-skill", "1"]), false);
        assert_eq!(out, sv(&["doom-app", "--skill", "1"]));
        let args = Args::try_parse_from(
            [sv(&["doom-app", "--iwad", "doom1.wad"]), out[1..].to_vec()].concat(),
        )
        .expect("parse");
        assert_eq!(args.skill, 1, "external skill value is 1");
        assert_eq!(
            args.skill.checked_sub(1),
            Some(0),
            "internal skill maps to 0 = ITYTD, matching vanilla"
        );
    }

    #[test]
    fn shim_gameplay_flags_set_and_default_off() {
        let out =
            translate_vanilla_args(sv(&["doom-app", "-nomonsters", "-respawn", "-fast"]), false);
        assert_eq!(
            out,
            sv(&["doom-app", "--nomonsters", "--respawn", "--fast"]),
        );
        let args = Args::try_parse_from(
            [sv(&["doom-app", "--iwad", "doom1.wad"]), out[1..].to_vec()].concat(),
        )
        .expect("parse");
        assert!(args.nomonsters && args.respawn && args.fast);

        // Default off when absent (so demos are unaffected).
        let base = Args::try_parse_from(sv(&["doom-app", "--iwad", "doom1.wad"])).expect("parse");
        assert!(!base.nomonsters && !base.respawn && !base.fast);
        assert_eq!(base.turbo, None);
        assert_eq!(base.loadgame, None);
    }

    #[test]
    fn shim_turbo_bare_and_value_and_clamp() {
        assert_eq!(
            translate_vanilla_args(sv(&["doom-app", "-turbo"]), false),
            sv(&["doom-app", "--turbo", "200"]),
            "bare -turbo defaults to 200"
        );
        assert_eq!(
            translate_vanilla_args(sv(&["doom-app", "-turbo", "150"]), false),
            sv(&["doom-app", "--turbo", "150"]),
        );
        assert_eq!(
            translate_vanilla_args(sv(&["doom-app", "-turbo", "999"]), false),
            sv(&["doom-app", "--turbo", "400"]),
            "clamp high to 400"
        );
        assert_eq!(
            translate_vanilla_args(sv(&["doom-app", "-turbo", "1"]), false),
            sv(&["doom-app", "--turbo", "10"]),
            "clamp low to 10"
        );
        // A following dash-arg is not eaten as the turbo value.
        assert_eq!(
            translate_vanilla_args(sv(&["doom-app", "-turbo", "-fast"]), false),
            sv(&["doom-app", "--turbo", "200", "--fast"]),
        );
    }

    #[test]
    fn shim_loadgame_and_config() {
        let out = translate_vanilla_args(
            sv(&["doom-app", "-loadgame", "3", "-config", "my.cfg"]),
            false,
        );
        assert_eq!(
            out,
            sv(&["doom-app", "--loadgame", "3", "--config", "my.cfg"]),
        );
        let args = Args::try_parse_from(
            [sv(&["doom-app", "--iwad", "doom1.wad"]), out[1..].to_vec()].concat(),
        )
        .expect("parse");
        assert_eq!(args.loadgame, Some(3));
        assert_eq!(args.config, Some(std::path::PathBuf::from("my.cfg")));
    }

    #[test]
    fn shim_demo_args_map_to_canonical() {
        let out = translate_vanilla_args(
            sv(&[
                "doom-app",
                "-timedemo",
                "d1",
                "-playdemo",
                "d2",
                "-record",
                "d3",
            ]),
            false,
        );
        assert_eq!(
            out,
            sv(&[
                "doom-app",
                "--timedemo",
                "d1",
                "--playdemo",
                "d2",
                "--record",
                "d3",
            ]),
        );
    }

    #[test]
    fn shim_leaves_canonical_long_args_untouched() {
        // Passing GNU --long forms directly must survive the shim verbatim, and
        // untouched flags (--iwad/--pwad/--verify-demo) are not mis-translated.
        let input = sv(&[
            "doom-app",
            "--iwad",
            "doom1.wad",
            "--warp",
            "E1M3",
            "--pwad",
            "extra.wad",
            "--verify-demo",
            "DEMO1",
        ]);
        let out = translate_vanilla_args(input.clone(), false);
        assert_eq!(out, input, "canonical --long args pass through unchanged");
        let args = Args::try_parse_from(out).expect("parse");
        assert_eq!(args.warp.as_deref(), Some("E1M3"));
        assert_eq!(args.verify_demo.as_deref(), Some("DEMO1"));
    }

    #[test]
    fn shim_mixed_vanilla_and_long_forms() {
        // A realistic mix: canonical --iwad plus vanilla -file/-warp/-skill.
        let doom1 = write_temp_iwad_with_maps(&["E1M1"], "iwad-mixed");
        let raw = sv(&[
            "doom-app",
            "--iwad",
            doom1.to_str().unwrap(),
            "-file",
            "p1.wad",
            "p2.wad",
            "-warp",
            "1",
            "5",
            "-skill",
            "4",
        ]);
        let out = preprocess_argv(raw).expect("preprocess");
        let args = Args::try_parse_from(out).expect("parse");
        assert_eq!(
            args.pwad,
            vec![
                std::path::PathBuf::from("p1.wad"),
                std::path::PathBuf::from("p2.wad")
            ]
        );
        assert_eq!(args.warp.as_deref(), Some("E1M5"));
        assert_eq!(args.skill, 4);
        let _ = std::fs::remove_file(&doom1);
    }

    #[test]
    fn cli_args_parse_iwad_and_pwad_flags() {
        let args = Args::try_parse_from([
            "doom-app",
            "--iwad",
            "doom2.wad",
            "--pwad",
            "winterbase.wad",
            "--pwad",
            "fixes.wad",
        ])
        .expect("args with explicit IWAD/PWAD flags should parse");

        assert_eq!(args.iwad, std::path::PathBuf::from("doom2.wad"));
        assert_eq!(
            args.pwad,
            vec![
                std::path::PathBuf::from("winterbase.wad"),
                std::path::PathBuf::from("fixes.wad")
            ]
        );
    }

    #[test]
    fn default_warp_map_prefers_map_markers_present_in_stack() {
        let stack = build_test_wad_stack_from_lumps(
            vec![(*b"E1M1\0\0\0\0", vec![]), (*b"THINGS\0\0", vec![])],
            vec![
                (*b"MAP01\0\0\0", vec![]),
                (*b"THINGS\0\0", vec![]),
                (*b"LINEDEFS", vec![]),
                (*b"SIDEDEFS", vec![]),
                (*b"VERTEXES", vec![]),
                (*b"SEGS\0\0\0\0", vec![]),
                (*b"SSECTORS", vec![]),
                (*b"NODES\0\0\0", vec![]),
                (*b"SECTORS\0", vec![]),
                (*b"REJECT\0\0", vec![]),
                (*b"BLOCKMAP", vec![]),
            ],
        );

        assert_eq!(default_warp_map(&stack), "MAP01");
    }

    // -----------------------------------------------------------------------
    // Test 25: CLI args parse --server flag with port
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_parse_server_flag() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--server", "5029"]);
        assert!(args.is_ok(), "args with --server must parse successfully");
        let args = args.expect("args parse must succeed");
        assert_eq!(args.server, Some(5029));
    }

    // -----------------------------------------------------------------------
    // Test 26: CLI args parse --connect flag with address
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_parse_connect_flag() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--connect",
            "127.0.0.1:5029",
        ]);
        assert!(args.is_ok(), "args with --connect must parse successfully");
        let args = args.expect("args parse must succeed");
        assert_eq!(args.connect.as_deref(), Some("127.0.0.1:5029"));
    }

    // -----------------------------------------------------------------------
    // Test 27: DeHackEd parse error for nonexistent file
    // -----------------------------------------------------------------------

    #[test]
    fn dehacked_file_not_found() {
        let mut tables = doom_game::tables::InfoTables::vanilla();
        let err = apply_dehacked_file(std::path::Path::new("nonexistent_patch.deh"), &mut tables)
            .expect_err("a missing patch file must be an error");
        assert!(format!("{err:#}").contains("nonexistent_patch.deh"));
    }

    // -----------------------------------------------------------------------
    // Test 28: a DeHackEd file is parsed, applied and summarized
    // -----------------------------------------------------------------------

    #[test]
    fn dehacked_file_applies_to_tables() {
        let dir = std::env::temp_dir().join(format!("doom-rs-deh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("zombie.deh");
        // Byte 0xE9 is not UTF-8 on its own; patches are 8-bit text.
        std::fs::write(
            &path,
            b"Patch File for DeHackEd v3.0\n# caf\xe9\n\nThing 2\nHit points = 200\n\nMisc 0\nMax Health = 300\n",
        )
        .expect("write patch");
        let mut tables = doom_game::tables::InfoTables::vanilla();
        let summary = apply_dehacked_file(&path, &mut tables).expect("patch applies");
        assert!(
            summary.starts_with("DeHackEd: applied 2 change(s) from "),
            "{summary}"
        );
        assert_eq!(
            tables.mobjinfo[doom_types::mobj_kind::MobjKind::Trooper as usize].spawn_health,
            200
        );
        assert_eq!(tables.misc.max_health, 300);

        std::fs::write(&path, b"Frame 1\nNext frame = 5000\n").expect("write patch");
        let err = apply_dehacked_file(&path, &mut tables).expect_err("bad value");
        assert!(format!("{err:#}").contains("apply error"));

        std::fs::write(&path, b"Thing 500\n").expect("write patch");
        let err = apply_dehacked_file(&path, &mut tables).expect_err("bad header");
        assert!(format!("{err:#}").contains("parse error"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_deh_files_installs_nothing() {
        assert!(install_dehacked(&[]).is_ok());
    }

    // -----------------------------------------------------------------------
    // Test 29: CLI args --deh defaults to None
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_deh_defaults_to_none() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad"]);
        assert!(args.is_ok());
        let args = args.expect("args parse must succeed");
        assert!(args.deh.is_empty(), "--deh must default to no patches");
    }

    // -----------------------------------------------------------------------
    // Test 30: CLI args --server defaults to None
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_server_defaults_to_none() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad"]);
        assert!(args.is_ok());
        let args = args.expect("args parse must succeed");
        assert!(args.server.is_none(), "--server must default to None");
    }

    // -----------------------------------------------------------------------
    // Test 31: CLI args --connect defaults to None
    // -----------------------------------------------------------------------

    #[test]
    fn cli_args_connect_defaults_to_none() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad"]);
        assert!(args.is_ok());
        let args = args.expect("args parse must succeed");
        assert!(args.connect.is_none(), "--connect must default to None");
    }

    #[test]
    fn cli_args_compat_defaults_to_extended() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad"]);
        assert!(args.is_ok());
        let args = args.expect("args parse must succeed");
        assert_eq!(
            args.compat,
            CompatibilityProfile::Extended,
            "--compat must default to extended"
        );
    }

    #[test]
    fn cli_args_compat_parses_vanilla_strict() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--compat",
            "vanilla-strict",
        ]);
        assert!(args.is_ok());
        let args = args.expect("args parse must succeed");
        assert_eq!(
            args.compat,
            CompatibilityProfile::VanillaStrict,
            "--compat vanilla-strict must parse"
        );
    }

    #[test]
    fn cli_args_compat_rejects_invalid_value() {
        let err = Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--compat", "banana"])
            .unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("invalid value"), "{msg}");
        assert!(msg.contains("banana"), "{msg}");
    }

    #[test]
    fn mode_validation_allows_playdemo_capture() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--playdemo",
            "repro.lmp",
            "--capture",
            "frame.bmp",
        ])
        .expect("args with playdemo capture should parse");

        assert!(
            validate_mode_args(&args).is_ok(),
            "--capture should be allowed with --playdemo"
        );
    }

    #[test]
    fn mode_validation_rejects_record_capture() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--record",
            "repro.lmp",
            "--capture",
            "frame.bmp",
        ])
        .expect("args with record capture should parse");

        assert_eq!(
            validate_mode_args(&args).unwrap_err(),
            "--capture cannot be combined with --record"
        );
    }

    #[test]
    fn mode_validation_rejects_server_capture() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--server",
            "5029",
            "--capture",
            "frame.bmp",
        ])
        .expect("args with server capture should parse");

        assert_eq!(
            validate_mode_args(&args).unwrap_err(),
            "--capture cannot be combined with --server"
        );
    }

    #[test]
    fn mode_validation_rejects_connect_capture() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--connect",
            "127.0.0.1:5029",
            "--capture",
            "frame.bmp",
        ])
        .expect("args with connect capture should parse");

        assert_eq!(
            validate_mode_args(&args).unwrap_err(),
            "--capture cannot be combined with --connect"
        );
    }

    #[test]
    fn cli_args_parse_export_sfx_wav() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--export-sfx-wav",
            "pistol.wav",
            "--sfx-name",
            "DSPISTOL",
        ]);
        assert!(
            args.is_ok(),
            "args with --export-sfx-wav must parse successfully"
        );
        let args = args.expect("args parse must succeed");
        assert_eq!(
            args.export_sfx_wav,
            Some(std::path::PathBuf::from("pistol.wav"))
        );
        assert_eq!(args.sfx_name, Some("DSPISTOL".to_string()));
    }

    #[test]
    fn export_sfx_wav_for_name_generates_valid_wav() {
        let mut sfx_data = Vec::new();
        sfx_data.extend_from_slice(&3u16.to_le_bytes()); // format
        sfx_data.extend_from_slice(&11_025u16.to_le_bytes()); // sample_rate
        sfx_data.extend_from_slice(&100u32.to_le_bytes()); // sample_count
        sfx_data.extend(vec![128u8; 100]); // 100 samples of silence

        let stack = build_test_wad_stack_from_lumps(vec![(*b"DSPISTOL", sfx_data.clone())], vec![]);

        let temp_dir = tempfile::tempdir().expect("tempdir must succeed");
        let out_path = temp_dir.path().join("pistol.wav");

        let result = export_sfx_wav_for_name(&stack, "DSPISTOL", &out_path);
        assert!(result.is_ok(), "SFX export should succeed");

        let wav_data = std::fs::read(&out_path).expect("read must succeed");
        // RIFF + 36 byte format/data headers + 100*2 bytes of 16-bit PCM = 244 bytes
        assert_eq!(wav_data[0..4], *b"RIFF");
        assert_eq!(wav_data[8..12], *b"WAVE");
        assert_eq!(wav_data.len(), 44 + 200);
    }

    #[test]
    fn mode_validation_rejects_turn_based_netplay() {
        let args = Args::try_parse_from([
            "doom-app",
            "--wad",
            "doom1.wad",
            "--turn-based",
            "--connect",
            "127.0.0.1:5029",
        ])
        .expect("args with turn-based connect should parse");

        assert_eq!(
            validate_mode_args(&args).unwrap_err(),
            "--turn-based is only supported in single-player mode"
        );
    }

    #[test]
    fn headless_capture_renders_every_tic() {
        let mut app = FakeCaptureApp {
            active_palette: 3,
            ..Default::default()
        };

        let capture = capture_headless_frame(&mut app, 4, None).expect("no frame dir");

        assert_eq!(app.ticks, 4, "capture must tick the app requested times");
        assert_eq!(app.renders, 4, "capture must render once per tic");
        assert_eq!(
            capture.active_palette, 3,
            "capture must preserve the app's active palette"
        );
        assert_eq!(
            capture.framebuffer.get_pixel(0, 0),
            Some(4),
            "rendered framebuffer should contain the app's last rendered content"
        );
    }

    #[test]
    fn headless_capture_dumps_every_frame_to_the_frame_dir() {
        let dir = std::env::temp_dir().join(format!("doom-rs-frames-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let mut app = FakeCaptureApp::default();
        capture_headless_frame(&mut app, 3, Some(&dir)).expect("frames written");
        for tic in 1..=3 {
            let frame = std::fs::read(dir.join(format!("shot_{tic:05}.raw"))).expect("frame");
            assert_eq!(frame.len(), 320 * 200);
            assert_eq!(
                frame[0],
                u8::try_from(tic).expect("small"),
                "frame {tic} is that tic's"
            );
        }
        assert!(!dir.join("shot_00004.raw").exists());
        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    // -----------------------------------------------------------------------
    // Test 32: Sound Ripples Feature Integration
    // -----------------------------------------------------------------------

    #[test]
    #[cfg(feature = "sound_ripples")]
    fn sound_ripples_spawned_on_sound_events_in_tick() {
        let mut game = make_doom_game();
        game.title_screen = None; // Disable title screen so gameplay is active
        game.phase_controller = doom_game::GamePhaseController::new(doom_game::MapId::new(1, 1)); // Ensure phase is Playing

        // We just use the player's handle instead since it already exists.

        // Enqueue a weapon fire sound.
        let player = game.gs.player.handle;
        doom_game::sound_prop::start_sound(&mut game.gs, player, doom_types::sfx::SfxId::PISTOL);

        // Open menu to pause the game, so `gs.tick()` doesn't clear the sound queue we just pushed!
        game.menu.open();

        // Let the game tick process the sound queue.

        game.tick(TicInput::default());

        // Check if effects were spawned.

        assert_eq!(
            game.cogmind_state.effects.effects.len(),
            9,
            "sound ripples must spawn 9 particles"
        );
    }

    #[test]
    fn cli_args_parse_pathfind() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--pathfind", "0,5"]);
        assert!(args.is_ok(), "args with --pathfind must parse successfully");
        let args = args.expect("args parse must succeed");
        assert_eq!(args.pathfind.expect("pathfind must exist"), "0,5");
    }

    #[test]
    fn cli_args_parse_analyze() {
        let args = Args::try_parse_from(["doom-app", "--wad", "doom1.wad", "--analyze"]);
        assert!(args.is_ok(), "args with --analyze must parse successfully");
        let args = args.expect("args parse must succeed");
        assert!(args.analyze);
    }
}
