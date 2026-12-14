//! Software renderer: palette-indexed 320x200 framebuffer, the vanilla
//! fixed-point 3D view ([`view`], a port of `r_*.c`), and the 2D screens
//! (status bar, menus, automap, intermission, finale, wipe, palette flash).
//!
//! Hot path — no Verus proofs in this crate.
//! `Framebuffer` and `PaletteLut` are the primary types consumed by `doom-tui`.

#![cfg_attr(not(any(feature = "std", test)), no_std)]

// `alloc` is always linked; without `std` its macros come in by `macro_use`.
#[cfg_attr(not(any(feature = "std", test)), macro_use)]
extern crate alloc;

pub mod anim;
pub mod automap;
pub mod colormap;
pub mod finale;
pub mod flat_cache;
pub mod font;
pub mod framebuffer;
pub mod hud_messages;
pub mod intermission;
pub mod menu_message;
pub mod menu_options_render;
pub mod menu_render;
pub mod palette;
pub mod palette_flash;
pub mod patch_cache;
mod prelude;
pub mod sky;
pub mod sprite;
/// Fixed-capacity per-column sprite clip history.
pub mod statusbar;
pub mod texture;
pub mod texture_columns;
pub mod texture_compose;
pub mod view;
pub mod view_window;
pub mod wad_font;
pub mod wipe;

pub use anim::{AnimSequence, AnimState, AnimType, SwitchList};
pub use automap::{draw_automap, draw_automap_title};
pub use colormap::{ColormapCache, IDENTITY_COLORMAP, INVULN_COLORMAP, build_invuln_colormap};
pub use finale::{FinaleAssets, draw_finale};
pub use flat_cache::FlatCache;
pub use font::BitmapFont;
pub use framebuffer::Framebuffer;
pub use hud_messages::{HudMessage, HudMessageQueue};
pub use intermission::{
    IntermissionPhase, IntermissionRenderer, draw_intermission, draw_intermission_text,
    draw_intermission_wad, draw_percentage, draw_time, format_map_name,
};
pub use menu_message::{draw_menu_message, draw_message_text};
pub use menu_render::{
    darken_framebuffer, draw_large_text, draw_menu, draw_menu_wad, draw_overlay_patch,
    draw_title_screen, draw_title_screen_wad,
};
pub use palette::{PaletteLut, Rgb};
pub use palette_flash::{PaletteFlash, PaletteFlashState};
pub use patch_cache::PatchCache;
pub use sky::{SKY_FLAT_NAME, is_sky_flat, sky_texture_for_episode, sky_texture_name};
pub use sprite::{SpriteCache, SpriteFrame, parse_picture};
pub use statusbar::{
    StatusBarData, draw_status_bar, draw_status_bar_data, draw_status_bar_wad, draw_stnum,
    draw_stysnum,
};
pub use texture::TextureCache;
pub use texture_compose::{
    ComposedTexture, PatchDef, PatchImage, PatchPost, TextureDef, TextureDirectory,
    compose_texture, parse_patch, parse_pnames, parse_texture_lump,
};
pub use view_window::{BORDER_PATCHES, ViewBorder, blit_view, border_flat_name, draw_view_border};
pub use wad_font::{GLYPH_GAP, SPACE_WIDTH, WadFont};
pub use wipe::ScreenWipe;
mod texture1_oom_test;
