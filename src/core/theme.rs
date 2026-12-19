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
    pub card: Rgba,
    pub card_hi: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub accent: Rgba,
    /// Text drawn on top of the accent.
    pub on_accent: Rgba,
    pub danger: Rgba,
    pub outline: Rgba,
}

impl Palette {
    /// `album` is the average color of the current cover, if any.
    pub fn build(look: Look, accent: Rgba, album: Option<Rgba>) -> Palette {
        let ink = Rgba::rgb(0x0B, 0x0E, 0x14);
        let (bg, text, dim, card, card_hi, outline) = match look {
            Look::Light => (
                Rgba::rgb(0xF4, 0xF5, 0xF8),
                Rgba::rgb(0x12, 0x16, 0x1F),
                Rgba::rgb(0x5B, 0x64, 0x74),
                Rgba::rgb(0xFF, 0xFF, 0xFF),
                Rgba::rgb(0xE6, 0xE9, 0xF0),
                Rgba::rgb(0x00, 0x00, 0x00).with_alpha(0.08),
            ),
            Look::Dark | Look::Album => {
                let base = match (look, album) {
                    // Keep the tint subtle and always dark enough for white text.
                    (Look::Album, Some(c)) => ink.mix(c.with_alpha(1.0), 0.22),
                    _ => ink,
                };
                (
                    base,
                    Rgba::rgb(0xEE, 0xF1, 0xF6),
                    Rgba::rgb(0x8C, 0x95, 0xA6),
                    base.mix(Rgba::rgb(0xFF, 0xFF, 0xFF), 0.06),
                    base.mix(Rgba::rgb(0xFF, 0xFF, 0xFF), 0.12),
                    Rgba::rgb(0xFF, 0xFF, 0xFF).with_alpha(0.07),
                )
            }
        };
        // On the album look the accent follows the cover when the cover has
        // enough color to be worth following.
        let accent = match (look, album) {
            (Look::Album, Some(c)) if saturation(c) > 0.25 => brighten_for(c, bg),
            _ => accent,
        };
        let on_accent =
            if contrast(accent, Rgba::rgb(0, 0, 0)) >= contrast(accent, Rgba::rgb(255, 255, 255)) {
                Rgba::rgb(0x0B, 0x0E, 0x14)
            } else {
                Rgba::rgb(0xFF, 0xFF, 0xFF)
            };
        Palette {
            bg,
            card,
            card_hi,
            text,
            dim,
            accent,
            on_accent,
            danger: Rgba::rgb(0xF8, 0x71, 0x71),
            outline,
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
        for look in [Look::Dark, Look::Light, Look::Album] {
            for album in [
                None,
                Some(Rgba::rgb(250, 240, 20)),
                Some(Rgba::rgb(10, 10, 120)),
            ] {
                let p = Palette::build(look, accent, album);
                assert!(contrast(p.text, p.bg) >= 7.0, "{look:?} {album:?}");
                assert!(contrast(p.dim, p.bg) >= 3.0, "{look:?} {album:?}");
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
        let dark = Palette::build(Look::Dark, accent, Some(Rgba::rgb(200, 30, 40)));
        assert_eq!(dark.accent, accent);
    }
}
