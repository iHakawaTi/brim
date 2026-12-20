//! System-stat math kept separate from the Windows calls that feed it.

/// CPU busy fraction from two samples of (idle, kernel, user) times.
/// Kernel time includes idle time on Windows.
pub fn cpu_busy(prev: (u64, u64, u64), now: (u64, u64, u64)) -> f32 {
    let idle = now.0.saturating_sub(prev.0);
    let kernel = now.1.saturating_sub(prev.1);
    let user = now.2.saturating_sub(prev.2);
    let total = kernel + user;
    if total == 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / total as f64).clamp(0.0, 1.0) as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerNews {
    PluggedIn,
    Unplugged,
    Low,
}

/// What's worth telling between two battery readings of (percent, plugged in).
/// Low is said twice on the way down: at 20% and at 10%.
pub fn power_news(prev: Option<(u8, bool)>, now: Option<(u8, bool)>) -> Option<PowerNews> {
    let ((was, was_plugged), (is, plugged)) = (prev?, now?);
    if plugged != was_plugged {
        return Some(if plugged {
            PowerNews::PluggedIn
        } else {
            PowerNews::Unplugged
        });
    }
    let crossed = |mark: u8| was > mark && is <= mark;
    (!plugged && (crossed(20) || crossed(10))).then_some(PowerNews::Low)
}

/// A fixed-size ring of samples for sparklines. No allocation after creation.
#[derive(Debug, Clone)]
pub struct History {
    buf: Vec<f32>,
    head: usize,
    len: usize,
}

impl History {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: vec![0.0; cap.max(1)],
            head: 0,
            len: 0,
        }
    }
    pub fn push(&mut self, v: f32) {
        let cap = self.buf.len();
        self.buf[self.head] = v;
        self.head = (self.head + 1) % cap;
        self.len = (self.len + 1).min(cap);
    }
    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.len
    }
    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }
    pub fn last(&self) -> Option<f32> {
        if self.len == 0 {
            None
        } else {
            Some(self.buf[(self.head + self.buf.len() - 1) % self.buf.len()])
        }
    }
    /// Oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        let cap = self.buf.len();
        let start = (self.head + cap - self.len) % cap;
        (0..self.len).map(move |i| self.buf[(start + i) % cap])
    }
    pub fn max(&self) -> f32 {
        self.iter().fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_math() {
        assert_eq!(cpu_busy((0, 0, 0), (0, 0, 0)), 0.0);
        // 100 ticks total (80 kernel incl. 60 idle, 20 user): 40% busy.
        let v = cpu_busy((10, 100, 50), (70, 180, 70));
        assert!((v - 0.4).abs() < 1e-6, "{v}");
        // Counter going backwards never panics or goes negative.
        assert_eq!(cpu_busy((100, 100, 100), (0, 0, 0)), 0.0);
    }

    #[test]
    fn power_news_is_rare() {
        use PowerNews::*;
        let n = |a, b| power_news(Some(a), Some(b));
        assert_eq!(n((50, false), (50, true)), Some(PluggedIn));
        assert_eq!(n((50, true), (50, false)), Some(Unplugged));
        assert_eq!(n((21, false), (20, false)), Some(Low));
        assert_eq!(n((20, false), (19, false)), None);
        assert_eq!(n((11, false), (9, false)), Some(Low));
        assert_eq!(n((19, true), (21, true)), None);
        assert_eq!(power_news(None, Some((5, false))), None);
        assert_eq!(power_news(Some((5, false)), None), None);
    }

    #[test]
    fn history_ring() {
        let mut h = History::new(3);
        assert!(h.is_empty());
        assert_eq!(h.last(), None);
        h.push(1.0);
        h.push(2.0);
        assert_eq!(h.iter().collect::<Vec<_>>(), vec![1.0, 2.0]);
        h.push(3.0);
        h.push(4.0);
        assert_eq!(h.iter().collect::<Vec<_>>(), vec![2.0, 3.0, 4.0]);
        assert_eq!(h.last(), Some(4.0));
        assert_eq!(h.len(), 3);
        assert_eq!(h.max(), 4.0);
    }
}
