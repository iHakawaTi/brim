//! What's drawn on each page of the panel and in the pill.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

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
use crate::win::sys::Stats;
use crate::win::winrt::{Media, Radios};

pub const PAGES: [(&str, char); 7] = [
    ("Home", '\u{E80F}'),
    ("Media", '\u{E8D6}'),
    ("Shelf", '\u{E7B8}'),
    ("Sound", '\u{E767}'),
    ("System", '\u{E9D9}'),
    ("Tools", '\u{E90F}'),
    ("Settings", '\u{E713}'),
];
pub const MEDIA: u8 = 1;
pub const SHELF: u8 = 2;
pub const SOUND: u8 = 3;
pub const SETTINGS: u8 = 6;

pub fn page_index(name: &str) -> u8 {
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
    pub const WIFI: char = '\u{E701}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const AWAKE: char = '\u{E945}';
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
    pub radios: Radios,
    pub keep_awake: bool,
    pub timer: &'a Countdown,
    pub now_ms: u64,
    pub hold: Option<(Hit, f32)>,
    pub cfg: &'a Config,
    pub local: (u32, u32, u32, u32, u32), // weekday, month, day, hour, minute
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

pub fn draw_rail(p: &mut Painter, r: Rect, page: u8) {
    let n = PAGES.len();
    let size = 34.0;
    let gap = 6.0;
    let total = n as f32 * size + (n as f32 - 1.0) * gap;
    let mut y = r.y + (r.h - total) / 2.0;
    for (i, (_, g)) in PAGES.iter().enumerate() {
        let hit = Hit::Page(i as u8);
        let b = Rect::new(r.x + (r.w - size) / 2.0, y, size, size);
        let active = i as u8 == page;
        let h = p.hover(hit);
        if active {
            // A soft tint of the accent, not a solid block.
            p.fill_round(b, 12.0, p.pal.accent.with_alpha(0.16));
        } else if h > 0.0 {
            p.fill_round(b, 12.0, p.pal.card_hi.with_alpha(h));
        }
        let c = if active {
            p.pal.accent
        } else {
            p.pal.dim.mix(p.pal.text, h)
        };
        p.icon(*g, p.press_inset(hit, b), 15.0, c);
        p.hit(b, hit);
        y += size + gap;
    }
}

pub fn draw_page(p: &mut Painter, c: Rect, page: u8, v: &View) {
    match page {
        0 => home(p, c, v),
        1 => media_page(p, c, v),
        2 => shelf_page(p, c, v),
        3 => sound(p, c, v),
        4 => system(p, c, v),
        5 => tools(p, c, v),
        _ => settings(p, c, v),
    }
}

fn round_button(p: &mut Painter, b: Rect, glyph: char, hit: Hit, primary: bool) {
    let h = p.hover(hit);
    let (bg, fg) = if primary {
        (p.pal.accent.mix(p.pal.text, 0.15 * h), p.pal.on_accent)
    } else {
        (p.pal.card_hi.with_alpha(h), p.pal.text)
    };
    let b2 = p.press_inset(hit, b);
    p.fill_round(b2, b2.h / 2.0, bg);
    p.icon(glyph, b2, (b.h * 0.4).round(), fg);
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

fn transport(p: &mut Painter, center_x: f32, y: f32, big: f32, playing: bool) {
    let small = (big * 0.8).round();
    let gap = 10.0;
    round_button(
        p,
        Rect::new(
            center_x - big / 2.0 - gap - small,
            y + (big - small) / 2.0,
            small,
            small,
        ),
        glyph::PREV,
        Hit::Prev,
        false,
    );
    round_button(
        p,
        Rect::new(center_x - big / 2.0, y, big, big),
        if playing { glyph::PAUSE } else { glyph::PLAY },
        Hit::PlayPause,
        true,
    );
    round_button(
        p,
        Rect::new(
            center_x + big / 2.0 + gap,
            y + (big - small) / 2.0,
            small,
            small,
        ),
        glyph::NEXT,
        Hit::Next,
        false,
    );
}

fn seek_bar(p: &mut Painter, r: Rect, v: &View, labels: bool) {
    let m = v.media;
    let frac = if m.length > 0.0 {
        (v.position / m.length) as f32
    } else {
        0.0
    };
    let h = p.hover(Hit::Seek);
    let th = 4.0 + 2.0 * h;
    let track = Rect::new(r.x, r.y + (r.h - th) / 2.0, r.w, th);
    p.bar(track, frac, p.pal.text.with_alpha(0.12), p.pal.accent);
    if m.can_seek && m.length > 0.0 {
        p.hit(r, Hit::Seek);
        if h > 0.0 {
            p.circle(
                track.x + track.w * frac,
                track.center_y(),
                6.0 * h,
                p.pal.text,
            );
        }
    }
    if labels && m.length > 0.0 {
        let y = r.bottom() + 2.0;
        p.text(
            &fmt::duration(v.position as u64),
            Rect::new(r.x, y, 60.0, 16.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        p.text(
            &fmt::duration(m.length as u64),
            Rect::new(r.right() - 60.0, y, 60.0, 16.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Right,
        );
    }
}

/// A slider row: [mute button] label? [track] percent.
fn slider_row(
    p: &mut Painter,
    r: Rect,
    label: Option<&str>,
    level: f32,
    muted: bool,
    slider: Hit,
    mute: Hit,
) {
    let b = Rect::new(r.x, r.y + (r.h - 30.0) / 2.0, 30.0, 30.0);
    round_button(
        p,
        b,
        if muted || level == 0.0 {
            glyph::MUTE
        } else {
            glyph::VOLUME
        },
        mute,
        false,
    );
    let mut x = b.right() + 10.0;
    if let Some(l) = label {
        p.text(
            l,
            Rect::new(x, r.y, 120.0, r.h),
            12.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        x += 126.0;
    }
    let track = Rect::new(x, r.y, r.right() - x - 44.0, r.h);
    let h = p.hover(slider);
    let bar = Rect::new(track.x, track.center_y() - 3.0, track.w, 6.0);
    let fill = if muted { p.pal.dim } else { p.pal.accent };
    p.bar(bar, level, p.pal.text.with_alpha(0.12), fill);
    if h > 0.0 {
        p.circle(bar.x + bar.w * level, bar.center_y(), 7.0 * h, p.pal.text);
    }
    p.hit(track, slider);
    p.text(
        &fmt::percent(level),
        Rect::new(track.right(), r.y, 44.0, r.h),
        12.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Right,
    );
}

fn volume_row(p: &mut Painter, r: Rect, v: &View) {
    match v.volume {
        Some((level, muted)) => slider_row(p, r, None, level, muted, Hit::Volume, Hit::Mute),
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

fn toggle(p: &mut Painter, b: Rect, glyph: char, hit: Hit, state: Option<bool>) {
    let on = state == Some(true);
    let h = p.hover(hit);
    let b2 = p.press_inset(hit, b);
    if on {
        p.fill_round(b2, 16.0, p.pal.accent.with_alpha(0.20 + 0.08 * h));
        p.stroke_round(b2, 16.0, p.pal.accent.with_alpha(0.35), 1.0);
    } else {
        p.card(b2, 16.0, h);
    }
    let fg = match state {
        None => p.pal.dim.with_alpha(0.5),
        Some(true) => p.pal.accent,
        Some(false) => p.pal.text,
    };
    p.icon(glyph, b2, 18.0, fg);
    if state.is_some() {
        p.hit(b, hit);
    }
}

fn home(p: &mut Painter, c: Rect, v: &View) {
    let cols = [
        Rect::new(c.x, c.y, c.w * 0.56, c.h),
        Rect::new(c.x + c.w * 0.56 + 14.0, c.y, c.w * 0.44 - 14.0, c.h),
    ];

    // Now playing.
    let card = cols[0];
    p.card(card, 22.0, 0.0);
    let m = v.media;
    if m.present {
        let side = (card.h - 150.0).clamp(96.0, 140.0);
        let art = Rect::new(card.x + 16.0, card.y + 16.0, side, side);
        cover(p, art, 16.0, v);
        p.hit(art, Hit::Cover);
        let tx = art.right() + 14.0;
        let tw = card.right() - tx - 14.0;
        p.text(
            if m.title.is_empty() {
                "Unknown title"
            } else {
                &m.title
            },
            Rect::new(tx, art.y + 6.0, tw, 24.0),
            16.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        p.text(
            &m.artist,
            Rect::new(tx, art.y + 32.0, tw, 20.0),
            13.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        p.text(
            &m.app,
            Rect::new(tx, art.y + 56.0, tw, 18.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        seek_bar(
            p,
            Rect::new(card.x + 16.0, card.bottom() - 82.0, card.w - 32.0, 14.0),
            v,
            false,
        );
        transport(p, card.center_x(), card.bottom() - 60.0, 46.0, m.playing);
    } else {
        p.icon(
            glyph::NOTE,
            Rect::new(card.x, card.y + card.h / 2.0 - 46.0, card.w, 40.0),
            28.0,
            p.pal.dim,
        );
        p.text(
            "Nothing playing",
            Rect::new(card.x, card.y + card.h / 2.0, card.w, 22.0),
            14.0,
            Weight::Semibold,
            p.pal.text,
            Align::Center,
        );
        p.text(
            "Play something in any app and it shows up here",
            Rect::new(
                card.x + 16.0,
                card.y + card.h / 2.0 + 22.0,
                card.w - 32.0,
                18.0,
            ),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Center,
        );
    }

    // Clock and weather, toggles, volume.
    let col = cols[1];
    let (wd, mo, day, hour, minute) = v.local;
    let clock = fmt::clock(hour, minute, v.cfg.clock_24h);
    // Measure the clock so the weather always starts after it.
    let clock_size = 48.0;
    let clock_w = p.measure(&clock, clock_size, Weight::Light);
    p.text(
        &clock,
        Rect::new(col.x, col.y - 4.0, clock_w + 4.0, 58.0),
        clock_size,
        Weight::Light,
        p.pal.text,
        Align::Left,
    );
    let mut used = col.x + clock_w;
    if !v.cfg.clock_24h {
        let ampm = fmt::am_pm(hour);
        let w = p.measure(ampm, 13.0, Weight::Semibold);
        p.text(
            ampm,
            Rect::new(used + 6.0, col.y + 24.0, w + 4.0, 20.0),
            13.0,
            Weight::Semibold,
            p.pal.dim,
            Align::Left,
        );
        used += 6.0 + w;
    }
    if let Some(w) = v.weather {
        let wx = used + 16.0;
        let ww = col.right() - wx;
        if ww >= 60.0 {
            let top = Rect::new(wx, col.y + 2.0, ww, 28.0);
            p.text(
                &format!("{}°", w.temp.round()),
                Rect::new(top.x, top.y, top.w - 26.0, top.h),
                22.0,
                Weight::Light,
                p.pal.text,
                Align::Right,
            );
            p.icon(
                w.sky.glyph(w.day),
                Rect::new(top.right() - 22.0, top.y, 22.0, top.h),
                15.0,
                p.pal.accent,
            );
            let detail = if ww >= 150.0 {
                format!("{}  ·  {}", w.sky.label(), w.high_low())
            } else {
                w.sky.label().to_string()
            };
            p.text(
                &detail,
                Rect::new(wx, col.y + 30.0, ww, 18.0),
                11.0,
                Weight::Regular,
                p.pal.dim,
                Align::Right,
            );
        }
    }
    p.text(
        &fmt::date(wd, mo, day),
        Rect::new(col.x, col.y + 52.0, col.w, 20.0),
        13.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    let cpu = v.stats.cpu.last().unwrap_or(0.0);
    let mem = if v.stats.mem_total > 0 {
        v.stats.mem_used as f32 / v.stats.mem_total as f32
    } else {
        0.0
    };
    let mut line = format!("CPU {}  ·  Memory {}", fmt::percent(cpu), fmt::percent(mem));
    if let Some((pct, charging)) = v.stats.battery {
        line.push_str(&format!(
            "  ·  Battery {pct}%{}",
            if charging { "+" } else { "" }
        ));
    }
    p.text(
        &line,
        Rect::new(col.x, col.y + 72.0, col.w, 18.0),
        11.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );

    let row = Rect::new(col.x, col.y + 104.0, col.w, 52.0);
    let tiles = row.columns(4, 10.0);
    toggle(p, tiles[0], glyph::WIFI, Hit::Wifi, v.radios.wifi);
    toggle(
        p,
        tiles[1],
        glyph::BLUETOOTH,
        Hit::Bluetooth,
        v.radios.bluetooth,
    );
    toggle(
        p,
        tiles[2],
        glyph::AWAKE,
        Hit::KeepAwake,
        Some(v.keep_awake),
    );
    toggle(
        p,
        tiles[3],
        glyph::TIMER,
        Hit::Timer,
        Some(v.timer.is_active()),
    );
    if v.timer.is_active() {
        let secs = v.timer.remaining_secs(v.now_ms);
        let t = tiles[3];
        p.text(
            &fmt::duration(secs),
            Rect::new(t.x - 10.0, t.bottom() + 2.0, t.w + 20.0, 16.0),
            11.0,
            Weight::Semibold,
            p.pal.accent,
            Align::Center,
        );
    }
    volume_row(p, Rect::new(col.x, col.bottom() - 40.0, col.w, 40.0), v);
}

fn pill_button(p: &mut Painter, r: Rect, label: &str, hit: Hit, on: bool) {
    let h = p.hover(hit);
    let bg = if on {
        p.pal.accent
    } else {
        p.pal.card.mix(p.pal.card_hi, h)
    };
    let fg = if on { p.pal.on_accent } else { p.pal.text };
    let r2 = p.press_inset(hit, r);
    p.fill_round(r2, r2.h / 2.0, bg);
    p.text(label, r2, 11.0, Weight::Semibold, fg, Align::Center);
    p.hit(r, hit);
}

fn media_page(p: &mut Painter, c: Rect, v: &View) {
    let m = v.media;
    let lyrics_mode = v.cfg.lyrics && v.show_lyrics && m.present;
    if v.cfg.lyrics && m.present {
        pill_button(
            p,
            Rect::new(c.right() - 70.0, c.y, 70.0, 24.0),
            "Lyrics",
            Hit::LyricsToggle,
            v.show_lyrics,
        );
    }
    if lyrics_mode {
        let side = 132.0;
        let art = Rect::new(c.x, c.y, side, side);
        cover(p, art, 18.0, v);
        p.text(
            if m.title.is_empty() {
                "Unknown title"
            } else {
                &m.title
            },
            Rect::new(c.x, art.bottom() + 8.0, side, 20.0),
            13.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        p.text(
            &m.artist,
            Rect::new(c.x, art.bottom() + 28.0, side, 18.0),
            11.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        transport(p, art.center_x(), c.bottom() - 40.0, 40.0, m.playing);
        let area = Rect::new(
            art.right() + 24.0,
            c.y + 30.0,
            c.right() - art.right() - 24.0,
            c.h - 30.0,
        );
        lyrics_view(p, area, v);
        return;
    }
    let side = c.h.min(176.0);
    let art = Rect::new(c.x, c.y + (c.h - side) / 2.0 - 10.0, side, side);
    cover(p, art, 20.0, v);
    let tx = art.right() + 22.0;
    let tw = c.right() - tx - if v.cfg.lyrics && m.present { 80.0 } else { 0.0 };
    if !m.present {
        p.text(
            "Nothing playing",
            Rect::new(tx, art.y + 20.0, tw, 30.0),
            20.0,
            Weight::Semibold,
            p.pal.text,
            Align::Left,
        );
        p.text(
            "Spotify, browsers, Media Player and most other apps show up here.",
            Rect::new(tx, art.y + 52.0, tw, 20.0),
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        return;
    }
    p.text(
        if m.title.is_empty() {
            "Unknown title"
        } else {
            &m.title
        },
        Rect::new(tx, art.y, tw, 30.0),
        21.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    p.text(
        &m.artist,
        Rect::new(tx, art.y + 30.0, tw, 22.0),
        14.0,
        Weight::Regular,
        p.pal.text.with_alpha(0.85),
        Align::Left,
    );
    let sub = if m.album.is_empty() {
        m.app.clone()
    } else {
        format!("{}  ·  {}", m.album, m.app)
    };
    let full_w = c.right() - tx;
    p.text(
        &sub,
        Rect::new(tx, art.y + 52.0, full_w, 18.0),
        12.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    seek_bar(p, Rect::new(tx, art.y + 84.0, full_w, 14.0), v, true);
    transport(p, tx + full_w / 2.0, art.y + 118.0, 52.0, m.playing);
    volume_row(p, Rect::new(tx, c.bottom() - 34.0, full_w, 34.0), v);
}

/// Lines scroll smoothly; the current one is bright, the others fade with distance.
fn lyrics_view(p: &mut Painter, area: Rect, v: &View) {
    let Some(l) = v.lyrics else {
        let msg = if v.lyrics_loading {
            "Looking for lyrics…"
        } else {
            "No synced lyrics found for this song"
        };
        p.text(msg, area, 13.0, Weight::Regular, p.pal.dim, Align::Left);
        return;
    };
    let current = l.current(v.position);
    let line_h = 28.0;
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
            (16.0, Weight::Semibold, p.pal.text)
        } else {
            (14.0, Weight::Regular, p.pal.dim)
        };
        p.text(text, r, size, weight, color, Align::Left);
        if v.media.can_seek && i < u16::MAX as usize {
            p.hit(r, Hit::LyricLine(i as u16));
        }
    }
    p.alpha = alpha;
}

fn sound(p: &mut Painter, c: Rect, v: &View) {
    p.text(
        "Speakers",
        Rect::new(c.x, c.y, c.w, 18.0),
        12.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Left,
    );
    volume_row(p, Rect::new(c.x, c.y + 20.0, c.w, 36.0), v);
    p.text(
        "Apps",
        Rect::new(c.x, c.y + 66.0, c.w, 18.0),
        12.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Left,
    );
    let list = Rect::new(c.x, c.y + 88.0, c.w, c.h - 88.0);
    if v.apps.is_empty() {
        p.text(
            "No apps are making sound right now",
            Rect::new(list.x, list.y, list.w, 30.0),
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        return;
    }
    let row_h = 32.0;
    for (i, a) in v.apps.iter().enumerate() {
        let y = list.y + i as f32 * row_h;
        if y + row_h > list.bottom() + 2.0 {
            break;
        }
        slider_row(
            p,
            Rect::new(list.x, y, list.w, row_h),
            Some(&a.name),
            a.level,
            a.muted,
            Hit::AppVolume(i as u8),
            Hit::AppMute(i as u8),
        );
    }
}

fn stat_card(p: &mut Painter, r: Rect, title: &str, big: &str, sub: &str) {
    p.card(r, 20.0, 0.0);
    p.text(
        title,
        Rect::new(r.x + 16.0, r.y + 12.0, r.w - 32.0, 18.0),
        12.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Left,
    );
    p.text(
        big,
        Rect::new(r.x + 16.0, r.y + 30.0, r.w - 32.0, 38.0),
        30.0,
        Weight::Light,
        p.pal.text,
        Align::Left,
    );
    p.text(
        sub,
        Rect::new(r.x + 16.0, r.y + 68.0, r.w - 32.0, 18.0),
        11.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
}

fn system(p: &mut Painter, c: Rect, v: &View) {
    let s = v.stats;
    let top = Rect::new(c.x, c.y, c.w, c.h - 64.0);
    let cards = top.columns(3, 12.0);
    let cpu = s.cpu.last().unwrap_or(0.0);
    stat_card(
        p,
        cards[0],
        "Processor",
        &fmt::percent(cpu),
        &format!("Peak {} in the last minute", fmt::percent(s.cpu.max())),
    );
    let spark = Rect::new(
        cards[0].x + 12.0,
        cards[0].y + 96.0,
        cards[0].w - 24.0,
        cards[0].h - 108.0,
    );
    p.sparkline(spark, s.cpu.iter(), s.cpu.capacity(), p.pal.accent);

    let mem = if s.mem_total > 0 {
        s.mem_used as f32 / s.mem_total as f32
    } else {
        0.0
    };
    stat_card(
        p,
        cards[1],
        "Memory",
        &fmt::percent(mem),
        &format!("{} of {}", fmt::bytes(s.mem_used), fmt::bytes(s.mem_total)),
    );
    p.bar(
        Rect::new(
            cards[1].x + 16.0,
            cards[1].bottom() - 26.0,
            cards[1].w - 32.0,
            8.0,
        ),
        mem,
        p.pal.text.with_alpha(0.1),
        p.pal.accent,
    );

    let used = if s.disk_total > 0 {
        1.0 - s.disk_free as f32 / s.disk_total as f32
    } else {
        0.0
    };
    stat_card(p, cards[2], "Disk C:", &fmt::bytes(s.disk_free), "free");
    p.bar(
        Rect::new(
            cards[2].x + 16.0,
            cards[2].bottom() - 26.0,
            cards[2].w - 32.0,
            8.0,
        ),
        used,
        p.pal.text.with_alpha(0.1),
        if used > 0.9 {
            p.pal.danger
        } else {
            p.pal.accent
        },
    );

    let bottom = Rect::new(c.x, c.bottom() - 52.0, c.w, 52.0);
    p.card(bottom, 18.0, 0.0);
    let halves = bottom.inset(4.0).columns(2, 8.0);
    p.text(
        &format!("Up for {}", fmt::uptime(Stats::uptime_secs())),
        halves[0].inset(10.0),
        13.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    let bat = match s.battery {
        Some((pct, true)) => format!("Battery {pct}%, charging"),
        Some((pct, false)) => format!("Battery {pct}%"),
        None => "Plugged in".into(),
    };
    p.text(
        &bat,
        halves[1].inset(10.0),
        13.0,
        Weight::Semibold,
        p.pal.text,
        Align::Right,
    );
}

fn tools(p: &mut Painter, c: Rect, v: &View) {
    let items: [(Hit, char, &str); 8] = [
        (Hit::Lock, glyph::LOCK, "Lock"),
        (Hit::Sleep, glyph::SLEEP, "Sleep"),
        (Hit::KeepAwake, glyph::AWAKE, "Keep awake"),
        (Hit::Timer, glyph::TIMER, "Timer"),
        (Hit::SignOut, glyph::SIGN_OUT, "Sign out"),
        (Hit::Restart, glyph::RESTART, "Restart"),
        (Hit::Shutdown, glyph::POWER, "Shut down"),
        (Hit::Screenshot, glyph::CAMERA, "Screenshot"),
    ];
    let grid = Rect::new(c.x, c.y, c.w, c.h - 26.0);
    let rows = grid.rows(2, 12.0);
    for (ri, row) in rows.iter().enumerate() {
        for (ci, cell) in row.columns(4, 12.0).iter().enumerate() {
            let (hit, g, label) = items[ri * 4 + ci];
            let on = match hit {
                Hit::KeepAwake => v.keep_awake,
                Hit::Timer => v.timer.is_active(),
                _ => false,
            };
            let h = p.hover(hit);
            let cell2 = p.press_inset(hit, *cell);
            if on {
                p.fill_round(cell2, 20.0, p.pal.accent.with_alpha(0.20 + 0.08 * h));
                p.stroke_round(cell2, 20.0, p.pal.accent.with_alpha(0.35), 1.0);
            } else {
                p.card(cell2, 20.0, h);
            }
            let fg = if on {
                p.pal.accent
            } else if hit.needs_hold() {
                p.pal.text.mix(p.pal.danger, h)
            } else {
                p.pal.text
            };
            let icon_box = Rect::new(cell.x, cell.y + cell.h / 2.0 - 30.0, cell.w, 34.0);
            p.icon(g, icon_box, 20.0, fg);
            let text = if hit == Hit::Timer && v.timer.is_active() {
                fmt::duration(v.timer.remaining_secs(v.now_ms))
            } else {
                label.to_string()
            };
            p.text(
                &text,
                Rect::new(
                    cell.x + 6.0,
                    cell.y + cell.h / 2.0 + 6.0,
                    cell.w - 12.0,
                    20.0,
                ),
                12.0,
                Weight::Semibold,
                fg,
                Align::Center,
            );
            if let Some((held, f)) = v.hold {
                if held == hit {
                    p.ring(
                        icon_box.center_x(),
                        icon_box.center_y(),
                        20.0,
                        f,
                        p.pal.danger,
                        3.0,
                    );
                }
            }
            p.hit(*cell, hit);
        }
    }
    // What each tile does is explained by its hover tip.
}

/// A segmented control: one pill per choice.
fn segments(p: &mut Painter, r: Rect, labels: &[&str], selected: usize, hit: fn(u8) -> Hit) {
    p.card(r, r.h / 2.0, 0.0);
    let cells = r.inset(3.0).columns(labels.len(), 4.0);
    for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
        let hh = hit(i as u8);
        let on = i == selected;
        let h = p.hover(hh);
        if on {
            p.fill_round(*cell, cell.h / 2.0, p.pal.accent.with_alpha(0.20));
        } else if h > 0.0 {
            p.fill_round(*cell, cell.h / 2.0, p.pal.card_hi.with_alpha(h));
        }
        p.text(
            label,
            *cell,
            11.0,
            Weight::Semibold,
            if on { p.pal.accent } else { p.pal.text },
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
        p.fill_round(r, 10.0, p.pal.card.with_alpha(h));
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
    p.fill_round(track, 9.0, p.pal.card_hi.mix(p.pal.accent, t));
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

    label(p, left.y + 172.0, "Open on");
    let screen = if v.cfg.screen == Screen::Mouse { 0 } else { 1 };
    segments(
        p,
        Rect::new(left.x, left.y + 190.0, left.w, 30.0),
        &["Screen with the mouse", "Main screen"],
        screen,
        Hit::Screen,
    );

    let edit = Rect::new(left.x, left.bottom() - 26.0, 150.0, 24.0);
    let h = p.hover(Hit::EditConfig);
    p.fill_round(edit, 12.0, p.pal.card.mix(p.pal.card_hi, h));
    p.icon(
        glyph::EDIT,
        Rect::new(edit.x + 6.0, edit.y, 20.0, edit.h),
        11.0,
        p.pal.dim,
    );
    p.text(
        "Edit config file",
        Rect::new(edit.x + 28.0, edit.y, edit.w - 32.0, edit.h),
        11.0,
        Weight::Semibold,
        p.pal.text,
        Align::Left,
    );
    p.hit(edit, Hit::EditConfig);

    let rows: [(&str, Opt, bool); 7] = [
        ("24-hour clock", Opt::Clock24, v.cfg.clock_24h),
        ("Reduce motion", Opt::ReduceMotion, v.cfg.reduce_motion),
        (
            "Hide during fullscreen apps",
            Opt::HideFullscreen,
            v.cfg.hide_on_fullscreen,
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
    let row_h = 26.0;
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
    p.text(
        "Weather city (open-meteo.com)",
        Rect::new(right.x + 8.0, fy, right.w, 16.0),
        11.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Left,
    );
    let field = Rect::new(right.x, fy + 20.0, right.w, 30.0);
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

/// The resting pill. `r` is the pill's body.
pub fn draw_pill(p: &mut Painter, r: Rect, v: &View) {
    let inner = Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h);
    let m = v.media;
    let (_, _, _, hour, minute) = v.local;
    let left = Rect::new(inner.x, inner.y + (inner.h - 22.0) / 2.0, 22.0, 22.0);
    let mut x = inner.x;
    if m.present {
        cover(p, left, 6.0, v);
        x = left.right() + 8.0;
    }
    let right_w = if v.timer.is_active() || !m.present {
        48.0
    } else {
        18.0
    };
    let mid = Rect::new(x, inner.y, inner.right() - x - right_w - 4.0, inner.h);
    if m.present {
        let c = if m.playing { p.pal.text } else { p.pal.dim };
        p.text(
            if m.title.is_empty() { &m.app } else { &m.title },
            mid,
            12.0,
            Weight::Semibold,
            c,
            Align::Left,
        );
    } else if let Some(w) = v.weather {
        p.text(
            &w.summary(),
            mid,
            12.0,
            Weight::Semibold,
            p.pal.dim,
            Align::Left,
        );
    } else {
        let (wd, mo, day, _, _) = v.local;
        let date = fmt::date(wd, mo, day);
        let short: String = date
            .split(',')
            .next()
            .unwrap_or("")
            .chars()
            .take(3)
            .collect::<String>()
            + &format!(" {day}");
        p.text(&short, mid, 12.0, Weight::Semibold, p.pal.dim, Align::Left);
    }
    let right = Rect::new(inner.right() - right_w, inner.y, right_w, inner.h);
    if v.timer.is_active() {
        p.text(
            &fmt::duration(v.timer.remaining_secs(v.now_ms)),
            right,
            12.0,
            Weight::Bold,
            p.pal.accent,
            Align::Right,
        );
    } else if m.present {
        // Three still bars: "something is playing", without redrawing every frame.
        if m.playing {
            let bx = right.right() - 12.0;
            for (i, h) in [6.0f32, 11.0, 8.0].iter().enumerate() {
                p.fill_round(
                    Rect::new(bx + i as f32 * 4.5, right.center_y() - h / 2.0, 2.5, *h),
                    1.25,
                    p.pal.accent,
                );
            }
        }
    } else {
        p.text(
            &fmt::clock(hour, minute, v.cfg.clock_24h),
            right,
            12.0,
            Weight::Bold,
            p.pal.text,
            Align::Right,
        );
    }
    p.hit(r, Hit::Pill);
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
        let mid = c.center_y();
        p.icon(
            glyph::SHELF,
            Rect::new(c.x, mid - 60.0, c.w, 40.0),
            28.0,
            p.pal.dim,
        );
        p.text(
            "Drop files or text on the top of the screen",
            Rect::new(c.x, mid - 14.0, c.w, 24.0),
            15.0,
            Weight::Semibold,
            p.pal.text,
            Align::Center,
        );
        p.text(
            "They wait here. Click one to copy it, or drag it out to drop it somewhere else.",
            Rect::new(c.x, mid + 12.0, c.w, 20.0),
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Center,
        );
        return;
    }
    let head = Rect::new(c.x, c.y, c.w, 24.0);
    p.text(
        &format!(
            "{} of {}  ·  click to copy, drag out to use",
            v.shelf.len(),
            MAX_ITEMS
        ),
        head,
        12.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    pill_button(
        p,
        Rect::new(head.right() - 64.0, head.y, 64.0, 24.0),
        "Clear",
        Hit::ShelfClear,
        false,
    );

    let grid = Rect::new(c.x, c.y + 34.0, c.w, c.h - 34.0);
    let rows = grid.rows(2, 10.0);
    for (i, item) in v.shelf.iter().enumerate().take(MAX_ITEMS) {
        let cell = rows[i / 5].columns(5, 10.0)[i % 5];
        let hit = Hit::ShelfItem(i as u8);
        let h = p.hover(hit).max(p.hover(Hit::ShelfRemove(i as u8)));
        let r = p.press_inset(hit, cell);
        p.card(r, 16.0, h);
        p.hit(cell, hit);
        let icon = Rect::new(r.x + 14.0, r.y + 14.0, 28.0, 28.0);
        p.icon(shelf_glyph(item), icon, 20.0, p.pal.accent);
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
                p.fill_round(r, 16.0, p.pal.accent.with_alpha(0.92));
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
        Hit::Timer => "Timer: click adds 5 minutes, right-click pauses, middle-click clears".into(),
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
            Opt::ShelfKeep => "Keep shelf items when Brim restarts (only paths and text are saved)",
        }
        .into(),
        Hit::City => {
            "Type a city for weather, then press Enter. Leave it empty to turn weather off".into()
        }
        Hit::EditConfig => "Open config.toml in your text editor".into(),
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
