//! What's drawn on each page of the panel and in the pill.
//!
//! The look: quiet neutral surfaces, one accent used only for "this is on" and
//! "this is now", and light that lives at the edge. The rim along the bottom
//! lip (drawn by the app, not here) carries the song's or the timer's progress.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::core::calendar;
use crate::core::config::{Config, Island, Look, Screen, Units};
use crate::core::fmt;
use crate::core::layout::Rect;
use crate::core::lyrics::Lyrics;
use crate::core::shelf::{Item, MAX_ITEMS};
use crate::core::theme::{Palette, Rgba};
use crate::core::timer::Countdown;
use crate::core::weather::Weather;
use crate::win::draw::{Align, Hit, Opt, Painter, Weight};
use crate::win::mixer::AppVolume;
use crate::win::sys::{LocalTime, Stats};
use crate::win::winrt::{Media, Radios};

pub const PAGES: [(&str, char); 7] = [
    ("Home", '\u{E80F}'),
    ("Media", '\u{E8D6}'),
    ("Time", '\u{E787}'),
    ("Shelf", '\u{E7B8}'),
    ("Sound", '\u{E767}'),
    ("System", '\u{E9D9}'),
    ("Settings", '\u{E713}'),
];
pub const MEDIA: u8 = 1;
pub const TIME: u8 = 2;
pub const SHELF: u8 = 3;
pub const SOUND: u8 = 4;
pub const SYSTEM: u8 = 5;
pub const SETTINGS: u8 = 6;

pub fn page_index(name: &str) -> u8 {
    // Tools became part of System in 1.0.
    if name.eq_ignore_ascii_case("tools") {
        return SYSTEM;
    }
    PAGES
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case(name))
        .unwrap_or(0) as u8
}

mod glyph {
    pub const PLAY: char = '\u{E768}';
    pub const PAUSE: char = '\u{E769}';
    pub const PREV: char = '\u{E892}';
    pub const NEXT: char = '\u{E893}';
    pub const VOLUME: char = '\u{E767}';
    pub const MUTE: char = '\u{E74F}';
    pub const SUN: char = '\u{E706}';
    pub const WIFI: char = '\u{E701}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const BOLT: char = '\u{E945}';
    pub const BATTERY: char = '\u{E83F}';
    pub const BATTERY_LOW: char = '\u{E851}';
    pub const TIMER: char = '\u{E916}';
    pub const LOCK: char = '\u{E72E}';
    pub const SLEEP: char = '\u{E708}';
    pub const SIGN_OUT: char = '\u{E748}';
    pub const RESTART: char = '\u{E777}';
    pub const POWER: char = '\u{E7E8}';
    pub const CAMERA: char = '\u{E722}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const FILE: char = '\u{E8A5}';
    pub const IMAGE: char = '\u{EB9F}';
    pub const NOTE_TEXT: char = '\u{E70B}';
    pub const CLOSE: char = '\u{E711}';
    pub const SHELF: char = '\u{E7B8}';
    pub const NOTE: char = '\u{E8D6}';
    pub const EDIT: char = '\u{E70F}';
    pub const BACK: char = '\u{E76B}';
    pub const FORWARD: char = '\u{E76C}';
}

/// Corner radii: controls sit inside surfaces, so theirs are smaller.
const R_TILE: f32 = 14.0;
const R_BAR: f32 = 12.0;

/// News the pill opens up for, for a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alert {
    Volume,
    Track,
    Charging,
    Unplugged,
    LowBattery,
    TimerDone,
}

impl Alert {
    /// Size of the pill while it shows this.
    pub fn size(self) -> (f32, f32) {
        match self {
            Alert::Track => (340.0, 52.0),
            Alert::Volume => (264.0, 36.0),
            _ => (228.0, 36.0),
        }
    }
    pub fn millis(self) -> u64 {
        match self {
            Alert::Volume => 1400,
            Alert::TimerDone => 8000,
            _ => 3200,
        }
    }
}

/// Everything a page needs to draw itself, borrowed from the app for one frame.
pub struct View<'a> {
    pub media: &'a Media,
    pub art: Option<&'a ID2D1Bitmap>,
    /// The previous cover and how far the new one has faded in (0..1).
    pub prev_art: Option<&'a ID2D1Bitmap>,
    pub art_fade: f32,
    pub position: f64,
    pub stats: &'a Stats,
    pub volume: Option<(f32, bool)>,
    /// The built-in screen's brightness, if it has one.
    pub brightness: Option<f32>,
    pub radios: Radios,
    pub keep_awake: bool,
    pub timer: &'a Countdown,
    pub now_ms: u64,
    pub hold: Option<(Hit, f32)>,
    pub cfg: &'a Config,
    pub local: LocalTime,
    /// Months between now and the month the calendar shows.
    pub month: i8,
    /// Day weeks start on here, 0 = Sunday.
    pub first_day: u32,
    /// The shortcut that opens the panel.
    pub hotkey: &'a str,
    pub weather: Option<&'a Weather>,
    pub lyrics: Option<&'a Lyrics>,
    pub lyrics_loading: bool,
    pub show_lyrics: bool,
    /// Smoothly moving line index for the lyrics scroll.
    pub lyric_scroll: f32,
    pub apps: &'a [AppVolume],
    pub autostart: bool,
    /// Text being typed into the city field, if it's being edited.
    pub city_edit: Option<&'a str>,
    pub caret_on: bool,
    pub shelf: &'a [Item],
    /// Which shelf card just got copied, and how visible the note is.
    pub copied: Option<(u8, f32)>,
}

/// `at` is where the marker is: it glides from page to page.
pub fn draw_rail(p: &mut Painter, r: Rect, page: u8, at: f32) {
    let n = PAGES.len() as f32;
    let size = ((r.h - (n - 1.0) * 2.0) / n).min(36.0);
    let gap = ((r.h - n * size) / (n - 1.0)).min(8.0);
    let top = r.y + (r.h - n * size - (n - 1.0) * gap) / 2.0;
    let cell = |i: f32| Rect::new(r.x + (r.w - size) / 2.0, top + i * (size + gap), size, size);
    p.fill_round(cell(at), R_BAR, p.pal.text.with_alpha(0.10));
    for (i, (_, g)) in PAGES.iter().enumerate() {
        let hit = Hit::Page(i as u8);
        let b = cell(i as f32);
        let near = (1.0 - (at - i as f32).abs()).max(0.0);
        let h = p.hover(hit);
        if i as u8 != page && h > 0.0 {
            p.fill_round(b, R_BAR, p.pal.card_hi.with_alpha(p.pal.card_hi.a * h));
        }
        let c = p.pal.dim.mix(p.pal.text, near.max(h));
        p.icon(*g, p.press_inset(hit, b), 16.0, c);
        p.hit(b, hit);
    }
}

pub fn draw_page(p: &mut Painter, c: Rect, page: u8, v: &View) {
    match page {
        0 => home(p, c, v),
        MEDIA => media_page(p, c, v),
        TIME => time_page(p, c, v),
        SHELF => shelf_page(p, c, v),
        SOUND => sound(p, c, v),
        SYSTEM => system(p, c, v),
        _ => settings(p, c, v),
    }
}

/// A round icon button. The primary one is filled with the text color: the
/// brightest thing on the page, whatever the theme.
fn round_button(p: &mut Painter, b: Rect, glyph: char, hit: Hit, primary: bool) {
    let h = p.hover(hit);
    let (bg, fg) = if primary {
        let face = p.pal.text.with_alpha(0.90 + 0.10 * h);
        (face, p.pal.bg.with_alpha(1.0))
    } else {
        let face = p.pal.card_hi;
        (face.with_alpha(face.a * h), p.pal.text)
    };
    let b2 = p.press_inset(hit, b);
    p.fill_round(b2, b2.h / 2.0, bg);
    p.icon(glyph, b2, (b.h * 0.42).round(), fg);
    p.hit(b, hit);
}

fn cover(p: &mut Painter, r: Rect, radius: f32, v: &View) {
    let alpha = p.alpha;
    match (v.prev_art, v.art) {
        (Some(prev), _) if v.art_fade < 1.0 => {
            // Crossfade from the old cover to the new one (or to the placeholder).
            p.bitmap(prev, r, radius);
            p.alpha = alpha * v.art_fade;
            match v.art {
                Some(bmp) => p.bitmap(bmp, r, radius),
                None => placeholder(p, r, radius),
            }
            p.alpha = alpha;
        }
        (_, Some(bmp)) => {
            p.alpha = alpha * v.art_fade.max(0.0);
            p.bitmap(bmp, r, radius);
            p.alpha = alpha;
        }
        _ => placeholder(p, r, radius),
    }
}

fn placeholder(p: &mut Painter, r: Rect, radius: f32) {
    p.fill_round(r, radius, p.pal.card_hi);
    p.icon(glyph::NOTE, r, (r.h * 0.35).round(), p.pal.dim);
}

/// Previous, play or pause, next, starting at `x`. Returns where it ends.
fn transport(p: &mut Painter, x: f32, y: f32, big: f32, playing: bool) -> f32 {
    let small = (big * 0.82).round();
    let gap = 8.0;
    let dy = y + (big - small) / 2.0;
    round_button(
        p,
        Rect::new(x, dy, small, small),
        glyph::PREV,
        Hit::Prev,
        false,
    );
    let play = Rect::new(x + small + gap, y, big, big);
    let g = if playing { glyph::PAUSE } else { glyph::PLAY };
    round_button(p, play, g, Hit::PlayPause, true);
    let next = Rect::new(play.right() + gap, dy, small, small);
    round_button(p, next, glyph::NEXT, Hit::Next, false);
    next.right()
}

fn title(m: &Media) -> &str {
    if m.title.is_empty() {
        "Unknown title"
    } else {
        &m.title
    }
}

fn seek_bar(p: &mut Painter, r: Rect, v: &View) {
    let m = v.media;
    if m.length <= 0.0 {
        return;
    }
    let frac = (v.position / m.length) as f32;
    let h = p.hover(Hit::Seek);
    let th = 4.0 + 2.0 * h;
    let track = Rect::new(r.x, r.y + (r.h - th) / 2.0, r.w, th);
    p.bar(track, frac, p.pal.text.with_alpha(0.14), p.pal.text);
    if m.can_seek {
        p.hit(r, Hit::Seek);
        if h > 0.0 {
            p.circle(
                track.x + track.w * frac.clamp(0.0, 1.0),
                track.center_y(),
                7.0 * h,
                p.pal.text,
            );
        }
    }
    let (y, dim) = (r.bottom(), p.pal.dim);
    for (secs, align) in [(v.position, Align::Left), (m.length, Align::Right)] {
        p.text(
            &fmt::duration(secs as u64),
            Rect::new(r.x, y, r.w, 16.0),
            11.0,
            Weight::Regular,
            dim,
            align,
        );
    }
}

/// A thick slider you can grab anywhere: icon on the left, level on the right.
/// With `mute`, the icon is a button.
struct LevelBar<'a> {
    glyph: char,
    label: &'a str,
    level: f32,
    off: bool,
    slider: Hit,
    mute: Option<Hit>,
}

fn level_bar(p: &mut Painter, r: Rect, b: LevelBar) {
    let h = p.hover(b.slider).max(b.mute.map_or(0.0, |m| p.hover(m)));
    p.card(r, R_BAR, h);
    let ink = p.pal.text;
    let fill = if b.off { 0.07 } else { 0.18 + 0.05 * h };
    p.fill_part(r, R_BAR, b.level, ink.with_alpha(fill));
    let end = r.x + r.w * b.level.clamp(0.0, 1.0);
    if h > 0.0 && !b.off {
        // A grip at the end of the fill: this is the part that moves.
        let gh = r.h * 0.4;
        let x = (end - 8.0).max(r.x + 4.0);
        let grip = Rect::new(x, r.center_y() - gh / 2.0, 3.0, gh);
        p.fill_round(grip, 1.5, ink.with_alpha(0.8 * h));
    }
    p.hit(r, b.slider);
    let icon = Rect::new(r.x, r.y, 44.0, r.h);
    let fg = if b.off { p.pal.dim } else { ink };
    match b.mute {
        Some(m) => {
            p.icon(b.glyph, p.press_inset(m, icon), 16.0, fg);
            p.hit(icon, m);
        }
        None => p.icon(b.glyph, icon, 16.0, fg),
    }
    p.text(
        b.label,
        Rect::new(icon.right(), r.y, r.w - 44.0 - 60.0, r.h),
        13.0,
        Weight::Semibold,
        fg,
        Align::Left,
    );
    p.text(
        &fmt::percent(b.level),
        Rect::new(r.right() - 66.0, r.y, 50.0, r.h),
        12.0,
        Weight::Regular,
        ink.with_alpha(0.8),
        Align::Right,
    );
}

fn volume_glyph(level: f32, muted: bool) -> char {
    if muted || level <= 0.0 {
        glyph::MUTE
    } else {
        glyph::VOLUME
    }
}

fn volume_bar(p: &mut Painter, r: Rect, label: &str, v: &View) {
    match v.volume {
        Some((level, muted)) => level_bar(
            p,
            r,
            LevelBar {
                glyph: volume_glyph(level, muted),
                label,
                level,
                off: muted,
                slider: Hit::Volume,
                mute: Some(Hit::Mute),
            },
        ),
        None => p.text(
            "No speaker found",
            r,
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        ),
    }
}

/// A quick toggle: what it is, and how it is right now.
fn toggle(
    p: &mut Painter,
    b: Rect,
    glyph: char,
    label: &str,
    state: &str,
    hit: Hit,
    on: Option<bool>,
) {
    let h = p.hover(hit);
    let r = p.press_inset(hit, b);
    let lit = on == Some(true);
    if lit {
        p.fill_round(r, R_TILE, p.pal.accent.with_alpha(0.18 + 0.06 * h));
    } else {
        p.card(r, R_TILE, h);
    }
    let fade = if on.is_none() { 0.5 } else { 1.0 };
    let (fg, sub) = if lit {
        (p.pal.accent, p.pal.accent)
    } else {
        (p.pal.text, p.pal.dim)
    };
    let narrow = r.w < 124.0;
    let icon = Rect::new(r.x + 2.0, r.y, if narrow { 34.0 } else { 46.0 }, r.h);
    p.icon(glyph, icon, 18.0, fg.with_alpha(fade));
    let tx = icon.right();
    let tw = r.right() - tx - 4.0;
    let mid = r.center_y();
    p.text(
        label,
        Rect::new(tx, mid - 18.0, tw, 18.0),
        if narrow { 11.5 } else { 13.0 },
        Weight::Semibold,
        p.pal.text.with_alpha(fade),
        Align::Left,
    );
    p.text(
        state,
        Rect::new(tx, mid, tw, 16.0),
        11.0,
        Weight::Regular,
        sub,
        Align::Left,
    );
    if on.is_some() {
        p.hit(b, hit);
    }
}

fn mem_fraction(s: &Stats) -> f32 {
    if s.mem_total == 0 {
        return 0.0;
    }
    s.mem_used as f32 / s.mem_total as f32
}

/// The clock with its date underneath. Returns the right edge of the time and
/// the bottom of the date.
fn clock(p: &mut Painter, x: f32, y: f32, w: f32, size: f32, v: &View) -> (f32, f32) {
    let t = &v.local;
    let time = fmt::clock(t.hour, t.minute, v.cfg.clock_24h);
    let tw = p.measure(&time, size, Weight::Light);
    // Segoe's line box starts 0.38 em above the digits and its baseline sits
    // 1.08 em down; place by the digits, so they align with the column's top.
    let base = y + size * 0.71;
    let face = p.pal.text;
    p.text(
        &time,
        Rect::new(x - size * 0.05, base - size * 1.08, tw + 8.0, size * 1.34),
        size,
        Weight::Light,
        face,
        Align::Left,
    );
    let mut right = x + tw - size * 0.08;
    if !v.cfg.clock_24h {
        let half = fmt::am_pm(t.hour);
        let hw = p.measure(half, 15.0, Weight::Regular);
        p.text(
            half,
            Rect::new(right + 6.0, base - 16.0, hw + 4.0, 20.0),
            15.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        right += 6.0 + hw;
    }
    let date = Rect::new(x, base + 10.0, w, 22.0);
    p.text(
        &fmt::date(t.weekday, t.month, t.day),
        date,
        15.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    (right, date.bottom())
}

/// Temperature, sky, and the day's range in a 44 high block.
fn weather(p: &mut Painter, r: Rect, w: &Weather, align: Align) {
    let temp = format!("{}°", w.temp.round());
    let tw = p.measure(&temp, 30.0, Weight::Light);
    let (ink, dim) = (p.pal.text, p.pal.dim);
    let sky = w.sky.glyph(w.day);
    if align == Align::Right {
        p.text(
            &temp,
            Rect::new(r.x, r.y, r.w, 38.0),
            30.0,
            Weight::Light,
            ink,
            align,
        );
        let icon = Rect::new(r.right() - tw - 34.0, r.y + 2.0, 24.0, 38.0);
        p.icon(sky, icon, 18.0, dim);
        p.text(
            w.sky.label(),
            Rect::new(r.x, r.y + 38.0, r.w, 18.0),
            12.0,
            Weight::Regular,
            dim,
            align,
        );
        return;
    }
    p.icon(sky, Rect::new(r.x, r.y, 24.0, 44.0), 22.0, dim);
    p.text(
        &temp,
        Rect::new(r.x + 36.0, r.y, tw + 4.0, 42.0),
        30.0,
        Weight::Light,
        ink,
        align,
    );
    let tx = r.x + 36.0 + tw + 16.0;
    for (i, s) in [w.sky.label(), w.high_low().as_str()].iter().enumerate() {
        p.text(
            s,
            Rect::new(tx, r.y + 4.0 + 18.0 * i as f32, r.right() - tx, 18.0),
            12.0,
            Weight::Regular,
            if i == 0 { ink } else { dim },
            align,
        );
    }
}

/// Left: the time, and what's playing. With nothing playing the clock takes
/// the room instead of an empty player. Right: controls.
fn home(p: &mut Painter, c: Rect, v: &View) {
    let m = v.media;
    let rw = (c.w * 0.42).clamp(220.0, 344.0);
    let right = Rect::new(c.right() - rw, c.y, rw, c.h);
    let left = Rect::new(c.x + 8.0, c.y + 8.0, c.w - rw - 36.0, c.h - 8.0);

    if m.present {
        let size = (left.h * 0.25).clamp(44.0, 72.0);
        let (end, below) = clock(p, left.x, left.y, left.w, size, v);
        if let Some(w) = v.weather {
            let room = left.right() - end - 16.0;
            if room >= 100.0 {
                let r = Rect::new(left.right() - room, left.y - 8.0, room, 56.0);
                weather(p, r, w, Align::Right);
            }
        }
        let side = (left.bottom() - below - 16.0).clamp(64.0, 136.0);
        let art = Rect::new(left.x, left.bottom() - side, side, side);
        cover(p, art, R_TILE, v);
        p.hit(art, Hit::Cover);
        let tx = art.right() + 20.0;
        let tw = left.right() - tx;
        let tall = side >= 110.0;
        p.text(
            title(m),
            Rect::new(tx, art.y, tw, 28.0),
            if tall { 20.0 } else { 15.0 },
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        if tall {
            p.text(
                &m.artist,
                Rect::new(tx, art.y + 30.0, tw, 20.0),
                14.0,
                Weight::Regular,
                p.pal.dim,
                Align::Left,
            );
        }
        let big = if tall { 48.0 } else { 34.0 };
        transport(p, tx - 8.0, art.bottom() - big, big, m.playing);
    } else {
        let size = (left.h * 0.42).min(left.w * 0.28).clamp(44.0, 124.0);
        let (_, below) = clock(p, left.x, left.y, left.w, size, v);
        if let Some(w) = v.weather {
            if left.bottom() - below >= 52.0 {
                let r = Rect::new(left.x, left.bottom() - 48.0, left.w, 44.0);
                weather(p, r, w, Align::Left);
            }
        }
    }

    // Quick toggles.
    let on_off = |s: Option<bool>| match s {
        Some(true) => "On",
        Some(false) => "Off",
        None => "Not available",
    };
    let grid = Rect::new(right.x, right.y, right.w, 120.0);
    let rows = grid.rows(2, 8.0);
    let (a, b) = (rows[0].columns(2, 8.0), rows[1].columns(2, 8.0));
    let (wifi, bt) = (v.radios.wifi, v.radios.bluetooth);
    toggle(p, a[0], glyph::WIFI, "Wi-Fi", on_off(wifi), Hit::Wifi, wifi);
    toggle(
        p,
        a[1],
        glyph::BLUETOOTH,
        "Bluetooth",
        on_off(bt),
        Hit::Bluetooth,
        bt,
    );
    let awake = Some(v.keep_awake);
    toggle(
        p,
        b[0],
        glyph::BOLT,
        "Keep awake",
        on_off(awake),
        Hit::KeepAwake,
        awake,
    );
    let left_over = fmt::duration(v.timer.remaining_secs(v.now_ms));
    let state = match (v.timer.is_active(), v.timer.is_running()) {
        (true, true) => left_over,
        (true, false) => format!("{left_over}, paused"),
        _ => "Not set".into(),
    };
    toggle(
        p,
        b[1],
        glyph::TIMER,
        "Timer",
        &state,
        Hit::Timer,
        Some(v.timer.is_active()),
    );

    // Sliders, then readouts, as far as the height allows.
    let mut y = grid.bottom() + 16.0;
    volume_bar(p, Rect::new(right.x, y, right.w, 40.0), "", v);
    y += 48.0;
    if let Some(level) = v.brightness {
        if y + 40.0 <= right.bottom() {
            let bar = LevelBar {
                glyph: glyph::SUN,
                label: "",
                level,
                off: false,
                slider: Hit::Brightness,
                mute: None,
            };
            level_bar(p, Rect::new(right.x, y, right.w, 40.0), bar);
            y += 48.0;
        }
    }
    if y + 44.0 <= right.bottom() {
        let mut facts = vec![
            (fmt::percent(v.stats.cpu.last().unwrap_or(0.0)), "Processor"),
            (fmt::percent(mem_fraction(v.stats)), "Memory"),
        ];
        if let Some((pct, plugged)) = v.stats.battery {
            facts.push((
                format!("{pct}%"),
                if plugged { "Plugged in" } else { "Battery" },
            ));
        }
        let r = Rect::new(right.x + 4.0, right.bottom() - 42.0, right.w - 4.0, 42.0);
        for (cell, (big, small)) in r.columns(facts.len(), 8.0).iter().zip(&facts) {
            p.text(
                big,
                Rect::new(cell.x, cell.y, cell.w, 25.0),
                18.0,
                Weight::Regular,
                p.pal.text,
                Align::Left,
            );
            p.text(
                small,
                Rect::new(cell.x, cell.y + 25.0, cell.w, 16.0),
                11.0,
                Weight::Regular,
                p.pal.dim,
                Align::Left,
            );
        }
    }
}

/// A small text button. `on` marks the choice in use.
fn chip(p: &mut Painter, r: Rect, label: &str, hit: Hit, on: bool) {
    let h = p.hover(hit);
    let r2 = p.press_inset(hit, r);
    let (bg, fg) = if on {
        (p.pal.accent.with_alpha(0.18 + 0.06 * h), p.pal.accent)
    } else {
        (p.pal.card.mix(p.pal.card_hi, h), p.pal.text)
    };
    p.fill_round(r2, 10.0, bg);
    p.text(label, r2, 12.0, Weight::Semibold, fg, Align::Center);
    p.hit(r, hit);
}

fn media_page(p: &mut Painter, c: Rect, v: &View) {
    let m = v.media;
    if !m.present {
        empty(
            p,
            c,
            glyph::NOTE,
            "Nothing playing",
            "Start a song or video in Spotify, a browser or any media app.",
        );
        return;
    }
    if v.cfg.lyrics {
        let b = Rect::new(c.right() - 68.0, c.y, 68.0, 28.0);
        chip(p, b, "Lyrics", Hit::LyricsToggle, v.show_lyrics);
    }
    if v.cfg.lyrics && v.show_lyrics {
        let side = (c.h - 116.0).clamp(80.0, 190.0);
        let art = Rect::new(c.x, c.y, side, side);
        cover(p, art, 18.0, v);
        p.text(
            title(m),
            Rect::new(c.x, art.bottom() + 10.0, side, 22.0),
            15.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        p.text(
            &m.artist,
            Rect::new(c.x, art.bottom() + 32.0, side, 18.0),
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        let big = 44.0;
        transport(p, c.x - 8.0, c.bottom() - big, big, m.playing);
        let x = art.right() + 36.0;
        let area = Rect::new(x, c.y, c.right() - x - 76.0, c.h);
        lyrics_view(p, area, v);
        return;
    }
    let side = c.h.min(c.w * 0.36);
    let art = Rect::new(c.x, c.y + (c.h - side) / 2.0, side, side);
    cover(p, art, 18.0, v);
    let tx = art.right() + 32.0;
    let tw = c.right() - tx;
    // Words on top, controls at the bottom, both lined up with the cover.
    let words = tw - if v.cfg.lyrics { 80.0 } else { 0.0 };
    p.text(
        title(m),
        Rect::new(tx, art.y - 4.0, words, 38.0),
        27.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    p.text(
        &m.artist,
        Rect::new(tx, art.y + 36.0, tw, 24.0),
        16.0,
        Weight::Regular,
        p.pal.text.with_alpha(0.86),
        Align::Left,
    );
    let source = if m.album.is_empty() { &m.app } else { &m.album };
    p.text(
        source,
        Rect::new(tx, art.y + 62.0, tw, 20.0),
        13.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    let big = 52.0;
    let row = art.bottom() - big;
    seek_bar(p, Rect::new(tx, row - 50.0, tw, 18.0), v);
    let end = transport(p, tx - 8.0, row, big, m.playing);
    let vol = (c.right() - end - 32.0).min(220.0);
    if vol >= 120.0 {
        let r = Rect::new(c.right() - vol, row + 6.0, vol, 40.0);
        volume_bar(p, r, "", v);
    }
}

/// What a page says when it has nothing to show yet.
fn empty(p: &mut Painter, c: Rect, glyph: char, what: &str, how: &str) {
    let mid = c.center_y();
    p.icon(
        glyph,
        Rect::new(c.x, mid - 64.0, c.w, 40.0),
        30.0,
        p.pal.dim,
    );
    p.text(
        what,
        Rect::new(c.x, mid - 16.0, c.w, 28.0),
        18.0,
        Weight::Semibold,
        p.pal.text,
        Align::Center,
    );
    p.text(
        how,
        Rect::new(c.x, mid + 14.0, c.w, 20.0),
        13.0,
        Weight::Regular,
        p.pal.dim,
        Align::Center,
    );
}

/// Lines scroll smoothly; the current one is bright, the others fade with distance.
fn lyrics_view(p: &mut Painter, area: Rect, v: &View) {
    let Some(l) = v.lyrics else {
        let msg = if v.lyrics_loading {
            "Looking for lyrics…"
        } else {
            "No synced lyrics for this song"
        };
        p.text(msg, area, 15.0, Weight::Regular, p.pal.dim, Align::Left);
        return;
    };
    let current = l.current(v.position);
    let line_h = 36.0;
    let center_y = area.y + area.h * 0.42;
    let scroll = v.lyric_scroll;
    let first = (scroll - 5.0).floor().max(0.0) as usize;
    let last = ((scroll + 6.0).ceil() as usize).min(l.lines.len());
    let alpha = p.alpha;
    for (i, line) in l.lines.iter().enumerate().take(last).skip(first) {
        let offset = i as f32 - scroll;
        let y = center_y + offset * line_h;
        if y < area.y - line_h || y > area.bottom() {
            continue;
        }
        let dist = offset.abs();
        let is_current = Some(i) == current;
        // Fade toward the edges of the area so lines don't get cut hard.
        let edge = ((y - area.y) / 30.0).clamp(0.0, 1.0)
            * ((area.bottom() - y - line_h) / 30.0 + 1.0).clamp(0.0, 1.0);
        p.alpha = alpha * edge * (1.0 - (dist * 0.22).min(0.75));
        let text = if line.text.is_empty() {
            "♪"
        } else {
            line.text.as_str()
        };
        let r = Rect::new(area.x, y, area.w, line_h);
        let (size, weight, color) = if is_current {
            (20.0, Weight::Semibold, p.pal.text)
        } else {
            (16.0, Weight::Regular, p.pal.dim)
        };
        p.text(text, r, size, weight, color, Align::Left);
        if v.media.can_seek && i < u16::MAX as usize {
            p.hit(r, Hit::LyricLine(i as u16));
        }
    }
    p.alpha = alpha;
}

fn time_page(p: &mut Painter, c: Rect, v: &View) {
    let cw = (c.w * 0.46).min(380.0);
    month(p, Rect::new(c.x + 8.0, c.y, cw - 8.0, c.h), v);
    timer(p, Rect::new(c.x + cw + 36.0, c.y, c.w - cw - 36.0, c.h), v);
}

fn month(p: &mut Painter, r: Rect, v: &View) {
    let t = &v.local;
    let (year, mon) = calendar::shift(t.year, t.month, v.month as i32);
    let head = Rect::new(r.x, r.y, r.w, 32.0);
    let cols = r.columns(7, 0.0);
    // Line the title up with the day numbers, which are centered in their cells.
    let nudge = (cols[0].w - 16.0) / 2.0;
    p.text(
        &if r.w < 280.0 {
            fmt::month_year(year, mon).replacen(&format!(" {year}"), "", 1)
        } else {
            fmt::month_year(year, mon)
        },
        Rect::new(head.x + nudge, head.y, head.w - nudge - 68.0, head.h),
        18.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    let mut x = head.right() - 32.0;
    let step = |d: i8| Hit::Month(v.month.saturating_add(d));
    for (g, hit) in [(glyph::FORWARD, step(1)), (glyph::BACK, step(-1))] {
        round_button(p, Rect::new(x, head.y, 32.0, 32.0), g, hit, false);
        x -= 34.0;
    }
    if v.month != 0 && r.w >= 280.0 {
        let b = Rect::new(x - 26.0, head.y + 3.0, 54.0, 26.0);
        chip(p, b, "Today", Hit::Month(0), false);
    }
    for (i, col) in cols.iter().enumerate() {
        let name = fmt::DAYS[(i + v.first_day as usize) % 7];
        p.text(
            &name[..2],
            Rect::new(col.x, head.bottom() + 6.0, col.w, 20.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Center,
        );
    }
    let top = head.bottom() + 30.0;
    let lead = calendar::lead(year, mon, v.first_day);
    let days = calendar::days_in_month(year, mon);
    // Six rows' worth of height whatever the month, so nothing moves around.
    let rh = (r.bottom() - top) / 6.0;
    for d in 1..=days {
        let i = lead + d - 1;
        let col = cols[(i % 7) as usize];
        let cell = Rect::new(col.x, top + (i / 7) as f32 * rh, col.w, rh);
        let today = v.month == 0 && d == t.day;
        if today {
            let rad = (rh / 2.0).min(17.0);
            p.circle(cell.center_x(), cell.center_y(), rad, p.pal.accent);
        }
        let past = v.month < 0 || (v.month == 0 && d < t.day);
        let (w, color) = match (today, past) {
            (true, _) => (Weight::Semibold, p.pal.on_accent),
            (_, true) => (Weight::Regular, p.pal.dim),
            _ => (Weight::Regular, p.pal.text),
        };
        p.text(&d.to_string(), cell, 13.0, w, color, Align::Center);
    }
}

fn timer(p: &mut Painter, r: Rect, v: &View) {
    let t = v.timer;
    let active = t.is_active();
    let row = Rect::new(r.x, r.bottom() - 36.0, r.w, 36.0);
    let dial = Rect::new(r.x, r.y, r.w, r.h - 36.0 - 20.0);
    let rad = (dial.h.min(dial.w) / 2.0 - 4.0).max(20.0);
    let (cx, cy) = (dial.center_x(), dial.center_y());
    p.ring(cx, cy, rad, 1.0, p.pal.text.with_alpha(0.10), 5.0);
    if active {
        let c = if t.is_running() {
            p.pal.accent
        } else {
            p.pal.dim
        };
        p.ring(cx, cy, rad, t.fraction_left(v.now_ms), c, 5.0);
    }
    let size = (rad * 0.5).min(52.0);
    p.text(
        &fmt::duration(t.remaining_secs(v.now_ms)),
        Rect::new(dial.x, cy - size * 0.78, dial.w, size * 1.34),
        size,
        Weight::Light,
        if active { p.pal.text } else { p.pal.dim },
        Align::Center,
    );
    let note = match (active, t.is_running()) {
        (true, true) => "left",
        (true, false) => "Paused",
        _ => "Pick a length",
    };
    p.text(
        note,
        Rect::new(dial.x, cy + size * 0.5, dial.w, 18.0),
        12.0,
        Weight::Regular,
        p.pal.dim,
        Align::Center,
    );
    let pause = if t.is_running() { "Pause" } else { "Resume" };
    let choices = if active {
        [
            ("+1 min", Hit::TimerAdd(1)),
            ("+5 min", Hit::TimerAdd(5)),
            (pause, Hit::TimerPause),
            ("Clear", Hit::TimerClear),
        ]
    } else {
        [
            ("5 min", Hit::TimerAdd(5)),
            ("15 min", Hit::TimerAdd(15)),
            ("25 min", Hit::TimerAdd(25)),
            ("60 min", Hit::TimerAdd(60)),
        ]
    };
    for (cell, (label, hit)) in row.columns(4, 8.0).iter().zip(choices) {
        chip(p, *cell, label, hit, false);
    }
}

fn sound(p: &mut Painter, c: Rect, v: &View) {
    volume_bar(p, Rect::new(c.x, c.y, c.w, 52.0), "Speakers", v);
    let list = Rect::new(c.x, c.y + 72.0, c.w, c.h - 72.0);
    if v.apps.is_empty() {
        p.text(
            "Apps show up here while they make sound",
            Rect::new(list.x + 16.0, list.y, list.w, 24.0),
            13.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        return;
    }
    for (i, a) in v.apps.iter().enumerate() {
        let r = Rect::new(list.x, list.y + i as f32 * 48.0, list.w, 40.0);
        if r.bottom() > list.bottom() + 1.0 {
            break;
        }
        let bar = LevelBar {
            glyph: volume_glyph(a.level, a.muted),
            label: &a.name,
            level: a.level,
            off: a.muted,
            slider: Hit::AppVolume(i as u8),
            mute: Some(Hit::AppMute(i as u8)),
        };
        level_bar(p, r, bar);
    }
}

/// The processor gets the page's one chart; everything else is a line of text
/// with a thin bar. Power actions sit along the bottom.
fn system(p: &mut Painter, c: Rect, v: &View) {
    let s = v.stats;
    let top = Rect::new(c.x + 4.0, c.y, c.w - 8.0, c.h - 72.0);
    let chart = Rect::new(top.x, top.y, top.w * 0.56, top.h);
    let (ink, dim) = (p.pal.text, p.pal.dim);
    p.text(
        "Processor",
        Rect::new(chart.x, chart.y, chart.w, 18.0),
        13.0,
        Weight::Regular,
        dim,
        Align::Left,
    );
    p.text(
        &format!("Peak {} in the last minute", fmt::percent(s.cpu.max())),
        Rect::new(chart.x, chart.y, chart.w, 18.0),
        12.0,
        Weight::Regular,
        dim,
        Align::Right,
    );
    p.text(
        &fmt::percent(s.cpu.last().unwrap_or(0.0)),
        Rect::new(chart.x - 2.0, chart.y + 18.0, chart.w, 56.0),
        42.0,
        Weight::Light,
        ink,
        Align::Left,
    );
    let plot = Rect::new(chart.x, chart.y + 84.0, chart.w, chart.h - 84.0);
    if plot.h >= 24.0 {
        for f in [0.0, 0.5, 1.0] {
            let y = (plot.y + plot.h * f).round() + 0.5;
            p.line(plot.x, y, plot.right(), y, p.pal.outline, 1.0);
        }
        p.sparkline(plot, s.cpu.iter(), s.cpu.capacity(), p.pal.accent);
    }

    let used = if s.disk_total > 0 {
        1.0 - s.disk_free as f32 / s.disk_total as f32
    } else {
        0.0
    };
    let mem = format!("{} of {}", fmt::bytes(s.mem_used), fmt::bytes(s.mem_total));
    let mut facts = vec![
        ("Memory", mem, Some(mem_fraction(s)), 0.92),
        (
            "Disk C:",
            format!("{} free", fmt::bytes(s.disk_free)),
            Some(used),
            0.92,
        ),
    ];
    if let Some((pct, plugged)) = s.battery {
        let text = format!("{pct}%{}", if plugged { ", plugged in" } else { "" });
        facts.push(("Battery", text, Some(pct as f32 / 100.0), 2.0));
    }
    facts.push(("On for", fmt::uptime(Stats::uptime_secs()), None, 2.0));
    let x = chart.right() + 40.0;
    let list = Rect::new(x, top.y, top.right() - x, top.h);
    let rh = list.h / facts.len() as f32;
    for (i, (name, value, level, alarm)) in facts.iter().enumerate() {
        let r = Rect::new(list.x, list.y + i as f32 * rh, list.w, rh);
        let line = Rect::new(r.x, r.y, r.w, 18.0);
        p.text(name, line, 13.0, Weight::Regular, dim, Align::Left);
        p.text(value, line, 13.0, Weight::Semibold, ink, Align::Right);
        if let (Some(l), true) = (level, rh >= 36.0) {
            let full = if l > alarm { p.pal.danger } else { ink };
            p.bar(
                Rect::new(r.x, r.y + 26.0, r.w, 4.0),
                *l,
                ink.with_alpha(0.12),
                full.with_alpha(0.75),
            );
        }
    }
    power(p, Rect::new(c.x, c.bottom() - 48.0, c.w, 48.0), v);
}

/// Three safe actions, a gap, then three that need a press-and-hold.
fn power(p: &mut Painter, r: Rect, v: &View) {
    let items = [
        (Hit::Lock, glyph::LOCK, "Lock"),
        (Hit::Sleep, glyph::SLEEP, "Sleep"),
        (Hit::Screenshot, glyph::CAMERA, "Screenshot"),
        (Hit::SignOut, glyph::SIGN_OUT, "Sign out"),
        (Hit::Restart, glyph::RESTART, "Restart"),
        (Hit::Shutdown, glyph::POWER, "Shut down"),
    ];
    let (gap, split) = (8.0, 24.0);
    let w = (r.w - 4.0 * gap - split) / 6.0;
    // Labels on every button or on none.
    let icons_only = items
        .iter()
        .any(|(_, _, s)| p.measure(s, 12.0, Weight::Semibold) + 38.0 > w);
    let mut x = r.x;
    for (i, (hit, g, label)) in items.into_iter().enumerate() {
        let cell = Rect::new(x, r.y, w, r.h);
        x += w + if i == 2 { split } else { gap };
        let h = p.hover(hit);
        let b = p.press_inset(hit, cell);
        p.card(b, R_TILE, h);
        let held = v.hold.filter(|(k, _)| *k == hit).map(|(_, f)| f);
        if let Some(f) = held {
            p.fill_part(b, R_TILE, f, p.pal.danger.with_alpha(0.45));
        }
        let fg = if hit.needs_hold() {
            p.pal
                .text
                .mix(p.pal.danger, if held.is_some() { 0.0 } else { h })
        } else {
            p.pal.text
        };
        let label = if held.is_some() {
            "Keep holding"
        } else {
            label
        };
        let tw = p.measure(label, 12.0, Weight::Semibold);
        let all = 26.0 + tw;
        if icons_only || all + 8.0 > b.w {
            p.icon(g, b, 16.0, fg);
        } else {
            let ix = b.center_x() - all / 2.0;
            p.icon(g, Rect::new(ix, b.y, 18.0, b.h), 16.0, fg);
            p.text(
                label,
                Rect::new(ix + 26.0, b.y, tw + 4.0, b.h),
                12.0,
                Weight::Semibold,
                fg,
                Align::Left,
            );
        }
        p.hit(cell, hit);
    }
}

/// A segmented control: one pill per choice.
fn segments(p: &mut Painter, r: Rect, labels: &[&str], selected: usize, hit: fn(u8) -> Hit) {
    p.card(r, R_BAR, 0.0);
    let cells = r.inset(3.0).columns(labels.len(), 4.0);
    for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
        let hh = hit(i as u8);
        let on = i == selected;
        let h = p.hover(hh);
        if on {
            p.fill_round(*cell, R_BAR - 3.0, p.pal.text.with_alpha(0.13));
        } else if h > 0.0 {
            p.fill_round(
                *cell,
                R_BAR - 3.0,
                p.pal.card_hi.with_alpha(p.pal.card_hi.a * h),
            );
        }
        p.text(
            label,
            *cell,
            12.0,
            Weight::Semibold,
            if on {
                p.pal.text
            } else {
                p.pal.dim.mix(p.pal.text, h)
            },
            Align::Center,
        );
        p.hit(*cell, hh);
    }
}

/// Each theme drawn as a small two-tone dot.
fn theme_swatches(p: &mut Painter, r: Rect, v: &View) {
    let accent =
        crate::core::theme::parse_hex(&v.cfg.accent).unwrap_or(Rgba::rgb(0x5E, 0xEA, 0xD4));
    // Two rows, so each dot stays easy to hit.
    let per_row = Look::ALL.len().div_ceil(2);
    let size = 24.0;
    let gap = ((r.w - per_row as f32 * size) / (per_row as f32 - 1.0)).clamp(4.0, 18.0);
    for (i, look) in Look::ALL.iter().enumerate() {
        let pal = Palette::build(*look, accent, None);
        let (row, col) = (i / per_row, i % per_row);
        let b = Rect::new(
            r.x + col as f32 * (size + gap),
            r.y + row as f32 * (size + 8.0),
            size,
            size,
        );
        let hit = Hit::Look(i as u8);
        let h = p.hover(hit);
        let sel = *look == v.cfg.look;
        let grow = 2.0 * h;
        let d = Rect::new(b.x - grow / 2.0, b.y - grow / 2.0, b.w + grow, b.h + grow);
        if sel {
            p.circle(d.center_x(), d.center_y(), d.w / 2.0 + 3.0, p.pal.accent);
            p.circle(d.center_x(), d.center_y(), d.w / 2.0 + 1.5, p.pal.bg);
        }
        let face = if pal.light {
            pal.bg.with_alpha(1.0).mix(Rgba::rgb(0, 0, 0), 0.06)
        } else {
            pal.bg
                .with_alpha(1.0)
                .mix(pal.bg2.with_alpha(1.0), 0.5)
                .mix(Rgba::rgb(255, 255, 255), 0.08)
        };
        p.circle(d.center_x(), d.center_y(), d.w / 2.0, face);
        if pal.is_glass() {
            // A highlight arc hints at glass.
            p.circle(
                d.center_x() - d.w * 0.18,
                d.center_y() - d.w * 0.18,
                d.w * 0.14,
                Rgba::rgb(255, 255, 255).with_alpha(0.35),
            );
        }
        if *look == Look::Album {
            // Album has no fixed accent: show a little rainbow-ish trio.
            for (k, c) in [
                Rgba::rgb(0xFF, 0x8A, 0x7A),
                Rgba::rgb(0x7D, 0xF3, 0xE1),
                Rgba::rgb(0xB5, 0xE8, 0x53),
            ]
            .iter()
            .enumerate()
            {
                p.circle(
                    d.x + d.w * (0.32 + 0.18 * k as f32),
                    d.center_y(),
                    d.w * 0.11,
                    *c,
                );
            }
        } else {
            p.circle(d.center_x(), d.center_y(), d.w * 0.22, pal.accent);
        }
        p.hit(b, hit);
    }
    let label = match p.hovered {
        Some(Hit::Look(i)) => Look::ALL.get(i as usize).copied().unwrap_or(v.cfg.look),
        _ => v.cfg.look,
    };
    let name = label.name();
    let mut cap = name.to_string();
    cap[..1].make_ascii_uppercase();
    p.text(
        &cap,
        Rect::new(r.x, r.y + 2.0 * size + 12.0, r.w, 16.0),
        11.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
}

fn switch_row(p: &mut Painter, r: Rect, label: &str, o: Opt, on: bool) {
    let hit = Hit::Opt(o);
    let h = p.hover(hit);
    if h > 0.0 {
        p.fill_round(r, 10.0, p.pal.card.with_alpha(p.pal.card.a * h));
    }
    p.text(
        label,
        Rect::new(r.x + 8.0, r.y, r.w - 60.0, r.h),
        12.0,
        Weight::Regular,
        p.pal.text,
        Align::Left,
    );
    let t = p.switch(o, on);
    let track = Rect::new(r.right() - 44.0, r.center_y() - 9.0, 36.0, 18.0);
    p.fill_round(track, 9.0, p.pal.text.with_alpha(0.16).mix(p.pal.accent, t));
    let knob_x = track.x + 9.0 + t * 18.0;
    p.circle(
        knob_x,
        track.center_y(),
        6.5,
        if t > 0.5 { p.pal.on_accent } else { p.pal.text },
    );
    p.hit(r, hit);
}

fn settings(p: &mut Painter, c: Rect, v: &View) {
    let left = Rect::new(c.x, c.y, c.w * 0.5 - 10.0, c.h);
    let right = Rect::new(c.x + c.w * 0.5 + 10.0, c.y, c.w * 0.5 - 10.0, c.h);
    let label = |p: &mut Painter, y: f32, s: &str| {
        p.text(
            s,
            Rect::new(left.x, y, left.w, 16.0),
            11.0,
            Weight::Semibold,
            p.pal.dim,
            Align::Left,
        )
    };

    label(p, left.y, "Theme");
    theme_swatches(
        p,
        Rect::new(left.x + 4.0, left.y + 22.0, left.w - 8.0, 76.0),
        v,
    );

    label(p, left.y + 112.0, "Pill");
    let island = match v.cfg.island {
        Island::Media => 0,
        Island::Always => 1,
        Island::Off => 2,
    };
    segments(
        p,
        Rect::new(left.x, left.y + 130.0, left.w, 30.0),
        &["While playing", "Always", "Off"],
        island,
        Hit::Island,
    );

    // A short panel leaves this one to the config file.
    let screen = if v.cfg.screen == Screen::Mouse { 0 } else { 1 };
    if left.h >= 254.0 {
        label(p, left.y + 172.0, "Open on");
        segments(
            p,
            Rect::new(left.x, left.y + 190.0, left.w, 30.0),
            &["Screen with the mouse", "Main screen"],
            screen,
            Hit::Screen,
        );
    }

    // The shortcut as keycaps, and the file with everything else in it.
    let mut x = left.x;
    let y = left.bottom() - 30.0;
    for key in v.hotkey.split('+').map(str::trim).filter(|k| !k.is_empty()) {
        let w = (p.measure(key, 11.0, Weight::Semibold) + 16.0).max(28.0);
        let cap = Rect::new(x, y + 2.0, w, 26.0);
        p.card(cap, 7.0, 0.0);
        p.text(key, cap, 11.0, Weight::Semibold, p.pal.text, Align::Center);
        x += w + 4.0;
    }
    p.text(
        match v.hotkey {
            "" if v.cfg.hotkey.eq_ignore_ascii_case("off") => "No shortcut set",
            "" => "Shortcut in use by another app",
            _ => "opens Brim",
        },
        Rect::new(x + 6.0, y, left.right() - 128.0 - x, 30.0),
        12.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    let edit = Rect::new(left.right() - 122.0, y, 122.0, 30.0);
    let h = p.hover(Hit::EditConfig);
    let e2 = p.press_inset(Hit::EditConfig, edit);
    p.fill_round(e2, 10.0, p.pal.card.mix(p.pal.card_hi, h));
    p.icon(
        glyph::EDIT,
        Rect::new(e2.x + 8.0, e2.y, 20.0, e2.h),
        12.0,
        p.pal.dim,
    );
    p.text(
        "More settings",
        Rect::new(e2.x + 32.0, e2.y, e2.w - 36.0, e2.h),
        12.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    p.hit(edit, Hit::EditConfig);

    let rows: [(&str, Opt, bool); 8] = [
        ("24-hour clock", Opt::Clock24, v.cfg.clock_24h),
        ("Reduce motion", Opt::ReduceMotion, v.cfg.reduce_motion),
        (
            "Hide during fullscreen apps",
            Opt::HideFullscreen,
            v.cfg.hide_on_fullscreen,
        ),
        (
            "Volume, songs and power in the pill",
            Opt::Alerts,
            v.cfg.alerts,
        ),
        ("Start with Windows", Opt::Autostart, v.autostart),
        ("Synced lyrics (lrclib.net)", Opt::Lyrics, v.cfg.lyrics),
        (
            "Fahrenheit",
            Opt::Fahrenheit,
            v.cfg.temperature_unit == Units::Fahrenheit,
        ),
        (
            "Keep the shelf after restart",
            Opt::ShelfKeep,
            v.cfg.shelf_keep,
        ),
    ];
    let row_h = ((right.h - 60.0) / rows.len() as f32).clamp(22.0, 26.0);
    for (i, (text, o, on)) in rows.iter().enumerate() {
        switch_row(
            p,
            Rect::new(right.x, right.y + i as f32 * row_h, right.w, row_h),
            text,
            *o,
            *on,
        );
    }

    // Weather city: click to type, Enter to save.
    let fy = right.y + rows.len() as f32 * row_h + 10.0;
    let field = Rect::new(right.x, fy + 20.0, right.w, 30.0);
    if field.bottom() > right.bottom() + 1.0 {
        return;
    }
    p.text(
        "Weather city (open-meteo.com)",
        Rect::new(right.x + 8.0, fy, right.w, 16.0),
        11.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Left,
    );
    let editing = v.city_edit.is_some();
    let h = p.hover(Hit::City);
    p.fill_round(field, 10.0, p.pal.card.mix(p.pal.card_hi, h));
    if editing {
        p.stroke_round(field, 10.0, p.pal.accent, 1.5);
    }
    let shown = match v.city_edit {
        Some(t) => format!("{t}{}", if v.caret_on { "|" } else { " " }),
        None if v.cfg.weather_city.is_empty() => "Off. Click and type a city".into(),
        None => v.cfg.weather_city.clone(),
    };
    let color = if v.city_edit.is_none() && v.cfg.weather_city.is_empty() {
        p.pal.dim
    } else {
        p.pal.text
    };
    p.text(
        &shown,
        Rect::new(field.x + 12.0, field.y, field.w - 24.0, field.h),
        12.0,
        Weight::Regular,
        color,
        Align::Left,
    );
    p.hit(field, Hit::City);
}

/// The resting pill, or the news it's showing. `r` is the pill's body.
pub fn draw_pill(p: &mut Painter, r: Rect, alert: Option<Alert>, v: &View) {
    let r2 = Rect::new(r.x + 12.0, r.y, r.w - 24.0, r.h);
    match alert {
        Some(a) => draw_alert(p, r2, a, v),
        None => draw_rest(p, r2, v),
    }
    p.hit(r, Hit::Pill);
}

fn draw_rest(p: &mut Painter, r: Rect, v: &View) {
    let m = v.media;
    let t = &v.local;
    let side = 22.0;
    let mut x = r.x;
    if m.present {
        let art = Rect::new(r.x - 4.0, r.center_y() - side / 2.0, side, side);
        cover(p, art, 6.0, v);
        x = art.right() + 8.0;
    }
    // The end of the pill: the timer if there is one, else the time.
    let (end, color) = if v.timer.is_active() {
        (
            fmt::duration(v.timer.remaining_secs(v.now_ms)),
            p.pal.accent,
        )
    } else if m.present {
        (String::new(), p.pal.text)
    } else {
        (fmt::clock(t.hour, t.minute, v.cfg.clock_24h), p.pal.text)
    };
    let ew = if end.is_empty() {
        0.0
    } else {
        p.measure(&end, 12.0, Weight::Semibold) + 2.0
    };
    p.text(&end, r, 12.0, Weight::Semibold, color, Align::Right);
    let mid = Rect::new(x, r.y, r.right() - x - ew - 8.0, r.h);
    let (text, color) = if m.present {
        let c = if m.playing { p.pal.text } else { p.pal.dim };
        let s = if m.title.is_empty() { &m.app } else { &m.title };
        (s.clone(), c)
    } else if let Some(w) = v.weather {
        (w.summary(), p.pal.dim)
    } else {
        let day = fmt::DAYS.get(t.weekday as usize).map_or("", |d| &d[..3]);
        (format!("{day} {}", t.day), p.pal.dim)
    };
    p.text(&text, mid, 12.0, Weight::Semibold, color, Align::Left);
}

fn draw_alert(p: &mut Painter, r: Rect, a: Alert, v: &View) {
    let icon = Rect::new(r.x, r.y, 20.0, r.h);
    let rest = Rect::new(
        icon.right() + 10.0,
        r.y,
        r.right() - icon.right() - 10.0,
        r.h,
    );
    match a {
        Alert::Track => {
            let side = r.h - 16.0;
            let art = Rect::new(r.x - 4.0, r.y + 8.0, side, side);
            cover(p, art, 8.0, v);
            let x = art.right() + 12.0;
            let m = v.media;
            let lines = [
                (title(m), 13.0, Weight::Semibold, p.pal.text),
                (m.artist.as_str(), 11.0, Weight::Regular, p.pal.dim),
            ];
            for (i, (s, size, w, c)) in lines.into_iter().enumerate() {
                let y = art.y + i as f32 * side / 2.0;
                let line = Rect::new(x, y, r.right() - x, side / 2.0);
                p.text(s, line, size, w, c, Align::Left);
            }
        }
        Alert::Volume => {
            let (level, muted) = v.volume.unwrap_or((0.0, true));
            p.icon(volume_glyph(level, muted), icon, 16.0, p.pal.text);
            let track = Rect::new(rest.x, r.center_y() - 2.5, rest.w - 46.0, 5.0);
            let fill = if muted { p.pal.dim } else { p.pal.text };
            p.bar(track, level, p.pal.text.with_alpha(0.14), fill);
            let s = if muted {
                "Muted".into()
            } else {
                fmt::percent(level)
            };
            p.text(&s, rest, 12.0, Weight::Semibold, p.pal.text, Align::Right);
        }
        Alert::TimerDone => {
            p.icon(glyph::TIMER, icon, 16.0, p.pal.accent);
            p.text(
                "Time's up",
                rest,
                13.0,
                Weight::Semibold,
                p.pal.accent,
                Align::Left,
            );
        }
        Alert::Charging | Alert::Unplugged | Alert::LowBattery => {
            let (g, s, c) = match a {
                Alert::Charging => (glyph::BOLT, "Plugged in", p.pal.accent),
                Alert::Unplugged => (glyph::BATTERY, "On battery", p.pal.text),
                _ => (glyph::BATTERY_LOW, "Battery low", p.pal.danger),
            };
            p.icon(g, icon, 16.0, c);
            p.text(s, rest, 13.0, Weight::Semibold, p.pal.text, Align::Left);
            if let Some((pct, _)) = v.stats.battery {
                let s = format!("{pct}%");
                p.text(&s, rest, 13.0, Weight::Semibold, c, Align::Right);
            }
        }
    }
}

fn shelf_glyph(item: &Item) -> char {
    match item {
        Item::Text(_) => glyph::NOTE_TEXT,
        i if i.is_image() => glyph::IMAGE,
        i if i.kind() == "Folder or file" => glyph::FOLDER,
        _ => glyph::FILE,
    }
}

/// Files and text you dropped on the top edge. Click a card to copy it, drag
/// it out to drop it somewhere else.
fn shelf_page(p: &mut Painter, c: Rect, v: &View) {
    if v.shelf.is_empty() {
        empty(
            p,
            c,
            glyph::SHELF,
            "Drop files or text on the top of the screen",
            "They wait here until you drag them out again, or click to copy.",
        );
        return;
    }
    let head = Rect::new(c.x, c.y, c.w, 28.0);
    p.text(
        &format!("{} of {} kept here", v.shelf.len(), MAX_ITEMS),
        head,
        13.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    chip(
        p,
        Rect::new(head.right() - 64.0, head.y, 64.0, 28.0),
        "Clear",
        Hit::ShelfClear,
        false,
    );

    let grid = Rect::new(c.x, c.y + 40.0, c.w, c.h - 40.0);
    let rows = grid.rows(2, 10.0);
    for (i, item) in v.shelf.iter().enumerate().take(MAX_ITEMS) {
        let cell = rows[i / 5].columns(5, 10.0)[i % 5];
        let hit = Hit::ShelfItem(i as u8);
        let h = p.hover(hit).max(p.hover(Hit::ShelfRemove(i as u8)));
        let r = p.press_inset(hit, cell);
        p.card(r, R_TILE, h);
        p.hit(cell, hit);
        let icon = Rect::new(r.x + 14.0, r.y + 14.0, 28.0, 28.0);
        p.icon(shelf_glyph(item), icon, 20.0, p.pal.text);
        p.text(
            &item.title(),
            Rect::new(r.x + 14.0, r.bottom() - 52.0, r.w - 28.0, 20.0),
            12.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        p.text(
            &item.kind(),
            Rect::new(r.x + 14.0, r.bottom() - 32.0, r.w - 28.0, 18.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        if h > 0.0 {
            let x = Rect::new(r.right() - 30.0, r.y + 8.0, 22.0, 22.0);
            let alpha = p.alpha;
            p.alpha = alpha * h;
            p.fill_round(x, 11.0, p.pal.card_hi);
            p.icon(glyph::CLOSE, x, 9.0, p.pal.text);
            p.alpha = alpha;
            p.hit(x, Hit::ShelfRemove(i as u8));
        }
        if let Some((ci, a)) = v.copied {
            if ci as usize == i && a > 0.0 {
                let alpha = p.alpha;
                p.alpha = alpha * a;
                p.fill_round(r, R_TILE, p.pal.accent);
                p.text(
                    "Copied",
                    r,
                    13.0,
                    Weight::Semibold,
                    p.pal.on_accent,
                    Align::Center,
                );
                p.alpha = alpha;
            }
        }
    }
}

/// What a button does, shown after the mouse rests on it.
pub fn tip(h: Hit, v: &View) -> String {
    let on_off = |name: &str, on: Option<bool>| match on {
        Some(true) => format!("{name} is on. Click to turn it off"),
        Some(false) => format!("{name} is off. Click to turn it on"),
        None => format!("{name} isn't available on this PC"),
    };
    match h {
        Hit::Page(i) => PAGES
            .get(i as usize)
            .map(|(n, _)| n.to_string())
            .unwrap_or_default(),
        Hit::PlayPause => {
            if v.media.playing {
                "Pause".into()
            } else {
                "Play".into()
            }
        }
        Hit::Next => "Next track".into(),
        Hit::Prev => "Previous track".into(),
        Hit::Seek => "Click or drag to jump to a point in the song".into(),
        Hit::Cover => "Open the Media page".into(),
        Hit::Volume => format!(
            "Volume {}. Drag or scroll to change it",
            v.volume.map(|(l, _)| fmt::percent(l)).unwrap_or_default()
        ),
        Hit::Mute => {
            if v.volume.map(|(_, m)| m).unwrap_or(false) {
                "Unmute".into()
            } else {
                "Mute".into()
            }
        }
        Hit::Wifi => on_off("Wi-Fi", v.radios.wifi),
        Hit::Bluetooth => on_off("Bluetooth", v.radios.bluetooth),
        Hit::KeepAwake => {
            if v.keep_awake {
                "Keep awake is on: your PC won't sleep or turn off the screen. Click to turn it off"
                    .into()
            } else {
                "Keep awake: click to stop your PC from sleeping or turning off the screen".into()
            }
        }
        Hit::Brightness => "Screen brightness. Drag or scroll to change it".into(),
        Hit::Timer => "Open the timer. Right-click pauses it, middle-click clears it".into(),
        Hit::TimerAdd(n) if v.timer.is_active() => {
            format!("Add {n} more minute{}", if n == 1 { "" } else { "s" })
        }
        Hit::TimerAdd(n) => format!("Start a {n}-minute timer"),
        Hit::TimerPause | Hit::TimerClear => String::new(),
        Hit::Month(0) => "Back to this month".into(),
        Hit::Month(m) if m > v.month => "Next month".into(),
        Hit::Month(_) => "Previous month".into(),
        Hit::Lock => "Lock your PC".into(),
        Hit::Sleep => "Put your PC to sleep".into(),
        Hit::SignOut => "Hold to sign out of Windows".into(),
        Hit::Restart => "Hold to restart your PC".into(),
        Hit::Shutdown => "Hold to shut down your PC".into(),
        Hit::Screenshot => "Take a screenshot with the Windows snipping tool".into(),
        Hit::Pill => "Open Brim".into(),
        Hit::AppVolume(i) => v
            .apps
            .get(i as usize)
            .map(|a| {
                format!(
                    "{} at {}. Drag or scroll to change it",
                    a.name,
                    fmt::percent(a.level)
                )
            })
            .unwrap_or_default(),
        Hit::AppMute(i) => v
            .apps
            .get(i as usize)
            .map(|a| format!("{} {}", if a.muted { "Unmute" } else { "Mute" }, a.name))
            .unwrap_or_default(),
        Hit::LyricsToggle => {
            if v.show_lyrics {
                "Hide the lyrics".into()
            } else {
                "Show synced lyrics".into()
            }
        }
        Hit::LyricLine(_) => "Jump to this line".into(),
        Hit::Look(i) => Look::ALL
            .get(i as usize)
            .map(|l| {
                let mut n = l.name().to_string();
                n[..1].make_ascii_uppercase();
                format!("{n} theme")
            })
            .unwrap_or_default(),
        Hit::Island(i) => [
            "Show the pill while something plays",
            "Always show the pill, with the clock",
            "Never show the pill",
        ][i.min(2) as usize]
            .into(),
        Hit::Screen(i) => {
            if i == 0 {
                "Open on the screen the mouse is on".into()
            } else {
                "Always open on the main screen".into()
            }
        }
        Hit::Opt(o) => match o {
            Opt::Clock24 => "Show the time as 21:30 instead of 9:30",
            Opt::ReduceMotion => "Turn off animations",
            Opt::HideFullscreen => "Stay out of the way during games, videos and presentations",
            Opt::Autostart => "Start Brim when you sign in to Windows",
            Opt::Lyrics => "Fetch time-synced lyrics from lrclib.net for the song playing",
            Opt::Fahrenheit => "Show temperatures in Fahrenheit",
            Opt::Alerts => {
                "Show volume, new songs, charging and low battery in the pill for a moment"
            }
            Opt::ShelfKeep => "Keep shelf items when Brim restarts (only paths and text are saved)",
        }
        .into(),
        Hit::City => {
            "Type a city for weather, then press Enter. Leave it empty to turn weather off".into()
        }
        Hit::EditConfig => "Open config.toml, with every setting, in your text editor".into(),
        Hit::ShelfItem(_) => "Click to copy, or drag it out to drop it somewhere".into(),
        Hit::ShelfRemove(_) => "Remove from the shelf".into(),
        Hit::ShelfClear => "Remove everything from the shelf".into(),
    }
}

/// Draw the hover tip for whatever is under the mouse.
pub fn draw_tooltip(p: &mut Painter, bounds: Rect, v: &View, alpha: f32) {
    let Some(h) = p.hovered else { return };
    if matches!(h, Hit::Pill | Hit::LyricLine(_)) && alpha < 1.0 {
        return;
    }
    let Some(anchor) = p.hits.iter().rev().find(|(_, k)| *k == h).map(|(r, _)| *r) else {
        return;
    };
    let text = tip(h, v);
    p.tooltip(&text, anchor, bounds, alpha);
}
