//! WAD file parsing, lump directory management, and PWAD stack.
//!
//! Supports IWAD (base) + PWAD (patch) stacking with runtime-validated
//! structural invariants: no out-of-bounds lumps.
//!
//! # Key types
//! - [`WadFile`] — a parsed, validated single WAD file
//! - [`WadStack`] — IWAD + PWADs with override-resolution semantics
//! - [`LumpDef`] — a validated lump descriptor (offset, size, name)

#![cfg_attr(not(any(feature = "std", test)), no_std)]

// `alloc` is always linked, for `Vec` and `String` without std.
extern crate alloc;

pub mod lump;
mod prelude;
pub mod stack;
pub mod wad;

pub use lump::{LumpDef, LumpName, RawLumpEntry};
pub use stack::WadStack;
pub use wad::{
    ClassicMapLumpGroup, MapLumpGroup, REQUIRED_MAP_LUMPS, UdmfMapLumpGroup, WadDir, WadError,
    WadFile, WadKind,
};
