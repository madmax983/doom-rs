//! Vanilla fixed-point helpers for the view (`m_fixed.c`, `r_main.c`).
//!
//! Every function works on raw 16.16 `fixed_t` / 32-bit `angle_t` values and
//! wraps exactly as the C originals do, so the renderer lands on the same
//! pixels as Chocolate Doom.

use doom_types::trig::{ANGLETOFINESHIFT, DBITS, FINESINE, SLOPERANGE, TANTOANGLE};

/// `FRACBITS`.
pub const FRACBITS: u32 = 16;
/// `FRACUNIT`.
pub const FRACUNIT: i32 = 1 << FRACBITS;
/// `ANG90`.
pub const ANG90: u32 = 0x4000_0000;
/// `ANG180`.
pub const ANG180: u32 = 0x8000_0000;
/// `ANG270`.
pub const ANG270: u32 = 0xC000_0000;

/// Vanilla `FixedMul`.
#[inline]
#[must_use]
pub const fn fixed_mul(a: i32, b: i32) -> i32 {
    ((a as i64 * b as i64) >> FRACBITS) as i32
}

/// Vanilla `FixedDiv`: saturates to `i32::MIN`/`i32::MAX` when the quotient
/// would overflow (which also covers division by zero).
#[inline]
#[must_use]
pub const fn fixed_div(a: i32, b: i32) -> i32 {
    if (a.unsigned_abs() >> 14) >= b.unsigned_abs() {
        if (a ^ b) < 0 { i32::MIN } else { i32::MAX }
    } else {
        (((a as i64) << FRACBITS) / b as i64) as i32
    }
}

/// `finesine[angle >> ANGLETOFINESHIFT]` for a binary angle.
#[inline]
#[must_use]
pub fn sine(angle: u32) -> i32 {
    FINESINE[(angle >> ANGLETOFINESHIFT) as usize]
}

/// `finecosine[angle >> ANGLETOFINESHIFT]` for a binary angle.
#[inline]
#[must_use]
pub fn cosine(angle: u32) -> i32 {
    FINESINE[(angle >> ANGLETOFINESHIFT) as usize + 2048]
}

/// Vanilla `SlopeDiv`.
#[inline]
const fn slope_div(num: u32, den: u32) -> usize {
    if den < 512 {
        return SLOPERANGE as usize;
    }
    let ans = (num << 3) / (den >> 8);
    if ans <= SLOPERANGE {
        ans as usize
    } else {
        SLOPERANGE as usize
    }
}

/// Vanilla `R_PointToAngle2`: the angle from `(x1, y1)` to `(x2, y2)`.
#[must_use]
pub fn point_to_angle2(x1: i32, y1: i32, x2: i32, y2: i32) -> u32 {
    let mut x = x2.wrapping_sub(x1);
    let mut y = y2.wrapping_sub(y1);
    if x == 0 && y == 0 {
        return 0;
    }
    if x >= 0 {
        if y >= 0 {
            if x > y {
                TANTOANGLE[slope_div(y as u32, x as u32)]
            } else {
                (ANG90 - 1).wrapping_sub(TANTOANGLE[slope_div(x as u32, y as u32)])
            }
        } else {
            y = y.wrapping_neg();
            if x > y {
                TANTOANGLE[slope_div(y as u32, x as u32)].wrapping_neg()
            } else {
                ANG270.wrapping_add(TANTOANGLE[slope_div(x as u32, y as u32)])
            }
        }
    } else {
        x = x.wrapping_neg();
        if y >= 0 {
            if x > y {
                (ANG180 - 1).wrapping_sub(TANTOANGLE[slope_div(y as u32, x as u32)])
            } else {
                ANG90.wrapping_add(TANTOANGLE[slope_div(x as u32, y as u32)])
            }
        } else {
            y = y.wrapping_neg();
            if x > y {
                ANG180.wrapping_add(TANTOANGLE[slope_div(y as u32, x as u32)])
            } else {
                (ANG270 - 1).wrapping_sub(TANTOANGLE[slope_div(x as u32, y as u32)])
            }
        }
    }
}

/// Vanilla `R_PointToDist`: the distance from `(viewx, viewy)` to `(x, y)`.
#[must_use]
pub fn point_to_dist(viewx: i32, viewy: i32, x: i32, y: i32) -> i32 {
    let mut dx = x.wrapping_sub(viewx).wrapping_abs();
    let mut dy = y.wrapping_sub(viewy).wrapping_abs();
    if dy > dx {
        core::mem::swap(&mut dx, &mut dy);
    }
    // `FixedDiv(dy, dx)` is at most FRACUNIT here, except when both are 0
    // (the view sits on the vertex): vanilla then reads far past the table,
    // so clamp to its last entry instead.
    let slope = (fixed_div(dy, dx) >> DBITS).clamp(0, SLOPERANGE as i32) as usize;
    let angle = TANTOANGLE[slope].wrapping_add(ANG90) >> ANGLETOFINESHIFT;
    fixed_div(dx, FINESINE[angle as usize])
}

/// Vanilla `R_PointOnSide`/`R_PointOnSegSide`: which side of the line
/// through `(lx, ly)` with direction `(ldx, ldy)` the point is on
/// (`false` = front, `true` = back).
#[must_use]
pub const fn point_on_side(x: i32, y: i32, lx: i32, ly: i32, ldx: i32, ldy: i32) -> bool {
    if ldx == 0 {
        if x <= lx {
            return ldy > 0;
        }
        return ldy < 0;
    }
    if ldy == 0 {
        if y <= ly {
            return ldx < 0;
        }
        return ldx > 0;
    }
    let dx = x.wrapping_sub(lx);
    let dy = y.wrapping_sub(ly);
    // Try to quickly decide by looking at the sign bits.
    if (ldy ^ ldx ^ dx ^ dy) < 0 {
        // (left is negative)
        return (ldy ^ dx) < 0;
    }
    let left = fixed_mul(ldy >> FRACBITS, dx);
    let right = fixed_mul(dy, ldx >> FRACBITS);
    right >= left
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_div_saturates_like_vanilla() {
        assert_eq!(fixed_div(FRACUNIT, 0), i32::MAX);
        assert_eq!(fixed_div(-FRACUNIT, 0), i32::MIN);
        assert_eq!(fixed_div(0, 0), i32::MAX);
        assert_eq!(
            fixed_div(10 * FRACUNIT, 4 * FRACUNIT),
            2 * FRACUNIT + FRACUNIT / 2
        );
        // Truncates toward zero.
        assert_eq!(fixed_div(-1, 3 * FRACUNIT), 0);
    }

    #[test]
    fn fixed_mul_floors_like_an_arithmetic_shift() {
        assert_eq!(fixed_mul(3 * FRACUNIT, FRACUNIT / 2), 3 * FRACUNIT / 2);
        assert_eq!(fixed_mul(-1, 1), -1);
    }

    #[test]
    fn point_to_angle_matches_game_geometry() {
        let pts = [
            (0, 0, 100, 0),
            (0, 0, 0, 100),
            (0, 0, -100, 5),
            (0, 0, -3, -100),
            (5 << 16, -7 << 16, -1234 << 16, 999 << 16),
            (1, 2, 3, -4),
        ];
        for (x1, y1, x2, y2) in pts {
            assert_eq!(
                point_to_angle2(x1, y1, x2, y2),
                doom_game::geom::r_point_to_angle2(x1, y1, x2, y2),
                "({x1},{y1})->({x2},{y2})"
            );
        }
        assert_eq!(point_to_angle2(0, 0, FRACUNIT, 0), 0);
        assert_eq!(point_to_angle2(0, 0, 0, 0), 0);
    }

    #[test]
    fn point_to_dist_is_close_to_euclidean() {
        let d = point_to_dist(0, 0, 300 << 16, 400 << 16);
        assert!((d - (500 << 16)).abs() < (1 << 16), "{d}");
        // Symmetric in which axis is longer.
        assert_eq!(
            point_to_dist(0, 0, 300 << 16, 400 << 16),
            point_to_dist(0, 0, 400 << 16, 300 << 16)
        );
        // On the vertex: no panic.
        let _ = point_to_dist(5, 5, 5, 5);
    }

    #[test]
    fn point_on_side_axis_aligned_and_general() {
        // Line pointing +x through the origin: points above are on the left (back).
        assert!(!point_on_side(0, -FRACUNIT, 0, 0, FRACUNIT, 0));
        assert!(point_on_side(0, FRACUNIT, 0, 0, FRACUNIT, 0));
        // Line pointing +y: points to the right (x > lx) are in front.
        assert!(!point_on_side(FRACUNIT, 0, 0, 0, 0, FRACUNIT));
        assert!(point_on_side(-FRACUNIT, 0, 0, 0, 0, FRACUNIT));
        // Diagonal line y = x pointing up-right.
        let d = 64 << 16;
        assert!(!point_on_side(10 << 16, 0, 0, 0, d, d));
        assert!(point_on_side(0, 10 << 16, 0, 0, d, d));
    }
}
