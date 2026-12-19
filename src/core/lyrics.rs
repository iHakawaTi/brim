//! Time-synced lyrics in the common LRC text format:
//!
//! ```text
//! [00:12.30]a line of text
//! [00:15.80][01:20.00]a line sung twice
//! ```
//!
//! Brim only displays lyrics it fetched for the song you're playing; none
//! are bundled. Tests here use made-up text.

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Seconds from the start of the song.
    pub at: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyrics {
    pub lines: Vec<Line>,
}

/// "[mm:ss.xx]" / "[mm:ss]" / "[mm:ss:xx]" -> seconds.
fn parse_stamp(s: &str) -> Option<f64> {
    let (m, rest) = s.split_once(':')?;
    let min: f64 = m.trim().parse().ok()?;
    let rest = rest.trim();
    // Some files use ':' before the fraction.
    let rest = match rest.find(':') {
        Some(i) => format!("{}.{}", &rest[..i], &rest[i + 1..]),
        None => rest.to_string(),
    };
    let sec: f64 = rest.parse().ok()?;
    if !(0.0..60.0).contains(&sec) || min < 0.0 {
        return None;
    }
    Some(min * 60.0 + sec)
}

impl Lyrics {
    pub fn parse(text: &str) -> Lyrics {
        let mut offset = 0.0f64;
        let mut lines = Vec::new();
        for raw in text.lines() {
            let mut rest = raw.trim();
            let mut stamps = Vec::new();
            while let Some(stripped) = rest.strip_prefix('[') {
                let Some(end) = stripped.find(']') else { break };
                let tag = &stripped[..end];
                if let Some(v) = tag.strip_prefix("offset:") {
                    // Positive offset means lyrics come earlier (milliseconds).
                    offset = v.trim().parse::<f64>().map(|ms| ms / 1000.0).unwrap_or(0.0);
                } else if let Some(t) = parse_stamp(tag) {
                    stamps.push(t);
                }
                rest = stripped[end + 1..].trim_start();
            }
            for t in stamps {
                lines.push(Line {
                    at: t,
                    text: rest.trim().to_string(),
                });
            }
        }
        for l in &mut lines {
            l.at = (l.at - offset).max(0.0);
        }
        lines.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        Lyrics { lines }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| l.text.is_empty())
    }

    /// Index of the line being sung at `t` seconds, if any has started.
    pub fn current(&self, t: f64) -> Option<usize> {
        let n = self.lines.partition_point(|l| l.at <= t);
        n.checked_sub(1)
    }

    /// When the next line starts after `t`, so the UI can wake up exactly
    /// then instead of redrawing every frame.
    pub fn next_change(&self, t: f64) -> Option<f64> {
        let n = self.lines.partition_point(|l| l.at <= t);
        self.lines.get(n).map(|l| l.at)
    }
}

/// A stable file name for caching one song's lyrics.
pub fn cache_key(artist: &str, title: &str) -> String {
    // FNV-1a: tiny, deterministic, good enough for file names.
    let mut h: u64 = 0xcbf29ce484222325;
    for b in artist
        .trim()
        .to_lowercase()
        .bytes()
        .chain([0u8])
        .chain(title.trim().to_lowercase().bytes())
    {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Song titles from browsers often carry extras that stop a lookup from
/// matching: "Song (Official Video)", "Artist - Song", "Song [Lyrics]".
pub fn clean_title(title: &str, artist: &str) -> String {
    let mut t = title.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        while let (Some(a), Some(b)) = (t.find(open), t.find(close)) {
            if b <= a {
                break;
            }
            let inner = t[a + 1..b].to_lowercase();
            let noise = [
                "official",
                "video",
                "audio",
                "lyric",
                "visualizer",
                "remaster",
                "hd",
                "4k",
                "mv",
            ];
            if noise.iter().any(|n| inner.contains(n)) {
                t.replace_range(a..=b, "");
            } else {
                break;
            }
        }
    }
    if !artist.is_empty() {
        let prefix = format!("{} - ", artist);
        if t.to_lowercase().starts_with(&prefix.to_lowercase()) {
            t = t[prefix.len()..].to_string();
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "[ti:Placeholder Song]\n[ar:Test Artist]\n\
        [00:01.00]first test line\n\
        [00:04.50]second test line\n\
        [00:09.25][00:20.00]repeated test line\n\
        [00:12:50]colon fraction line\n\
        not a timed line\n\
        [00:15.00]\n";

    #[test]
    fn parses_and_sorts() {
        let l = Lyrics::parse(SAMPLE);
        let times: Vec<f64> = l.lines.iter().map(|x| x.at).collect();
        assert_eq!(times, vec![1.0, 4.5, 9.25, 12.5, 15.0, 20.0]);
        assert_eq!(l.lines[2].text, "repeated test line");
        assert_eq!(l.lines[5].text, "repeated test line");
        assert_eq!(l.lines[4].text, "");
        assert!(!l.is_empty());
    }

    #[test]
    fn current_and_next() {
        let l = Lyrics::parse(SAMPLE);
        assert_eq!(l.current(0.5), None);
        assert_eq!(l.current(1.0), Some(0));
        assert_eq!(l.current(5.0), Some(1));
        assert_eq!(l.current(999.0), Some(5));
        assert_eq!(l.next_change(5.0), Some(9.25));
        assert_eq!(l.next_change(25.0), None);
    }

    #[test]
    fn offset_tag_shifts_lines() {
        let l = Lyrics::parse("[offset:500]\n[00:02.00]shifted line");
        assert_eq!(l.lines[0].at, 1.5);
    }

    #[test]
    fn plain_text_is_empty() {
        assert!(Lyrics::parse("no timing here\nat all").is_empty());
        assert!(Lyrics::parse("").is_empty());
        assert!(Lyrics::parse("[xx:yy]bad stamp").is_empty());
    }

    #[test]
    fn cache_keys() {
        assert_eq!(cache_key("A", "B"), cache_key(" a ", "b"));
        assert_ne!(cache_key("A", "B"), cache_key("AB", ""));
        assert_eq!(cache_key("x", "y").len(), 16);
    }

    #[test]
    fn title_cleanup() {
        assert_eq!(
            clean_title("Made Up Song (Official Video)", "Some Band"),
            "Made Up Song"
        );
        assert_eq!(
            clean_title("Some Band - Made Up Song [Lyrics]", "Some Band"),
            "Made Up Song"
        );
        assert_eq!(
            clean_title("Made Up Song (Live)", ""),
            "Made Up Song (Live)"
        );
    }
}
