//! Small, allocation-free animation primitives.
//!
//! Brim only renders while something is moving, so every animated value has
//! to be able to say "I'm done" precisely. Springs settle to their target and
//! snap once they are within an invisible distance of it.

/// A damped spring that moves `value` towards `target`.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    /// Stiffness (k). Higher is faster.
    pub stiffness: f32,
    /// Damping ratio. 1.0 is critically damped, below 1.0 overshoots a little.
    pub damping_ratio: f32,
}

impl Spring {
    pub const fn new(value: f32, stiffness: f32, damping_ratio: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            stiffness,
            damping_ratio,
        }
    }

    /// Jump straight to a value without animating.
    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    pub fn set_target(&mut self, t: f32) {
        self.target = t;
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.0005 && self.velocity.abs() < 0.002
    }

    /// Advance by `dt` seconds. Uses fixed sub-steps so the result does not
    /// depend on the frame rate (a slow PC sees the same curve, just with
    /// fewer frames). Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt.clamp(0.0, 0.1);
        const SUB: f32 = 1.0 / 240.0;
        let mut left = dt;
        let damping = 2.0 * self.damping_ratio * self.stiffness.sqrt();
        while left > 0.0 {
            let h = left.min(SUB);
            let force = -self.stiffness * (self.value - self.target) - damping * self.velocity;
            // Semi-implicit Euler: stable for these stiffness values.
            self.velocity += force * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// Exponential approach, for small UI fades (hover, press) that should never
/// overshoot.
#[derive(Debug, Clone, Copy, Default)]
pub struct Fade {
    pub value: f32,
    pub target: f32,
}

impl Fade {
    /// `rate` is roughly "fraction of the remaining distance covered per
    /// 1/60 s".
    pub fn step(&mut self, dt: f32, rate: f32) -> bool {
        let d = self.target - self.value;
        if d.abs() < 0.002 {
            self.value = self.target;
            return false;
        }
        let k = 1.0 - (1.0 - rate.clamp(0.0, 1.0)).powf(dt.max(0.0) * 60.0);
        self.value += d * k;
        true
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Smoothstep between edges, clamped.
pub fn smooth(edge0: f32, edge1: f32, x: f32) -> f32 {
    if edge1 <= edge0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_on_target() {
        let mut s = Spring::new(0.0, 300.0, 0.8);
        s.set_target(1.0);
        let mut frames = 0;
        while s.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 600, "spring never settled");
        }
        assert_eq!(s.value, 1.0);
        assert_eq!(s.velocity, 0.0);
        // About half a second at these settings: snappy but not instant.
        assert!(frames > 10 && frames < 90, "took {frames} frames");
    }

    #[test]
    fn spring_is_frame_rate_independent() {
        let mut a = Spring::new(0.0, 300.0, 0.8);
        let mut b = a;
        a.set_target(1.0);
        b.set_target(1.0);
        for _ in 0..12 {
            a.step(1.0 / 60.0);
        }
        for _ in 0..6 {
            b.step(1.0 / 30.0);
        }
        assert!(
            (a.value - b.value).abs() < 0.01,
            "{} vs {}",
            a.value,
            b.value
        );
    }

    #[test]
    fn underdamped_spring_overshoots_a_little() {
        let mut s = Spring::new(0.0, 300.0, 0.7);
        s.set_target(1.0);
        let mut peak = 0.0f32;
        while s.step(1.0 / 120.0) {
            peak = peak.max(s.value);
        }
        assert!(peak > 1.0 && peak < 1.15, "peak {peak}");
    }

    #[test]
    fn settled_spring_does_no_work() {
        let mut s = Spring::new(0.5, 300.0, 1.0);
        assert!(!s.step(1.0 / 60.0));
        assert_eq!(s.value, 0.5);
    }

    #[test]
    fn huge_dt_is_clamped() {
        let mut s = Spring::new(0.0, 300.0, 1.0);
        s.set_target(1.0);
        s.step(5.0);
        assert!(s.value.is_finite() && s.value <= 1.05);
    }

    #[test]
    fn fade_reaches_target_without_overshoot() {
        let mut f = Fade {
            value: 0.0,
            target: 1.0,
        };
        let mut n = 0;
        while f.step(1.0 / 60.0, 0.25) {
            assert!(f.value <= 1.0);
            n += 1;
            assert!(n < 200);
        }
        assert_eq!(f.value, 1.0);
    }

    #[test]
    fn smooth_is_clamped_and_monotonic() {
        assert_eq!(smooth(0.2, 0.8, 0.0), 0.0);
        assert_eq!(smooth(0.2, 0.8, 1.0), 1.0);
        let mut last = 0.0;
        for i in 0..=100 {
            let v = smooth(0.2, 0.8, i as f32 / 100.0);
            assert!(v >= last);
            last = v;
        }
        assert_eq!(smooth(0.5, 0.5, 0.6), 1.0);
    }
}
