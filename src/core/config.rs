//! User settings, read from `%APPDATA%\Brim\config.toml`.
//!
//! The file is written once with comments explaining every key, then only
//! ever read. Missing or invalid keys fall back to their defaults, so a
//! half-edited file never stops Brim from starting.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Island {
    /// The pill shows while something is playing.
    Media,
    /// The pill always shows, with the clock.
    Always,
    /// No pill; only the hover strip and the shortcut open the panel.
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Dark,
    Light,
    /// Dark, tinted by the album art of whatever is playing.
    Album,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Screen {
    /// Lives on the primary monitor.
    Primary,
    /// Opens on whichever monitor the mouse is on.
    Mouse,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, rename_all = "snake_case")]
pub struct Config {
    pub panel_width: f32,
    pub panel_height: f32,
    pub corner_radius: f32,
    pub hover_width: f32,
    pub hover_delay_ms: u32,
    pub close_delay_ms: u32,
    pub hotkey: String,
    pub island: Island,
    pub look: Look,
    pub accent: String,
    pub screen: Screen,
    pub reduce_motion: bool,
    pub hide_on_fullscreen: bool,
    pub release_gpu_after_sec: u32,
    pub clock_24h: bool,
    pub start_page: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            panel_width: 720.0,
            panel_height: 280.0,
            corner_radius: 28.0,
            hover_width: 220.0,
            hover_delay_ms: 90,
            close_delay_ms: 380,
            hotkey: "Win+Alt+B".into(),
            island: Island::Media,
            look: Look::Album,
            accent: "#5EEAD4".into(),
            screen: Screen::Mouse,
            reduce_motion: false,
            hide_on_fullscreen: true,
            release_gpu_after_sec: 6,
            clock_24h: false,
            start_page: "home".into(),
        }
    }
}

/// Limits that keep a typo from producing an unusable panel.
impl Config {
    pub fn sanitized(mut self) -> Self {
        let d = Config::default();
        let fix =
            |v: f32, lo: f32, hi: f32, def: f32| if v.is_finite() { v.clamp(lo, hi) } else { def };
        self.panel_width = fix(self.panel_width, 560.0, 1400.0, d.panel_width);
        self.panel_height = fix(self.panel_height, 220.0, 600.0, d.panel_height);
        self.corner_radius = fix(self.corner_radius, 0.0, 48.0, d.corner_radius);
        self.hover_width = fix(self.hover_width, 40.0, 1200.0, d.hover_width);
        self.hover_delay_ms = self.hover_delay_ms.min(2000);
        self.close_delay_ms = self.close_delay_ms.clamp(100, 5000);
        self.release_gpu_after_sec = self.release_gpu_after_sec.clamp(1, 600);
        if crate::core::theme::parse_hex(&self.accent).is_none() {
            self.accent = d.accent;
        }
        if crate::core::hotkey::Hotkey::parse(&self.hotkey).is_err()
            && !self.hotkey.eq_ignore_ascii_case("off")
        {
            self.hotkey = d.hotkey;
        }
        self
    }

    /// Parse the file's text. Returns the config plus a list of problems to
    /// show the user (never an error: a bad file means defaults).
    pub fn from_toml(text: &str) -> (Config, Vec<String>) {
        let mut problems = Vec::new();
        let cfg = match toml::from_str::<Config>(text) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!(
                    "config.toml could not be read, using defaults: {}",
                    e.message()
                ));
                Config::default()
            }
        };
        let clean = cfg.clone().sanitized();
        if clean != cfg {
            problems.push("Some values in config.toml were out of range and were adjusted.".into());
        }
        (clean, problems)
    }
}

/// The file Brim writes the first time it runs.
pub const DEFAULT_FILE: &str = r##"# Brim settings. Save this file and Brim picks up the changes right away.
# Delete a line to go back to its default.

# Size of the open panel, in pixels at 100% display scaling.
panel_width = 720
panel_height = 280
corner_radius = 28

# The strip at the top edge that opens the panel when the mouse rests on it.
hover_width = 220
hover_delay_ms = 90
close_delay_ms = 380

# Keyboard shortcut that opens the panel, like "Ctrl+Shift+Space", or "off".
hotkey = "Win+Alt+B"

# The small pill at the top: "media" (while something plays), "always", or "off".
island = "media"

# "dark", "light", or "album" (dark, tinted by the cover of what's playing).
look = "album"
accent = "#5EEAD4"

# "mouse" opens on the screen the mouse is on, "primary" keeps it on the main one.
screen = "mouse"

reduce_motion = false
hide_on_fullscreen = true

# Free graphics memory this many seconds after the panel closes.
release_gpu_after_sec = 6

clock_24h = false

# Page the panel opens on: "home", "media", "system" or "tools".
start_page = "home"
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_file_parses_to_defaults() {
        let (cfg, problems) = Config::from_toml(DEFAULT_FILE);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn empty_file_is_defaults() {
        let (cfg, problems) = Config::from_toml("");
        assert!(problems.is_empty());
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let (cfg, _) = Config::from_toml("island = \"always\"\nclock_24h = true\n");
        assert_eq!(cfg.island, Island::Always);
        assert!(cfg.clock_24h);
        assert_eq!(cfg.panel_width, 720.0);
    }

    #[test]
    fn broken_file_falls_back() {
        let (cfg, problems) = Config::from_toml("panel_width = = 3");
        assert_eq!(cfg, Config::default());
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn wrong_enum_value_falls_back() {
        let (cfg, problems) = Config::from_toml("look = \"neon\"");
        assert_eq!(cfg.look, Look::Album);
        assert!(!problems.is_empty());
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let (cfg, problems) = Config::from_toml(
            "panel_width = 10\nclose_delay_ms = 0\naccent = \"blue\"\nhotkey = \"B\"",
        );
        assert_eq!(cfg.panel_width, 560.0);
        assert_eq!(cfg.close_delay_ms, 100);
        assert_eq!(cfg.accent, "#5EEAD4");
        assert_eq!(cfg.hotkey, "Win+Alt+B");
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn hotkey_off_is_kept() {
        let (cfg, problems) = Config::from_toml("hotkey = \"off\"");
        assert_eq!(cfg.hotkey, "off");
        assert!(problems.is_empty());
    }
}
