//! The two optional web lookups, on their own thread: synced lyrics from
//! LRCLIB and weather from Open-Meteo. Both use WinHTTP, which ships with
//! Windows, so Brim needs no TLS library of its own and follows the system
//! proxy settings.
//!
//! Nothing here runs unless the user turns the feature on in settings.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::core::lyrics::{cache_key, clean_title, Lyrics};
use crate::core::net::{lrclib_get_url, lrclib_search_url, lrclib_synced, split_https, USER_AGENT};
use crate::core::weather::{
    forecast_url, geocode_url, parse_forecast, parse_place, Place, Weather,
};
use crate::win::util::{data_dir, log};

pub const WM_APP_LYRICS: u32 = 0x8000 + 12;
pub const WM_APP_WEATHER: u32 = 0x8000 + 13;

/// Lyrics for one song: `None` once we know there are none.
#[derive(Default, Clone)]
pub struct LyricsState {
    pub key: String,
    pub lyrics: Option<Arc<Lyrics>>,
    pub loading: bool,
}

pub enum Job {
    Lyrics {
        artist: String,
        title: String,
        album: String,
        length: f64,
    },
    Weather {
        city: String,
        fahrenheit: bool,
    },
    Quit,
}

#[derive(Clone)]
pub struct Web {
    tx: Sender<Job>,
    pub lyrics: Arc<Mutex<LyricsState>>,
    pub weather: Arc<Mutex<Option<Weather>>>,
}

impl Web {
    pub fn start(hwnd: HWND) -> Web {
        let (tx, rx) = channel();
        let w = Web {
            tx,
            lyrics: Arc::default(),
            weather: Arc::default(),
        };
        let (l, we) = (w.lyrics.clone(), w.weather.clone());
        let h = hwnd.0 as isize;
        std::thread::Builder::new()
            .name("brim-web".into())
            .spawn(move || run(rx, h, l, we))
            .ok();
        w
    }
    pub fn send(&self, j: Job) {
        let _ = self.tx.send(j);
    }
}

fn post(hwnd: isize, msg: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

fn lyrics_dir() -> std::path::PathBuf {
    data_dir().join("lyrics")
}

/// Look in the on-disk cache. `Some(None)` means "we already know there are none".
pub fn cached_lyrics(artist: &str, title: &str) -> Option<Option<Lyrics>> {
    let key = cache_key(artist, title);
    let dir = lyrics_dir();
    if let Ok(text) = std::fs::read_to_string(dir.join(format!("{key}.lrc"))) {
        let l = Lyrics::parse(&text);
        return Some(if l.is_empty() { None } else { Some(l) });
    }
    let none = dir.join(format!("{key}.none"));
    if let Ok(meta) = std::fs::metadata(&none) {
        // Ask again after a week; lyrics sites add songs over time.
        let fresh = meta
            .modified()
            .ok()
            .and_then(|m| m.elapsed().ok())
            .map(|e| e.as_secs() < 7 * 86_400)
            .unwrap_or(false);
        if fresh {
            return Some(None);
        }
    }
    None
}

/// Keep the cache to the 300 most recent songs.
fn prune_cache() {
    let Ok(rd) = std::fs::read_dir(lyrics_dir()) else {
        return;
    };
    let mut files: Vec<_> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if files.len() <= 300 {
        return;
    }
    files.sort();
    for (_, p) in files.iter().take(files.len() - 300) {
        let _ = std::fs::remove_file(p);
    }
}

fn run(
    rx: Receiver<Job>,
    hwnd: isize,
    lyrics: Arc<Mutex<LyricsState>>,
    weather: Arc<Mutex<Option<Weather>>>,
) {
    let session = Session::open();
    let mut place: Option<(String, Place)> = None;
    while let Ok(job) = rx.recv() {
        let Some(s) = &session else { continue };
        match job {
            Job::Quit => break,
            Job::Lyrics {
                artist,
                title,
                album,
                length,
            } => {
                let key = cache_key(&artist, &title);
                let clean = clean_title(&title, &artist);
                let mut text = s
                    .get(&lrclib_get_url(&artist, &clean, &album, length))
                    .and_then(|b| lrclib_synced(&b));
                if text.is_none() {
                    text = s
                        .get(&lrclib_search_url(&artist, &clean))
                        .and_then(|b| lrclib_synced(&b));
                }
                let parsed = text.as_deref().map(Lyrics::parse).filter(|l| !l.is_empty());
                let dir = lyrics_dir();
                let _ = std::fs::create_dir_all(&dir);
                match (&text, &parsed) {
                    (Some(t), Some(_)) => {
                        let _ = std::fs::write(dir.join(format!("{key}.lrc")), t);
                    }
                    _ => {
                        let _ = std::fs::write(dir.join(format!("{key}.none")), b"");
                    }
                }
                prune_cache();
                let mut st = lyrics.lock().unwrap_or_else(|e| e.into_inner());
                if st.key == key {
                    st.lyrics = parsed.map(Arc::new);
                    st.loading = false;
                    drop(st);
                    post(hwnd, WM_APP_LYRICS);
                }
            }
            Job::Weather { city, fahrenheit } => {
                if place.as_ref().map(|(c, _)| c != &city).unwrap_or(true) {
                    place = s
                        .get(&geocode_url(&city))
                        .and_then(|b| parse_place(&b))
                        .map(|p| (city.clone(), p));
                    if place.is_none() {
                        log(&format!("weather: no place found for \"{city}\""));
                    }
                }
                let w = place.as_ref().and_then(|(_, p)| {
                    s.get(&forecast_url(p, fahrenheit))
                        .and_then(|b| parse_forecast(&b, &p.name, fahrenheit))
                });
                *weather.lock().unwrap_or_else(|e| e.into_inner()) = w;
                post(hwnd, WM_APP_WEATHER);
            }
        }
    }
}

/// One WinHTTP session, reused for every request (keeps connections warm).
struct Session(*mut core::ffi::c_void);

impl Session {
    fn open() -> Option<Session> {
        unsafe {
            let ua = HSTRING::from(USER_AGENT);
            let h = WinHttpOpen(
                &ua,
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if h.is_null() {
                log("web: WinHttpOpen failed");
                return None;
            }
            // Resolve, connect, send, receive: never let a slow server hang the worker.
            let _ = WinHttpSetTimeouts(h, 5000, 5000, 5000, 8000);
            Some(Session(h))
        }
    }

    /// GET an https URL. Returns the body for a 200 reply, None otherwise.
    fn get(&self, url: &str) -> Option<String> {
        let (host, path) = split_https(url)?;
        unsafe {
            let host = HSTRING::from(host);
            let path = HSTRING::from(path);
            let conn = WinHttpConnect(self.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0);
            if conn.is_null() {
                return None;
            }
            let req = WinHttpOpenRequest(
                conn,
                w!("GET"),
                &path,
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            let result = (|| {
                if req.is_null() {
                    return None;
                }
                WinHttpSendRequest(req, None, None, 0, 0, 0).ok()?;
                WinHttpReceiveResponse(req, std::ptr::null_mut()).ok()?;
                let mut status = 0u32;
                let mut len = 4u32;
                WinHttpQueryHeaders(
                    req,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    PCWSTR::null(),
                    Some(&mut status as *mut u32 as *mut _),
                    &mut len,
                    std::ptr::null_mut(),
                )
                .ok()?;
                if status != 200 {
                    return None;
                }
                let mut body = Vec::new();
                loop {
                    let mut avail = 0u32;
                    WinHttpQueryDataAvailable(req, &mut avail).ok()?;
                    if avail == 0 {
                        break;
                    }
                    let start = body.len();
                    body.resize(start + avail as usize, 0u8);
                    let mut read = 0u32;
                    WinHttpReadData(req, body[start..].as_mut_ptr() as *mut _, avail, &mut read)
                        .ok()?;
                    body.truncate(start + read as usize);
                    if body.len() > 2 * 1024 * 1024 {
                        return None; // far bigger than any reply we expect
                    }
                }
                String::from_utf8(body).ok()
            })();
            if !req.is_null() {
                let _ = WinHttpCloseHandle(req);
            }
            let _ = WinHttpCloseHandle(conn);
            result
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
