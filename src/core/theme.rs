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
    pub opacity: f32,
}

struct Base {
    bg: Rgba,
    bg2: Rgba,
    text: Rgba,
    dim: Rgba,
    accent: Rgba,
    light: bool,
    /// Background opacity; below 1.0 the desktop shows through (blurred).
    opacity: f32,
}

/// Brim's themes. Muted accents and low-contrast cards keep them calm; text
/// contrast is still checked by the tests below.
fn base(look: Look, accent: Rgba) -> Base {
    let white = Rgba::rgb(0xE9, 0xEC, 0xF1);
    let dark = |bg: Rgba, dim: Rgba, accent: Rgba| Base {
        bg,
        bg2: bg,
        text: white,
        dim,
        accent,
        light: false,
        opacity: 1.0,
    };
    let light = |bg: Rgba, text: Rgba, dim: Rgba, accent: Rgba| Base {
        bg,
        bg2: bg,
        text,
        dim,
        accent,
        light: true,
        opacity: 1.0,
    };
    match look {
        Look::Album | Look::Ink => dark(
            Rgba::rgb(0x14, 0x17, 0x1D),
            Rgba::rgb(0x8E, 0x96, 0xA4),
            accent,
        ),
        Look::Slate => dark(
            Rgba::rgb(0x1D, 0x22, 0x29),
            Rgba::rgb(0x95, 0x9F, 0xAD),
            Rgba::rgb(0xA3, 0xB8, 0xD4),
        ),
        Look::Ocean => dark(
            Rgba::rgb(0x10, 0x1B, 0x26),
            Rgba::rgb(0x8A, 0x9C, 0xAE),
            Rgba::rgb(0x86, 0xBC, 0xDC),
        ),
        Look::Forest => dark(
            Rgba::rgb(0x15, 0x1D, 0x19),
            Rgba::rgb(0x91, 0xA3, 0x98),
            Rgba::rgb(0xAC, 0xCB, 0x8F),
        ),
        Look::Dusk => dark(
            Rgba::rgb(0x1F, 0x19, 0x27),
            Rgba::rgb(0xA1, 0x96, 0xAD),
            Rgba::rgb(0xE3, 0xA7, 0xA2),
        ),
        Look::Rose => dark(
            Rgba::rgb(0x23, 0x1B, 0x1F),
            Rgba::rgb(0xA8, 0x98, 0x9F),
            Rgba::rgb(0xE6, 0xB4, 0xC4),
        ),
        Look::Mono => dark(
            Rgba::rgb(0, 0, 0),
            Rgba::rgb(0x8C, 0x8C, 0x8C),
            Rgba::rgb(0xE4, 0xE4, 0xE4),
        ),
        Look::Aurora => Base {
            bg2: Rgba::rgb(0x1F, 0x19, 0x31),
            ..dark(
                Rgba::rgb(0x0F, 0x21, 0x27),
                Rgba::rgb(0x9A, 0xA6, 0xB8),
                Rgba::rgb(0x9D, 0xE2, 0xD6),
            )
        },
        Look::Smoke => Base {
            opacity: 0.80,
            ..dark(
                Rgba::rgb(0x16, 0x19, 0x1F),
                Rgba::rgb(0xA7, 0xAE, 0xBA),
                Rgba::rgb(0x9F, 0xD6, 0xCC),
            )
        },
        Look::Frost => Base {
            opacity: 0.80,
            ..light(
                Rgba::rgb(0xF6, 0xF7, 0xF9),
                Rgba::rgb(0x14, 0x18, 0x20),
                Rgba::rgb(0x4A, 0x52, 0x60),
                Rgba::rgb(0x2F, 0x6F, 0x8F),
            )
        },
        Look::Paper => light(
            Rgba::rgb(0xF3, 0xF2, 0xEF),
            Rgba::rgb(0x1A, 0x1D, 0x24),
            Rgba::rgb(0x5A, 0x60, 0x6B),
            Rgba::rgb(0x2E, 0x77, 0x6F),
        ),
        Look::Sand => light(
            Rgba::rgb(0xEF, 0xE8, 0xDC),
            Rgba::rgb(0x2A, 0x25, 0x1F),
            Rgba::rgb(0x6B, 0x60, 0x53),
            Rgba::rgb(0x9C, 0x60, 0x37),
        ),
    }
}

/// The background as it looks over the worst-case desktop (glass themes are
/// see-through, so a white wallpaper behind dark glass is the hard case).
#[cfg_attr(not(test), allow(dead_code))]
pub fn worst_backdrop(p: &Palette) -> Rgba {
    if p.opacity >= 1.0 {
        return p.bg.with_alpha(1.0);
    }
    let behind = if p.light {
        Rgba::rgb(0, 0, 0)
    } else {
        Rgba::rgb(255, 255, 255)
    };
    behind.mix(p.bg.with_alpha(1.0), p.opacity)
}

impl Palette {
    /// `accent` is the user's accent (used by Album and Ink); `album` is the
    /// average color of the current cover, if any.
    pub fn build(look: Look, accent: Rgba, album: Option<Rgba>) -> Palette {
        let mut b = base(look, accent);
        if let (Look::Album, Some(c)) = (look, album) {
            // Keep the tint subtle, and back it off for bright covers so text
            // stays crisp even on the lightest card.
            let ink = b.bg;
            let mut t = 0.18;
            loop {
                b.bg = ink.mix(c.with_alpha(1.0), t);
                if t <= 0.0 || contrast(b.text, b.bg.mix(Rgba::rgb(255, 255, 255), 0.10)) >= 7.0 {
                    break;
                }
                t -= 0.02;
            }
            b.bg2 = b.bg;
            if saturation(c) > 0.25 {
                // Follow the cover, but muted: a quarter of the way to grey.
                let grey = Rgba::rgb(160, 160, 160);
                b.accent = brighten_for(c.with_alpha(1.0).mix(grey, 0.25), b.bg);
            }
        }
        let toward = if b.light {
            Rgba::rgb(0, 0, 0)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let mid = b.bg.mix(b.bg2, 0.5);
        let glass = b.opacity < 1.0;
        let (card, card_hi) = if glass {
            // Translucent cards over the frosted background.
            (
                toward.with_alpha(if b.light { 0.05 } else { 0.07 }),
                toward.with_alpha(if b.light { 0.10 } else { 0.13 }),
            )
        } else if b.light {
            (
                mid.mix(Rgba::rgb(255, 255, 255), 0.55),
                mid.mix(toward, 0.06),
            )
        } else {
            (mid.mix(toward, 0.05), mid.mix(toward, 0.10))
        };
        let behind = if b.light {
            Rgba::rgb(0, 0, 0)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let worst = if glass {
            behind.mix(b.bg, b.opacity)
        } else {
            b.bg
        };
        let worst2 = if glass {
            behind.mix(b.bg2, b.opacity)
        } else {
            b.bg2
        };
        let solid = |c: Rgba, over: Rgba| over.mix(c.with_alpha(1.0), c.a);
        let card_hi_solid = solid(card_hi, worst);
        // Secondary text must stay readable on the lightest card too.
        let mut dim = b.dim;
        for _ in 0..12 {
            if contrast(dim, card_hi_solid) >= 3.2
                && contrast(dim, worst) >= 3.2
                && contrast(dim, worst2) >= 3.2
            {
                break;
            }
            dim = dim.mix(b.text, 0.15);
        }
        let outline = toward.with_alpha(if b.light { 0.08 } else { 0.06 });
        let on_accent = if contrast(b.accent, Rgba::rgb(0, 0, 0))
            >= contrast(b.accent, Rgba::rgb(255, 255, 255))
        {
            Rgba::rgb(0x12, 0x15, 0x1B)
        } else {
            Rgba::rgb(0xFF, 0xFF, 0xFF)
        };
        let danger = if b.light {
            Rgba::rgb(0xB4, 0x3A, 0x3A)
        } else {
            Rgba::rgb(0xEC, 0x8A, 0x8A)
        };
        Palette {
            bg: b.bg.with_alpha(b.opacity),
            bg2: b.bg2.with_alpha(b.opacity),
            card,
            card_hi,
            text: b.text,
            dim,
            accent: b.accent,
            on_accent,
            danger,
            outline,
            light: b.light,
            opacity: b.opacity,
        }
    }

    pub fn is_glass(&self) -> bool {
        self.opacity < 1.0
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
        let accent = parse_hex("#8BD3C7").unwrap();
        for look in Look::ALL {
            for album in [
                None,
                Some(Rgba::rgb(250, 240, 20)),
                Some(Rgba::rgb(10, 10, 120)),
            ] {
                let p = Palette::build(look, accent, album);
                // Glass is judged over the worst desktop it could sit on.
                let back = worst_backdrop(&p);
                let back2 = worst_backdrop(&Palette { bg: p.bg2, ..p });
                let need = if p.is_glass() { 4.5 } else { 7.0 };
                let solid = |c: Rgba| back.mix(c.with_alpha(1.0), c.a);
                for bg in [back, back2, solid(p.card), solid(p.card_hi)] {
                    assert!(
                        contrast(p.text, bg) >= need,
                        "{look:?} {album:?} text {}",
                        contrast(p.text, bg)
                    );
                    assert!(
                        contrast(p.dim, bg) >= 3.0,
                        "{look:?} {album:?} dim {}",
                        contrast(p.dim, bg)
                    );
                }
                assert!(
                    contrast(p.accent, back) >= 2.5,
                    "{look:?} {album:?} accent {}",
                    contrast(p.accent, back)
                );
                assert!(contrast(p.on_accent, p.accent) >= 3.0, "{look:?} {album:?}");
            }
        }
    }

    #[test]
    fn album_accent_follows_colorful_covers_only() {
        let accent = parse_hex("#8BD3C7").unwrap();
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
        let accent = parse_hex("#8BD3C7").unwrap();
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
        assert!(Palette::build(Look::Frost, accent, None).is_glass());
        assert!(Palette::build(Look::Smoke, accent, None).is_glass());
        assert!(!Palette::build(Look::Ink, accent, None).is_glass());
        let aurora = Palette::build(Look::Aurora, accent, None);
        assert_ne!(aurora.bg, aurora.bg2);
    }
}
