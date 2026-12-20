//! An immediate-mode painter on top of Direct2D: shapes, text, icons and
//! click targets. Pages call these each frame; hit areas recorded here are
//! what mouse input is matched against.

use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows_numerics::Vector2;

use crate::core::layout::{self, Rect};
use crate::core::theme::{Palette, Rgba};
use crate::win::gfx::Shared;
use crate::win::util::wide;

/// On/off settings shown as switches on the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opt {
    Clock24,
    ReduceMotion,
    HideFullscreen,
    Autostart,
    Lyrics,
    Fahrenheit,
    ShelfKeep,
    Alerts,
}

/// Things that can be clicked. Recorded with their rectangle each frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hit {
    Page(u8),
    PlayPause,
    Next,
    Prev,
    Seek,
    Cover,
    Volume,
    Mute,
    Brightness,
    Wifi,
    Bluetooth,
    KeepAwake,
    /// The timer tile on Home: opens the Time page.
    Timer,
    /// Start the timer, or add to it, in minutes.
    TimerAdd(u8),
    TimerPause,
    TimerClear,
    /// Show the month this many months from now.
    Month(i8),
    Lock,
    Sleep,
    SignOut,
    Restart,
    Shutdown,
    Screenshot,
    Pill,
    AppVolume(u8),
    AppMute(u8),
    LyricsToggle,
    LyricLine(u16),
    Look(u8),
    Island(u8),
    Screen(u8),
    Opt(Opt),
    City,
    EditConfig,
    ShelfItem(u8),
    ShelfRemove(u8),
    ShelfClear,
}

impl Hit {
    /// Actions that need a press-and-hold so they can't happen by accident.
    pub fn needs_hold(self) -> bool {
        matches!(self, Hit::SignOut | Hit::Restart | Hit::Shutdown)
    }
    /// Sliders: press and drag.
    pub fn is_slider(self) -> bool {
        matches!(
            self,
            Hit::Volume | Hit::Brightness | Hit::Seek | Hit::AppVolume(_)
        )
    }
}

/// Small animated values keyed by what they belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimKey {
    Hover(Hit),
    Press(Hit),
    Switch(Opt),
}

pub type Anims = HashMap<AnimKey, crate::core::anim::Fade>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Light,
    Regular,
    Semibold,
}

pub fn color(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

pub fn rf(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

/// Text formats are created on first use and kept for the life of the app
/// (they don't hold GPU memory).
#[derive(Default)]
pub struct Fonts {
    cache: HashMap<(u32, Weight, bool), IDWriteTextFormat>,
}

impl Fonts {
    pub fn get(
        &mut self,
        shared: &Shared,
        size: f32,
        weight: Weight,
        icon: bool,
    ) -> Option<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, weight, icon);
        if let Some(f) = self.cache.get(&key) {
            return Some(f.clone());
        }
        let family = windows::core::HSTRING::from(if icon {
            shared.icon_font
        } else {
            shared.text_font(size)
        });
        let w = match weight {
            Weight::Light => DWRITE_FONT_WEIGHT_LIGHT,
            Weight::Regular => DWRITE_FONT_WEIGHT_NORMAL,
            Weight::Semibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        };
        unsafe {
            let f = shared
                .dwrite
                .CreateTextFormat(
                    &family,
                    None,
                    w,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    windows::core::w!("en-us"),
                )
                .ok()?;
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            if !icon {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                if let Ok(sign) = shared.dwrite.CreateEllipsisTrimmingSign(&f) {
                    let _ = f.SetTrimming(&trimming, &sign);
                }
            }
            self.cache.insert(key, f.clone());
            Some(f)
        }
    }
}

pub struct Painter<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub factory: &'a ID2D1Factory1,
    pub shared: &'a Shared,
    pub fonts: &'a mut Fonts,
    pub pal: Palette,
    pub brush: ID2D1SolidColorBrush,
    pub hits: &'a mut Vec<(Rect, Hit)>,
    pub hovered: Option<Hit>,
    pub anims: &'a Anims,
    /// Global opacity multiplier (content fade-in).
    pub alpha: f32,
}

impl<'a> Painter<'a> {
    fn set(&self, c: Rgba) {
        unsafe { self.brush.SetColor(&color(c.with_alpha(c.a * self.alpha))) }
    }

    pub fn hit(&mut self, r: Rect, h: Hit) {
        self.hits.push((r, h));
    }

    /// 0..1, easing in and out as the mouse enters and leaves `h`.
    pub fn hover(&self, h: Hit) -> f32 {
        self.anims
            .get(&AnimKey::Hover(h))
            .map(|f| f.value)
            .unwrap_or(0.0)
    }

    pub fn switch(&self, o: Opt, on: bool) -> f32 {
        self.anims
            .get(&AnimKey::Switch(o))
            .map(|f| f.value)
            .unwrap_or(if on { 1.0 } else { 0.0 })
    }

    /// Pressed buttons sink a little.
    pub fn press_inset(&self, h: Hit, r: Rect) -> Rect {
        let t = self
            .anims
            .get(&AnimKey::Press(h))
            .map(|f| f.value)
            .unwrap_or(0.0);
        r.inset((r.h * 0.04).min(2.0) * t)
    }

    /// A quiet surface: a translucent step up from the background with a
    /// hairline edge. `h` is the hover amount.
    pub fn card(&self, r: Rect, radius: f32, h: f32) {
        self.fill_round(r, radius, self.pal.card.mix(self.pal.card_hi, h));
        self.stroke_round(r, radius, self.pal.outline, 1.0);
    }

    /// `s` laid out in a box. Digits are all the same width, so clocks and
    /// percentages don't jiggle as they change.
    fn layout(
        &mut self,
        s: &str,
        size: f32,
        weight: Weight,
        icon: bool,
        w: f32,
        h: f32,
    ) -> Option<IDWriteTextLayout> {
        let fmt = self.fonts.get(self.shared, size, weight, icon)?;
        let text = wide(s);
        unsafe {
            let l = self
                .shared
                .dwrite
                .CreateTextLayout(&text, &fmt, w, h)
                .ok()?;
            if s.bytes().any(|b| b.is_ascii_digit()) {
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: text.len() as u32,
                };
                let _ = l.SetTypography(&self.shared.figures, all);
            }
            Some(l)
        }
    }

    /// An outline around whatever has the keyboard.
    pub fn focus_ring(&self, h: Option<Hit>) {
        let found = self.hits.iter().rev().find(|(_, k)| Some(*k) == h);
        if let Some((r, _)) = found {
            let r = r.inset(-3.0);
            self.stroke_round(r, (r.h / 2.0).min(17.0), self.pal.accent, 2.0);
        }
    }

    /// Width of `s` in DIPs, for laying things out next to text.
    pub fn measure(&mut self, s: &str, size: f32, weight: Weight) -> f32 {
        let mut m = DWRITE_TEXT_METRICS::default();
        match self.layout(s, size, weight, false, 10_000.0, 1_000.0) {
            Some(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => {
                m.widthIncludingTrailingWhitespace
            }
            _ => s.chars().count() as f32 * size * 0.55,
        }
    }

    /// A small label that explains the button under the mouse.
    pub fn tooltip(&mut self, text: &str, anchor: Rect, bounds: Rect, alpha: f32) {
        if text.is_empty() || alpha <= 0.01 {
            return;
        }
        let size = 11.0;
        let w = (self.measure(text, size, Weight::Regular) + 20.0).min(bounds.w - 8.0);
        let h = 24.0;
        let mut x = anchor.center_x() - w / 2.0;
        x = x.clamp(bounds.x + 4.0, bounds.right() - w - 4.0);
        // Below the button if there's room, otherwise above it.
        let below = anchor.bottom() + 6.0;
        let y = if below + h <= bounds.bottom() - 2.0 {
            below
        } else {
            (anchor.y - h - 6.0).max(bounds.y + 2.0)
        };
        let r = Rect::new(x, y, w, h);
        let keep = self.alpha;
        self.alpha = keep * alpha;
        let face = if self.pal.light {
            Rgba::rgb(0x24, 0x26, 0x2B)
        } else {
            Rgba::rgb(0xF4, 0xF5, 0xF7)
        };
        let ink = if self.pal.light {
            Rgba::rgb(0xF4, 0xF5, 0xF7)
        } else {
            Rgba::rgb(0x16, 0x18, 0x1C)
        };
        self.fill_round(r, 8.0, face.with_alpha(0.96));
        self.text(
            text,
            r.inset(2.0),
            size,
            Weight::Regular,
            ink,
            Align::Center,
        );
        self.alpha = keep;
    }

    pub fn fill_round(&self, r: Rect, radius: f32, c: Rgba) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        self.set(c);
        let rr = D2D1_ROUNDED_RECT {
            rect: rf(r),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.dc.FillRoundedRectangle(&rr, &self.brush) }
    }

    pub fn stroke_round(&self, r: Rect, radius: f32, c: Rgba, width: f32) {
        self.set(c);
        let rr = D2D1_ROUNDED_RECT {
            rect: rf(r.inset(width / 2.0)),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.dc.DrawRoundedRectangle(&rr, &self.brush, width, None) }
    }

    pub fn circle(&self, cx: f32, cy: f32, radius: f32, c: Rgba) {
        self.set(c);
        let e = D2D1_ELLIPSE {
            point: Vector2 { X: cx, Y: cy },
            radiusX: radius,
            radiusY: radius,
        };
        unsafe { self.dc.FillEllipse(&e, &self.brush) }
    }

    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba, width: f32) {
        self.set(c);
        unsafe {
            self.dc.DrawLine(
                Vector2 { X: x0, Y: y0 },
                Vector2 { X: x1, Y: y1 },
                &self.brush,
                width,
                None,
            )
        }
    }

    pub fn text(&mut self, s: &str, r: Rect, size: f32, weight: Weight, c: Rgba, align: Align) {
        self.text_impl(s, r, size, weight, c, align, false)
    }

    /// One glyph from Segoe Fluent Icons / MDL2 Assets.
    pub fn icon(&mut self, glyph: char, r: Rect, size: f32, c: Rgba) {
        let mut buf = [0u8; 4];
        self.text_impl(
            glyph.encode_utf8(&mut buf),
            r,
            size,
            Weight::Regular,
            c,
            Align::Center,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn text_impl(
        &mut self,
        s: &str,
        r: Rect,
        size: f32,
        weight: Weight,
        c: Rgba,
        align: Align,
        icon: bool,
    ) {
        if s.is_empty() || r.w <= 0.0 {
            return;
        }
        let Some(l) = self.layout(s, size, weight, icon, r.w, r.h) else {
            return;
        };
        self.set(c);
        unsafe {
            let _ = l.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.dc.DrawTextLayout(
                Vector2 { X: r.x, Y: r.y },
                &l,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    /// The left `fraction` of a rounded box, cut off straight. Used for thick
    /// sliders and for hold-to-confirm buttons filling up.
    pub fn fill_part(&self, r: Rect, radius: f32, fraction: f32, c: Rgba) {
        let part = Rect::new(r.x, r.y, r.w * fraction.clamp(0.0, 1.0), r.h);
        if part.w <= 0.0 {
            return;
        }
        unsafe {
            self.dc
                .PushAxisAlignedClip(&rf(part), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        self.fill_round(r, radius, c);
        unsafe { self.dc.PopAxisAlignedClip() }
    }

    /// A rounded progress track with a filled part.
    pub fn bar(&self, r: Rect, fraction: f32, track: Rgba, fill: Rgba) {
        let rad = r.h / 2.0;
        self.fill_round(r, rad, track);
        let f = fraction.clamp(0.0, 1.0);
        if f > 0.0 {
            let w = (r.w * f).max(r.h);
            self.fill_round(Rect::new(r.x, r.y, w, r.h), rad, fill);
        }
    }

    /// A sparkline of 0..1 values, oldest first.
    pub fn sparkline(&self, r: Rect, values: impl Iterator<Item = f32>, capacity: usize, c: Rgba) {
        let pts: Vec<f32> = values.collect();
        if pts.len() < 2 || capacity < 2 {
            return;
        }
        let step = r.w / (capacity as f32 - 1.0);
        let x0 = r.right() - step * (pts.len() as f32 - 1.0);
        unsafe {
            let Ok(geo) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else { return };
            let y = |v: f32| r.bottom() - v.clamp(0.0, 1.0) * r.h;
            sink.BeginFigure(
                Vector2 {
                    X: x0,
                    Y: r.bottom(),
                },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            for (i, v) in pts.iter().enumerate() {
                sink.AddLine(Vector2 {
                    X: x0 + i as f32 * step,
                    Y: y(*v),
                });
            }
            sink.AddLine(Vector2 {
                X: r.right(),
                Y: r.bottom(),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();
            self.set(c.with_alpha(c.a * 0.18));
            self.dc.FillGeometry(&geo, &self.brush, None);
            // Line on top.
            let Ok(line) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = line.Open() else { return };
            sink.BeginFigure(
                Vector2 {
                    X: x0,
                    Y: y(pts[0]),
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for (i, v) in pts.iter().enumerate().skip(1) {
                sink.AddLine(Vector2 {
                    X: x0 + i as f32 * step,
                    Y: y(*v),
                });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.set(c);
            self.dc.DrawGeometry(&line, &self.brush, 1.6, None);
        }
    }

    /// Ring that fills while a destructive button is held.
    pub fn ring(&self, cx: f32, cy: f32, radius: f32, fraction: f32, c: Rgba, width: f32) {
        let f = fraction.clamp(0.0, 1.0);
        if f <= 0.0 {
            return;
        }
        if f >= 0.999 {
            self.set(c);
            let e = D2D1_ELLIPSE {
                point: Vector2 { X: cx, Y: cy },
                radiusX: radius,
                radiusY: radius,
            };
            unsafe { self.dc.DrawEllipse(&e, &self.brush, width, None) };
            return;
        }
        let a0 = -std::f32::consts::FRAC_PI_2;
        let a1 = a0 + f * std::f32::consts::TAU;
        unsafe {
            let Ok(geo) = self.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = geo.Open() else { return };
            sink.BeginFigure(
                Vector2 {
                    X: cx + radius * a0.cos(),
                    Y: cy + radius * a0.sin(),
                },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 {
                    X: cx + radius * a1.cos(),
                    Y: cy + radius * a1.sin(),
                },
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if f > 0.5 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = sink.Close();
            self.set(c);
            self.dc.DrawGeometry(&geo, &self.brush, width, None);
        }
    }

    pub fn bitmap(&self, bmp: &ID2D1Bitmap, r: Rect, radius: f32) {
        unsafe {
            if radius <= 0.0 {
                self.dc.DrawBitmap(
                    bmp,
                    Some(&rf(r)),
                    self.alpha,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
                return;
            }
            // Rounded corners through a bitmap brush: no offscreen layer needed.
            let Ok(brush) = self.dc.CreateBitmapBrush(bmp, None, None) else {
                return;
            };
            let size = bmp.GetSize();
            if size.width <= 0.0 || size.height <= 0.0 {
                return;
            }
            let sx = r.w / size.width;
            let sy = r.h / size.height;
            let m = windows_numerics::Matrix3x2 {
                M11: sx,
                M12: 0.0,
                M21: 0.0,
                M22: sy,
                M31: r.x,
                M32: r.y,
            };
            brush.SetTransform(&m);
            brush.SetOpacity(self.alpha);
            let rr = D2D1_ROUNDED_RECT {
                rect: rf(r),
                radiusX: radius,
                radiusY: radius,
            };
            self.dc.FillRoundedRectangle(&rr, &brush);
        }
    }
}

/// The lip of the island, lit up to `progress` from the left: around the first
/// corner, along the bottom, around the second. This is Brim's signature: it
/// carries the song's position, or the timer's.
pub fn rim_geometry(
    factory: &ID2D1Factory1,
    body: Rect,
    corner: f32,
    progress: f32,
    inset: f32,
) -> Option<ID2D1PathGeometry1> {
    let b = Rect::new(body.x + inset, body.y, body.w - 2.0 * inset, body.h - inset);
    let c = (corner - inset).min(b.h).min(b.w / 2.0);
    if c <= 0.0 || b.w <= 0.0 || progress <= 0.0 {
        return None;
    }
    let (first, line, last) = layout::rim_parts(progress, b.w, c);
    let quarter = std::f32::consts::FRAC_PI_2;
    let arc = |x: f32, y: f32| D2D1_ARC_SEGMENT {
        point: Vector2 { X: x, Y: y },
        size: D2D_SIZE_F {
            width: c,
            height: c,
        },
        rotationAngle: 0.0,
        sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        let start = Vector2 {
            X: b.x,
            Y: b.bottom() - c,
        };
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
        let a = first * quarter;
        sink.AddArc(&arc(b.x + c - c * a.cos(), b.bottom() - c + c * a.sin()));
        if line > 0.0 {
            sink.AddLine(Vector2 {
                X: b.x + c + (b.w - 2.0 * c) * line,
                Y: b.bottom(),
            });
        }
        if last > 0.0 {
            let a = last * quarter;
            sink.AddArc(&arc(
                b.right() - c + c * a.sin(),
                b.bottom() - c + c * a.cos(),
            ));
        }
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close().ok()?;
        Some(geo)
    }
}

/// The island's outline: a body hanging from the top edge, with rounded
/// bottom corners and concave shoulders where it meets the edge.
pub fn island_geometry(
    factory: &ID2D1Factory1,
    body: Rect,
    corner: f32,
    shoulder: f32,
) -> Option<ID2D1PathGeometry1> {
    if body.w <= 0.5 || body.h <= 0.5 {
        return None;
    }
    let (l, r, h) = (body.x, body.right(), body.h);
    let c = corner.min(h).min(body.w / 2.0).max(0.0);
    let s = shoulder.min(h).max(0.0);
    let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
    let arc = |to: Vector2, rad: f32, cw: bool| D2D1_ARC_SEGMENT {
        point: to,
        size: D2D_SIZE_F {
            width: rad,
            height: rad,
        },
        rotationAngle: 0.0,
        sweepDirection: if cw {
            D2D1_SWEEP_DIRECTION_CLOCKWISE
        } else {
            D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
        },
        arcSize: D2D1_ARC_SIZE_SMALL,
    };
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.BeginFigure(p(l - s, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        if s > 0.0 {
            sink.AddArc(&arc(p(l, s), s, true));
        }
        sink.AddLine(p(l, h - c));
        if c > 0.0 {
            sink.AddArc(&arc(p(l + c, h), c, false));
        }
        sink.AddLine(p(r - c, h));
        if c > 0.0 {
            sink.AddArc(&arc(p(r, h - c), c, false));
        }
        sink.AddLine(p(r, s));
        if s > 0.0 {
            sink.AddArc(&arc(p(r + s, 0.0), s, true));
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close().ok()?;
        Some(geo)
    }
}
