//! Vanilla trigonometry lookup tables (`tables.c` / `tables.h`).
//!
//! The tables are bit-exact copies of the originals: Doom's renderer and
//! play simulation index them directly, so recomputing them with floating
//! point would move walls, sprites and demo positions.

pub use crate::finesine_table::FINESINE;
pub use crate::finetangent_table::FINETANGENT;
pub use crate::tantoangle_table::TANTOANGLE;

/// Fine angles in a full circle (`FINEANGLES`).
pub const FINEANGLES: usize = 8192;
/// Mask for a fine angle index (`FINEMASK`).
pub const FINEMASK: usize = FINEANGLES - 1;
/// Shift from a binary angle to a fine angle index (`ANGLETOFINESHIFT`).
pub const ANGLETOFINESHIFT: u32 = 19;
/// Entries in [`TANTOANGLE`] minus one (`SLOPERANGE`).
pub const SLOPERANGE: u32 = 2048;
/// Bits of slope precision in [`TANTOANGLE`] lookups (`SLOPEBITS`).
pub const SLOPEBITS: u32 = 11;
/// `FRACBITS - SLOPEBITS`, the shift from a 16.16 slope to a table index.
pub const DBITS: u32 = 16 - SLOPEBITS;

/// Vanilla `finesine[i]`.
#[inline]
#[must_use]
pub fn finesine(i: usize) -> i32 {
    FINESINE[i]
}

/// Vanilla `finecosine[i]`, which is `finesine` read a quarter turn on.
#[inline]
#[must_use]
pub fn finecosine(i: usize) -> i32 {
    FINESINE[i + FINEANGLES / 4]
}

/// Vanilla `finetangent[i]`.
#[inline]
#[must_use]
pub fn finetangent(i: usize) -> i32 {
    FINETANGENT[i]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_have_vanilla_lengths() {
        assert_eq!(FINESINE.len(), FINEANGLES * 5 / 4);
        assert_eq!(FINETANGENT.len(), FINEANGLES / 2);
        assert_eq!(TANTOANGLE.len(), SLOPERANGE as usize + 1);
    }

    #[test]
    fn finetangent_is_center_sampled_and_odd() {
        // tables.c: finetangent[2047] == -25, finetangent[2048] == 25.
        assert_eq!(finetangent(2047), -25);
        assert_eq!(finetangent(2048), 25);
        assert_eq!(finetangent(0), -170_910_304);
        assert_eq!(finetangent(4095), 170_910_304);
        for i in 0..2048 {
            assert_eq!(finetangent(i), -finetangent(4095 - i), "index {i}");
        }
    }

    #[test]
    fn finetangent_is_monotonic() {
        assert!(FINETANGENT.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn finecosine_is_finesine_shifted() {
        assert_eq!(finecosine(0), FINESINE[2048]);
        assert_eq!(finecosine(0), 65_535);
        assert_eq!(finecosine(FINEANGLES - 1), FINESINE[FINEANGLES - 1 + 2048]);
    }

    #[test]
    fn tantoangle_endpoints() {
        assert_eq!(TANTOANGLE[0], 0);
        assert_eq!(TANTOANGLE[2048], 0x2000_0000);
    }
}
