//! What's drawn on each page of the panel and in the pill.

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::core::fmt;
use crate::core::layout::Rect;
use crate::core::timer::Countdown;
use crate::win::draw::{Align, Hit, Painter, Weight};
use crate::win::sys::Stats;
use crate::win::winrt::{Media, Radios};

pub const PAGES: [(&str, char); 4] = [
    ("Home", '\u{E80F}'),
    ("Media", '\u{E8D6}'),
    ("System", '\u{E9D9}'),
    ("Tools", '\u{E90F}'),
];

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
    pub const SETTINGS: char = '\u{E713}';
    pub const NOTE: char = '\u{E8D6}';
}

/// Everything a page needs to draw itself, borrowed from the app for one frame.
pub struct View<'a> {
    pub media: &'a Media,
    pub art: Option<&'a ID2D1Bitmap>,
    pub position: f64,
    pub stats: &'a Stats,
    pub volume: Option<(f32, bool)>,
    pub radios: Radios,
    pub keep_awake: bool,
    pub timer: &'a Countdown,
    pub now_ms: u64,
    pub hold: Option<(Hit, f32)>,
    pub clock_24h: bool,
    pub local: (u32, u32, u32, u32, u32), // weekday, month, day, hour, minute
}

pub fn draw_rail(p: &mut Painter, r: Rect, page: u8) {
    let n = PAGES.len();
    let size = 40.0;
    let gap = 10.0;
    let total = n as f32 * size + (n as f32 - 1.0) * gap;
    let mut y = r.y + (r.h - total) / 2.0;
    for (i, (_, g)) in PAGES.iter().enumerate() {
        let b = Rect::new(r.x + (r.w - size) / 2.0, y, size, size);
        let active = i as u8 == page;
        let hovered = p.is_hovered(Hit::Page(i as u8));
        if active {
            p.fill_round(b, 14.0, p.pal.accent);
        } else if hovered {
            p.fill_round(b, 14.0, p.pal.card_hi);
        }
        let c = if active {
            p.pal.on_accent
        } else if hovered {
            p.pal.text
        } else {
            p.pal.dim
        };
        p.icon(*g, b, 17.0, c);
        p.hit(b, Hit::Page(i as u8));
        y += size + gap;
    }
}

pub fn draw_page(p: &mut Painter, c: Rect, page: u8, v: &View) {
    match page {
        0 => home(p, c, v),
        1 => media_page(p, c, v),
        2 => system(p, c, v),
        _ => tools(p, c, v),
    }
}

fn round_button(p: &mut Painter, b: Rect, glyph: char, hit: Hit, primary: bool, on: bool) {
    let hovered = p.is_hovered(hit);
    let (bg, fg) = if primary || on {
        (
            if hovered {
                p.pal.accent.mix(p.pal.text, 0.15)
            } else {
                p.pal.accent
            },
            p.pal.on_accent,
        )
    } else if hovered {
        (p.pal.card_hi, p.pal.text)
    } else {
        (p.pal.card_hi.with_alpha(0.0), p.pal.text)
    };
    p.fill_round(b, b.h / 2.0, bg);
    p.icon(glyph, b, (b.h * 0.4).round(), fg);
    p.hit(b, hit);
}

fn cover(p: &mut Painter, r: Rect, radius: f32, v: &View) {
    match v.art {
        Some(bmp) => p.bitmap(bmp, r, radius),
        None => {
            p.fill_round(r, radius, p.pal.card_hi);
            p.icon(glyph::NOTE, r, (r.h * 0.35).round(), p.pal.dim);
        }
    }
}

fn transport(p: &mut Painter, center_x: f32, y: f32, big: f32, playing: bool) {
    let small = (big * 0.8).round();
    let gap = 12.0;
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
        false,
    );
    round_button(
        p,
        Rect::new(center_x - big / 2.0, y, big, big),
        if playing { glyph::PAUSE } else { glyph::PLAY },
        Hit::PlayPause,
        true,
        false,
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
    let track = Rect::new(r.x, r.y + (r.h - 4.0) / 2.0, r.w, 4.0);
    p.bar(track, frac, p.pal.text.with_alpha(0.12), p.pal.accent);
    if m.can_seek && m.length > 0.0 {
        p.hit(r, Hit::Seek);
        if p.is_hovered(Hit::Seek) {
            p.circle(track.x + track.w * frac, track.center_y(), 6.0, p.pal.text);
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

fn volume_row(p: &mut Painter, r: Rect, v: &View) {
    let Some((level, muted)) = v.volume else {
        p.text(
            "No speaker found",
            r,
            12.0,
            Weight::Regular,
            p.pal.dim,
            Align::Left,
        );
        return;
    };
    let b = Rect::new(r.x, r.y + (r.h - 32.0) / 2.0, 32.0, 32.0);
    round_button(
        p,
        b,
        if muted || level == 0.0 {
            glyph::MUTE
        } else {
            glyph::VOLUME
        },
        Hit::Mute,
        false,
        false,
    );
    let track = Rect::new(
        b.right() + 10.0,
        r.y,
        r.right() - b.right() - 10.0 - 40.0,
        r.h,
    );
    let bar = Rect::new(track.x, track.center_y() - 3.0, track.w, 6.0);
    let fill = if muted { p.pal.dim } else { p.pal.accent };
    p.bar(bar, level, p.pal.text.with_alpha(0.12), fill);
    if p.is_hovered(Hit::Volume) {
        p.circle(bar.x + bar.w * level, bar.center_y(), 7.0, p.pal.text);
    }
    p.hit(track, Hit::Volume);
    p.text(
        &fmt::percent(level),
        Rect::new(track.right(), r.y, 40.0, r.h),
        12.0,
        Weight::Semibold,
        p.pal.dim,
        Align::Right,
    );
}

fn toggle(p: &mut Painter, b: Rect, glyph: char, hit: Hit, state: Option<bool>) {
    let on = state == Some(true);
    let hovered = p.is_hovered(hit);
    let bg = if on {
        p.pal.accent
    } else if hovered {
        p.pal.card_hi
    } else {
        p.pal.card
    };
    p.fill_round(b, 16.0, bg);
    let fg = match state {
        None => p.pal.dim.with_alpha(0.5),
        Some(true) => p.pal.on_accent,
        Some(false) => p.pal.text,
    };
    p.icon(glyph, b, 18.0, fg);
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
    p.fill_round(card, 22.0, p.pal.card);
    let m = v.media;
    if m.present {
        let art = Rect::new(card.x + 14.0, card.y + 14.0, 96.0, 96.0);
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
            p.pal.dim.with_alpha(0.8),
            Align::Left,
        );
        let bar_y = card.bottom() - 82.0;
        seek_bar(
            p,
            Rect::new(card.x + 16.0, bar_y, card.w - 32.0, 14.0),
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

    // Clock, toggles, volume.
    let col = cols[1];
    let (wd, mo, day, hour, minute) = v.local;
    let clock = fmt::clock(hour, minute, v.clock_24h);
    p.text(
        &clock,
        Rect::new(col.x, col.y - 2.0, col.w, 54.0),
        46.0,
        Weight::Bold,
        p.pal.text,
        Align::Left,
    );
    if !v.clock_24h {
        let approx_w = clock.chars().count() as f32 * 25.0;
        p.text(
            fmt::am_pm(hour),
            Rect::new(col.x + approx_w + 6.0, col.y + 24.0, 40.0, 20.0),
            13.0,
            Weight::Semibold,
            p.pal.dim,
            Align::Left,
        );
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

fn media_page(p: &mut Painter, c: Rect, v: &View) {
    let m = v.media;
    let side = c.h.min(176.0);
    let art = Rect::new(c.x, c.y + (c.h - side) / 2.0 - 10.0, side, side);
    cover(p, art, 20.0, v);
    if m.present {
        p.hit(art, Hit::Cover);
    }
    let tx = art.right() + 22.0;
    let tw = c.right() - tx;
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
    p.text(
        &sub,
        Rect::new(tx, art.y + 52.0, tw, 18.0),
        12.0,
        Weight::Regular,
        p.pal.dim,
        Align::Left,
    );
    seek_bar(p, Rect::new(tx, art.y + 84.0, tw, 14.0), v, true);
    transport(p, tx + tw / 2.0, art.y + 118.0, 52.0, m.playing);
    volume_row(p, Rect::new(tx, c.bottom() - 34.0, tw, 34.0), v);
}

fn stat_card(p: &mut Painter, r: Rect, title: &str, big: &str, sub: &str) {
    p.fill_round(r, 20.0, p.pal.card);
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
        28.0,
        Weight::Bold,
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
    p.fill_round(bottom, 18.0, p.pal.card);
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
        (Hit::Settings, glyph::SETTINGS, "Settings"),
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
            let hovered = p.is_hovered(hit);
            let bg = if on {
                p.pal.accent
            } else if hovered {
                p.pal.card_hi
            } else {
                p.pal.card
            };
            p.fill_round(*cell, 20.0, bg);
            let fg = if on {
                p.pal.on_accent
            } else if hit.needs_hold() && hovered {
                p.pal.danger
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
            if let Some((h, f)) = v.hold {
                if h == hit {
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
    let hint = match p.hovered {
        Some(h) if h.needs_hold() => "Hold to confirm",
        Some(Hit::Timer) => "Click adds 5 minutes, right-click pauses, middle-click clears",
        Some(Hit::Settings) => "Opens config.toml; changes apply when you save",
        _ => "",
    };
    p.text(
        hint,
        Rect::new(c.x, c.bottom() - 18.0, c.w, 18.0),
        11.0,
        Weight::Regular,
        p.pal.dim,
        Align::Center,
    );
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
            &fmt::clock(hour, minute, v.clock_24h),
            right,
            12.0,
            Weight::Bold,
            p.pal.text,
            Align::Right,
        );
    }
    p.hit(r, Hit::Pill);
}
