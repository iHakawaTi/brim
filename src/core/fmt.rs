//! Text formatting for times, sizes and percentages.

/// "3:07" or "1:02:03".
pub fn duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// "3 days 4 h" / "5 h 12 min" / "12 min".
pub fn uptime(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs / 3600) % 24;
    let m = (secs / 60) % 60;
    if d > 0 {
        format!("{d} day{} {h} h", if d == 1 { "" } else { "s" })
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

/// "9:41" (12-hour, no AM/PM, as on a phone's status bar) or "21:41".
pub fn clock(hour: u32, minute: u32, h24: bool) -> String {
    if h24 {
        format!("{hour:02}:{minute:02}")
    } else {
        let h = match hour % 12 {
            0 => 12,
            h => h,
        };
        format!("{h}:{minute:02}")
    }
}

pub fn am_pm(hour: u32) -> &'static str {
    if hour < 12 {
        "AM"
    } else {
        "PM"
    }
}

/// Bytes as "7.8 GB" / "512 MB".
pub fn bytes(b: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = b as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else {
        format!("{:.0} MB", b / MB)
    }
}

pub fn percent(fraction: f32) -> String {
    format!("{:.0}%", (fraction.clamp(0.0, 1.0) * 100.0).round())
}

pub const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// "December 2026".
pub fn month_year(year: i32, month: u32) -> String {
    let mo = MONTHS
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{mo} {year}")
}

/// "Saturday, December 19". `weekday` 0 = Sunday, `month` 1..=12.
pub fn date(weekday: u32, month: u32, day: u32) -> String {
    let wd = DAYS.get(weekday as usize).copied().unwrap_or("");
    let mo = MONTHS
        .get(month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{wd}, {mo} {day}")
}

/// A friendly name for a media app from its app id.
/// "Spotify.exe" -> "Spotify", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic" -> "Media Player".
pub fn app_name(app_id: &str) -> String {
    let lower = app_id.to_ascii_lowercase();
    let known = [
        ("spotify", "Spotify"),
        ("zunemusic", "Media Player"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("firefox", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vlc", "VLC"),
        ("applemusic", "Apple Music"),
        ("tidal", "Tidal"),
        ("deezer", "Deezer"),
        ("foobar", "foobar2000"),
        ("musicbee", "MusicBee"),
    ];
    for (needle, name) in known {
        if lower.contains(needle) {
            return name.to_string();
        }
    }
    let tail = app_id.rsplit(['\\', '/', '!']).next().unwrap_or(app_id);
    let tail = tail
        .strip_suffix(".exe")
        .or_else(|| tail.strip_suffix(".EXE"))
        .unwrap_or(tail);
    let tail = tail.rsplit('.').next().unwrap_or(tail);
    if tail.is_empty() {
        "Media".into()
    } else {
        tail.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(187), "3:07");
        assert_eq!(duration(3723), "1:02:03");
    }

    #[test]
    fn uptimes() {
        assert_eq!(uptime(59), "0 min");
        assert_eq!(uptime(3600 * 5 + 720), "5 h 12 min");
        assert_eq!(uptime(86_400 + 3600 * 4), "1 day 4 h");
        assert_eq!(uptime(86_400 * 3), "3 days 0 h");
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(0, 5, false), "12:05");
        assert_eq!(clock(13, 41, false), "1:41");
        assert_eq!(clock(12, 0, false), "12:00");
        assert_eq!(clock(9, 7, true), "09:07");
        assert_eq!(am_pm(11), "AM");
        assert_eq!(am_pm(12), "PM");
    }

    #[test]
    fn sizes_and_percent() {
        assert_eq!(bytes(512 * 1024 * 1024), "512 MB");
        assert_eq!(bytes(8_375_000_000), "7.8 GB");
        assert_eq!(percent(0.426), "43%");
        assert_eq!(percent(1.7), "100%");
    }

    #[test]
    fn dates() {
        assert_eq!(date(6, 12, 19), "Saturday, December 19");
        assert_eq!(date(9, 13, 1), ",  1");
        assert_eq!(month_year(2026, 12), "December 2026");
    }

    #[test]
    fn app_names() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Media Player"
        );
        assert_eq!(app_name("C:\\Apps\\Plexamp.exe"), "Plexamp");
        assert_eq!(app_name("MSEdge"), "Edge");
        assert_eq!(app_name(""), "Media");
    }
}
