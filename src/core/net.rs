//! URL helpers for the two optional web lookups (lyrics and weather).

/// Percent-encode a query value (RFC 3986 unreserved characters kept).
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Split "https://host/path?query" into ("host", "/path?query").
/// Only HTTPS is accepted.
pub fn split_https(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains('@') || host.contains(':') {
        return None;
    }
    Some((host, path))
}

pub const USER_AGENT: &str = concat!("Brim/", env!("CARGO_PKG_VERSION"));

pub fn lrclib_get_url(artist: &str, title: &str, album: &str, duration: f64) -> String {
    let mut u = format!(
        "https://lrclib.net/api/get?artist_name={}&track_name={}",
        encode(artist),
        encode(title)
    );
    if !album.is_empty() {
        u.push_str(&format!("&album_name={}", encode(album)));
    }
    if duration > 0.0 {
        u.push_str(&format!("&duration={}", duration.round() as u64));
    }
    u
}

pub fn lrclib_search_url(artist: &str, title: &str) -> String {
    format!(
        "https://lrclib.net/api/search?track_name={}&artist_name={}",
        encode(title),
        encode(artist)
    )
}

/// Pull the synced lyrics out of an LRCLIB reply: one object from /get, or
/// an array from /search (first entry that has synced lyrics).
pub fn lrclib_synced(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let pick = |o: &serde_json::Value| {
        o.get("syncedLyrics")
            .and_then(|s| s.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
    };
    match &v {
        serde_json::Value::Array(items) => items.iter().find_map(pick),
        o => pick(o),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding() {
        assert_eq!(encode("a b&c=d"), "a%20b%26c%3Dd");
        assert_eq!(encode("Amman"), "Amman");
        assert_eq!(encode("é"), "%C3%A9");
    }

    #[test]
    fn splitting() {
        assert_eq!(
            split_https("https://lrclib.net/api/get?x=1"),
            Some(("lrclib.net", "/api/get?x=1"))
        );
        assert_eq!(
            split_https("https://example.com"),
            Some(("example.com", "/"))
        );
        assert_eq!(split_https("http://example.com/"), None);
        assert_eq!(split_https("https://user@evil.com/"), None);
        assert_eq!(split_https("https://host:444/"), None);
    }

    #[test]
    fn lrclib_urls() {
        let u = lrclib_get_url("Test Artist", "Made Up", "", 200.4);
        assert_eq!(u, "https://lrclib.net/api/get?artist_name=Test%20Artist&track_name=Made%20Up&duration=200");
        assert!(lrclib_search_url("a", "b").starts_with("https://lrclib.net/api/search?"));
    }

    #[test]
    fn lrclib_replies() {
        assert_eq!(
            lrclib_synced(r#"{"syncedLyrics":"[00:01.00]placeholder"}"#).as_deref(),
            Some("[00:01.00]placeholder")
        );
        assert_eq!(
            lrclib_synced(r#"{"syncedLyrics":null,"plainLyrics":"x"}"#),
            None
        );
        assert_eq!(
            lrclib_synced(r#"[{"syncedLyrics":""},{"syncedLyrics":"[00:02.00]made up"}]"#)
                .as_deref(),
            Some("[00:02.00]made up")
        );
        assert_eq!(lrclib_synced("not json"), None);
    }
}
