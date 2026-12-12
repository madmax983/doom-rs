//! Software renderer: palette-indexed 320x200 framebuffer, column/span drawing,
//! BSP traversal, sprite compositing, fuzz effect, palette flash.
//!
//! Hot path — no Verus proofs in this crate.
//! `Framebuffer` and `PaletteLut` are the primary types consumed by `doom-tui`.

#![cfg_attr(not(any(feature = "std", test)), no_std)]

// `alloc` is always linked; without `std` its macros come in by `macro_use`.
#[cfg_attr(not(any(feature = "std", test)), macro_use)]
extern crate alloc;

pub mod anim;
pub mod automap;
pub mod clip;
pub mod colormap;
pub mod column;
pub mod finale;
pub mod flat_cache;
pub mod font;
pub mod framebuffer;
pub mod fuzz;
pub mod hud_messages;
pub mod intermission;
pub mod lighting;
pub mod menu_message;
pub mod menu_options_render;
pub mod menu_render;
pub mod palette;
pub mod palette_flash;
pub mod patch_cache;
mod prelude;
pub mod render;
pub mod render_flags;
pub mod seg;
pub mod sky;
pub mod span;
pub mod sprite;
/// Fixed-capacity per-column sprite clip history.
pub mod sprite_clip;
pub mod sprite_lookup;
pub mod statusbar;
pub mod texture;
pub mod texture_compose;
pub mod view_window;
pub mod visplane;
pub mod wad_font;
pub mod weapon_anim;
pub mod wipe;

pub use anim::{AnimSequence, AnimState, AnimType, SwitchList};
pub use automap::{draw_automap, draw_automap_title};
pub use colormap::{ColormapCache, INVULN_COLORMAP, build_invuln_colormap};
pub use column::{DrawColumnParams, IDENTITY_COLORMAP, draw_column, draw_column_solid};
pub use finale::{FinaleAssets, draw_finale};
pub use flat_cache::FlatCache;
pub use font::BitmapFont;
pub use framebuffer::Framebuffer;
pub use fuzz::{FUZZ_TABLE, draw_fuzz_column, draw_fuzz_column_in_view};
pub use hud_messages::{HudMessage, HudMessageQueue};
pub use intermission::{
    IntermissionPhase, IntermissionRenderer, draw_intermission, draw_intermission_text,
    draw_intermission_wad, draw_percentage, draw_time, format_map_name,
};
pub use lighting::{
    LightParams, compute_flat_light, compute_wall_light, compute_wall_light_with_falloff,
    light_to_colormap_index, shade_column, shade_pixel, shade_span,
};
pub use menu_message::{draw_menu_message, draw_message_text};
pub use menu_render::{
    darken_framebuffer, draw_large_text, draw_menu, draw_menu_wad, draw_overlay_patch,
    draw_title_screen, draw_title_screen_wad,
};
pub use palette::{PaletteLut, Rgb};
pub use palette_flash::{PaletteFlash, PaletteFlashState};
pub use patch_cache::PatchCache;
pub use render::{
    MaskedColumnDraw, PLAYER_HEIGHT, RenderOut, draw_masked_columns, render_level,
    render_level_in_view, render_level_with_view_height,
    render_level_with_view_height_and_extra_light,
    render_level_with_view_height_and_extra_light_and_fixed_colormap,
};
pub use render_flags::RenderFlag;
pub use sky::{
    SKY_FALLBACK_COLOR, SKY_FLAT_NAME, column_to_angle, draw_sky_columns, draw_sky_fallback,
    is_sky_flat, sky_texel_column, sky_texture_for_episode, sky_texture_name,
};
pub use span::{DrawSpanParams, FLAT_DIM, FLAT_MASK, draw_span, draw_span_solid};
pub use sprite::{
    SpriteCache, SpriteClip, SpriteFrame, compute_sprite_rotation, draw_sprite, draw_sprite_ex,
    draw_weapon_sprite, render_actors_ex, render_actors_in_view,
    render_actors_with_masked_and_fixed_colormap_ex, render_actors_with_masked_ex,
    render_flag_for_thing, render_things, render_things_ex, sector_for_point, sprite_lump_name,
    thing_has_rotations, thing_sprite_prefix,
};
pub use sprite_lookup::{
    ActorRenderInfo, ResolvedSprite, compute_rotation, render_flag_from_state, resolve_sprite,
    sprite_lump_name_str, sprite_lump_name_with_mirror,
};
pub use statusbar::{
    StatusBarData, draw_status_bar, draw_status_bar_data, draw_status_bar_wad, draw_stnum,
    draw_stysnum,
};
pub use texture::TextureCache;
pub use texture_compose::{
    ComposedTexture, PatchDef, PatchImage, PatchPost, TextureDef, TextureDirectory,
    compose_texture, parse_patch, parse_pnames, parse_texture_lump,
};
pub use view_window::{
    BORDER_PATCHES, PSPRITE_WEAPON_TOP, ViewBorder, blit_view, border_flat_name,
    draw_psprite_in_view, draw_view_border,
};
pub use wad_font::{GLYPH_GAP, SPACE_WIDTH, WadFont};
pub use weapon_anim::{
    MAX_BOB, RAISE_SPEED, WEAPON_BASE_X, WEAPON_BASE_Y, WEAPON_BOTTOM, WEAPON_FLASH_LIGHT_BONUS,
    WEAPON_TOP, WeaponAnimState, WeaponBob, WeaponSprite, WeaponTransition, draw_weapon_animated,
    draw_weapon_animated_with_override, draw_weapon_in_view, draw_weapon_shaded,
    get_weapon_light_params, psprite_position, weapon_light_bonus, weapon_sprite_name,
};
pub use wipe::ScreenWipe;
mod texture1_oom_test;
