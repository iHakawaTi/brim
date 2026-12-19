//! A background thread for the Windows Runtime APIs: media sessions (what's
//! playing, play/pause, seek, cover art) and the Wi-Fi/Bluetooth radios.
//!
//! These calls are asynchronous and can block, so they never run on the UI
//! thread. The worker keeps a snapshot in a mutex and posts a message to the
//! UI window whenever it changes; the UI only ever reads the snapshot.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_MEDIA: u32 = 0x8000 + 10;
pub const WM_APP_RADIO: u32 = 0x8000 + 11;

#[derive(Debug, Clone, Default)]
pub struct Media {
    pub present: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    /// Bumped when the cover changes so the UI knows to decode it again.
    pub art_version: u64,
    pub art: Option<Arc<Vec<u8>>>,
    /// Position in seconds when last reported, its time (FILETIME ticks), and length.
    pub position: f64,
    pub position_at: i64,
    pub length: f64,
    pub can_seek: bool,
}

impl Media {
    /// Position now, moving forward while playing.
    pub fn position_now(&self, now_filetime: i64) -> f64 {
        let mut p = self.position;
        if self.playing && self.position_at > 0 {
            p += (now_filetime - self.position_at).max(0) as f64 / 1e7;
        }
        if self.length > 0.0 {
            p.clamp(0.0, self.length)
        } else {
            p.max(0.0)
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

pub enum Cmd {
    Refresh,
    RefreshArt,
    PlayPause,
    Next,
    Prev,
    Seek(f64),
    RadiosRefresh,
    ToggleRadio(bool /* wifi? */),
    Quit,
}

#[derive(Clone)]
pub struct Worker {
    tx: Sender<Cmd>,
    pub media: Arc<Mutex<Media>>,
    pub radios: Arc<Mutex<Radios>>,
}

impl Worker {
    pub fn start(hwnd: HWND) -> Worker {
        let (tx, rx) = channel();
        let media = Arc::new(Mutex::new(Media::default()));
        let radios = Arc::new(Mutex::new(Radios::default()));
        let w = Worker {
            tx: tx.clone(),
            media: media.clone(),
            radios: radios.clone(),
        };
        let hwnd_raw = hwnd.0 as isize;
        std::thread::Builder::new()
            .name("brim-winrt".into())
            .spawn(move || run(rx, tx, hwnd_raw, media, radios))
            .ok();
        w
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

fn post(hwnd: isize, msg: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

fn run(
    rx: Receiver<Cmd>,
    tx: Sender<Cmd>,
    hwnd: isize,
    media: Arc<Mutex<Media>>,
    radios: Arc<Mutex<Radios>>,
) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
    let mut session: Option<Session> = None;
    let mut session_tokens: Vec<i64> = Vec::new();

    if let Some(m) = &manager {
        let t = tx.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Cmd::Refresh);
            Ok(())
        }));
    }
    let _ = tx.send(Cmd::Refresh);

    let mut last_art_key = String::new();

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Quit => break,
            Cmd::Refresh | Cmd::RefreshArt => {
                let current = manager.as_ref().and_then(|m| m.GetCurrentSession().ok());
                // Re-subscribe when the session object changes.
                let changed = match (&session, &current) {
                    (Some(a), Some(b)) => {
                        a.SourceAppUserModelId().ok() != b.SourceAppUserModelId().ok()
                    }
                    (None, None) => false,
                    _ => true,
                };
                if changed {
                    if let Some(old) = &session {
                        for (i, tok) in session_tokens.drain(..).enumerate() {
                            let _ = match i {
                                0 => old.RemoveMediaPropertiesChanged(tok),
                                1 => old.RemovePlaybackInfoChanged(tok),
                                _ => old.RemoveTimelinePropertiesChanged(tok),
                            };
                        }
                    }
                    session_tokens.clear();
                    if let Some(s) = &current {
                        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
                        if let Ok(t) =
                            s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                let _ = a.send(Cmd::RefreshArt);
                                Ok(())
                            }))
                        {
                            session_tokens.push(t);
                        }
                        if let Ok(t) =
                            s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                                let _ = b.send(Cmd::Refresh);
                                Ok(())
                            }))
                        {
                            session_tokens.push(t);
                        }
                        if let Ok(t) =
                            s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                                let _ = c.send(Cmd::Refresh);
                                Ok(())
                            }))
                        {
                            session_tokens.push(t);
                        }
                    }
                    session = current;
                }
                let snapshot = read_session(
                    session.as_ref(),
                    &mut last_art_key,
                    matches!(cmd, Cmd::RefreshArt) || changed,
                );
                {
                    let mut m = media.lock().unwrap_or_else(|e| e.into_inner());
                    let art_version = m.art_version;
                    let art = m.art.clone();
                    *m = snapshot.0;
                    match snapshot.1 {
                        ArtUpdate::Keep => {
                            m.art = art;
                            m.art_version = art_version;
                        }
                        ArtUpdate::Set(bytes) => {
                            m.art = bytes.map(Arc::new);
                            m.art_version = art_version + 1;
                        }
                    }
                }
                post(hwnd, WM_APP_MEDIA);
            }
            Cmd::PlayPause | Cmd::Next | Cmd::Prev | Cmd::Seek(_) => {
                if let Some(s) = &session {
                    let r = match cmd {
                        Cmd::PlayPause => s.TryTogglePlayPauseAsync(),
                        Cmd::Next => s.TrySkipNextAsync(),
                        Cmd::Prev => s.TrySkipPreviousAsync(),
                        Cmd::Seek(secs) => s.TryChangePlaybackPositionAsync((secs * 1e7) as i64),
                        _ => unreachable!(),
                    };
                    let _ = r.and_then(|op| op.get());
                }
            }
            Cmd::RadiosRefresh | Cmd::ToggleRadio(_) => {
                let _ = Radio::RequestAccessAsync().and_then(|op| op.get());
                if let Ok(list) = Radio::GetRadiosAsync().and_then(|op| op.get()) {
                    let mut state = Radios::default();
                    let n = list.Size().unwrap_or(0);
                    for i in 0..n {
                        let Ok(r) = list.GetAt(i) else { continue };
                        let kind = r.Kind().ok();
                        let is_wifi = kind == Some(RadioKind::WiFi);
                        let is_bt = kind == Some(RadioKind::Bluetooth);
                        if !is_wifi && !is_bt {
                            continue;
                        }
                        let mut on = r.State().ok() == Some(RadioState::On);
                        if let Cmd::ToggleRadio(want_wifi) = cmd {
                            if want_wifi == is_wifi {
                                let next = if on { RadioState::Off } else { RadioState::On };
                                if r.SetStateAsync(next).and_then(|op| op.get()).is_ok() {
                                    on = r.State().ok() == Some(RadioState::On);
                                }
                            }
                        }
                        if is_wifi {
                            state.wifi = Some(on);
                        } else {
                            state.bluetooth = Some(on);
                        }
                    }
                    *radios.lock().unwrap_or_else(|e| e.into_inner()) = state;
                }
                post(hwnd, WM_APP_RADIO);
            }
        }
    }
}

enum ArtUpdate {
    Keep,
    Set(Option<Vec<u8>>),
}

fn read_session(
    s: Option<&Session>,
    last_art_key: &mut String,
    want_art: bool,
) -> (Media, ArtUpdate) {
    let Some(s) = s else {
        last_art_key.clear();
        return (Media::default(), ArtUpdate::Set(None));
    };
    let mut m = Media {
        present: true,
        ..Default::default()
    };
    m.app = crate::core::fmt::app_name(
        &s.SourceAppUserModelId()
            .map(|h| h.to_string())
            .unwrap_or_default(),
    );
    if let Ok(info) = s.GetPlaybackInfo() {
        m.playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        m.can_seek = info
            .Controls()
            .and_then(|c| c.IsPlaybackPositionEnabled())
            .unwrap_or(false);
    }
    if let Ok(t) = s.GetTimelineProperties() {
        m.position = t.Position().map(|p| p.Duration as f64 / 1e7).unwrap_or(0.0);
        m.length = t.EndTime().map(|p| p.Duration as f64 / 1e7).unwrap_or(0.0);
        m.position_at = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
    }
    let mut art = ArtUpdate::Keep;
    if let Ok(props) = s.TryGetMediaPropertiesAsync().and_then(|op| op.get()) {
        m.title = props.Title().map(|h| h.to_string()).unwrap_or_default();
        m.artist = props.Artist().map(|h| h.to_string()).unwrap_or_default();
        m.album = props
            .AlbumTitle()
            .map(|h| h.to_string())
            .unwrap_or_default();
        let key = format!("{}\u{1}{}\u{1}{}", m.title, m.artist, m.album);
        if want_art || key != *last_art_key {
            *last_art_key = key;
            art = ArtUpdate::Set(read_thumbnail(&props));
        }
    }
    (m, art)
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let r = props.Thumbnail().ok()?;
    let stream = r.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 16 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    let n = reader.LoadAsync(size as u32).ok()?.get().ok()?;
    let mut buf = vec![0u8; n as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}
