//! Vanilla finale texts (`d_englsh.h`), re-exported from [`crate::strings`].
//!
//! The text length matters: the Doom 1 text screen holds for
//! `strlen(text) * TEXTSPEED + TEXTWAIT` tics, so these strings must match
//! vanilla byte for byte. A `DeHackEd` replacement is picked up by
//! [`super::Finale::start`] through [`crate::tables::deh_string`].

pub use crate::strings::{
    C1TEXT, C2TEXT, C3TEXT, C4TEXT, C5TEXT, C6TEXT, E1TEXT, E2TEXT, E3TEXT, E4TEXT, P1TEXT, P2TEXT,
    P3TEXT, P4TEXT, P5TEXT, P6TEXT, T1TEXT, T2TEXT, T3TEXT, T4TEXT, T5TEXT, T6TEXT,
};
