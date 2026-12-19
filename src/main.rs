//! Brim: a light, native edge dashboard for Windows.
//!
//! Brim is a Rust rewrite inspired by Astraeus by Icetist
//! (https://github.com/Icetist/Astraeus), used under the GNU GPL v3.
//! Brim is free software under the same license; see LICENSE.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
// On other systems only the core is built (for tests), so the Windows callers are missing.
#![cfg_attr(not(windows), allow(dead_code))]

mod core;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    win::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Brim runs on Windows 10 and 11.");
}
