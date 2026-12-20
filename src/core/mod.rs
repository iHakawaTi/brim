//! Platform-independent logic. Everything here is plain Rust so it can be
//! unit-tested on any machine; the Windows layer in `crate::win` calls into it.

pub mod anim;
pub mod calendar;
pub mod config;
pub mod fmt;
pub mod hotkey;
pub mod layout;
pub mod lyrics;
pub mod net;
pub mod shelf;
pub mod stats;
pub mod theme;
pub mod timer;
pub mod weather;
