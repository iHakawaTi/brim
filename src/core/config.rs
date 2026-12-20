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

/// Brim's themes. Names from earlier versions still work as aliases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    /// Graphite, tinted by the cover of whatever is playing.
    Album,
    /// Warm near-black with a champagne accent.
    #[serde(alias = "ink", alias = "dark")]
    Graphite,
    /// Deep navy with an ice-blue accent.
    #[serde(alias = "ocean")]
    Midnight,
    /// True black; easy on OLED screens.
    #[serde(alias = "mono")]
    Obsidian,
    /// Deep green with a soft jade accent.
    #[serde(alias = "forest")]
    Emerald,
    /// Dark plum with a lilac accent.
    #[serde(alias = "dusk")]
    Plum,
    /// Dark rosewood with a peach accent.
    #[serde(alias = "rose")]
    Rosewood,
    /// Cool grey-blue.
    Slate,
    /// A still teal-to-violet gradient.
    Aurora,
    /// Dark glass: the desktop shows through, softly.
    Smoke,
    /// Light glass: the desktop shows through, softly.
    Frost,
    /// Soft white.
    #[serde(alias = "paper", alias = "light")]
    Porcelain,
    /// Warm light sand.
    Sand,
}

impl Look {
    pub const ALL: [Look; 13] = [
        Look::Album,
        Look::Graphite,
        Look::Midnight,
        Look::Obsidian,
        Look::Emerald,
        Look::Plum,
        Look::Rosewood,
        Look::Slate,
        Look::Aurora,
        Look::Smoke,
        Look::Frost,
        Look::Porcelain,
        Look::Sand,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Look::Album => "album",
            Look::Graphite => "graphite",
            Look::Midnight => "midnight",
            Look::Obsidian => "obsidian",
            Look::Emerald => "emerald",
            Look::Plum => "plum",
            Look::Rosewood => "rosewood",
            Look::Slate => "slate",
            Look::Aurora => "aurora",
            Look::Smoke => "smoke",
            Look::Frost => "frost",
            Look::Porcelain => "porcelain",
            Look::Sand => "sand",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Celsius,
    Fahrenheit,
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
    pub lyrics: bool,
    pub weather_city: String,
    pub temperature_unit: Units,
    pub shelf_keep: bool,
    pub alerts: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            panel_width: 900.0,
            panel_height: 340.0,
            corner_radius: 28.0,
            hover_width: 220.0,
            hover_delay_ms: 90,
            close_delay_ms: 380,
            hotkey: DEFAULT_HOTKEY.into(),
            island: Island::Media,
            look: Look::Album,
            accent: "#8BD3C7".into(),
            screen: Screen::Mouse,
            reduce_motion: false,
            hide_on_fullscreen: true,
            release_gpu_after_sec: 6,
            clock_24h: false,
            start_page: "home".into(),
            lyrics: false,
            weather_city: String::new(),
            temperature_unit: Units::Celsius,
            shelf_keep: false,
            alerts: true,
        }
    }
}

/// E for edge. Not Win+Alt+B: Windows 11 uses that to switch HDR on and off.
pub const DEFAULT_HOTKEY: &str = "Win+Alt+E";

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
        let mut cfg = match toml::from_str::<Config>(text) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!(
                    "config.toml could not be read, using defaults: {}",
                    e.message()
                ));
                Config::default()
            }
        };
        // Brim 0.1 and 0.2 wrote their smaller default size into the file;
        // nobody picked it, so it follows the default like a missing key would.
        if (cfg.panel_width, cfg.panel_height) == (720.0, 280.0) {
            let d = Config::default();
            (cfg.panel_width, cfg.panel_height) = (d.panel_width, d.panel_height);
        }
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
panel_width = 900
panel_height = 340
corner_radius = 28

# The strip at the top edge that opens the panel when the mouse rests on it.
hover_width = 220
hover_delay_ms = 90
close_delay_ms = 380

# Keyboard shortcut that opens the panel, like "Ctrl+Shift+Space", or "off".
hotkey = "Win+Alt+E"

# The small pill at the top: "media" (while something plays), "always", or "off".
island = "media"

# Theme: "album" (follows the cover of what's playing), "graphite", "midnight",
# "obsidian", "emerald", "plum", "rosewood", "slate", "aurora", "smoke" and "frost"
# (see-through glass), "porcelain" or "sand" (light).
look = "album"
# Accent color for the album theme when nothing is playing.
accent = "#8BD3C7"

# "mouse" opens on the screen the mouse is on, "primary" keeps it on the main one.
screen = "mouse"

reduce_motion = false
hide_on_fullscreen = true

# Free graphics memory this many seconds after the panel closes.
release_gpu_after_sec = 6

clock_24h = false

# Page the panel opens on: "home", "media", "time", "shelf", "sound", "system" or "settings".
start_page = "home"

# Optional web lookups. Both are off until you turn them on.
# Synced lyrics come from lrclib.net (sends the song's title, artist, album and length).
lyrics = false
# Weather comes from open-meteo.com (sends the city you type). Empty means off.
weather_city = ""
temperature_unit = "celsius"

# Keep what's on the shelf when Brim restarts (only the paths and text are saved).
shelf_keep = false

# Let the pill open up for a moment when the volume or song changes, or when you
# plug in, unplug or run low on battery.
alerts = true
"##;

/// Set one `key = value` line in the config text, keeping every other line
/// and comment as it is. `value` is already TOML (quoted if a string).
pub fn set_key(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut found = false;
    for line in text.lines() {
        let t = line.trim_start();
        let is_key = !t.starts_with('#')
            && t.split('=')
                .next()
                .map(|k| k.trim() == key)
                .unwrap_or(false)
            && t.contains('=');
        if is_key && !found {
            out.push_str(&format!("{key} = {value}"));
            found = true;
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    if !found {
        out.push_str(&format!("{key} = {value}\n"));
    }
    out
}

/// A TOML string literal.
pub fn quote(s: &str) -> String {
    let mut q = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            c if c.is_control() => {}
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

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
        assert_eq!(cfg.panel_width, 900.0);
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
    fn old_theme_names_still_work() {
        for (old, new) in [
            ("dark", Look::Graphite),
            ("ink", Look::Graphite),
            ("light", Look::Porcelain),
            ("paper", Look::Porcelain),
            ("ocean", Look::Midnight),
            ("mono", Look::Obsidian),
            ("forest", Look::Emerald),
            ("dusk", Look::Plum),
            ("rose", Look::Rosewood),
        ] {
            assert_eq!(
                Config::from_toml(&format!("look = \"{old}\"")).0.look,
                new,
                "{old}"
            );
        }
        for l in Look::ALL {
            let (cfg, p) = Config::from_toml(&format!("look = \"{}\"", l.name()));
            assert_eq!(cfg.look, l);
            assert!(p.is_empty());
        }
    }

    #[test]
    fn set_key_keeps_comments() {
        let out = set_key(DEFAULT_FILE, "look", "\"plum\"");
        assert!(out.contains("look = \"plum\""));
        assert!(out.contains("# Theme:"));
        assert_eq!(out.matches("look =").count(), 1);
        let (cfg, p) = Config::from_toml(&out);
        assert!(p.is_empty());
        assert_eq!(cfg.look, Look::Plum);
        // Keys that aren't there yet are added at the end.
        let out = set_key("island = \"off\"\n", "lyrics", "true");
        assert_eq!(out, "island = \"off\"\nlyrics = true\n");
        // A commented-out key is not touched.
        let out = set_key("# look = \"x\"\n", "look", "\"ink\"");
        assert!(out.starts_with("# look = \"x\"\nlook = \"ink\""));
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("Amman"), "\"Amman\"");
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
        let (cfg, _) = Config::from_toml(&format!("weather_city = {}", quote("Paris, \"Texas\"")));
        assert_eq!(cfg.weather_city, "Paris, \"Texas\"");
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let (cfg, problems) = Config::from_toml(
            "panel_width = 10\nclose_delay_ms = 0\naccent = \"blue\"\nhotkey = \"B\"",
        );
        assert_eq!(cfg.panel_width, 560.0);
        assert_eq!(cfg.close_delay_ms, 100);
        assert_eq!(cfg.accent, "#8BD3C7");
        assert_eq!(cfg.hotkey, DEFAULT_HOTKEY);
        assert_eq!(problems.len(), 1);
    }

    #[test]
    fn old_default_size_follows_the_new_default() {
        let (cfg, problems) = Config::from_toml("panel_width = 720\npanel_height = 280");
        assert_eq!((cfg.panel_width, cfg.panel_height), (900.0, 340.0));
        assert!(problems.is_empty());
        let (cfg, _) = Config::from_toml("panel_width = 720\npanel_height = 300");
        assert_eq!((cfg.panel_width, cfg.panel_height), (720.0, 300.0));
    }

    #[test]
    fn hotkey_off_is_kept() {
        let (cfg, problems) = Config::from_toml("hotkey = \"off\"");
        assert_eq!(cfg.hotkey, "off");
        assert!(problems.is_empty());
    }
}
