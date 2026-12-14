//! Sky names: which flat marks a sky ceiling and which texture is the sky.
//!
//! The sky itself is drawn by the vanilla renderer in [`crate::view`]
//! (`R_DrawPlanes`' sky branch).

/// The flat name that marks "draw sky here instead of a normal ceiling".
pub const SKY_FLAT_NAME: [u8; 8] = *b"F_SKY1\0\0";

/// Check if a flat name is the sky marker `F_SKY1`.
///
/// Compares the first 6 bytes case-insensitively; any trailing bytes
/// (null padding) are ignored.
#[must_use]
pub const fn is_sky_flat(name: &[u8; 8]) -> bool {
    name[0].eq_ignore_ascii_case(&b'F')
        && name[1] == b'_'
        && name[2].eq_ignore_ascii_case(&b'S')
        && name[3].eq_ignore_ascii_case(&b'K')
        && name[4].eq_ignore_ascii_case(&b'Y')
        && name[5] == b'1'
}

/// Return the sky texture lump name for a given Doom 1 episode number.
///
/// - Episode 1 -> `SKY1`
/// - Episode 2 -> `SKY2`
/// - Episode 3 -> `SKY3`
/// - Episode 4+ -> `SKY4`
///
/// If `episode` is 0 the default `SKY1` is returned.
#[must_use]
pub const fn sky_texture_for_episode(episode: u8) -> [u8; 8] {
    match episode {
        2 => *b"SKY2\0\0\0\0",
        3 => *b"SKY3\0\0\0\0",
        4.. => *b"SKY4\0\0\0\0",
        _ => *b"SKY1\0\0\0\0", // 0 or 1
    }
}

/// Determine which sky texture lump name to use based on the map name.
///
/// Doom 1 (`ExMy` format):
///   - E1 -> `SKY1`, E2 -> `SKY2`, E3 -> `SKY3`, E4 -> `SKY4`
///
/// Doom 2 (`MAPxx` format):
///   - MAP01-MAP11 -> `SKY1`, MAP12-MAP20 -> `SKY2`, MAP21-MAP32 -> `SKY3`
///
/// Anything else defaults to `SKY1`.
#[must_use]
pub fn sky_texture_name(map_name: &str) -> [u8; 8] {
    let name = map_name.to_uppercase();
    let bytes = name.as_bytes();

    // Doom 1: ExMy format
    if bytes.len() >= 4 && bytes[0] == b'E' && bytes[2] == b'M' {
        let episode = bytes[1];
        return match episode {
            b'2' => *b"SKY2\0\0\0\0",
            b'3' => *b"SKY3\0\0\0\0",
            b'4' => *b"SKY4\0\0\0\0",
            _ => *b"SKY1\0\0\0\0", // E1 and anything else
        };
    }

    // Doom 2: MAPxx format
    if bytes.len() >= 5 && bytes[0] == b'M' && bytes[1] == b'A' && bytes[2] == b'P' {
        if let Ok(num) = name[3..].parse::<u32>() {
            return if num >= 21 {
                *b"SKY3\0\0\0\0"
            } else if num >= 12 {
                *b"SKY2\0\0\0\0"
            } else {
                *b"SKY1\0\0\0\0"
            };
        }
    }

    // Default
    *b"SKY1\0\0\0\0"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_sky_flat_detects_f_sky1() {
        assert!(is_sky_flat(b"F_SKY1\0\0"));
        assert!(!is_sky_flat(b"FLOOR4_8"));
        assert!(!is_sky_flat(b"CEIL3_5\0"));
    }

    #[test]
    fn is_sky_flat_rejects_partial_match() {
        assert!(!is_sky_flat(b"F_SKY2\0\0"));
        assert!(!is_sky_flat(b"F_SKY\0\0\0"));
        assert!(!is_sky_flat(b"G_SKY1\0\0"));
    }

    #[test]
    fn is_sky_flat_case_insensitive() {
        assert!(is_sky_flat(b"f_sky1\0\0"), "all lowercase must match");
        assert!(is_sky_flat(b"F_SKY1\0\0"), "all uppercase must match");
        assert!(is_sky_flat(b"f_Sky1\0\0"), "mixed case must match");
        assert!(is_sky_flat(b"F_sky1\0\0"), "mixed case must match");
        assert!(!is_sky_flat(b"f_sky2\0\0"), "F_SKY2 must not match");
    }

    #[test]
    fn sky_texture_for_episode_all_four() {
        assert_eq!(&sky_texture_for_episode(1)[..4], b"SKY1");
        assert_eq!(&sky_texture_for_episode(2)[..4], b"SKY2");
        assert_eq!(&sky_texture_for_episode(3)[..4], b"SKY3");
        assert_eq!(&sky_texture_for_episode(4)[..4], b"SKY4");
    }

    #[test]
    fn sky_texture_for_episode_defaults() {
        // Episode 0 and 1 both return SKY1.
        assert_eq!(&sky_texture_for_episode(0)[..4], b"SKY1");
        assert_eq!(&sky_texture_for_episode(1)[..4], b"SKY1");
        // Episode 5+ returns SKY4.
        assert_eq!(&sky_texture_for_episode(5)[..4], b"SKY4");
        assert_eq!(&sky_texture_for_episode(255)[..4], b"SKY4");
    }

    #[test]
    fn sky_texture_name_all_episodes() {
        assert_eq!(&sky_texture_name("E1M1")[..4], b"SKY1");
        assert_eq!(&sky_texture_name("E1M9")[..4], b"SKY1");
        assert_eq!(&sky_texture_name("E2M1")[..4], b"SKY2");
        assert_eq!(&sky_texture_name("E3M5")[..4], b"SKY3");
        assert_eq!(&sky_texture_name("E4M1")[..4], b"SKY4");
    }

    #[test]
    fn sky_texture_name_doom2_mapping() {
        assert_eq!(&sky_texture_name("MAP01")[..4], b"SKY1");
        assert_eq!(&sky_texture_name("MAP11")[..4], b"SKY1");
        assert_eq!(&sky_texture_name("MAP12")[..4], b"SKY2");
        assert_eq!(&sky_texture_name("MAP20")[..4], b"SKY2");
        assert_eq!(&sky_texture_name("MAP21")[..4], b"SKY3");
        assert_eq!(&sky_texture_name("MAP32")[..4], b"SKY3");
    }

    #[test]
    fn sky_texture_name_unknown_defaults_to_sky1() {
        assert_eq!(&sky_texture_name("LEVEL01")[..4], b"SKY1");
        assert_eq!(&sky_texture_name("")[..4], b"SKY1");
    }

    #[test]
    fn sky_flat_name_constant_matches_detector() {
        assert!(is_sky_flat(&SKY_FLAT_NAME));
    }
}
