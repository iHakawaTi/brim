//! Brim's colors. Its own palette: a deep ink background, soft mint accent,
//! and an optional tint pulled from the album art.

use crate::core::config::Look;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }
    pub fn with_alpha(self, a: f32) -> Self {
        Self {
            a: a.clamp(0.0, 1.0),
            ..self
        }
    }
    pub fn mix(self, other: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        Rgba {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
    /// Relative luminance (WCAG).
    pub fn luminance(self) -> f32 {
        fn ch(c: f32) -> f32 {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * ch(self.r) + 0.7152 * ch(self.g) + 0.0722 * ch(self.b)
    }
}

pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn parse_hex(s: &str) -> Option<Rgba> {
    let h = s.trim().strip_prefix('#')?;
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some(Rgba::rgb(v(0)?, v(2)?, v(4)?)),
        3 => {
            let d = |i: usize| {
                u8::from_str_radix(h.get(i..i + 1)?, 16)
                    .ok()
                    .map(|x| x * 17)
            };
            Some(Rgba::rgb(d(0)?, d(1)?, d(2)?))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Rgba,
    /// Second background color for a still vertical gradient (Aurora), or
    /// the same as `bg`. A gradient brush costs the same as a solid fill.
    pub bg2: Rgba,
    pub card: Rgba,
    pub card_hi: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub accent: Rgba,
    /// Text drawn on top of the accent.
    pub on_accent: Rgba,
    pub danger: Rgba,
    pub outline: Rgba,
    pub light: bool,
}

struct Base {
    bg: Rgba,
    bg2: Rgba,
    text: Rgba,
    dim: Rgba,
    accent: Rgba,
    light: bool,
}

fn base(look: Look, accent: Rgba) -> Base {
    let white = Rgba::rgb(0xEE, 0xF1, 0xF6);
    let dark = |bg: Rgba, bg2: Rgba, dim: Rgba, accent: Rgba| Base {
        bg,
        bg2,
        text: white,
        dim,
        accent,
        light: false,
    };
    match look {
        Look::Album | Look::Ink => dark(
            Rgba::rgb(0x0B, 0x0E, 0x14),
            Rgba::rgb(0x0B, 0x0E, 0x14),
            Rgba::rgb(0x8C, 0x95, 0xA6),
            accent,
        ),
        Look::Paper => Base {
            bg: Rgba::rgb(0xF4, 0xF5, 0xF8),
            bg2: Rgba::rgb(0xF4, 0xF5, 0xF8),
            text: Rgba::rgb(0x12, 0x16, 0x1F),
            dim: Rgba::rgb(0x5B, 0x64, 0x74),
            accent: Rgba::rgb(0x0F, 0x76, 0x6E),
            light: true,
        },
        Look::Dusk => dark(
            Rgba::rgb(0x1A, 0x10, 0x24),
            Rgba::rgb(0x1A, 0x10, 0x24),
            Rgba::rgb(0xA8, 0x95, 0xB8),
            Rgba::rgb(0xFF, 0x8A, 0x7A),
        ),
        Look::Forest => dark(
            Rgba::rgb(0x0C, 0x17, 0x12),
            Rgba::rgb(0x0C, 0x17, 0x12),
            Rgba::rgb(0x8F, 0xA8, 0x99),
            Rgba::rgb(0xB5, 0xE8, 0x53),
        ),
        Look::Mono => dark(
            Rgba::rgb(0, 0, 0),
            Rgba::rgb(0, 0, 0),
            Rgba::rgb(0x9A, 0x9A, 0x9A),
            Rgba::rgb(0xFF, 0xFF, 0xFF),
        ),
        Look::Aurora => dark(
            Rgba::rgb(0x07, 0x1E, 0x24),
            Rgba::rgb(0x1B, 0x10, 0x33),
            Rgba::rgb(0x9C, 0xA9, 0xC0),
            Rgba::rgb(0x7D, 0xF3, 0xE1),
        ),
    }
}

impl Palette {
    /// `accent` is the user's accent (used by Album and Ink); `album` is the
    /// average color of the current cover, if any.
    pub fn build(look: Look, accent: Rgba, album: Option<Rgba>) -> Palette {
        let mut b = base(look, accent);
        if let (Look::Album, Some(c)) = (look, album) {
            // Keep the tint subtle, and back it off for bright covers so white
            // text stays crisp even on the lightest card.
            let ink = b.bg;
            let mut t = 0.22;
            loop {
                b.bg = ink.mix(c.with_alpha(1.0), t);
                if t <= 0.0 || contrast(b.text, b.bg.mix(Rgba::rgb(255, 255, 255), 0.13)) >= 7.0 {
                    break;
                }
                t -= 0.02;
            }
            b.bg2 = b.bg;
            if saturation(c) > 0.25 {
                b.accent = brighten_for(c, b.bg);
            }
        }
        let toward = if b.light {
            Rgba::rgb(0, 0, 0)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let mid = b.bg.mix(b.bg2, 0.5);
        let (card, card_hi) = if b.light {
            (Rgba::rgb(0xFF, 0xFF, 0xFF), Rgba::rgb(0xE6, 0xE9, 0xF0))
        } else {
            (mid.mix(toward, 0.07), mid.mix(toward, 0.13))
        };
        // Secondary text must stay readable on the lightest card too.
        let mut dim = b.dim;
        for _ in 0..10 {
            if contrast(dim, card_hi) >= 3.2
                && contrast(dim, b.bg) >= 3.2
                && contrast(dim, b.bg2) >= 3.2
            {
                break;
            }
            dim = dim.mix(b.text, 0.15);
        }
        let outline = toward.with_alpha(if b.light { 0.08 } else { 0.07 });
        let on_accent = if contrast(b.accent, Rgba::rgb(0, 0, 0))
            >= contrast(b.accent, Rgba::rgb(255, 255, 255))
        {
            Rgba::rgb(0x0B, 0x0E, 0x14)
        } else {
            Rgba::rgb(0xFF, 0xFF, 0xFF)
        };
        let danger = if b.light {
            Rgba::rgb(0xC5, 0x22, 0x22)
        } else {
            Rgba::rgb(0xF8, 0x71, 0x71)
        };
        Palette {
            bg: b.bg,
            bg2: b.bg2,
            card,
            card_hi,
            text: b.text,
            dim,
            accent: b.accent,
            on_accent,
            danger,
            outline,
            light: b.light,
        }
    }
}

fn saturation(c: Rgba) -> f32 {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    if max <= 0.0 {
        0.0
    } else {
        (max - min) / max
    }
}

/// Lift a color until it reads clearly against `bg`.
fn brighten_for(c: Rgba, bg: Rgba) -> Rgba {
    let mut out = c.with_alpha(1.0);
    for _ in 0..12 {
        if contrast(out, bg) >= 4.5 {
            break;
        }
        out = out.mix(Rgba::rgb(255, 255, 255), 0.15);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex("#ffffff"), Some(Rgba::rgb(255, 255, 255)));
        assert_eq!(parse_hex("#0f0"), Some(Rgba::rgb(0, 255, 0)));
        assert_eq!(parse_hex("5EEAD4"), None);
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
    }

    #[test]
    fn text_is_readable_on_every_look() {
        let accent = parse_hex("#5EEAD4").unwrap();
        for look in Look::ALL {
            for album in [
                None,
                Some(Rgba::rgb(250, 240, 20)),
                Some(Rgba::rgb(10, 10, 120)),
            ] {
                let p = Palette::build(look, accent, album);
                for bg in [p.bg, p.bg2, p.card, p.card_hi] {
                    assert!(contrast(p.text, bg) >= 7.0, "{look:?} {album:?}");
                    assert!(contrast(p.dim, bg) >= 3.0, "{look:?} {album:?}");
                }
                assert!(contrast(p.accent, p.bg) >= 3.0, "{look:?} {album:?}");
                assert!(contrast(p.on_accent, p.accent) >= 3.0, "{look:?} {album:?}");
            }
        }
    }

    #[test]
    fn album_accent_follows_colorful_covers_only() {
        let accent = parse_hex("#5EEAD4").unwrap();
        let grey = Palette::build(Look::Album, accent, Some(Rgba::rgb(120, 120, 120)));
        assert_eq!(grey.accent, accent);
        let red = Palette::build(Look::Album, accent, Some(Rgba::rgb(200, 30, 40)));
        assert_ne!(red.accent, accent);
        assert!(contrast(red.accent, red.bg) >= 4.5);
        let dark = Palette::build(Look::Ink, accent, Some(Rgba::rgb(200, 30, 40)));
        assert_eq!(dark.accent, accent);
    }

    #[test]
    fn themes_are_distinct() {
        let accent = parse_hex("#5EEAD4").unwrap();
        let all: Vec<Palette> = Look::ALL
            .iter()
            .map(|l| Palette::build(*l, accent, None))
            .collect();
        for i in 1..all.len() {
            for j in (i + 1)..all.len() {
                assert_ne!(all[i], all[j]);
            }
        }
        assert!(Palette::build(Look::Paper, accent, None).light);
        let aurora = Palette::build(Look::Aurora, accent, None);
        assert_ne!(aurora.bg, aurora.bg2);
    }
}
