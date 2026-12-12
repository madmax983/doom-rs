//! The `alloc` names that `std`'s prelude would bring in.
//!
//! The crate builds without `std` (see the `std` feature), so modules that
//! need `Vec`, `String`, `Box` and friends `use crate::prelude::*;` instead of
//! relying on the std prelude. With `std` linked these are the same items.

// A prelude offers the full set whether or not this crate uses each name.
#![allow(unused_imports)]

pub use alloc::borrow::ToOwned;
pub use alloc::boxed::Box;
pub use alloc::string::{String, ToString};
pub use alloc::vec::Vec;
