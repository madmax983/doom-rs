//! Doom picture-format parser and sprite rendering.
//!
//! All sprite lumps and patch lumps use the "picture" format:
//!
//! ```text
//! Header (8 bytes):
//!   u16  width
//!   u16  height
//!   i16  leftoffset   ← pixels to the left of the center point
//!   i16  topoffset    ← pixels above the origin
//!
//! Column offsets (width × 4 bytes):
//!   width × u32  col_offset  ← byte offset from start of lump to column data
//!
//! Column data at each col_offset:
//!   loop:
//!     u8  topdelta    ← 0xFF = end of column; otherwise row where post starts
//!     u8  length      ← number of pixels in this post
//!     u8  _unused     ← skip (padding)
//!     length × u8  pixels  ← palette indices
//!     u8  _unused     ← skip (padding)
//! ```
//!
//! Pixels not covered by any post are transparent (`None`).

use crate::prelude::*;
use hashbrown::HashMap;

use doom_types::CompatibilityProfile;
use doom_wad::{LumpDef, WadFile, WadStack};

// ---------------------------------------------------------------------------
// Core types
// ---------------------------------------------------------------------------

/// A parsed Doom picture (sprite frame, patch, weapon overlay, etc.).
///
/// Pixel storage is column-major: `pixels[col * height + row]`.
/// Transparent pixels are `None`; opaque pixels are `Some(palette_index)`.
#[derive(Clone, Debug)]
pub struct SpriteFrame {
    /// Width in pixels.
    pub width: u16,
    /// Height in pixels.
    pub height: u16,
    /// Pixels to the left of the sprite's center point (for X centering).
    pub left_offset: i16,
    /// Pixels above the sprite's baseline/origin (for Y positioning).
    pub top_offset: i16,
    /// Column-major pixel data. `pixels[col * height + row]`.
    /// Length is always `width * height`.
    pub pixels: Vec<Option<u8>>,
}

/// Cache of all sprite frames loaded from WAD lumps between `S_START` and `S_END`.
///
/// Keyed by `LumpName`.
/// ⚡ Bolt Optimization: Using `LumpName` (which wraps `[u8; 8]`) directly as a Map key instead of
/// `String` eliminates thousands of heap allocations per frame by bypassing string
/// allocation and UTF-8 conversion overhead during sprite lookups.
pub struct SpriteCache {
    frames: HashMap<doom_wad::lump::LumpName, SpriteFrame>,
    /// The raw bytes of every sprite lump, by its full name.
    lumps: HashMap<doom_wad::lump::LumpName, Vec<u8>>,
    /// Every name [`Self::frames`] answers to: the full lump name it came
    /// from, and whether it is that lump drawn mirrored.
    sources: HashMap<doom_wad::lump::LumpName, (doom_wad::lump::LumpName, bool)>,
}

impl SpriteCache {
    /// Load all sprite lumps between `S_START` and `S_END` from the WAD.
    ///
    /// Lumps that fail to parse (too small, malformed column offsets) are
    /// silently skipped — this matches vanilla Doom's behaviour.
    #[must_use]
    pub fn load(wad: &WadFile) -> Self {
        let mut cache = Self::empty();
        for lump in wad.lumps_between("S_START", "S_END") {
            cache.insert_frame(wad, lump);
        }
        cache
    }

    /// Load all sprite lumps between sprite markers from a WAD stack.
    #[must_use]
    pub fn load_from_stack(wad_stack: &WadStack) -> Self {
        Self::load_from_stack_extended(wad_stack)
    }

    /// Load sprites with extended stacked-marker support (`SS_START`/`SS_END`).
    #[must_use]
    pub fn load_from_stack_extended(wad_stack: &WadStack) -> Self {
        Self::load_from_stack_impl(wad_stack, true)
    }

    /// Load sprites using only vanilla-style `S_START`/`S_END` sections.
    #[must_use]
    pub fn load_from_stack_strict(wad_stack: &WadStack) -> Self {
        Self::load_from_stack_impl(wad_stack, false)
    }

    /// Load all sprite lumps between sprite markers from a WAD stack with an
    /// explicit compatibility profile.
    #[must_use]
    pub fn load_from_stack_with_profile(
        wad_stack: &WadStack,
        compat: CompatibilityProfile,
    ) -> Self {
        match compat {
            CompatibilityProfile::Extended => Self::load_from_stack_extended(wad_stack),
            CompatibilityProfile::VanillaStrict => Self::load_from_stack_strict(wad_stack),
        }
    }

    fn load_from_stack_impl(wad_stack: &WadStack, allow_ss_markers: bool) -> Self {
        let mut cache = Self::empty();
        let mut in_sprite_section = false;

        for (wad, lump) in wad_stack.all_lumps() {
            match lump.name.as_str() {
                "S_START" => {
                    in_sprite_section = true;
                    continue;
                }
                "S_END" => {
                    in_sprite_section = false;
                    continue;
                }
                "SS_START" if allow_ss_markers => {
                    in_sprite_section = true;
                    continue;
                }
                "SS_END" if allow_ss_markers => {
                    in_sprite_section = false;
                    continue;
                }
                _ => {}
            }

            if !in_sprite_section {
                continue;
            }

            cache.insert_frame(wad, lump);
        }
        cache
    }

    /// Look up a sprite frame by 8-byte lump name (uppercase, null-trimmed).
    ///
    /// The name is normalised to uppercase with trailing null bytes stripped
    /// before lookup, matching how WAD lump names are stored.
    #[must_use]
    pub fn get(&self, name: &[u8; 8]) -> Option<&SpriteFrame> {
        self.frames.get(&doom_wad::lump::LumpName::from_raw(*name))
    }

    /// Find the lump vanilla's `R_InstallSpriteLump` files under `sprite`,
    /// `frame` and `rotation`, and whether it is drawn mirrored.
    ///
    /// A lump name holds one or two frame/rotation pairs (`SKELA1D1` is frame
    /// A rotation 1, and frame D rotation 1 mirrored). A rotation-0 lump
    /// serves every rotation, so it is preferred, as in vanilla.
    #[must_use]
    pub fn find_vanilla_frame(
        &self,
        sprite: &str,
        frame: u8,
        rotation: u8,
    ) -> Option<(&SpriteFrame, bool)> {
        let frame_ch = b'A'.saturating_add(frame);
        let find = |rot: u8| {
            let rot_ch = b'0'.saturating_add(rot);
            let mut found: Option<(&doom_wad::lump::LumpName, &SpriteFrame, bool)> = None;
            for (name, data) in &self.frames {
                let n = name.as_str().as_bytes();
                if n.len() < 6 || !n.starts_with(sprite.as_bytes()) {
                    continue;
                }
                let hit = if n[4] == frame_ch && n[5] == rot_ch {
                    Some(false)
                } else if n.len() == 8 && n[6] == frame_ch && n[7] == rot_ch {
                    Some(true)
                } else {
                    None
                };
                // Keep the lowest name so the answer never depends on hash order.
                if let Some(flip) = hit
                    && found.is_none_or(|(best, _, _)| name.as_str() < best.as_str())
                {
                    found = Some((name, data, flip));
                }
            }
            found.map(|(_, data, flip)| (data, flip))
        };
        find(0).or_else(|| find(rotation))
    }

    /// Number of sprite frames in the cache.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Returns `true` if the cache contains no sprite frames.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Insert a frame directly (used in tests and by callers that pre-parse frames).
    pub fn insert(&mut self, name: doom_wad::lump::LumpName, frame: SpriteFrame) {
        self.frames.insert(name, frame);
    }

    /// Construct an empty cache (useful in tests).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            frames: HashMap::new(),
            lumps: HashMap::new(),
            sources: HashMap::new(),
        }
    }

    /// The raw lump behind a frame name, and whether that name is the lump
    /// drawn mirrored. `None` for frames inserted without a lump.
    ///
    /// Vanilla draws sprites straight from the lump, and a short post is
    /// read past its end into the bytes that follow it, so the renderer
    /// needs the lump itself and not only the decoded image.
    #[must_use]
    pub fn lump(&self, name: &[u8; 8]) -> Option<(&[u8], bool)> {
        let (full, flip) = self
            .sources
            .get(&doom_wad::lump::LumpName::from_raw(*name))?;
        Some((self.lumps.get(full)?.as_slice(), *flip))
    }

    fn insert_frame(&mut self, wad: &WadFile, lump: &LumpDef) {
        if lump.size == 0 {
            return;
        }
        let data = wad.lump_data(lump);
        if let Some(frame) = parse_picture(data) {
            for (alias, flip) in Self::insert_with_aliases(&mut self.frames, lump.name, frame) {
                self.sources.insert(alias, (lump.name, flip));
            }
            self.lumps.insert(lump.name, data.to_vec());
        }
    }

    /// Insert a sprite lump under its own name and under the frame/rotation
    /// names it stands for, as vanilla's `R_InstallSpriteLump` files it.
    ///
    /// A lump such as `SARGA2A8` is frame A rotation 2, and also frame A
    /// rotation 8 drawn mirrored. It is filed as `SARGA2` (as is) and as
    /// `SARGA8` (a column-reversed copy with the same offsets, which draws
    /// exactly as vanilla's flipped column walk does), so per-rotation
    /// lookups find both.
    ///
    /// Returns every name inserted, with whether it is the mirrored image.
    fn insert_with_aliases(
        frames: &mut HashMap<doom_wad::lump::LumpName, SpriteFrame>,
        name: doom_wad::lump::LumpName,
        frame: SpriteFrame,
    ) -> Vec<(doom_wad::lump::LumpName, bool)> {
        let mut names = Vec::with_capacity(3);
        let full = name.as_str().as_bytes();
        if full.len() == 8 {
            let mut first = [0u8; 8];
            first[..6].copy_from_slice(&full[..6]);
            let first = doom_wad::lump::LumpName::from_raw(first);
            frames.insert(first, frame.clone());
            names.push((first, false));
            let mut second = [0u8; 8];
            second[..4].copy_from_slice(&full[..4]);
            second[4..6].copy_from_slice(&full[6..8]);
            let second = doom_wad::lump::LumpName::from_raw(second);
            frames.insert(second, frame.mirrored());
            names.push((second, true));
        }
        frames.insert(name, frame);
        names.push((name, false));
        names
    }
}

impl SpriteFrame {
    /// A copy with the columns in reverse order and the same offsets: the
    /// image vanilla draws for a lump filed with `flip` set.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let h = usize::from(self.height);
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for col in self.pixels.chunks_exact(h.max(1)).rev() {
            pixels.extend_from_slice(col);
        }
        Self {
            width: self.width,
            height: self.height,
            left_offset: self.left_offset,
            top_offset: self.top_offset,
            pixels,
        }
    }
}

// ---------------------------------------------------------------------------
// Picture parsing
// ---------------------------------------------------------------------------

/// Parse a Doom picture-format lump into a [`SpriteFrame`].
///
/// Returns `None` if the data is too short, the dimensions are zero, or the
/// column offset table would overflow the buffer.
#[must_use]
pub fn parse_picture(data: &[u8]) -> Option<SpriteFrame> {
    // Minimum: 8-byte header.
    if data.len() < 8 {
        return None;
    }

    let width = u16::from_le_bytes([data[0], data[1]]) as usize;
    let height = u16::from_le_bytes([data[2], data[3]]) as usize;
    let left = i16::from_le_bytes([data[4], data[5]]);
    let top = i16::from_le_bytes([data[6], data[7]]);

    // Zero-dimension pictures are not renderable.
    if width == 0 || height == 0 {
        return None;
    }

    // The column offset table follows the header: width × 4 bytes.
    let col_table_end = 8usize.checked_add(width.checked_mul(4)?)?;
    if data.len() < col_table_end {
        return None;
    }

    let mut pixels = vec![None::<u8>; width * height];

    for col in 0..width {
        let table_pos = 8 + col * 4;
        let off = u32::from_le_bytes(data[table_pos..table_pos + 4].try_into().ok()?) as usize;

        // Parse the column's posts.
        let mut pos = off;
        loop {
            if pos >= data.len() {
                break;
            }
            let topdelta = data[pos];
            pos += 1;

            // 0xFF signals end of column.
            if topdelta == 0xFF {
                break;
            }

            if pos >= data.len() {
                break;
            }
            let length = data[pos] as usize;
            pos += 1;

            // Skip the first unused byte (pre-pixel padding).
            pos += 1;

            for i in 0..length {
                if pos >= data.len() {
                    break;
                }
                let pixel = data[pos];
                pos += 1;

                let row = (topdelta as usize) + i;
                if row < height {
                    pixels[col * height + row] = Some(pixel);
                }
            }

            // Skip the post-pixel trailing padding byte.
            pos += 1;
        }
    }

    Some(SpriteFrame {
        width: width as u16,
        height: height as u16,
        left_offset: left,
        top_offset: top,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    /// Build a minimal valid 1×1 picture lump with a single pixel at (0,0).
    ///
    /// Layout:
    ///   [0..2]  width  = 1 (u16 LE)
    ///   [2..4]  height = 1 (u16 LE)
    ///   [4..6]  `left_offset` = 0 (i16 LE)
    ///   [6..8]  `top_offset`  = 0 (i16 LE)
    ///   [8..12] `col_offset`  = 12 (u32 LE) — column 0 data starts at byte 12
    ///   [12]    topdelta = 0
    ///   [13]    length   = 1
    ///   [14]    _pad     = 0
    ///   [15]    pixel    = 7
    ///   [16]    _pad     = 0
    ///   [17]    topdelta = 0xFF  (end of column)
    fn picture_with_pixel(pixel: u8) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&1u16.to_le_bytes()); // width = 1
        data.extend_from_slice(&1u16.to_le_bytes()); // height = 1
        data.extend_from_slice(&0i16.to_le_bytes()); // left_offset = 0
        data.extend_from_slice(&0i16.to_le_bytes()); // top_offset = 0
        let col_offset: u32 = 12; // header(8) + col_offsets(1×4) = 12
        data.extend_from_slice(&col_offset.to_le_bytes());
        // Post: topdelta=0, length=1, padding, pixel=7, padding, end-marker
        data.extend_from_slice(&[0, 1, 0, pixel, 0, 0xFF]);
        data
    }

    fn minimal_picture() -> Vec<u8> {
        picture_with_pixel(7)
    }

    /// Build a minimal valid IWAD with zero lumps.
    fn empty_wad() -> Vec<u8> {
        let mut data = vec![0u8; 12];
        data[0..4].copy_from_slice(b"IWAD");
        data[4..8].copy_from_slice(&0i32.to_le_bytes()); // numlumps = 0
        data[8..12].copy_from_slice(&12i32.to_le_bytes()); // dir at end of header
        data
    }

    fn wad_with_lumps_kind(kind: [u8; 4], lumps: &[(&str, &[u8])]) -> Vec<u8> {
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&kind);
        data.extend_from_slice(&(lumps.len() as i32).to_le_bytes());
        data.extend_from_slice(&0i32.to_le_bytes()); // dir offset placeholder

        let mut offsets: Vec<(usize, usize)> = Vec::new();
        for (_, payload) in lumps {
            let pos = data.len();
            data.extend_from_slice(payload);
            offsets.push((pos, payload.len()));
        }

        let dir_offset = data.len() as i32;
        data[8..12].copy_from_slice(&dir_offset.to_le_bytes());

        for (i, (name, _)) in lumps.iter().enumerate() {
            let (filepos, size) = offsets[i];
            data.extend_from_slice(&(filepos as i32).to_le_bytes());
            data.extend_from_slice(&(size as i32).to_le_bytes());
            let mut name_buf = [0u8; 8];
            for (j, &b) in name.as_bytes().iter().take(8).enumerate() {
                name_buf[j] = b.to_ascii_uppercase();
            }
            data.extend_from_slice(&name_buf);
        }

        data
    }

    /// Build a minimal IWAD with the specified named lumps.
    fn wad_with_lumps(lumps: &[(&str, &[u8])]) -> Vec<u8> {
        wad_with_lumps_kind(*b"IWAD", lumps)
    }

    // ------------------------------------------------------------------
    // 1. Parse a minimal valid picture — pixel must be present
    // ------------------------------------------------------------------
    #[test]
    fn test_parse_picture_minimal() {
        let data = minimal_picture();
        let frame = parse_picture(&data).expect("should parse minimal picture");
        assert_eq!(frame.width, 1);
        assert_eq!(frame.height, 1);
        assert_eq!(frame.left_offset, 0);
        assert_eq!(frame.top_offset, 0);
        // Column 0, row 0 → pixels[0 * 1 + 0] = Some(7)
        assert_eq!(frame.pixels.len(), 1);
        assert_eq!(frame.pixels[0], Some(7), "pixel at (0,0) should be Some(7)");
    }

    // ------------------------------------------------------------------
    // 2. Too-small buffer returns None
    // ------------------------------------------------------------------
    #[test]
    fn test_parse_picture_empty_lump() {
        // Completely empty.
        assert!(parse_picture(&[]).is_none(), "empty slice must return None");
        // 7 bytes — one short of the 8-byte header.
        assert!(
            parse_picture(&[0u8; 7]).is_none(),
            "7-byte slice must return None"
        );
    }

    // ------------------------------------------------------------------
    // 3. Pixel not covered by any post is None (transparent)
    // ------------------------------------------------------------------
    #[test]
    fn test_parse_picture_transparent() {
        // Build a 1×2 picture where only row 0 has a pixel; row 1 is transparent.
        let mut data = Vec::new();
        data.extend_from_slice(&1u16.to_le_bytes()); // width = 1
        data.extend_from_slice(&2u16.to_le_bytes()); // height = 2
        data.extend_from_slice(&0i16.to_le_bytes()); // left_offset
        data.extend_from_slice(&0i16.to_le_bytes()); // top_offset
        let col_offset: u32 = 12; // header(8) + col_offsets(1×4) = 12
        data.extend_from_slice(&col_offset.to_le_bytes());
        // Post: topdelta=0, length=1, pad, pixel=42, pad, end
        // Only row 0 gets a pixel; row 1 is never written → transparent.
        data.extend_from_slice(&[0, 1, 0, 42, 0, 0xFF]);

        let frame = parse_picture(&data).expect("should parse");
        assert_eq!(frame.width, 1);
        assert_eq!(frame.height, 2);
        assert_eq!(frame.pixels[0], Some(42), "row 0 should be Some(42)");
        assert_eq!(frame.pixels[1], None, "row 1 should be transparent (None)");
    }

    // ------------------------------------------------------------------
    // 4. Loading a WAD without S_START/S_END gives an empty cache
    // ------------------------------------------------------------------
    #[test]
    fn test_sprite_cache_empty_wad() {
        let wad_bytes = empty_wad();
        let wad = doom_wad::WadFile::parse(wad_bytes).expect("wad parse failed");
        let cache = SpriteCache::load(&wad);
        assert!(cache.is_empty(), "no S_START/S_END → cache must be empty");
        assert_eq!(cache.len(), 0);
    }

    // ------------------------------------------------------------------
    // 7. SpriteCache::get() retrieves a manually inserted frame
    // ------------------------------------------------------------------
    #[test]
    fn test_sprite_cache_name_lookup() {
        let mut cache = SpriteCache::empty();

        let frame = SpriteFrame {
            width: 2,
            height: 2,
            left_offset: 1,
            top_offset: 1,
            pixels: vec![Some(10), Some(20), Some(30), Some(40)],
        };
        cache.insert(doom_wad::lump::LumpName::from_str("TROOA1"), frame);

        // Lookup via exact byte array name (null-padded).
        let found = cache.get(b"TROOA1\0\0");
        assert!(found.is_some(), "TROOA1 should be found in cache");
        let f = found.expect("value must exist in test");
        assert_eq!(f.width, 2);
        assert_eq!(f.height, 2);

        // Non-existent name returns None.
        assert!(cache.get(b"NOTHERE\0").is_none());

        // len() reflects the insertion.
        assert_eq!(cache.len(), 1);
        assert!(!cache.is_empty());
    }

    // ------------------------------------------------------------------
    // Extra: WAD with S_START/S_END markers but valid sprite lump parses
    // ------------------------------------------------------------------
    #[test]
    fn test_sprite_cache_loads_from_wad_markers() {
        let pic = minimal_picture();
        // Lumps: S_START (marker, empty), PISGA0 (sprite), S_END (marker, empty)
        let wad_bytes = wad_with_lumps(&[("S_START", &[]), ("PISGA0", &pic), ("S_END", &[])]);
        let wad = doom_wad::WadFile::parse(wad_bytes).expect("wad parse");
        let cache = SpriteCache::load(&wad);
        // The sprite lump should have been loaded.
        assert_eq!(cache.len(), 1, "one sprite lump expected");
        let frame = cache.get(b"PISGA0\0\0");
        assert!(frame.is_some(), "PISGA0 should be in cache");
        assert_eq!(frame.expect("value must exist in test").pixels[0], Some(7));
    }

    /// A 2x1 picture: column 0 is `left`, column 1 is `right`; offsets (1, 0).
    fn two_column_picture(left: u8, right: u8) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1i16.to_le_bytes());
        out.extend_from_slice(&0i16.to_le_bytes());
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&22u32.to_le_bytes());
        for colour in [left, right] {
            out.extend_from_slice(&[0, 1, 0, colour, 0, 0xFF]);
        }
        out
    }

    #[test]
    fn double_rotation_lumps_are_filed_under_both_rotations() {
        // SARGA2A8: frame A rotation 2, and rotation 8 drawn mirrored.
        let pic = two_column_picture(3, 4);
        let wad_bytes = wad_with_lumps(&[("S_START", &[]), ("SARGA2A8", &pic), ("S_END", &[])]);
        let wad = doom_wad::WadFile::parse(wad_bytes).expect("wad parse");
        let cache = SpriteCache::load(&wad);
        assert_eq!(cache.len(), 3);
        let direct = cache.get(b"SARGA2\0\0").expect("first half");
        assert_eq!(direct.pixels, vec![Some(3), Some(4)]);
        let mirrored = cache.get(b"SARGA8\0\0").expect("second half");
        assert_eq!(mirrored.pixels, vec![Some(4), Some(3)]);
        assert_eq!(mirrored.left_offset, 1, "offsets are kept, as vanilla");
        assert!(cache.get(b"SARGA2A8").is_some());
        // The raw lump stays reachable under every name, with the flip.
        let (lump, flip) = cache.lump(b"SARGA8\0\0").expect("lump behind rotation 8");
        assert!(flip);
        assert_eq!(lump, pic.as_slice());
        assert_eq!(cache.lump(b"SARGA2\0\0").map(|(_, f)| f), Some(false));
    }

    #[test]
    fn mirrored_reverses_columns_of_taller_frames() {
        let frame = SpriteFrame {
            width: 3,
            height: 2,
            left_offset: 5,
            top_offset: 6,
            pixels: vec![Some(1), Some(2), None, Some(4), Some(5), Some(6)],
        };
        let m = frame.mirrored();
        assert_eq!(
            m.pixels,
            vec![Some(5), Some(6), None, Some(4), Some(1), Some(2)]
        );
        assert_eq!(
            (m.width, m.height, m.left_offset, m.top_offset),
            (3, 2, 5, 6)
        );
    }

    #[test]
    fn test_sprite_cache_stack_extended_honors_ss_markers() {
        let iwad_bytes = wad_with_lumps(&[
            ("S_START", &[]),
            ("PISGA0", &picture_with_pixel(1)),
            ("S_END", &[]),
        ]);
        let pwad_bytes = wad_with_lumps_kind(
            *b"PWAD",
            &[
                ("SS_START", &[]),
                ("PISGA0", &picture_with_pixel(9)),
                ("SS_END", &[]),
            ],
        );

        let mut stack = WadStack::new();
        stack.push_iwad(iwad_bytes).expect("iwad push");
        stack.push_pwad(pwad_bytes).expect("pwad push");

        let cache = SpriteCache::load_from_stack_extended(&stack);
        let frame = cache.get(b"PISGA0\0\0").expect("sprite should load");
        assert_eq!(frame.pixels[0], Some(9));
    }

    #[test]
    fn test_sprite_cache_stack_strict_ignores_ss_markers() {
        let iwad_bytes = wad_with_lumps(&[
            ("S_START", &[]),
            ("PISGA0", &picture_with_pixel(1)),
            ("S_END", &[]),
        ]);
        let pwad_bytes = wad_with_lumps_kind(
            *b"PWAD",
            &[
                ("SS_START", &[]),
                ("PISGA0", &picture_with_pixel(9)),
                ("SS_END", &[]),
            ],
        );

        let mut stack = WadStack::new();
        stack.push_iwad(iwad_bytes).expect("iwad push");
        stack.push_pwad(pwad_bytes).expect("pwad push");

        let cache = SpriteCache::load_from_stack_strict(&stack);
        let frame = cache.get(b"PISGA0\0\0").expect("sprite should load");
        assert_eq!(frame.pixels[0], Some(1));
    }
}
