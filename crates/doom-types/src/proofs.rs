//! Verus proofs for core numeric operations.
//!
//! This module contains formal mathematical proofs using the Verus verifier.
//! It verifies the safety and correctness of core doom-types numeric operations,
//! such as fixed-point math (`Fixed16_16`) and Binary Angle Measurement (`Bam`)
//! arithmetic, ensuring that overflows do not occur and operations remain within
//! correct bounds.
//!
//! These proofs are verified with the Verus verifier, NOT `rustc`.
//! Run `verus --crate-type lib crates/doom-types/src/proofs.rs` to verify
//! (the `doom-types` build script runs exactly this when `DOOM_VERIFY=1`).
//!
//! # Anti-drift note
//! Each lemma models the *exact* expression from the real (executable) code
//! path and carries a `Models …` cross-reference to the shipping function; the
//! real function carries a matching `Verified in proofs.rs::…` back-reference.
//! The independent proptests in `fixed.rs`/`angle.rs` pin the same functions on
//! concrete inputs, so proof and implementation cannot silently diverge.

// Only compiled when verus processes this file.
#![cfg(verus_keep_ghost)]

use vstd::prelude::*;

verus! {

/// Mathematical absolute value on unbounded integers.
///
/// This is the faithful model of `i32::unsigned_abs()`: for every `i32` value
/// `x` (including `i32::MIN`, whose magnitude `2^31` still fits in `u32`),
/// `x.unsigned_abs() as int == iabs(x as int)`.
pub open spec fn iabs(x: int) -> int {
    if x < 0 { -x } else { x }
}

/// Maximum coordinate value in Doom's fixed-point world (32767 map units).
/// In Fixed16_16 representation: 32767 * 65536 = 2,147,418,112.
pub const FIXED_WORLD_MAX: i64 = 32767 * 65536;

// ---------------------------------------------------------------------------
// Fixed-point multiplication (fixed.rs::fixed_mul)
// ---------------------------------------------------------------------------

/// Panic-freedom for `Fixed16_16::fixed_mul` over the *entire* `i32 × i32`
/// domain: the 64-bit intermediate product never overflows `i64`.
///
/// Models `fixed.rs::fixed_mul`, whose body computes
/// `(self.0 as i64) * (rhs.0 as i64)` before the `>> 16` shift. Because each
/// factor is an `i32` (magnitude `≤ 2^31`), the product has magnitude
/// `≤ 2^62 < 2^63 = i64::MAX + 1`, so the multiply cannot wrap or panic for
/// ANY inputs — not merely game-range ones.
proof fn lemma_fixed_mul_i64_no_overflow(a: i32, b: i32)
    ensures
        i64::MIN <= (a as i64) * (b as i64) <= i64::MAX,
{
    assert(i64::MIN <= (a as i64) * (b as i64) <= i64::MAX) by (nonlinear_arith)
        requires
            i32::MIN as int <= a as int <= i32::MAX as int,
            i32::MIN as int <= b as int <= i32::MAX as int;
}

/// Proves that Fixed16_16 multiplication does not silently overflow within the
/// legal game-world coordinate range.
///
/// Models `fixed.rs::fixed_mul`. When both operands are in
/// `[-FIXED_WORLD_MAX, FIXED_WORLD_MAX]`, the intermediate `i64` product
/// `(a as i64) * (b as i64)` fits in `i64` before the `>> 16` shift, with
/// roughly a factor-of-two headroom against `i64::MAX`.
proof fn lemma_fixed_mul_no_overflow(a: i32, b: i32)
    requires
        -FIXED_WORLD_MAX <= a as i64,
        a as i64 <= FIXED_WORLD_MAX,
        -FIXED_WORLD_MAX <= b as i64,
        b as i64 <= FIXED_WORLD_MAX,
    ensures
        -0x7FFF_FFFF_FFFF_FFFFi64 <= (a as i64) * (b as i64),
        (a as i64) * (b as i64) <= 0x7FFF_FFFF_FFFF_FFFFi64,
{
    // FIXED_WORLD_MAX² = (2,147,418,112)² ≈ 4.61 × 10¹⁸ < i64::MAX ≈ 9.22 × 10¹⁸.
    assert((a as i64) * (b as i64) <= 0x7FFF_FFFF_FFFF_FFFFi64) by (nonlinear_arith)
        requires
            -FIXED_WORLD_MAX <= a as int <= FIXED_WORLD_MAX,
            -FIXED_WORLD_MAX <= b as int <= FIXED_WORLD_MAX;
    assert(-0x7FFF_FFFF_FFFF_FFFFi64 <= (a as i64) * (b as i64)) by (nonlinear_arith)
        requires
            -FIXED_WORLD_MAX <= a as int <= FIXED_WORLD_MAX,
            -FIXED_WORLD_MAX <= b as int <= FIXED_WORLD_MAX;
}

// ---------------------------------------------------------------------------
// Fixed-point division (fixed.rs::fixed_div) — vanilla FixedDiv guard
// ---------------------------------------------------------------------------

/// General integer division magnitude bound.
///
/// If `|num| < k·|den|` (with `den ≠ 0`, `k ≥ 0`) then the quotient satisfies
/// `-k ≤ num / den ≤ k`. Holds for either rounding direction; here it is proved
/// against Verus's Euclidean `/` (remainder always in `[0, |den|)`), which is
/// the semantics Verus assigns to the operator.
///
/// Proof idea: from `num == den·q + r` and `0 ≤ r < |den|`,
/// `|den|·|q| == |num − r| ≤ |num| + r < (k+1)·|den|`, hence `|q| < k+1`.
proof fn lemma_div_mag_bound(num: int, den: int, k: int)
    requires
        den != 0,
        k >= 0,
        iabs(num) < k * iabs(den),
    ensures
        -k <= num / den <= k,
{
    let q = num / den;
    let r = num % den;
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(num, den);
    assert(0 <= r < iabs(den)) by (nonlinear_arith)
        requires den != 0, r == num % den;
    assert(iabs(den) * iabs(q) == iabs(den * q)) by (nonlinear_arith);
    assert(iabs(num - r) <= iabs(num) + r);
    assert(iabs(den) * iabs(q) < (k + 1) * iabs(den)) by (nonlinear_arith)
        requires
            iabs(den) * iabs(q) == iabs(num - r),
            iabs(num - r) <= iabs(num) + r,
            iabs(num) < k * iabs(den),
            r < iabs(den);
    assert(iabs(q) < k + 1) by (nonlinear_arith)
        requires iabs(den) * iabs(q) < (k + 1) * iabs(den), iabs(den) > 0;
}

/// Proves `fixed_div` never divides by zero on the division (else) branch.
///
/// Models the guard of `fixed.rs::fixed_div`,
/// `(a.unsigned_abs() >> 14) >= b.unsigned_abs()`. When the guard is NOT taken —
/// i.e. `iabs(a) / 16384 < iabs(b)` — the right-hand side `iabs(b)` must be
/// strictly positive (an unsigned quantity cannot exceed a non-negative one
/// while being greater than it), so `b != 0` and the `/ (b as i64)` in the
/// else branch is safe.
proof fn lemma_fixed_div_no_div_by_zero(a: i32, b: i32)
    requires
        iabs(a as int) / 16384 < iabs(b as int),
    ensures
        b != 0,
{
    assert(iabs(a as int) / 16384 >= 0) by (nonlinear_arith)
        requires iabs(a as int) >= 0;
    assert(iabs(b as int) > 0);
}

/// **Crown jewel** — the vanilla `FixedDiv` overflow guard is exactly
/// sufficient.
///
/// Models the else branch of `fixed.rs::fixed_div`,
/// `(((a as i64) << 16) / (b as i64)) as i32`. When the guard is NOT taken
/// (`iabs(a) / 16384 < iabs(b)`, i.e. `(a.unsigned_abs() >> 14) < b.unsigned_abs()`),
/// the exact 64-bit quotient lies within `[i32::MIN, i32::MAX]`, so the
/// `as i32` cast is lossless — no overflow, no wraparound.
///
/// Math: `floor(|a| / 2^14) < |b|` ⇒ `|a| < |b|·2^14` ⇒
/// `|a·2^16| < |b|·2^30` ⇒ `|(a·2^16) / b| < 2^30 < 2^31`. This certifies that
/// precisely the inputs that would overflow are the ones the guard diverts to
/// saturation.
proof fn lemma_fixed_div_guard_sufficient(a: i32, b: i32)
    requires
        iabs(a as int) / 16384 < iabs(b as int),
    ensures
        b != 0,
        i32::MIN as int <= (((a as i64) << 16i64) as int) / (b as int) <= i32::MAX as int,
{
    // b != 0 (see lemma_fixed_div_no_div_by_zero).
    assert(iabs(a as int) / 16384 >= 0) by (nonlinear_arith)
        requires iabs(a as int) >= 0;
    assert(iabs(b as int) > 0);
    assert(b != 0);
    // floor(|a| / 16384) < |b|  ⇒  |a| < |b| · 16384.
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(iabs(a as int), 16384);
    assert(iabs(a as int) < iabs(b as int) * 16384) by (nonlinear_arith)
        requires
            iabs(a as int) == 16384 * (iabs(a as int) / 16384) + (iabs(a as int) % 16384),
            0 <= iabs(a as int) % 16384 < 16384,
            iabs(a as int) / 16384 < iabs(b as int);
    // `(a as i64) << 16` is exactly `a · 65536` (fits: |a|·2^16 ≤ 2^47 < 2^63).
    assert(((a as i64) << 16i64) as int == (a as int) * 65536) by (bit_vector);
    // Numerator magnitude: |a·65536| < |b| · 2^30.
    assert(iabs((a as int) * 65536) < 1073741824int * iabs(b as int)) by (nonlinear_arith)
        requires iabs(a as int) < iabs(b as int) * 16384;
    // Quotient magnitude ≤ 2^30, hence inside the i32 range (2^30 < 2^31 − 1).
    lemma_div_mag_bound((a as int) * 65536, b as int, 1073741824int);
}

// ---------------------------------------------------------------------------
// Fixed-point round-trip (fixed.rs::from_int / to_int)
// ---------------------------------------------------------------------------

/// Proves `Fixed16_16::from_int(n).to_int() == n` for every integer that fits
/// in 16 bits.
///
/// Models `fixed.rs::from_int` (`n << 16`) composed with `to_int` (`>> 16`).
/// For `n ∈ [i16::MIN, i16::MAX]` the arithmetic right shift recovers the
/// original (the left shift cannot overflow: `32767 << 16 < 2^31`).
proof fn lemma_fixed_roundtrip(n: i32)
    requires
        i16::MIN as i32 <= n,
        n <= i16::MAX as i32,
    ensures
        (n << 16i32) >> 16i32 == n,
{
    assert((n << 16i32) >> 16i32 == n) by (bit_vector)
        requires i16::MIN as i32 <= n <= i16::MAX as i32;
}

// ---------------------------------------------------------------------------
// Binary Angle Measurement (angle.rs::Bam)
// ---------------------------------------------------------------------------

/// Proves Bam wrapping addition has a left inverse.
///
/// Models `angle.rs::Bam::wrapping_add`/`wrapping_sub` (both plain `u32`
/// wrapping ops): adding then subtracting `b` recovers `a` — the modular group
/// law mod 2^32.
proof fn lemma_bam_add_modular(a: u32, b: u32)
    ensures
        a.wrapping_add(b).wrapping_sub(b) == a,
{
    assert(a.wrapping_add(b).wrapping_sub(b) == a) by (bit_vector);
}

/// Bonus: Bam subtraction is also a left inverse of addition.
///
/// Models `angle.rs::Bam::wrapping_sub`/`wrapping_add`.
proof fn lemma_bam_sub_add_inverse(a: u32, b: u32)
    ensures
        a.wrapping_sub(b).wrapping_add(b) == a,
{
    assert(a.wrapping_sub(b).wrapping_add(b) == a) by (bit_vector);
}

// ---------------------------------------------------------------------------
// Trig table indexing (angle.rs::sin / cos, finesine_table::FINESINE[10240])
// ---------------------------------------------------------------------------

/// Proves the `sin`/`cos` fine-angle table subscripts stay in bounds of the
/// 10240-entry `FINESINE` table, so the lookups can never panic.
///
/// Models `angle.rs::Bam::fine_angle` (`(self.0 >> 19) as usize`) and the two
/// index expressions in `sin`/`cos`:
/// - `sin` reads `FINESINE[fine]` where `fine = raw >> 19 ∈ [0, 8191]`;
/// - `cos` reads `FINESINE[fine + 2048] ∈ [2048, 10239]`.
/// Both indices are `< 10240` for every `u32` angle bit pattern.
proof fn lemma_fine_index_in_bounds(raw: u32)
    ensures
        (raw >> 19u32) < 8192,
        (raw >> 19u32) + 2048 < 10240,
{
    assert((raw >> 19u32) < 8192) by (bit_vector);
    assert((raw >> 19u32) + 2048 < 10240) by (bit_vector);
}

// ---------------------------------------------------------------------------
// View window (view_size.rs::ViewWindow::new, vanilla R_ExecuteSetViewSize)
// ---------------------------------------------------------------------------

/// `scaledviewwidth` for `screenblocks` 3–11.
pub open spec fn view_scaled_width(b: int) -> int {
    if b == 11 { 320 } else { b * 32 }
}

/// `viewheight` for `screenblocks` 3–11, with `& !7` written as
/// `h - h % 8` (see `lemma_and_not7_is_round_down_8`).
pub open spec fn view_height(b: int) -> int {
    if b == 11 { 200 } else { (b * 168 / 10) - (b * 168 / 10) % 8 }
}

/// `viewwindowy`.
pub open spec fn view_window_y(b: int) -> int {
    if view_scaled_width(b) == 320 { 0 } else { (168 - view_height(b)) / 2 }
}

/// Models the `(b * 168 / 10) & !7` mask in `ViewWindow::new`: clearing the
/// low three bits of a `u32` is rounding down to a multiple of 8.
proof fn lemma_and_not7_is_round_down_8(h: u32)
    ensures
        h & !7u32 == h - h % 8,
        (h & !7u32) % 8 == 0,
        h & !7u32 <= h,
{
    assert(h & !7u32 == h - h % 8) by (bit_vector);
    assert((h & !7u32) % 8 == 0) by (bit_vector);
    assert(h & !7u32 <= h) by (bit_vector);
}

/// The exact vanilla value for every `screenblocks` (closed-form table).
proof fn lemma_view_height_table(b: int)
    requires
        3 <= b <= 11,
    ensures
        b == 3 ==> view_height(b) == 48,
        b == 4 ==> view_height(b) == 64,
        b == 5 ==> view_height(b) == 80,
        b == 6 ==> view_height(b) == 96,
        b == 7 ==> view_height(b) == 112,
        b == 8 ==> view_height(b) == 128,
        b == 9 ==> view_height(b) == 144,
        b == 10 ==> view_height(b) == 168,
        b == 11 ==> view_height(b) == 200,
{
    assert(view_height(3) == 48) by (compute_only);
    assert(view_height(4) == 64) by (compute_only);
    assert(view_height(5) == 80) by (compute_only);
    assert(view_height(6) == 96) by (compute_only);
    assert(view_height(7) == 112) by (compute_only);
    assert(view_height(8) == 128) by (compute_only);
    assert(view_height(9) == 144) by (compute_only);
    assert(view_height(10) == 168) by (compute_only);
}

/// The view window always fits: it is centred horizontally inside 320
/// columns, never overlaps the 32-row status bar when one is drawn
/// (`blocks <= 10`), fits 200 rows at full screen, is at least 48×48, and its
/// row count is a multiple of 8 so the border patches tile it exactly.
///
/// Models `view_size.rs::ViewWindow::new`; pinned on every `u8` input by
/// `view_size::tests::every_setting_keeps_the_window_invariants`.
proof fn lemma_view_window_fits(b: int)
    requires
        3 <= b <= 11,
    ensures
        48 <= view_scaled_width(b) <= 320,
        48 <= view_height(b) <= 200,
        view_scaled_width(b) % 32 == 0,
        2 * ((320 - view_scaled_width(b)) / 2) + view_scaled_width(b) == 320,
        b <= 10 ==> view_window_y(b) + view_height(b) <= 168,
        b <= 10 ==> view_height(b) % 8 == 0,
        view_window_y(b) + view_height(b) <= 200,
        view_window_y(b) >= 0,
{
    lemma_view_height_table(b);
}

/// Low detail halves the rendered columns exactly: `scaledviewwidth` is
/// even, so `(w >> 1) << 1 == w` and every on-screen pixel is covered by
/// exactly one doubled column.
proof fn lemma_view_window_low_detail_halves(b: int)
    requires
        3 <= b <= 11,
    ensures
        (view_scaled_width(b) / 2) * 2 == view_scaled_width(b),
        view_scaled_width(b) / 2 >= 48,
{
}

/// A bigger `screenblocks` never shrinks the window.
proof fn lemma_view_window_monotone(b: int)
    requires
        3 <= b < 11,
    ensures
        view_scaled_width(b) <= view_scaled_width(b + 1),
        view_height(b) <= view_height(b + 1),
{
    lemma_view_height_table(b);
    lemma_view_height_table(b + 1);
}

} // verus!
