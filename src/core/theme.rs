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
    /// Background opacity; below 1.0 the desktop shows through.
    opacity: f32,
}

/// Brim's themes. Each has a quiet vertical gradient (a touch lighter at the
/// top), restrained accents, and translucent cards so layers read as depth
/// rather than as flat blocks. Text contrast is checked by the tests below.
fn base(look: Look, accent: Rgba) -> Base {
    let white = Rgba::rgb(0xEC, 0xEE, 0xF2);
    let dark = |top: Rgba, bottom: Rgba, dim: Rgba, accent: Rgba| Base {
        bg: top,
        bg2: bottom,
        text: white,
        dim,
        accent,
        light: false,
        opacity: 1.0,
    };
    let light = |top: Rgba, bottom: Rgba, text: Rgba, dim: Rgba, accent: Rgba| Base {
        bg: top,
        bg2: bottom,
        text,
        dim,
        accent,
        light: true,
        opacity: 1.0,
    };
    match look {
        Look::Album | Look::Graphite => {
            let accent = if look == Look::Graphite {
                Rgba::rgb(0xD9, 0xC4, 0xA3)
            } else {
                accent
            };
            dark(
                Rgba::rgb(0x1A, 0x1B, 0x1F),
                Rgba::rgb(0x0F, 0x10, 0x13),
                Rgba::rgb(0x93, 0x96, 0x9E),
                accent,
            )
        }
        Look::Midnight => dark(
            Rgba::rgb(0x14, 0x1B, 0x2E),
            Rgba::rgb(0x0A, 0x0E, 0x1A),
            Rgba::rgb(0x8E, 0x99, 0xB0),
            Rgba::rgb(0x9F, 0xC6, 0xFF),
        ),
        Look::Obsidian => dark(
            Rgba::rgb(0x0A, 0x0A, 0x0B),
            Rgba::rgb(0, 0, 0),
            Rgba::rgb(0x8E, 0x8E, 0x92),
            Rgba::rgb(0xF2, 0xF2, 0xF2),
        ),
        Look::Emerald => dark(
            Rgba::rgb(0x12, 0x22, 0x1C),
            Rgba::rgb(0x09, 0x13, 0x10),
            Rgba::rgb(0x8A, 0xA2, 0x98),
            Rgba::rgb(0x86, 0xDB, 0xB8),
        ),
        Look::Plum => dark(
            Rgba::rgb(0x21, 0x18, 0x2D),
            Rgba::rgb(0x13, 0x0E, 0x1B),
            Rgba::rgb(0xA0, 0x96, 0xB0),
            Rgba::rgb(0xCC, 0xB0, 0xF4),
        ),
        Look::Rosewood => dark(
            Rgba::rgb(0x25, 0x19, 0x1C),
            Rgba::rgb(0x16, 0x0F, 0x11),
            Rgba::rgb(0xA9, 0x98, 0x9C),
            Rgba::rgb(0xF2, 0xBC, 0xA9),
        ),
        Look::Slate => dark(
            Rgba::rgb(0x21, 0x27, 0x30),
            Rgba::rgb(0x14, 0x18, 0x1E),
            Rgba::rgb(0x98, 0xA2, 0xB0),
            Rgba::rgb(0xAE, 0xC3, 0xDE),
        ),
        Look::Aurora => dark(
            Rgba::rgb(0x0E, 0x24, 0x2A),
            Rgba::rgb(0x1D, 0x16, 0x31),
            Rgba::rgb(0x9A, 0xA8, 0xB9),
            Rgba::rgb(0x9F, 0xE6, 0xD8),
        ),
        Look::Smoke => Base {
            opacity: 0.86,
            ..dark(
                Rgba::rgb(0x1C, 0x1E, 0x23),
                Rgba::rgb(0x12, 0x14, 0x18),
                Rgba::rgb(0xA7, 0xAC, 0xB6),
                Rgba::rgb(0xB8, 0xD8, 0xF0),
            )
        },
        Look::Frost => Base {
            opacity: 0.86,
            ..light(
                Rgba::rgb(0xFA, 0xFB, 0xFC),
                Rgba::rgb(0xEE, 0xF0, 0xF4),
                Rgba::rgb(0x15, 0x18, 0x1E),
                Rgba::rgb(0x4B, 0x52, 0x5E),
                Rgba::rgb(0x2C, 0x5D, 0x8A),
            )
        },
        Look::Porcelain => light(
            Rgba::rgb(0xFB, 0xFB, 0xF9),
            Rgba::rgb(0xEE, 0xEE, 0xEA),
            Rgba::rgb(0x18, 0x1A, 0x1F),
            Rgba::rgb(0x5C, 0x60, 0x68),
            Rgba::rgb(0x1E, 0x6B, 0x64),
        ),
        Look::Sand => light(
            Rgba::rgb(0xF6, 0xF0, 0xE6),
            Rgba::rgb(0xEA, 0xE1, 0xD2),
            Rgba::rgb(0x2A, 0x24, 0x1D),
            Rgba::rgb(0x6A, 0x5E, 0x50),
            Rgba::rgb(0x8A, 0x57, 0x30),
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
    /// `accent` is the user's accent (used by Album); `album` is the average
    /// and the most vivid color of the current cover, if any.
    pub fn build(look: Look, accent: Rgba, album: Option<(Rgba, Rgba)>) -> Palette {
        let mut b = base(look, accent);
        if let (Look::Album, Some((c, vivid))) = (look, album) {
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
            if saturation(vivid) > 0.25 {
                // Follow the cover, a touch softer than it is.
                let grey = Rgba::rgb(160, 160, 160);
                b.accent = brighten_for(vivid.with_alpha(1.0).mix(grey, 0.10), b.bg);
            }
        }
        let toward = if b.light {
            Rgba::rgb(0, 0, 0)
        } else {
            Rgba::rgb(255, 255, 255)
        };
        let glass = b.opacity < 1.0;
        // Translucent cards on every theme: they pick up the gradient behind
        // them, which reads as layered rather than pasted on.
        let (card, card_hi) = if b.light {
            (
                Rgba::rgb(255, 255, 255).with_alpha(if glass { 0.45 } else { 0.62 }),
                toward.with_alpha(0.06),
            )
        } else {
            (toward.with_alpha(0.045), toward.with_alpha(0.09))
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
        // Hairlines: just enough to define edges.
        let outline = toward.with_alpha(0.07);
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

/// The color that stands out on an 8x8 BGRA cover: what you'd name it by.
pub fn vivid(px: &[u8; 256]) -> Rgba {
    let mut best = (-1.0, Rgba::rgb(128, 128, 128));
    for p in px.as_chunks::<4>().0 {
        let c = Rgba::rgb(p[2], p[1], p[0]);
        let score = saturation(c) * c.r.max(c.g).max(c.b);
        if score > best.0 {
            best = (score, c);
        }
    }
    best.1
}

/// The cover as light on the panel: 8x8 soft colors from an 8x8 BGRA cover.
/// Color varies only from left to right, so no shapes from the cover show,
/// and it falls off from the top edge to the theme's own background.
/// Every pixel is dimmed until `text` stays readable on it, so a bright cover
/// can never wash out the words. Drawn scaled up, it reads as a smooth glow.
pub fn cover_light(px: &[u8; 256], bg: Rgba, bg2: Rgba, text: Rgba) -> [u8; 256] {
    let px = px.as_chunks::<4>().0;
    let column = |x: usize| {
        let near = x.saturating_sub(1)..=(x + 1).min(7);
        let (mut sum, mut n) = ([0u32; 3], 0);
        for p in near.flat_map(|x| (0..8).map(move |y| px[y * 8 + x])) {
            for (s, v) in sum.iter_mut().zip(p) {
                *s += v as u32;
            }
            n += 1;
        }
        Rgba::rgb((sum[2] / n) as u8, (sum[1] / n) as u8, (sum[0] / n) as u8)
    };
    let columns: [Rgba; 8] = std::array::from_fn(column);
    let mut out = [255u8; 256];
    for i in 0..64 {
        let row = (i / 8) as f32 / 7.0;
        let ink = bg.with_alpha(1.0).mix(bg2.with_alpha(1.0), row);
        let c = columns[i % 8];
        let mut t = 0.55 * (1.0 - row) + 0.10;
        let mut lit = ink.mix(c, t);
        while t > 0.0 && contrast(text, lit.mix(Rgba::rgb(255, 255, 255), 0.10)) < 7.0 {
            t -= 0.03;
            lit = ink.mix(c, t);
        }
        let b = |v: f32| (v * 255.0).round() as u8;
        out[i * 4..i * 4 + 3].copy_from_slice(&[b(lit.b), b(lit.g), b(lit.r)]);
    }
    out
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
                Some((Rgba::rgb(250, 240, 20), Rgba::rgb(255, 250, 0))),
                Some((Rgba::rgb(10, 10, 120), Rgba::rgb(0, 0, 255))),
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
        let both = |r, g, b| Some((Rgba::rgb(r, g, b), Rgba::rgb(r, g, b)));
        let accent = parse_hex("#8BD3C7").unwrap();
        let grey = Palette::build(Look::Album, accent, both(120, 120, 120));
        assert_eq!(grey.accent, accent);
        let red = Palette::build(Look::Album, accent, both(200, 30, 40));
        assert_ne!(red.accent, accent);
        assert!(contrast(red.accent, red.bg) >= 4.5);
        let dark = Palette::build(Look::Graphite, accent, both(200, 30, 40));
        assert_ne!(dark.accent, red.accent, "only Album follows the cover");
    }

    #[test]
    fn vivid_finds_the_color_among_greys() {
        let mut px = [90u8; 256];
        px[40..44].copy_from_slice(&[30, 60, 220, 255]); // one orange-red pixel, BGRA
        assert_eq!(vivid(&px), Rgba::rgb(220, 60, 30));
    }

    #[test]
    fn cover_light_never_hurts_reading() {
        let p = Palette::build(Look::Album, parse_hex("#8BD3C7").unwrap(), None);
        for c in [[255u8; 3], [0, 240, 255], [40, 20, 200], [0, 0, 0]] {
            let mut px = [255u8; 256];
            for q in px.as_chunks_mut::<4>().0 {
                q[..3].copy_from_slice(&c);
            }
            let lit = cover_light(&px, p.bg, p.bg2, p.text);
            for q in lit.as_chunks::<4>().0 {
                let l = Rgba::rgb(q[2], q[1], q[0]);
                assert!(contrast(p.text, l) >= 7.0 && q[3] == 255);
                assert!(contrast(p.dim, l) >= 3.0, "{c:?} {}", contrast(p.dim, l));
            }
        }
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
        assert!(Palette::build(Look::Porcelain, accent, None).light);
        assert!(Palette::build(Look::Frost, accent, None).is_glass());
        assert!(Palette::build(Look::Smoke, accent, None).is_glass());
        assert!(!Palette::build(Look::Graphite, accent, None).is_glass());
        // Every theme has its gentle top-to-bottom gradient.
        for l in Look::ALL {
            let p = Palette::build(l, accent, None);
            assert_ne!(p.bg, p.bg2, "{l:?}");
        }
    }
}
