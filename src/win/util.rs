//! Small helpers shared by the Windows layer.

use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::GetTickCount64;

/// UTF-16 with no terminator, for DrawText.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Milliseconds since boot (monotonic).
pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// High-resolution seconds, for animation timing.
pub fn now_secs() -> f64 {
    unsafe {
        let mut f = 0i64;
        let mut c = 0i64;
        let _ = QueryPerformanceFrequency(&mut f);
        let _ = QueryPerformanceCounter(&mut c);
        if f == 0 {
            0.0
        } else {
            c as f64 / f as f64
        }
    }
}

pub fn loword(v: usize) -> i32 {
    (v & 0xFFFF) as u16 as i16 as i32
}
pub fn hiword(v: usize) -> i32 {
    ((v >> 16) & 0xFFFF) as u16 as i16 as i32
}

/// Folder for Brim's files: %APPDATA%\Brim
pub fn data_dir() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Brim")
}

/// Append a line to %APPDATA%\Brim\brim.log, kept under 256 KB.
pub fn log(msg: &str) {
    use std::io::Write;
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("brim.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 256 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "[{}] {msg}", now_ms() / 1000);
    }
}
