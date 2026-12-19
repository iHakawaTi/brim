//! The app: windows, the open/close state machine, input and rendering.
//!
//! Three kinds of window:
//! - a hidden host window: tray icon, shortcut, timers, worker messages;
//! - one invisible "strip" per monitor along the top edge, to sense hover;
//! - the island: the pill when resting, the panel when open. One window and
//!   one GPU surface for both, so the panel grows out of the pill.
//!
//! Nothing is drawn unless something is moving or changed, and the message
//! loop sleeps in GetMessage the rest of the time.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap, ID2D1Brush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{
    FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, RevokeDragDrop};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::core::anim::{Fade, Spring};
use crate::core::config::{quote, set_key, Config, Island, Look, Screen, Units, DEFAULT_FILE};
use crate::core::hotkey::Hotkey;
use crate::core::layout::{self, Rect};
use crate::core::lyrics::cache_key;
use crate::core::shelf::{Item, Shelf};
use crate::core::theme::{parse_hex, Palette, Rgba};
use crate::core::timer::Countdown;
use crate::core::weather::Weather;
use crate::win::draw::{self, AnimKey, Anims, Fonts, Hit, Opt, Painter};
use crate::win::gfx::{Device, Shared, Surface};
use crate::win::mixer::{self, AppVolume};
use crate::win::pages::{self, View};
use crate::win::shelf::{
    self as shelf_ole, DropTarget, WM_APP_SHELF_DROP, WM_APP_SHELF_HOVER, WM_APP_SHELF_LEAVE,
};
use crate::win::sys::{self, Stats, Volume};
use crate::win::tray;
use crate::win::util::{data_dir, hiword, log, loword, now_ms, now_secs};
use crate::win::web::{self, Job, LyricsState, Web, WM_APP_LYRICS, WM_APP_WEATHER};
use crate::win::winrt::{Cmd, Media, Radios, Worker, WM_APP_MEDIA, WM_APP_RADIO};

// Defined in Win32 Controls; declared here so we don't pull in that whole module.
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_APP_CONFIG: u32 = 0x8000 + 20;
const WM_APP_FOREGROUND: u32 = 0x8000 + 21;
const WM_APP_SHOW: u32 = 0x8000 + 22;

const T_OPEN: usize = 1;
const T_CLOSE: usize = 2;
const T_TICK: usize = 3;
const T_RELEASE: usize = 4;
const T_WATCH: usize = 5;
const T_LYRIC: usize = 6;
const T_CARET: usize = 7;
const T_COPIED: usize = 8;
const T_TIP: usize = 9;
/// How long the mouse rests on a button before its tip shows.
const TIP_DELAY_MS: u32 = 450;

const HOTKEY_ID: i32 = 1;
const HOLD_SECS: f32 = 0.9;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Hidden,
    Pill,
    Panel,
}

struct App {
    cfg: Config,
    host: HWND,
    island: HWND,
    strips: Vec<(HWND, HMONITOR)>,
    taskbar_created: u32,

    shared: Shared,
    device: Option<Device>,
    surface: Option<Surface>,
    fonts: Fonts,
    art: Option<ID2D1Bitmap>,
    art_version: u64,
    album_color: Option<Rgba>,
    pal: Palette,

    worker: Worker,
    media: Media,
    radios: Radios,
    stats: Stats,
    volume: Option<Volume>,
    volume_state: Option<(f32, bool)>,

    shown: Shown,
    open: Spring,
    page: u8,
    page_fade: Fade,
    via_key: bool,
    open_monitor: HMONITOR,
    pending_monitor: Option<HMONITOR>,
    scale: f32,

    hits: Vec<(Rect, Hit)>,
    hovered: Option<Hit>,
    pressed: Option<Hit>,
    dragging: Option<Hit>,
    hold: Option<(Hit, f64)>,
    tracking: bool,

    keep_awake: bool,
    timer: Countdown,
    flash_until: u64,
    fullscreen: bool,

    web: Web,
    lyrics: LyricsState,
    show_lyrics: bool,
    lyric_scroll: Spring,
    weather: Option<Weather>,
    weather_at: u64,
    weather_key: String,
    apps: Vec<AppVolume>,
    autostart: bool,
    editing: Option<String>,
    caret_on: bool,

    tip: Fade,

    shelf: Shelf,
    shelf_drag: bool,
    copied: Option<(u8, u64)>,
    press_pos: (f32, f32),

    anims: Anims,
    prev_art: Option<ID2D1Bitmap>,
    art_fade: Fade,
    page_dir: f32,

    dirty: bool,
    last_frame: f64,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app unless it's already borrowed (a re-entrant message
/// sent while we're inside a call); those fall through to DefWindowProc.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| {
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

enum After {
    Nothing,
    TrayMenu,
    /// Drag a shelf item out; OLE runs its own loop, so outside the borrow.
    DragOut(usize),
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // OLE (not just COM): drag and drop and the clipboard need it.
        let _ = OleInitialize(None);

        // One Brim at a time: a second launch just opens the first one's panel.
        let _mutex = CreateMutexW(None, true, w!("Local\\Brim.Island"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(w!("BrimHost"), PCWSTR::null()) {
                let _ = PostMessageW(Some(h), WM_APP_SHOW, WPARAM(0), LPARAM(0));
            }
            return;
        }

        let (cfg, problems) = load_config();
        for p in &problems {
            log(p);
        }

        let inst = GetModuleHandleW(None).unwrap_or_default();
        for (name, cursor) in [
            (w!("BrimHost"), false),
            (w!("BrimIsland"), true),
            (w!("BrimStrip"), true),
        ] {
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wndproc),
                hInstance: inst.into(),
                lpszClassName: name,
                hCursor: if cursor {
                    LoadCursorW(None, IDC_ARROW).unwrap_or_default()
                } else {
                    HCURSOR::default()
                },
                ..Default::default()
            };
            RegisterClassExW(&wc);
        }

        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("BrimHost"),
            w!("Brim"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .unwrap_or_default();
        let island = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            w!("BrimIsland"),
            w!("Brim"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .unwrap_or_default();

        let shared = match Shared::new() {
            Ok(s) => s,
            Err(e) => {
                log(&format!("could not start DirectWrite/WIC: {e}"));
                return;
            }
        };

        let worker = Worker::start(host);
        let web = Web::start(host);
        let pal = palette(&cfg, None);
        let page = pages::page_index(&cfg.start_page);
        let app = App {
            cfg,
            host,
            island,
            strips: Vec::new(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            shared,
            device: None,
            surface: None,
            fonts: Fonts::default(),
            art: None,
            art_version: 0,
            album_color: None,
            pal,
            worker,
            media: Media::default(),
            radios: Radios::default(),
            stats: Stats::new(),
            volume: None,
            volume_state: None,
            shown: Shown::Hidden,
            // Nearly critically damped: quick, with no bounce.
            open: Spring::new(0.0, 420.0, 0.96),
            page,
            page_fade: Fade {
                value: 1.0,
                target: 1.0,
            },
            via_key: false,
            open_monitor: HMONITOR::default(),
            pending_monitor: None,
            scale: 1.0,
            hits: Vec::new(),
            hovered: None,
            pressed: None,
            dragging: None,
            hold: None,
            tracking: false,
            keep_awake: false,
            timer: Countdown::default(),
            flash_until: 0,
            fullscreen: false,
            web,
            lyrics: LyricsState::default(),
            show_lyrics: true,
            lyric_scroll: Spring::new(0.0, 220.0, 1.0),
            weather: None,
            weather_at: 0,
            weather_key: String::new(),
            apps: Vec::new(),
            autostart: sys::autostart_enabled(),
            editing: None,
            caret_on: true,
            tip: Fade {
                value: 0.0,
                target: 0.0,
            },
            shelf: Shelf::default(),
            shelf_drag: false,
            copied: None,
            press_pos: (0.0, 0.0),
            anims: HashMap::new(),
            prev_art: None,
            art_fade: Fade {
                value: 1.0,
                target: 1.0,
            },
            page_dir: 1.0,
            dirty: false,
            last_frame: now_secs(),
        };
        APP.with(|c| *c.borrow_mut() = Some(app));

        DropTarget::register(island, host);
        with_app(|a| {
            if a.cfg.shelf_keep {
                a.shelf = Shelf::load(&std::fs::read_to_string(shelf_path()).unwrap_or_default());
            }
            tray::add(a.host);
            a.register_hotkey();
            a.build_strips();
            a.worker.send(Cmd::RadiosRefresh);
            a.stats.sample();
            sys::efficiency_mode(true);
        });
        watch_config(host);
        let _hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut msg = MSG::default();
        loop {
            let busy = with_app(|a| a.wants_frame()).unwrap_or(false);
            if busy {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return shutdown();
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                with_app(|a| a.render());
                if with_app(|a| a.animating()).unwrap_or(false) {
                    // Wait for the next composition: frames match the display, no busy loop.
                    let _ = DwmFlush();
                }
            } else {
                let r = GetMessageW(&mut msg, None, 0, 0);
                if r.0 <= 0 {
                    return shutdown();
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

fn shutdown() {
    with_app(|a| {
        tray::remove(a.host);
        if a.keep_awake {
            sys::keep_awake(false);
        }
        a.worker.send(Cmd::Quit);
        a.web.send(Job::Quit);
        for (h, _) in &a.strips {
            unsafe {
                let _ = RevokeDragDrop(*h);
            }
        }
        unsafe {
            let _ = RevokeDragDrop(a.island);
        }
    });
    // Everything worth keeping is already on disk (settings and the shelf are
    // written as they change). End the process right here so a worker that is
    // still waiting on a media app or the network can't keep Brim alive.
    unsafe {
        let _ = windows::Win32::System::Threading::TerminateProcess(
            windows::Win32::System::Threading::GetCurrentProcess(),
            0,
        );
    }
}

fn shelf_path() -> std::path::PathBuf {
    data_dir().join("shelf.txt")
}

fn config_path() -> std::path::PathBuf {
    data_dir().join("config.toml")
}

fn load_config() -> (Config, Vec<String>) {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => Config::from_toml(&text),
        Err(_) => {
            let _ = std::fs::create_dir_all(data_dir());
            let _ = std::fs::write(&path, DEFAULT_FILE);
            (Config::default(), Vec::new())
        }
    }
}

fn palette(cfg: &Config, album: Option<Rgba>) -> Palette {
    let accent = parse_hex(&cfg.accent).unwrap_or(Rgba::rgb(0x5E, 0xEA, 0xD4));
    Palette::build(cfg.look, accent, album)
}

/// Posts a message whenever config.toml is saved.
fn watch_config(host: HWND) {
    let dir = data_dir();
    let host = host.0 as isize;
    std::thread::Builder::new()
        .name("brim-config".into())
        .spawn(move || unsafe {
            let path = windows::core::HSTRING::from(dir.as_os_str());
            let Ok(h) = FindFirstChangeNotificationW(&path, false, FILE_NOTIFY_CHANGE_LAST_WRITE)
            else {
                return;
            };
            loop {
                if WaitForSingleObject(h, INFINITE) != WAIT_OBJECT_0 {
                    break;
                }
                // Editors often write in several steps; let them finish.
                std::thread::sleep(std::time::Duration::from_millis(150));
                let _ = PostMessageW(
                    Some(HWND(host as *mut _)),
                    WM_APP_CONFIG,
                    WPARAM(0),
                    LPARAM(0),
                );
                if FindNextChangeNotification(h).is_err() {
                    break;
                }
            }
        })
        .ok();
}

unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if let Some(host) = with_app(|a| a.host) {
        unsafe {
            let _ = PostMessageW(Some(host), WM_APP_FOREGROUND, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match with_app(|a| a.handle(hwnd, msg, wp, lp)) {
        Some((Some(r), After::Nothing)) => r,
        Some((r, After::TrayMenu)) => {
            // The menu runs its own message loop, so show it outside the borrow.
            if let Some(host) = with_app(|a| a.host) {
                let cmd = tray::menu(host, sys::autostart_enabled());
                with_app(|a| a.tray_command(cmd));
            }
            r.unwrap_or(LRESULT(0))
        }
        Some((r, After::DragOut(i))) => {
            let item = with_app(|a| a.shelf.items.get(i).cloned()).flatten();
            if let Some(item) = item {
                shelf_ole::drag_out(&item);
            }
            with_app(|a| a.after_drag());
            r.unwrap_or(LRESULT(0))
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn monitor_info(m: HMONITOR) -> (RECT, f32) {
    unsafe {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(m, &mut mi);
        let (mut x, mut y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (mi.rcMonitor, x as f32 / 96.0)
    }
}

fn primary_monitor() -> HMONITOR {
    unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
}

fn cursor_monitor() -> HMONITOR {
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY)
    }
}

fn local_time() -> (u32, u32, u32, u32, u32) {
    let t = unsafe { GetLocalTime() };
    (
        t.wDayOfWeek as u32,
        t.wMonth as u32,
        t.wDay as u32,
        t.wHour as u32,
        t.wMinute as u32,
    )
}

fn set_timer(hwnd: HWND, id: usize, ms: u32) {
    unsafe {
        SetTimer(Some(hwnd), id, ms.max(1), None);
    }
}

/// A timer Windows may batch with others' wake-ups (saves power).
fn set_lazy_timer(hwnd: HWND, id: usize, ms: u32, tolerance: u32) {
    unsafe {
        SetCoalescableTimer(Some(hwnd), id, ms, None, tolerance);
    }
}

fn kill_timer(hwnd: HWND, id: usize) {
    unsafe {
        let _ = KillTimer(Some(hwnd), id);
    }
}

impl App {
    // ---------- state ----------

    fn wants_frame(&self) -> bool {
        self.surface.is_some() && (self.dirty || self.animating())
    }

    fn animating(&self) -> bool {
        !self.open.is_settled()
            || (self.page_fade.value - self.page_fade.target).abs() > 0.002
            || self.hold.is_some()
            || (self.art_fade.value - self.art_fade.target).abs() > 0.002
            || (self.shown == Shown::Panel && !self.lyric_scroll.is_settled())
            || (self.tip.value - self.tip.target).abs() > 0.002
            || self
                .anims
                .values()
                .any(|f| (f.value - f.target).abs() > 0.002)
    }

    /// Point a small animation at a new value (instantly when motion is reduced).
    fn animate(&mut self, key: AnimKey, target: f32) {
        let reduce = self.cfg.reduce_motion;
        let f = self.anims.entry(key).or_insert(Fade {
            value: 0.0,
            target: 0.0,
        });
        f.target = target;
        if reduce {
            f.value = target;
        }
    }

    fn set_hovered(&mut self, h: Option<Hit>) {
        if h == self.hovered {
            return;
        }
        if let Some(old) = self.hovered {
            self.animate(AnimKey::Hover(old), 0.0);
        }
        if let Some(new) = h {
            self.animate(AnimKey::Hover(new), 1.0);
        }
        self.hovered = h;
        // Tips wait for the mouse to settle, then fade in.
        self.tip = Fade {
            value: 0.0,
            target: 0.0,
        };
        if h.is_some() && self.shown == Shown::Panel {
            set_timer(self.host, T_TIP, TIP_DELAY_MS);
        } else {
            kill_timer(self.host, T_TIP);
        }
        self.last_frame = now_secs();
        self.invalidate();
    }

    fn invalidate(&mut self) {
        self.dirty = true;
    }

    fn pill_wanted(&self) -> bool {
        if self.fullscreen && self.cfg.hide_on_fullscreen {
            return false;
        }
        let flashing = now_ms() < self.flash_until;
        match self.cfg.island {
            Island::Off => false,
            Island::Always => true,
            Island::Media => {
                (self.media.present && self.media.playing) || self.timer.is_active() || flashing
            }
        }
    }

    fn ensure_device(&mut self) -> bool {
        kill_timer(self.host, T_RELEASE);
        if self.device.is_none() {
            match Device::new() {
                Ok(d) => self.device = Some(d),
                Err(e) => {
                    log(&format!("graphics device failed: {e}"));
                    return false;
                }
            }
        }
        true
    }

    fn drop_gpu(&mut self) {
        self.surface = None;
        self.art = None;
        self.art_version = 0; // decode again next time
        if let Some(d) = self.device.take() {
            d.trim();
        }
    }

    /// Place the island window at the top center of `mon`, at `size` DIPs.
    fn place_island(&mut self, mon: HMONITOR, size: (f32, f32)) -> bool {
        let (r, scale) = monitor_info(mon);
        self.scale = scale;
        let (w, h) = (
            (size.0 * scale).round() as i32,
            (size.1 * scale).round() as i32,
        );
        let x = r.left + ((r.right - r.left) - w) / 2;
        unsafe {
            let _ = SetWindowPos(
                self.island,
                Some(HWND_TOPMOST),
                x,
                r.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        if !self.ensure_device() {
            return false;
        }
        let dpi = 96.0 * scale;
        if let Some(s) = &mut self.surface {
            if s.resize(w as u32, h as u32, dpi).is_err() {
                self.surface = None;
            }
        }
        if self.surface.is_none() {
            let created = Surface::new(
                self.device.as_ref().unwrap(),
                self.island,
                w as u32,
                h as u32,
                dpi,
            );
            match created {
                Ok(s) => self.surface = Some(s),
                Err(e) => {
                    log(&format!("surface failed: {e}"));
                    self.drop_gpu();
                    return false;
                }
            }
        }
        self.invalidate();
        true
    }

    fn hide_island(&mut self) {
        unsafe {
            let _ = ShowWindow(self.island, SW_HIDE);
        }
        kill_timer(self.host, T_WATCH);
        self.shown = Shown::Hidden;
        self.surface = None;
        set_timer(self.host, T_RELEASE, self.cfg.release_gpu_after_sec * 1000);
        sys::efficiency_mode(true);
    }

    /// Show, hide or keep the pill to match what's going on. Only acts while
    /// the panel is closed.
    fn sync_pill(&mut self) {
        if self.shown == Shown::Panel {
            return;
        }
        let want = self.pill_wanted();
        match (self.shown, want) {
            (Shown::Hidden, true) => {
                if self.place_island(primary_monitor(), layout::pill_window_size()) {
                    self.shown = Shown::Pill;
                    self.open.snap(0.0);
                    // Look again now and then for a video going fullscreen (no event for that).
                    set_lazy_timer(self.host, T_WATCH, 4000, 1000);
                }
            }
            (Shown::Pill, false) => self.hide_island(),
            (Shown::Pill, true) => self.invalidate(),
            _ => {}
        }
        self.sync_tick();
    }

    /// The one-second tick runs only while it has something to show.
    fn sync_tick(&self) {
        let need = self.shown == Shown::Panel
            || (self.shown == Shown::Pill
                && (self.timer.is_active()
                    || self.flash_until != 0
                    || self.cfg.island == Island::Always));
        if need {
            set_lazy_timer(self.host, T_TICK, 1000, 50);
        } else {
            kill_timer(self.host, T_TICK);
        }
    }

    fn open_panel(&mut self, via_key: bool, mon: Option<HMONITOR>) {
        kill_timer(self.host, T_CLOSE);
        kill_timer(self.host, T_OPEN);
        if !via_key && self.cfg.hide_on_fullscreen && sys::fullscreen_app_active() {
            return;
        }
        let mon = mon.unwrap_or_else(|| match self.cfg.screen {
            Screen::Mouse => cursor_monitor(),
            Screen::Primary => primary_monitor(),
        });
        if self.shown != Shown::Panel || mon != self.open_monitor {
            let size = layout::open_window_size(self.cfg.panel_width, self.cfg.panel_height);
            if !self.place_island(mon, size) {
                return;
            }
            if self.shown == Shown::Hidden {
                self.open.snap(0.0);
            }
            if self.shown != Shown::Panel {
                // Fresh numbers right away, not a second later.
                self.volume = Some(Volume::open());
                self.volume_state = self.volume.as_ref().and_then(|v| v.get());
                self.stats.sample();
                self.worker.send(Cmd::RadiosRefresh);
                self.page = pages::page_index(&self.cfg.start_page);
                self.maybe_fetch_weather();
                self.on_page_shown();
                self.page_fade = Fade {
                    value: 1.0,
                    target: 1.0,
                };
            }
            self.shown = Shown::Panel;
            self.open_monitor = mon;
            sys::efficiency_mode(false);
        }
        self.open.set_target(1.0);
        if self.cfg.reduce_motion {
            self.open.snap(1.0);
        }
        self.last_frame = now_secs();
        self.via_key = via_key;
        if via_key {
            self.set_activatable(true);
            unsafe {
                let _ = SetForegroundWindow(self.island);
                let _ = SetFocus(Some(self.island));
            }
        }
        self.sync_tick();
        self.invalidate();
    }

    fn close_panel(&mut self) {
        if self.shown != Shown::Panel {
            return;
        }
        kill_timer(self.host, T_CLOSE);
        self.open.set_target(0.0);
        if self.cfg.reduce_motion {
            self.open.snap(0.0);
        }
        self.hold = None;
        if self.dragging.take().is_some() {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        self.pressed = None;
        self.commit_edit(true);
        if self.via_key {
            self.via_key = false;
            self.set_activatable(false);
        }
        self.last_frame = now_secs();
        self.invalidate();
    }

    /// Called once the close animation has settled.
    fn finish_close(&mut self) {
        self.shown = Shown::Hidden;
        self.volume = None;
        self.hovered = None;
        self.apps.clear();
        self.anims.retain(|k, _| matches!(k, AnimKey::Switch(_)));
        kill_timer(self.host, T_LYRIC);
        if self.pill_wanted() {
            // Shrink to the pill (and move back to the main screen if needed).
            self.sync_pill();
        } else {
            self.hide_island();
        }
        self.sync_tick();
    }

    fn set_activatable(&self, on: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.island, GWL_EXSTYLE);
            let na = WS_EX_NOACTIVATE.0 as isize;
            let next = if on { ex & !na } else { ex | na };
            SetWindowLongPtrW(self.island, GWL_EXSTYLE, next);
        }
    }

    fn register_hotkey(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.host), HOTKEY_ID);
        }
        if self.cfg.hotkey.eq_ignore_ascii_case("off") {
            return;
        }
        if let Ok(h) = Hotkey::parse(&self.cfg.hotkey) {
            let ok = unsafe {
                RegisterHotKey(
                    Some(self.host),
                    HOTKEY_ID,
                    HOT_KEY_MODIFIERS(h.modifiers) | MOD_NOREPEAT,
                    h.vk,
                )
            };
            if ok.is_err() {
                log(&format!(
                    "{} is taken by another app; pick another hotkey in config.toml",
                    self.cfg.hotkey
                ));
            }
        }
    }

    /// One thin hover strip at the top of each monitor (or only the main one).
    fn build_strips(&mut self) {
        for (h, _) in self.strips.drain(..) {
            unsafe {
                let _ = RevokeDragDrop(h);
                let _ = DestroyWindow(h);
            }
        }
        let mut monitors: Vec<HMONITOR> = Vec::new();
        unsafe extern "system" fn collect(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
            let v = unsafe { &mut *(lp.0 as *mut Vec<HMONITOR>) };
            v.push(m);
            TRUE
        }
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(collect),
                LPARAM(&mut monitors as *mut _ as isize),
            );
        }
        if self.cfg.screen == Screen::Primary || monitors.is_empty() {
            monitors = vec![primary_monitor()];
        }
        let inst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        for m in monitors {
            let (r, scale) = monitor_info(m);
            let w = (self.cfg.hover_width * scale).round() as i32;
            let h = (2.0 * scale).round().max(2.0) as i32;
            let x = r.left + ((r.right - r.left) - w) / 2;
            let created = unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                    w!("BrimStrip"),
                    w!(""),
                    WS_POPUP,
                    x,
                    r.top,
                    w,
                    h,
                    None,
                    None,
                    Some(inst.into()),
                    None,
                )
            };
            if let Ok(hwnd) = created {
                unsafe {
                    // Alpha 1 of 255: invisible, but still receives the mouse.
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                DropTarget::register(hwnd, self.host);
                self.strips.push((hwnd, m));
            }
        }
    }

    fn reload_config(&mut self) {
        let (cfg, problems) = load_config();
        for p in &problems {
            log(p);
        }
        self.apply_config(cfg);
    }

    // ---------- input ----------

    fn to_dip(&self, lp: LPARAM) -> (f32, f32) {
        let s = self.scale.max(0.5);
        (
            loword(lp.0 as usize) as f32 / s,
            hiword(lp.0 as usize) as f32 / s,
        )
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, h)| *h)
    }

    fn hit_rect(&self, h: Hit) -> Option<Rect> {
        self.hits
            .iter()
            .rev()
            .find(|(_, k)| *k == h)
            .map(|(r, _)| *r)
    }

    fn track_leave(&mut self, hwnd: HWND) {
        unsafe {
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut t);
        }
    }

    fn drag_to(&mut self, h: Hit, x: f32) {
        let Some(r) = self.hit_rect(h) else { return };
        let v = layout::slider_value(r, x);
        match h {
            Hit::Volume => {
                if let Some(vol) = &self.volume {
                    vol.set(v);
                    self.volume_state = vol.get();
                }
            }
            Hit::AppVolume(i) => {
                if let Some(a) = self.apps.get_mut(i as usize) {
                    a.set(v);
                    a.refresh();
                }
            }
            Hit::Seek if self.media.length > 0.0 => {
                let secs = v as f64 * self.media.length;
                self.media.position = secs;
                self.media.position_at = sys::filetime_now();
                self.worker.send(Cmd::Seek(secs));
            }
            _ => {}
        }
        self.invalidate();
    }

    fn activate(&mut self, h: Hit) {
        match h {
            Hit::Page(i) => self.set_page(i),
            Hit::Cover => self.set_page(1),
            Hit::PlayPause => {
                let now = sys::filetime_now();
                self.media.position = self.media.position_now(now);
                self.media.position_at = now;
                self.media.playing = !self.media.playing;
                self.worker.send(Cmd::PlayPause);
            }
            Hit::Next => self.worker.send(Cmd::Next),
            Hit::Prev => self.worker.send(Cmd::Prev),
            Hit::Mute => {
                if let Some(v) = &self.volume {
                    v.toggle_mute();
                    self.volume_state = v.get();
                }
            }
            Hit::Wifi | Hit::Bluetooth => {
                let wifi = h == Hit::Wifi;
                let slot = if wifi {
                    &mut self.radios.wifi
                } else {
                    &mut self.radios.bluetooth
                };
                if let Some(on) = slot {
                    *on = !*on; // shown right away; the worker confirms
                }
                self.worker.send(Cmd::ToggleRadio(wifi));
            }
            Hit::KeepAwake => {
                let want = !self.keep_awake;
                // Only show it as on if Windows accepted the request.
                if sys::keep_awake(want) {
                    self.keep_awake = want;
                } else {
                    log("Windows refused the keep-awake request");
                }
            }
            Hit::Timer => {
                self.timer.add_minutes(now_ms(), 5);
                self.sync_tick();
            }
            Hit::Lock => {
                self.close_now();
                sys::lock();
            }
            Hit::Sleep => {
                self.close_now();
                sys::sleep();
            }
            Hit::Screenshot => {
                self.close_now();
                sys::screenshot();
            }
            Hit::ShelfItem(i) => {
                if let Some(item) = self.shelf.items.get(i as usize).cloned() {
                    if shelf_ole::copy(self.island, &item) {
                        self.copied = Some((i, now_ms()));
                        set_timer(self.host, T_COPIED, 1300);
                    }
                }
            }
            Hit::ShelfRemove(i) => {
                self.shelf.remove(i as usize);
                self.save_shelf();
            }
            Hit::ShelfClear => {
                self.shelf.clear();
                self.save_shelf();
            }
            Hit::Pill => self.open_panel(false, None),
            Hit::AppMute(i) => {
                if let Some(a) = self.apps.get_mut(i as usize) {
                    a.toggle_mute();
                    a.refresh();
                }
            }
            Hit::LyricsToggle => {
                self.show_lyrics = !self.show_lyrics;
                self.snap_lyrics();
            }
            Hit::LyricLine(i) => {
                let at = self
                    .lyrics
                    .lyrics
                    .as_ref()
                    .and_then(|l| l.lines.get(i as usize))
                    .map(|l| l.at);
                if let Some(at) = at {
                    self.media.position = at;
                    self.media.position_at = sys::filetime_now();
                    self.worker.send(Cmd::Seek(at));
                }
            }
            Hit::Look(i) => {
                if let Some(l) = Look::ALL.get(i as usize) {
                    self.save_setting("look", &quote(l.name()));
                }
            }
            Hit::Island(i) => {
                let v = ["media", "always", "off"][i.min(2) as usize];
                self.save_setting("island", &quote(v));
            }
            Hit::Screen(i) => {
                self.save_setting("screen", &quote(if i == 0 { "mouse" } else { "primary" }))
            }
            Hit::Opt(o) => self.toggle_opt(o),
            Hit::City => self.start_editing(),
            Hit::EditConfig => {
                self.close_panel();
                sys::open(&config_path().display().to_string());
            }
            Hit::SignOut
            | Hit::Restart
            | Hit::Shutdown
            | Hit::Seek
            | Hit::Volume
            | Hit::AppVolume(_) => {}
        }
        self.invalidate();
    }

    fn finish_hold(&mut self, h: Hit) {
        self.hold = None;
        self.close_now();
        match h {
            Hit::SignOut => sys::sign_out(),
            Hit::Restart => sys::shutdown(true),
            Hit::Shutdown => sys::shutdown(false),
            _ => {}
        }
    }

    fn close_now(&mut self) {
        self.close_panel();
        self.open.snap(0.0);
        if self.shown == Shown::Panel {
            self.finish_close();
        }
    }

    fn set_page(&mut self, i: u8) {
        let i = i.min(pages::PAGES.len() as u8 - 1);
        if i != self.page {
            self.page_dir = if i > self.page { 1.0 } else { -1.0 };
            self.page = i;
            self.page_fade = Fade {
                value: if self.cfg.reduce_motion { 1.0 } else { 0.0 },
                target: 1.0,
            };
            self.last_frame = now_secs();
            self.commit_edit(false);
        }
        self.on_page_shown();
        self.invalidate();
    }

    /// Work that only happens while a page is on screen.
    fn on_page_shown(&mut self) {
        match self.page {
            pages::SOUND => self.apps = mixer::list(5),
            pages::SETTINGS => {
                self.autostart = sys::autostart_enabled();
                self.sync_switches();
            }
            _ => self.apps.clear(),
        }
        if self.page == pages::MEDIA {
            self.snap_lyrics();
        }
    }

    fn save_shelf(&self) {
        if self.cfg.shelf_keep {
            if let Err(e) = std::fs::write(shelf_path(), self.shelf.save()) {
                log(&format!("could not save the shelf: {e}"));
            }
        }
    }

    /// Back from dragging a shelf item out: the mouse may be anywhere now.
    fn after_drag(&mut self) {
        self.pressed = None;
        self.tracking = false;
        self.set_hovered(None);
        if self.shown == Shown::Panel && !self.via_key {
            set_timer(self.host, T_CLOSE, self.cfg.close_delay_ms);
        }
        self.invalidate();
    }

    // ---------- settings ----------

    /// Write one key to config.toml (keeping comments) and apply it now.
    fn save_setting(&mut self, key: &str, value: &str) {
        let path = config_path();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_FILE.to_string());
        let next = set_key(&text, key, value);
        if let Err(e) = std::fs::write(&path, &next) {
            log(&format!("could not save settings: {e}"));
        }
        let (cfg, problems) = Config::from_toml(&next);
        for p in &problems {
            log(p);
        }
        self.apply_config(cfg);
    }

    fn toggle_opt(&mut self, o: Opt) {
        match o {
            Opt::Clock24 => self.save_setting(
                "clock_24h",
                if self.cfg.clock_24h { "false" } else { "true" },
            ),
            Opt::ReduceMotion => self.save_setting(
                "reduce_motion",
                if self.cfg.reduce_motion {
                    "false"
                } else {
                    "true"
                },
            ),
            Opt::HideFullscreen => self.save_setting(
                "hide_on_fullscreen",
                if self.cfg.hide_on_fullscreen {
                    "false"
                } else {
                    "true"
                },
            ),
            Opt::Lyrics => {
                self.save_setting("lyrics", if self.cfg.lyrics { "false" } else { "true" })
            }
            Opt::Fahrenheit => {
                let f = self.cfg.temperature_unit == Units::Fahrenheit;
                self.save_setting(
                    "temperature_unit",
                    &quote(if f { "celsius" } else { "fahrenheit" }),
                );
            }
            Opt::ShelfKeep => {
                let keep = !self.cfg.shelf_keep;
                self.save_setting("shelf_keep", if keep { "true" } else { "false" });
                if keep {
                    self.save_shelf();
                } else {
                    let _ = std::fs::remove_file(shelf_path());
                }
            }
            Opt::Autostart => {
                sys::set_autostart(!self.autostart);
                self.autostart = sys::autostart_enabled();
            }
        }
        self.sync_switches();
    }

    fn sync_switches(&mut self) {
        let states = [
            (Opt::Clock24, self.cfg.clock_24h),
            (Opt::ReduceMotion, self.cfg.reduce_motion),
            (Opt::HideFullscreen, self.cfg.hide_on_fullscreen),
            (Opt::Autostart, self.autostart),
            (Opt::Lyrics, self.cfg.lyrics),
            (
                Opt::Fahrenheit,
                self.cfg.temperature_unit == Units::Fahrenheit,
            ),
            (Opt::ShelfKeep, self.cfg.shelf_keep),
        ];
        for (o, on) in states {
            let key = AnimKey::Switch(o);
            let v = if on { 1.0 } else { 0.0 };
            // First time on screen: start at the current state, no animation.
            self.anims.entry(key).or_insert(Fade {
                value: v,
                target: v,
            });
            self.animate(key, if on { 1.0 } else { 0.0 });
        }
        self.last_frame = now_secs();
    }

    /// Typing into the city field needs keyboard focus, so the panel becomes
    /// an ordinary focused window until Enter, Esc or a click elsewhere.
    fn start_editing(&mut self) {
        if self.editing.is_some() {
            return;
        }
        self.editing = Some(self.cfg.weather_city.clone());
        self.caret_on = true;
        self.set_activatable(true);
        unsafe {
            let _ = SetForegroundWindow(self.island);
            let _ = SetFocus(Some(self.island));
        }
        set_lazy_timer(self.host, T_CARET, 530, 30);
        self.invalidate();
    }

    fn commit_edit(&mut self, save: bool) {
        let Some(text) = self.editing.take() else {
            return;
        };
        kill_timer(self.host, T_CARET);
        if !self.via_key {
            self.set_activatable(false);
        }
        if save {
            let city = text.trim().to_string();
            self.save_setting("weather_city", &quote(&city));
            if city.is_empty() {
                self.weather = None;
            }
            self.weather_at = 0;
            self.maybe_fetch_weather();
        }
        self.invalidate();
    }

    fn apply_config(&mut self, cfg: Config) {
        if cfg == self.cfg {
            return;
        }
        let size_changed =
            cfg.panel_width != self.cfg.panel_width || cfg.panel_height != self.cfg.panel_height;
        let strips_changed =
            cfg.hover_width != self.cfg.hover_width || cfg.screen != self.cfg.screen;
        let hotkey_changed = cfg.hotkey != self.cfg.hotkey;
        let lyrics_on = cfg.lyrics && !self.cfg.lyrics;
        let weather_changed = cfg.weather_city != self.cfg.weather_city
            || cfg.temperature_unit != self.cfg.temperature_unit;
        self.cfg = cfg;
        self.pal = palette(&self.cfg, self.album_color);
        if hotkey_changed {
            self.register_hotkey();
        }
        if strips_changed {
            self.build_strips();
        }
        if size_changed && self.shown == Shown::Panel {
            let mon = self.open_monitor;
            let size = layout::open_window_size(self.cfg.panel_width, self.cfg.panel_height);
            self.place_island(mon, size);
        }
        if lyrics_on {
            self.lyrics = LyricsState::default();
            self.request_lyrics();
        }
        if weather_changed {
            self.weather_at = 0;
            if self.cfg.weather_city.trim().is_empty() {
                self.weather = None;
            } else if self.shown == Shown::Panel {
                self.maybe_fetch_weather();
            }
        }
        self.sync_switches();
        self.sync_pill();
        self.invalidate();
    }

    // ---------- lyrics and weather ----------

    /// Fetch (or load from cache) lyrics when the song changes.
    fn request_lyrics(&mut self) {
        if !self.cfg.lyrics || !self.media.present || self.media.title.is_empty() {
            return;
        }
        let key = cache_key(&self.media.artist, &self.media.title);
        if key == self.lyrics.key {
            return;
        }
        let mut st = LyricsState {
            key: key.clone(),
            lyrics: None,
            loading: false,
        };
        match web::cached_lyrics(&self.media.artist, &self.media.title) {
            Some(found) => st.lyrics = found.map(std::sync::Arc::new),
            None => {
                st.loading = true;
                self.web.send(Job::Lyrics {
                    artist: self.media.artist.clone(),
                    title: self.media.title.clone(),
                    album: self.media.album.clone(),
                    length: self.media.length,
                });
            }
        }
        *self.web.lyrics.lock().unwrap_or_else(|e| e.into_inner()) = st.clone();
        self.lyrics = st;
        self.snap_lyrics();
    }

    /// Jump the lyrics scroll to the current line (after a song change or seek).
    fn snap_lyrics(&mut self) {
        let pos = self.media.position_now(sys::filetime_now());
        let idx = self
            .lyrics
            .lyrics
            .as_ref()
            .and_then(|l| l.current(pos))
            .unwrap_or(0) as f32;
        self.lyric_scroll.snap(idx);
        self.invalidate();
    }

    /// Wake up exactly when the next lyric line starts, instead of redrawing
    /// every frame while the lyrics are on screen.
    fn sync_lyric_timer(&self) {
        let visible = self.shown == Shown::Panel
            && self.page == pages::MEDIA
            && self.show_lyrics
            && self.cfg.lyrics
            && self.media.playing;
        let next = if visible {
            let pos = self.media.position_now(sys::filetime_now());
            self.lyrics
                .lyrics
                .as_ref()
                .and_then(|l| l.next_change(pos))
                .map(|t| ((t - pos) * 1000.0).max(0.0) as u32 + 15)
        } else {
            None
        };
        match next {
            Some(ms) => set_timer(self.host, T_LYRIC, ms),
            None => kill_timer(self.host, T_LYRIC),
        }
    }

    /// Weather refreshes when the panel opens, at most every 30 minutes.
    fn maybe_fetch_weather(&mut self) {
        let city = self.cfg.weather_city.trim().to_string();
        if city.is_empty() {
            return;
        }
        let fahrenheit = self.cfg.temperature_unit == Units::Fahrenheit;
        let key = format!("{city}|{fahrenheit}");
        let now = now_ms();
        if key == self.weather_key
            && self.weather_at != 0
            && now.saturating_sub(self.weather_at) < 30 * 60 * 1000
        {
            return;
        }
        self.weather_key = key;
        self.weather_at = now;
        self.web.send(Job::Weather { city, fahrenheit });
    }

    fn handle(&mut self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> (Option<LRESULT>, After) {
        let done = (Some(LRESULT(0)), After::Nothing);
        let pass = (None, After::Nothing);
        if hwnd == self.host {
            return self.handle_host(msg, wp, lp);
        }
        if let Some(&(_, mon)) = self.strips.iter().find(|(h, _)| *h == hwnd) {
            return match msg {
                WM_MOUSEMOVE => {
                    if self.shown != Shown::Panel {
                        self.track_leave(hwnd);
                        self.pending_monitor = Some(mon);
                        set_timer(self.host, T_OPEN, self.cfg.hover_delay_ms);
                    }
                    done
                }
                WM_MOUSELEAVE => {
                    kill_timer(self.host, T_OPEN);
                    done
                }
                WM_MOUSEACTIVATE => (Some(LRESULT(MA_NOACTIVATE as isize)), After::Nothing),
                _ => pass,
            };
        }
        if hwnd != self.island {
            return pass;
        }
        match msg {
            WM_MOUSEACTIVATE if !self.via_key => {
                (Some(LRESULT(MA_NOACTIVATE as isize)), After::Nothing)
            }
            WM_MOUSEMOVE => {
                if !self.tracking {
                    self.track_leave(hwnd);
                    self.tracking = true;
                }
                kill_timer(self.host, T_CLOSE);
                let (x, y) = self.to_dip(lp);
                if let Some(d) = self.dragging {
                    self.drag_to(d, x);
                    return done;
                }
                // Pulling a shelf card a few pixels starts dragging it out.
                if let Some(Hit::ShelfItem(i)) = self.pressed {
                    let (px, py) = self.press_pos;
                    if (x - px).abs() + (y - py).abs() > 6.0 {
                        self.pressed = None;
                        return (Some(LRESULT(0)), After::DragOut(i as usize));
                    }
                }
                let h = self.hit_at(x, y);
                if h != self.hovered {
                    self.set_hovered(h);
                    if self.hold.map(|(k, _)| Some(k) != h).unwrap_or(false) {
                        self.hold = None; // moved off a held button: cancel
                    }
                }
                if self.shown == Shown::Pill {
                    self.pending_monitor = None;
                    set_timer(self.host, T_OPEN, self.cfg.hover_delay_ms);
                }
                done
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.set_hovered(None);
                self.hold = None;
                self.invalidate();
                kill_timer(self.host, T_OPEN);
                if self.shown == Shown::Panel
                    && !self.via_key
                    && self.dragging.is_none()
                    && self.editing.is_none()
                    && !self.shelf_drag
                {
                    set_timer(self.host, T_CLOSE, self.cfg.close_delay_ms);
                }
                done
            }
            WM_LBUTTONDOWN => {
                let (x, y) = self.to_dip(lp);
                let h = self.hit_at(x, y);
                self.pressed = h;
                self.press_pos = (x, y);
                if let Some(h) = h {
                    if h.needs_hold() {
                        self.hold = Some((h, now_secs()));
                        self.last_frame = now_secs();
                    } else if h.is_slider() {
                        self.dragging = Some(h);
                        unsafe {
                            SetCapture(hwnd);
                        }
                        self.drag_to(h, x);
                    }
                }
                self.invalidate();
                done
            }
            WM_LBUTTONUP => {
                let (x, y) = self.to_dip(lp);
                if self.dragging.take().is_some() {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    self.pressed = None;
                    return done;
                }
                self.hold = None;
                let h = self.hit_at(x, y);
                if let Some(hit) = h {
                    if Some(hit) == self.pressed {
                        self.activate(hit);
                    }
                }
                self.pressed = None;
                self.invalidate();
                done
            }
            WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = self.to_dip(lp);
                if self.hit_at(x, y) == Some(Hit::Timer) {
                    if msg == WM_RBUTTONUP {
                        self.timer.toggle_pause(now_ms());
                    } else {
                        self.timer.clear();
                    }
                    self.sync_tick();
                    self.invalidate();
                }
                done
            }
            WM_MOUSEWHEEL => {
                let delta = hiword(wp.0) as f32 / 120.0;
                let mut pt = POINT {
                    x: loword(lp.0 as usize),
                    y: hiword(lp.0 as usize),
                };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut pt);
                }
                let s = self.scale.max(0.5);
                let (x, y) = (pt.x as f32 / s, pt.y as f32 / s);
                match self.hit_at(x, y) {
                    Some(Hit::Volume) | Some(Hit::Mute) => {
                        if let (Some(vol), Some((v, _))) = (&self.volume, self.volume_state) {
                            vol.set(v + delta * 0.02);
                            self.volume_state = vol.get();
                        }
                    }
                    _ if self.shown == Shown::Panel => {
                        let n = pages::PAGES.len() as i32;
                        let step = if delta > 0.0 { -1 } else { 1 };
                        let next = (self.page as i32 + step).rem_euclid(n);
                        self.set_page(next as u8);
                    }
                    _ => {}
                }
                self.invalidate();
                done
            }
            WM_CHAR if self.editing.is_some() => {
                let ch = char::from_u32(wp.0 as u32).unwrap_or('\0');
                if let Some(t) = &mut self.editing {
                    if ch == '\u{8}' {
                        t.pop();
                    } else if !ch.is_control() && t.chars().count() < 60 {
                        t.push(ch);
                    }
                }
                self.caret_on = true;
                self.invalidate();
                done
            }
            WM_KEYDOWN if self.editing.is_some() => {
                let k = VIRTUAL_KEY(wp.0 as u16);
                if k == VK_RETURN {
                    self.commit_edit(true);
                } else if k == VK_ESCAPE {
                    self.commit_edit(false);
                }
                done
            }
            WM_KEYDOWN => {
                let n = pages::PAGES.len() as u8;
                let k = VIRTUAL_KEY(wp.0 as u16);
                if k == VK_ESCAPE {
                    self.close_panel();
                } else if k == VK_LEFT || k == VK_UP {
                    self.set_page((self.page + n - 1) % n);
                } else if k == VK_RIGHT || k == VK_DOWN {
                    self.set_page((self.page + 1) % n);
                } else if k == VK_SPACE {
                    self.activate(Hit::PlayPause);
                } else if (b'1' as u16..=b'4' as u16).contains(&k.0) {
                    self.set_page((k.0 - b'1' as u16) as u8);
                }
                done
            }
            WM_ACTIVATE => {
                if loword(wp.0) == 0 {
                    // Clicked somewhere else: keep what was typed.
                    let was_editing = self.editing.is_some();
                    self.commit_edit(true);
                    if self.via_key {
                        self.close_panel();
                    } else if was_editing && !self.tracking {
                        set_timer(self.host, T_CLOSE, self.cfg.close_delay_ms);
                    }
                }
                pass
            }
            _ => pass,
        }
    }

    fn handle_host(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) -> (Option<LRESULT>, After) {
        let done = (Some(LRESULT(0)), After::Nothing);
        match msg {
            WM_TIMER => {
                match wp.0 {
                    T_OPEN => {
                        kill_timer(self.host, T_OPEN);
                        let mon = self.pending_monitor.take();
                        self.open_panel(
                            false,
                            if self.cfg.screen == Screen::Mouse {
                                mon
                            } else {
                                None
                            },
                        );
                    }
                    T_CLOSE => {
                        kill_timer(self.host, T_CLOSE);
                        self.close_panel();
                    }
                    T_RELEASE => {
                        kill_timer(self.host, T_RELEASE);
                        if self.shown == Shown::Hidden {
                            self.drop_gpu();
                        }
                    }
                    T_TICK => self.tick(),
                    T_LYRIC => {
                        kill_timer(self.host, T_LYRIC);
                        self.last_frame = now_secs();
                        self.invalidate();
                    }
                    T_TIP => {
                        kill_timer(self.host, T_TIP);
                        self.tip.target = 1.0;
                        if self.cfg.reduce_motion {
                            self.tip.value = 1.0;
                        }
                        self.last_frame = now_secs();
                        self.invalidate();
                    }
                    T_COPIED => {
                        kill_timer(self.host, T_COPIED);
                        self.copied = None;
                        self.invalidate();
                    }
                    T_CARET => {
                        self.caret_on = !self.caret_on;
                        self.invalidate();
                    }
                    T_WATCH => {
                        let fs = sys::fullscreen_app_active();
                        if fs != self.fullscreen {
                            self.fullscreen = fs;
                            self.sync_pill();
                        }
                    }
                    _ => {}
                }
                done
            }
            WM_HOTKEY => {
                self.toggle_from_user();
                done
            }
            WM_APP_SHOW => {
                self.open_panel(true, None);
                done
            }
            tray::WM_APP_TRAY => match loword(lp.0 as usize) as u32 {
                WM_LBUTTONUP => {
                    self.toggle_from_user();
                    done
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => (Some(LRESULT(0)), After::TrayMenu),
                _ => done,
            },
            WM_APP_MEDIA => {
                let snap = self
                    .worker
                    .media
                    .lock()
                    .map(|m| m.clone())
                    .unwrap_or_else(|e| e.into_inner().clone());
                let jumped =
                    (snap.position - self.media.position_now(sys::filetime_now())).abs() > 2.0;
                self.media = snap;
                self.request_lyrics();
                if jumped {
                    self.snap_lyrics();
                }
                self.sync_pill();
                self.invalidate();
                done
            }
            WM_APP_RADIO => {
                self.radios = self.worker.radios.lock().map(|r| *r).unwrap_or_default();
                self.invalidate();
                done
            }
            WM_APP_SHELF_HOVER => {
                self.shelf_drag = true;
                kill_timer(self.host, T_CLOSE);
                if self.shown != Shown::Panel || self.open.target < 0.5 {
                    self.open_panel(false, None);
                }
                if self.shown == Shown::Panel {
                    self.set_page(pages::SHELF);
                }
                done
            }
            WM_APP_SHELF_LEAVE => {
                self.shelf_drag = false;
                if self.shown == Shown::Panel && !self.tracking && !self.via_key {
                    set_timer(self.host, T_CLOSE, self.cfg.close_delay_ms);
                }
                done
            }
            WM_APP_SHELF_DROP => {
                self.shelf_drag = false;
                let items: Vec<Item> = shelf_ole::take_dropped();
                if self.shelf.add(items) > 0 {
                    self.save_shelf();
                }
                if self.shown == Shown::Panel {
                    self.set_page(pages::SHELF);
                }
                self.invalidate();
                done
            }
            WM_APP_LYRICS => {
                self.lyrics = self
                    .web
                    .lyrics
                    .lock()
                    .map(|l| l.clone())
                    .unwrap_or_default();
                self.snap_lyrics();
                done
            }
            WM_APP_WEATHER => {
                self.weather = self
                    .web
                    .weather
                    .lock()
                    .map(|w| w.clone())
                    .unwrap_or_default();
                self.invalidate();
                done
            }
            WM_APP_CONFIG => {
                self.reload_config();
                done
            }
            WM_APP_FOREGROUND => {
                let fs = sys::fullscreen_app_active();
                if fs != self.fullscreen {
                    self.fullscreen = fs;
                    if fs && self.shown == Shown::Panel && !self.via_key {
                        self.close_panel();
                    }
                    self.sync_pill();
                }
                done
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                self.build_strips();
                if self.shown == Shown::Pill {
                    self.shown = Shown::Hidden;
                    self.sync_pill();
                }
                (None, After::Nothing)
            }
            m if m != 0 && m == self.taskbar_created => {
                tray::add(self.host);
                done
            }
            _ => (None, After::Nothing),
        }
    }

    fn toggle_from_user(&mut self) {
        if self.shown == Shown::Panel && self.open.target > 0.5 {
            self.close_panel();
        } else {
            self.open_panel(true, None);
        }
    }

    fn tray_command(&mut self, cmd: usize) {
        match cmd {
            tray::ID_OPEN => self.open_panel(true, None),
            tray::ID_SETTINGS => {
                self.open_panel(true, None);
                self.set_page(pages::SETTINGS);
            }
            tray::ID_LOG => sys::open(&data_dir().join("brim.log").display().to_string()),
            tray::ID_AUTOSTART => sys::set_autostart(!sys::autostart_enabled()),
            tray::ID_EXIT => unsafe { PostQuitMessage(0) },
            _ => {}
        }
    }

    fn tick(&mut self) {
        let now = now_ms();
        if self.timer.take_finished(now) {
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
            self.flash_until = now + 8000;
            self.sync_pill();
        }
        if self.shown == Shown::Panel {
            self.stats.sample();
            if self.page == pages::SOUND && self.dragging.is_none() {
                self.apps = mixer::list(5);
            }
            if let Some(v) = &self.volume {
                self.volume_state = v.get(); // picks up the keyboard's volume keys
            }
        }
        if self.flash_until != 0 && now >= self.flash_until {
            self.flash_until = 0;
            self.sync_pill();
        }
        self.sync_tick();
        self.invalidate();
    }

    // ---------- drawing ----------

    fn render(&mut self) {
        let t = now_secs();
        let dt = ((t - self.last_frame) as f32).clamp(0.0, 1.0 / 20.0);
        self.last_frame = t;
        self.open.step(dt);
        self.page_fade.step(dt, 0.3);
        self.art_fade.step(dt, 0.16);
        self.tip.step(dt, 0.3);
        if self.art_fade.value >= 1.0 {
            self.prev_art = None;
        }
        for f in self.anims.values_mut() {
            f.step(dt, 0.35);
        }
        // Forget hover fades that have gone back to zero.
        self.anims
            .retain(|k, f| matches!(k, AnimKey::Switch(_)) || f.target > 0.0 || f.value > 0.002);
        if let Some(l) = &self.lyrics.lyrics {
            let pos = self.media.position_now(sys::filetime_now());
            let target = l.current(pos).unwrap_or(0) as f32;
            if target != self.lyric_scroll.target {
                self.lyric_scroll.set_target(target);
                if self.cfg.reduce_motion {
                    self.lyric_scroll.snap(target);
                }
            }
        }
        self.lyric_scroll.step(dt);
        let mut hold_view = None;
        if let Some((h, start)) = self.hold {
            let f = ((t - start) as f32 / HOLD_SECS).min(1.0);
            if f >= 1.0 {
                self.finish_hold(h);
                return;
            }
            hold_view = Some((h, f));
        }
        if self.shown == Shown::Panel && self.open.target == 0.0 && self.open.is_settled() {
            self.finish_close();
        }
        if self.surface.is_none() || self.device.is_none() {
            self.dirty = false;
            return;
        }

        // Decode new cover art on the device that will draw it.
        if self.media.art_version != self.art_version {
            self.art_version = self.media.art_version;
            // Keep the old cover for a short crossfade into the new one.
            self.prev_art = if self.cfg.reduce_motion {
                None
            } else {
                self.art.take()
            };
            self.art = None;
            self.art_fade = Fade {
                value: if self.prev_art.is_some() { 0.0 } else { 1.0 },
                target: 1.0,
            };
            let mut album = None;
            if let (Some(bytes), Some(s)) = (self.media.art.clone(), self.surface.as_ref()) {
                match crate::win::art::decode(&self.shared, &s.dc, &bytes) {
                    Ok((bmp, avg)) => {
                        self.art = Some(bmp);
                        album = avg;
                    }
                    Err(e) => log(&format!("cover art could not be decoded: {e}")),
                }
            }
            if album != self.album_color {
                self.album_color = album;
                self.pal = palette(&self.cfg, album);
            }
        }

        let local = local_time();
        let now = now_ms();
        let position = self.media.position_now(sys::filetime_now());
        let pill_visible =
            self.shown == Shown::Pill || (self.shown == Shown::Panel && self.pill_wanted());
        let (dc, factory, ww) = {
            let s = self.surface.as_ref().unwrap();
            (
                s.dc.clone(),
                self.device.as_ref().unwrap().factory.clone(),
                s.dip_size().0,
            )
        };
        let shape = layout::island_shape(
            self.open.value,
            ww,
            self.cfg.panel_width,
            self.cfg.panel_height,
            self.cfg.corner_radius,
            pill_visible,
        );
        let flashing = now < self.flash_until;

        let ok = unsafe {
            dc.BeginDraw();
            dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            match dc.CreateSolidColorBrush(&draw::color(self.pal.bg), None) {
                Err(_) => false,
                Ok(brush) => {
                    if let Some(geo) =
                        draw::island_geometry(&factory, shape.body, shape.corner, shape.shoulder)
                    {
                        match gradient(&dc, &self.pal, shape.body) {
                            Some(g) => dc.FillGeometry(&geo, &g, None),
                            None => dc.FillGeometry(&geo, &brush, None),
                        }
                        brush.SetColor(&draw::color(self.pal.outline));
                        dc.DrawGeometry(&geo, &brush, 1.0, None);
                    }
                    self.hits.clear();
                    let view = View {
                        media: &self.media,
                        art: self.art.as_ref(),
                        prev_art: self.prev_art.as_ref(),
                        art_fade: self.art_fade.value,
                        position,
                        stats: &self.stats,
                        volume: self.volume_state,
                        radios: self.radios,
                        keep_awake: self.keep_awake,
                        timer: &self.timer,
                        now_ms: now,
                        hold: hold_view,
                        cfg: &self.cfg,
                        local,
                        weather: self.weather.as_ref(),
                        lyrics: self.lyrics.lyrics.as_deref(),
                        lyrics_loading: self.lyrics.loading,
                        show_lyrics: self.show_lyrics,
                        lyric_scroll: self.lyric_scroll.value,
                        apps: &self.apps,
                        autostart: self.autostart,
                        city_edit: self.editing.as_deref(),
                        caret_on: self.caret_on,
                        shelf: &self.shelf.items,
                        copied: self.copied.map(|(i, _)| (i, 1.0)),
                    };
                    let mut p = Painter {
                        dc: &dc,
                        factory: &factory,
                        shared: &self.shared,
                        fonts: &mut self.fonts,
                        pal: self.pal,
                        brush,
                        hits: &mut self.hits,
                        hovered: self.hovered,
                        pressed: self.pressed,
                        anims: &self.anims,
                        alpha: 1.0,
                    };
                    if shape.pill_alpha > 0.01 {
                        p.alpha = shape.pill_alpha;
                        if flashing {
                            let accent = p.pal.accent;
                            p.text(
                                "Time's up",
                                shape.body,
                                13.0,
                                draw::Weight::Bold,
                                accent,
                                draw::Align::Center,
                            );
                            p.hit(shape.body, Hit::Pill);
                        } else {
                            pages::draw_pill(&mut p, shape.body, &view);
                        }
                    }
                    if shape.content_alpha > 0.01 {
                        p.alpha = shape.content_alpha;
                        dc.PushAxisAlignedClip(
                            &draw::rf(shape.body),
                            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        );
                        let lay =
                            layout::panel_layout(ww, self.cfg.panel_width, self.cfg.panel_height);
                        let shift = (1.0 - self.open.value.min(1.0)) * -6.0;
                        let rail = Rect {
                            y: lay.rail.y + shift,
                            ..lay.rail
                        };
                        pages::draw_rail(&mut p, rail, self.page);
                        p.alpha = shape.content_alpha * self.page_fade.value;
                        // New pages slide in from the side they come from.
                        let slide = (1.0 - self.page_fade.value) * 8.0 * self.page_dir;
                        let content = Rect {
                            x: lay.content.x + slide,
                            y: lay.content.y + shift,
                            ..lay.content
                        };
                        pages::draw_page(&mut p, content, self.page, &view);
                        p.alpha = shape.content_alpha;
                        if self.dragging.is_none() && self.hold.is_none() {
                            pages::draw_tooltip(
                                &mut p,
                                shape.body.inset(4.0),
                                &view,
                                self.tip.value,
                            );
                        }
                        dc.PopAxisAlignedClip();
                    }
                    true
                }
            }
        };
        let ended = unsafe { dc.EndDraw(None, None).is_ok() };
        let presented = ok && ended && self.surface.as_ref().map(|s| s.present()).unwrap_or(false);
        self.dirty = false;
        self.sync_lyric_timer();
        if !presented {
            // Driver update, GPU reset, remote session: rebuild from scratch.
            log("graphics device lost, rebuilding");
            let shown = self.shown;
            self.drop_gpu();
            match shown {
                Shown::Panel => {
                    let mon = self.open_monitor;
                    self.place_island(
                        mon,
                        layout::open_window_size(self.cfg.panel_width, self.cfg.panel_height),
                    );
                }
                Shown::Pill => {
                    self.place_island(primary_monitor(), layout::pill_window_size());
                }
                Shown::Hidden => {}
            }
        }
    }
}

/// A still top-to-bottom gradient for themes that have one (Aurora). Costs
/// the same to fill as a solid color and never animates.
fn gradient(
    dc: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    pal: &Palette,
    body: Rect,
) -> Option<ID2D1Brush> {
    if pal.bg == pal.bg2 {
        return None;
    }
    unsafe {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: draw::color(pal.bg),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: draw::color(pal.bg2),
            },
        ];
        // The plain render-target version: two stops, no extended color spaces.
        let rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget = dc;
        let coll = rt
            .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            .ok()?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            // Straight down: a quiet light-to-dark fall, like light from above.
            startPoint: windows_numerics::Vector2 {
                X: body.center_x(),
                Y: 0.0,
            },
            endPoint: windows_numerics::Vector2 {
                X: body.center_x(),
                Y: body.bottom().max(1.0),
            },
        };
        let b = rt.CreateLinearGradientBrush(&props, None, &coll).ok()?;
        Some(b.into())
    }
}
