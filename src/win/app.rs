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

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{
    FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_LAST_WRITE,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::core::anim::{Fade, Spring};
use crate::core::config::{Config, Island, Screen, DEFAULT_FILE};
use crate::core::hotkey::Hotkey;
use crate::core::layout::{self, Rect};
use crate::core::theme::{parse_hex, Palette, Rgba};
use crate::core::timer::Countdown;
use crate::win::draw::{self, Fonts, Hit, Painter};
use crate::win::gfx::{Device, Shared, Surface};
use crate::win::pages::{self, View};
use crate::win::sys::{self, Stats, Volume};
use crate::win::tray;
use crate::win::util::{data_dir, hiword, log, loword, now_ms, now_secs};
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
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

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
            open: Spring::new(0.0, 360.0, 0.78),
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
            dirty: false,
            last_frame: now_secs(),
        };
        APP.with(|c| *c.borrow_mut() = Some(app));

        with_app(|a| {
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
    });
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
                self.strips.push((hwnd, m));
            }
        }
    }

    fn reload_config(&mut self) {
        let (cfg, problems) = load_config();
        for p in &problems {
            log(p);
        }
        if cfg == self.cfg {
            return;
        }
        let size_changed =
            cfg.panel_width != self.cfg.panel_width || cfg.panel_height != self.cfg.panel_height;
        let strips_changed =
            cfg.hover_width != self.cfg.hover_width || cfg.screen != self.cfg.screen;
        let hotkey_changed = cfg.hotkey != self.cfg.hotkey;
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
        self.sync_pill();
        self.invalidate();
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
                self.keep_awake = !self.keep_awake;
                sys::keep_awake(self.keep_awake);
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
            Hit::Settings => {
                self.close_panel();
                sys::open(&config_path().display().to_string());
            }
            Hit::Pill => self.open_panel(false, None),
            Hit::SignOut | Hit::Restart | Hit::Shutdown | Hit::Seek | Hit::Volume => {}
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
            self.page = i;
            self.page_fade = Fade {
                value: if self.cfg.reduce_motion { 1.0 } else { 0.0 },
                target: 1.0,
            };
            self.last_frame = now_secs();
        }
        self.invalidate();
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
                let h = self.hit_at(x, y);
                if h != self.hovered {
                    self.hovered = h;
                    if self.hold.map(|(k, _)| Some(k) != h).unwrap_or(false) {
                        self.hold = None; // moved off a held button: cancel
                    }
                    self.invalidate();
                }
                if self.shown == Shown::Pill {
                    self.pending_monitor = None;
                    set_timer(self.host, T_OPEN, self.cfg.hover_delay_ms);
                }
                done
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.hovered = None;
                self.hold = None;
                self.invalidate();
                kill_timer(self.host, T_OPEN);
                if self.shown == Shown::Panel && !self.via_key && self.dragging.is_none() {
                    set_timer(self.host, T_CLOSE, self.cfg.close_delay_ms);
                }
                done
            }
            WM_LBUTTONDOWN => {
                let (x, y) = self.to_dip(lp);
                let h = self.hit_at(x, y);
                self.pressed = h;
                if let Some(h) = h {
                    if h.needs_hold() {
                        self.hold = Some((h, now_secs()));
                        self.last_frame = now_secs();
                    } else if matches!(h, Hit::Volume | Hit::Seek) {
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
                if loword(wp.0) == 0 && self.via_key {
                    self.close_panel();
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
                self.media = snap;
                self.sync_pill();
                self.invalidate();
                done
            }
            WM_APP_RADIO => {
                self.radios = self.worker.radios.lock().map(|r| *r).unwrap_or_default();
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
            tray::ID_SETTINGS => sys::open(&config_path().display().to_string()),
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
        self.page_fade.step(dt, 0.22);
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
            self.art = None;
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
                        dc.FillGeometry(&geo, &brush, None);
                        brush.SetColor(&draw::color(self.pal.outline));
                        dc.DrawGeometry(&geo, &brush, 1.0, None);
                    }
                    self.hits.clear();
                    let view = View {
                        media: &self.media,
                        art: self.art.as_ref(),
                        position,
                        stats: &self.stats,
                        volume: self.volume_state,
                        radios: self.radios,
                        keep_awake: self.keep_awake,
                        timer: &self.timer,
                        now_ms: now,
                        hold: hold_view,
                        clock_24h: self.cfg.clock_24h,
                        local,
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
                        let shift = (1.0 - self.open.value.min(1.0)) * -12.0;
                        let rail = Rect {
                            y: lay.rail.y + shift,
                            ..lay.rail
                        };
                        pages::draw_rail(&mut p, rail, self.page);
                        p.alpha = shape.content_alpha * self.page_fade.value;
                        let slide = (1.0 - self.page_fade.value) * 10.0;
                        let content = Rect {
                            y: lay.content.y + shift + slide,
                            ..lay.content
                        };
                        pages::draw_page(&mut p, content, self.page, &view);
                        dc.PopAxisAlignedClip();
                    }
                    true
                }
            }
        };
        let ended = unsafe { dc.EndDraw(None, None).is_ok() };
        let presented = ok && ended && self.surface.as_ref().map(|s| s.present()).unwrap_or(false);
        self.dirty = false;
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
