//! The sounds `M_Responder` plays, by lump name.
//!
//! The menu queues them on itself and the caller drains the queue with
//! [`GameMenu::take_sounds`](super::GameMenu::take_sounds). Vanilla starts
//! every menu sound with a `NULL` origin, and `S_StartSound` first stops
//! whatever that origin was playing, so of several sounds queued in one tic
//! only the last is heard.

/// The menu opens, goes back a page, or takes a function key (`sfx_swtchn`).
pub const OPEN_SOUND: &str = "DSSWTCHN";
/// The menu or a message box closes (`sfx_swtchx`).
pub const CLOSE_SOUND: &str = "DSSWTCHX";
/// The cursor moves one row (`sfx_pstop`).
pub const MOVE_SOUND: &str = "DSPSTOP";
/// An item is picked (`sfx_pistol`).
pub const SELECT_SOUND: &str = "DSPISTOL";
/// A slider is nudged, even against its end stop (`sfx_stnmov`).
pub const SLIDER_SOUND: &str = "DSSTNMOV";
/// Quicksave or End Game asked for with no game running (`sfx_oof`).
pub const REFUSED_SOUND: &str = "DSOOF";
