//! Geometry: the island's shape as it grows from the pill into the panel,
//! and where things sit inside the panel. All values are in DIPs (pixels at
//! 100% scaling); the Windows layer multiplies by the monitor's scale.

use crate::core::anim::{lerp, smooth};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }
    pub fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }
    /// Split into `n` equal columns with `gap` between them.
    pub fn columns(&self, n: usize, gap: f32) -> Vec<Rect> {
        let n = n.max(1);
        let w = (self.w - gap * (n as f32 - 1.0)) / n as f32;
        (0..n)
            .map(|i| Rect::new(self.x + i as f32 * (w + gap), self.y, w, self.h))
            .collect()
    }
    /// Split into `n` equal rows with `gap` between them.
    pub fn rows(&self, n: usize, gap: f32) -> Vec<Rect> {
        let n = n.max(1);
        let h = (self.h - gap * (n as f32 - 1.0)) / n as f32;
        (0..n)
            .map(|i| Rect::new(self.x, self.y + i as f32 * (h + gap), self.w, h))
            .collect()
    }
}

/// Size of the resting pill.
pub const PILL_W: f32 = 196.0;
pub const PILL_H: f32 = 32.0;
/// The closed size while nothing shows.
pub const HIDDEN: (f32, f32) = (PILL_W * 0.6, 0.0);
/// Where the island meets the screen edge it curves outwards ("shoulders").
pub const SHOULDER: f32 = 14.0;
/// Width of the page rail on the left of the panel.
pub const RAIL_W: f32 = 60.0;

/// The island's outline at one moment of the open animation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IslandShape {
    /// Body of the island (without the shoulders), relative to the window.
    pub body: Rect,
    pub corner: f32,
    pub shoulder: f32,
    /// 0..1 opacity of the panel's contents.
    pub content_alpha: f32,
    /// 0..1 opacity of the pill's contents.
    pub pill_alpha: f32,
}

/// `progress` is the open spring's value (0 = pill/closed, 1 = open; may
/// overshoot slightly). `window_w` is the width of the surface we draw into;
/// the island is centered in it. `rest` is the closed size: the pill's, or
/// `HIDDEN` when it's tucked away behind the edge, or anything in between.
pub fn island_shape(
    progress: f32,
    window_w: f32,
    panel_w: f32,
    panel_h: f32,
    corner: f32,
    rest: (f32, f32),
) -> IslandShape {
    let p = progress.max(0.0);
    let (w0, h0) = (rest.0.max(0.0), rest.1.max(0.0));
    // Width leads height only slightly: a calm grow, not a stretch.
    let pw = smooth(0.0, 0.85, p.min(1.0)) + (p - 1.0).max(0.0) * 0.3;
    let ph = p;
    let w = lerp(w0, panel_w, pw).max(0.0);
    let h = lerp(h0, panel_h, ph).max(0.0);
    let max_corner = (h / 2.0).min(w / 2.0);
    let corner = lerp(PILL_H / 2.0, corner, smooth(0.0, 1.0, p.min(1.0))).min(max_corner);
    let shoulder = SHOULDER.min(h * 0.6);
    IslandShape {
        body: Rect::new((window_w - w) / 2.0, 0.0, w, h),
        corner,
        shoulder,
        content_alpha: smooth(0.45, 0.9, p),
        // The pill's contents arrive once it's most of the way out.
        pill_alpha: (1.0 - smooth(0.0, 0.25, p)) * smooth(PILL_H * 0.5, PILL_H * 0.95, h0),
    }
}

/// Size of the window that holds the island when fully open.
pub fn open_window_size(panel_w: f32, panel_h: f32) -> (f32, f32) {
    (panel_w + 2.0 * SHOULDER, panel_h)
}

/// Size of the window around a pill of the given size.
pub fn pill_window_size(pill: (f32, f32)) -> (f32, f32) {
    (pill.0 + 2.0 * SHOULDER, pill.1)
}

/// The rim fades in as the island comes out of the edge.
pub fn rim_alpha(body_h: f32) -> f32 {
    smooth(PILL_H * 0.6, PILL_H, body_h)
}

/// How much of the rim's left corner, straight part and right corner is lit
/// (each 0..1) when `progress` of the whole rim is.
pub fn rim_parts(progress: f32, body_w: f32, corner: f32) -> (f32, f32, f32) {
    let arc = corner * std::f32::consts::FRAC_PI_2;
    let line = (body_w - 2.0 * corner).max(0.0);
    let mut left = (2.0 * arc + line) * progress.clamp(0.0, 1.0);
    let mut take = |len: f32| {
        if len <= 0.0 {
            return 0.0;
        }
        let f = (left / len).clamp(0.0, 1.0);
        left -= len * f;
        f
    };
    (take(arc), take(line), take(arc))
}

/// Areas of the open panel. `w`/`h` are the window's size in DIPs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelLayout {
    pub rail: Rect,
    pub content: Rect,
}

pub fn panel_layout(window_w: f32, panel_w: f32, panel_h: f32) -> PanelLayout {
    let left = (window_w - panel_w) / 2.0;
    let pad = 16.0;
    let rail = Rect::new(left + 10.0, 14.0, RAIL_W - 10.0, panel_h - 28.0);
    let cx = left + RAIL_W + 8.0;
    let content = Rect::new(cx, pad, left + panel_w - pad - cx, panel_h - 2.0 * pad);
    PanelLayout { rail, content }
}

/// Fraction 0..1 along a horizontal slider for a mouse x.
pub fn slider_value(track: Rect, mouse_x: f32) -> f32 {
    if track.w <= 0.0 {
        return 0.0;
    }
    ((mouse_x - track.x) / track.w).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_with_pill_is_the_pill() {
        let (ww, _) = open_window_size(720.0, 280.0);
        let s = island_shape(0.0, ww, 720.0, 280.0, 28.0, (PILL_W, PILL_H));
        assert_eq!(s.body.w, PILL_W);
        assert_eq!(s.body.h, PILL_H);
        assert_eq!(s.content_alpha, 0.0);
        assert_eq!(s.pill_alpha, 1.0);
        assert!((s.body.center_x() - ww / 2.0).abs() < 1e-3);
    }

    #[test]
    fn closed_without_pill_is_invisible() {
        let s = island_shape(0.0, 748.0, 720.0, 280.0, 28.0, HIDDEN);
        assert_eq!(s.body.h, 0.0);
        assert_eq!(s.pill_alpha, 0.0);
        assert_eq!(s.shoulder, 0.0);
    }

    #[test]
    fn open_is_the_panel() {
        let s = island_shape(1.0, 748.0, 720.0, 280.0, 28.0, (PILL_W, PILL_H));
        assert_eq!(s.body.w, 720.0);
        assert_eq!(s.body.h, 280.0);
        assert_eq!(s.corner, 28.0);
        assert_eq!(s.content_alpha, 1.0);
        assert_eq!(s.pill_alpha, 0.0);
        assert_eq!(s.body.x, SHOULDER);
    }

    #[test]
    fn shape_grows_monotonically_and_stays_valid() {
        let mut last = (0.0, 0.0);
        for i in 0..=100 {
            let p = i as f32 / 100.0;
            let s = island_shape(p, 748.0, 720.0, 280.0, 28.0, (PILL_W, PILL_H));
            assert!(s.body.w >= last.0 - 1e-3 && s.body.h >= last.1 - 1e-3);
            assert!(s.corner <= s.body.h / 2.0 + 1e-3 && s.corner <= s.body.w / 2.0 + 1e-3);
            assert!(s.body.x >= 0.0, "fits in window at p={p}");
            last = (s.body.w, s.body.h);
        }
    }

    #[test]
    fn rim_fills_left_corner_then_line_then_right_corner() {
        assert_eq!(rim_parts(0.0, 200.0, 16.0), (0.0, 0.0, 0.0));
        assert_eq!(rim_parts(1.0, 200.0, 16.0), (1.0, 1.0, 1.0));
        let (a, b, c) = rim_parts(0.5, 200.0, 16.0);
        assert!(a == 1.0 && (b - 0.5).abs() < 1e-3 && c == 0.0);
        let (a, b, _) = rim_parts(0.02, 200.0, 16.0);
        assert!(a > 0.0 && a < 1.0 && b == 0.0);
        // Square corners: only the line counts.
        assert_eq!(rim_parts(0.25, 200.0, 0.0), (0.0, 0.25, 0.0));
    }

    #[test]
    fn overshoot_stays_finite() {
        let s = island_shape(1.08, 748.0, 720.0, 280.0, 28.0, (PILL_W, PILL_H));
        assert!(s.body.h > 280.0 && s.body.h < 310.0);
        assert!(s.body.w.is_finite());
    }

    #[test]
    fn default_size_layout() {
        let (ww, wh) = open_window_size(900.0, 340.0);
        let l = panel_layout(ww, 900.0, 340.0);
        assert!(l.content.w > 780.0 && l.content.h > 300.0);
        assert!(l.content.bottom() <= wh);
    }

    #[test]
    fn layout_fits_in_panel() {
        let (ww, wh) = open_window_size(720.0, 280.0);
        let l = panel_layout(ww, 720.0, 280.0);
        assert!(l.rail.right() < l.content.x);
        assert!(l.content.right() <= SHOULDER + 720.0);
        assert!(l.content.bottom() <= wh);
        assert!(l.content.w > 500.0);
    }

    #[test]
    fn rect_helpers() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        let cols = r.columns(3, 5.0);
        assert_eq!(cols.len(), 3);
        assert!((cols[2].right() - 100.0).abs() < 1e-3);
        let rows = r.rows(2, 10.0);
        assert_eq!(rows[1].y, 30.0);
        assert!(r.contains(99.0, 49.0) && !r.contains(100.0, 10.0));
        assert_eq!(slider_value(Rect::new(10.0, 0.0, 100.0, 4.0), 60.0), 0.5);
        assert_eq!(slider_value(Rect::new(10.0, 0.0, 100.0, 4.0), -5.0), 0.0);
    }
}
