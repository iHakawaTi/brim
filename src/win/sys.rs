//! Thin wrappers over Windows: stats, volume, power actions, start with
//! Windows, keep-awake, efficiency mode and fullscreen detection.

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{FILETIME, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, SetSuspendState, SetThreadExecutionState, ES_CONTINUOUS,
    ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SYSTEM_POWER_STATUS,
};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::{
    ExitWindowsEx, LockWorkStation, EWX_LOGOFF, SHUTDOWN_REASON,
};
use windows::Win32::System::SystemInformation::{
    GetSystemTimeAsFileTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect,
    SW_SHOWNORMAL,
};

use crate::core::stats::{cpu_busy, History};

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Current time as FILETIME ticks (100 ns since 1601), the clock WinRT media timelines use.
pub fn filetime_now() -> i64 {
    unsafe { ft(GetSystemTimeAsFileTime()) as i64 }
}

pub struct Stats {
    prev: Option<(u64, u64, u64)>,
    pub cpu: History,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disk_free: u64,
    pub disk_total: u64,
    pub battery: Option<(u8, bool)>,
}

impl Stats {
    pub fn new() -> Self {
        Self {
            prev: None,
            cpu: History::new(60),
            mem_used: 0,
            mem_total: 0,
            disk_free: 0,
            disk_total: 0,
            battery: None,
        }
    }

    pub fn sample(&mut self) {
        unsafe {
            let (mut i, mut k, mut u) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            if windows::Win32::System::Threading::GetSystemTimes(
                Some(&mut i),
                Some(&mut k),
                Some(&mut u),
            )
            .is_ok()
            {
                let now = (ft(i), ft(k), ft(u));
                if let Some(prev) = self.prev {
                    self.cpu.push(cpu_busy(prev, now));
                }
                self.prev = Some(now);
            }
            let mut m = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                self.mem_total = m.ullTotalPhys;
                self.mem_used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
            }
            let (mut free, mut total) = (0u64, 0u64);
            if GetDiskFreeSpaceExW(w!("C:\\"), None, Some(&mut total), Some(&mut free)).is_ok() {
                self.disk_free = free;
                self.disk_total = total;
            }
            let mut p = SYSTEM_POWER_STATUS::default();
            self.battery = if GetSystemPowerStatus(&mut p).is_ok()
                && p.BatteryFlag != 128
                && p.BatteryLifePercent <= 100
            {
                Some((p.BatteryLifePercent, p.ACLineStatus == 1))
            } else {
                None
            };
        }
    }

    pub fn uptime_secs() -> u64 {
        unsafe { GetTickCount64() / 1000 }
    }
}

/// The default speaker's volume. Looked up fresh each time the panel opens,
/// because the default device can change (headphones plugged in).
pub struct Volume {
    ep: Option<IAudioEndpointVolume>,
}

impl Volume {
    pub fn open() -> Volume {
        let ep = unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|e| e.GetDefaultAudioEndpoint(eRender, eConsole))
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None))
                .ok()
        };
        Volume { ep }
    }
    pub fn get(&self) -> Option<(f32, bool)> {
        let ep = self.ep.as_ref()?;
        unsafe {
            Some((
                ep.GetMasterVolumeLevelScalar().ok()?,
                ep.GetMute().ok()?.as_bool(),
            ))
        }
    }
    pub fn set(&self, v: f32) {
        if let Some(ep) = &self.ep {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
                if v > 0.0 {
                    let _ = ep.SetMute(false, std::ptr::null());
                }
            }
        }
    }
    pub fn toggle_mute(&self) {
        if let (Some(ep), Some((_, muted))) = (&self.ep, self.get()) {
            unsafe {
                let _ = ep.SetMute(!muted, std::ptr::null());
            }
        }
    }
}

pub fn lock() {
    unsafe {
        let _ = LockWorkStation();
    }
}

pub fn sleep() {
    unsafe {
        let _ = SetSuspendState(false, false, false);
    }
}

pub fn sign_out() {
    unsafe {
        let _ = ExitWindowsEx(EWX_LOGOFF, SHUTDOWN_REASON(0));
    }
}

/// Restart and shut down go through shutdown.exe, which handles the
/// privilege dance and app-close prompts the same way the Start menu does.
pub fn shutdown(restart: bool) {
    let _ = std::process::Command::new("shutdown")
        .args([if restart { "/r" } else { "/s" }, "/t", "0"])
        .spawn();
}

pub fn open(path: &str) {
    let h = HSTRING::from(path);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &h,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn keep_awake(on: bool) {
    unsafe {
        let flags = if on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        SetThreadExecutionState(flags);
    }
}

/// Windows 11 efficiency mode while the panel is closed: Windows may run us
/// on efficiency cores at low clock and trim our memory first.
pub fn efficiency_mode(on: bool) {
    unsafe {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if on {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &state as *const _ as *const _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
        if on {
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
    }
}

/// True while a game, video or presentation fills the screen.
pub fn fullscreen_app_active() -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_BUSY
                || state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
            {
                return true;
            }
        }
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg == GetShellWindow() || fg == GetDesktopWindow() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(fg, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if class == "WorkerW" || class == "Progman" || class == "Shell_TrayWnd" {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r).is_err() {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(mon, &mut mi).as_bool() {
            return false;
        }
        let m = mi.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_NAME: PCWSTR = w!("Brim");

pub fn autostart_enabled() -> bool {
    unsafe {
        let mut size = 0u32;
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_NAME,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
        .is_ok()
    }
}

pub fn set_autostart(on: bool) {
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .is_err()
        {
            return;
        }
        if on {
            let exe = std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let value: Vec<u16> = format!("\"{exe}\"")
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
            let _ = RegSetValueExW(key, RUN_NAME, None, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(key, RUN_NAME);
        }
        let _ = RegCloseKey(key);
    }
}

/// Blur whatever is behind a window (for the glass themes). Uses the same
/// accent mechanism Windows' own shell surfaces use. It isn't in the public
/// headers, so it's looked up at run time and simply does nothing if missing.
pub fn set_blur(hwnd: windows::Win32::Foundation::HWND, on: bool) {
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct CompositionData {
        attribute: u32,
        data: *mut core::ffi::c_void,
        size: usize,
    }
    type SetWca =
        unsafe extern "system" fn(windows::Win32::Foundation::HWND, *mut CompositionData) -> i32;
    unsafe {
        let Ok(user32) = windows::Win32::System::LibraryLoader::GetModuleHandleW(w!("user32.dll"))
        else {
            return;
        };
        let Some(f) = windows::Win32::System::LibraryLoader::GetProcAddress(
            user32,
            windows::core::s!("SetWindowCompositionAttribute"),
        ) else {
            return;
        };
        let f: SetWca = std::mem::transmute(f);
        // 3 = blur behind, 0 = off. Brim draws its own tint on top.
        let mut policy = AccentPolicy {
            state: if on { 3 } else { 0 },
            flags: 0,
            color: 0,
            animation: 0,
        };
        let mut data = CompositionData {
            attribute: 19,
            data: &mut policy as *mut _ as *mut _,
            size: std::mem::size_of::<AccentPolicy>(),
        };
        f(hwnd, &mut data);
    }
}

/// Clip a window to the island's outline (in window pixels) so the blur
/// behind a glass theme takes the island's shape. `None` removes the clip.
pub fn set_island_region(
    hwnd: windows::Win32::Foundation::HWND,
    shape: Option<(i32, i32, i32, i32, i32)>,
) {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let Some((l, r, h, corner, shoulder)) = shape else {
            SetWindowRgn(hwnd, None, false);
            return;
        };
        if h <= 0 || r <= l {
            SetWindowRgn(hwnd, Some(CreateRectRgn(0, 0, 0, 0)), false);
            return;
        }
        let c = corner.max(0);
        // Rounded bottom corners; the rounded top is pushed above the window.
        let body = CreateRoundRectRgn(l, -c - 1, r + 1, h + 1, 2 * c + 1, 2 * c + 1);
        let s = shoulder.max(0);
        if s > 0 {
            for (sq, circle) in [
                ((l - s, 0, l, s), (l - 2 * s, 0, l + 1, 2 * s + 1)),
                ((r, 0, r + s, s), (r, 0, r + 2 * s + 1, 2 * s + 1)),
            ] {
                let square = CreateRectRgn(sq.0, sq.1, sq.2, sq.3);
                let round = CreateEllipticRgn(circle.0, circle.1, circle.2, circle.3);
                CombineRgn(Some(square), Some(square), Some(round), RGN_DIFF);
                CombineRgn(Some(body), Some(body), Some(square), RGN_OR);
                let _ = DeleteObject(square.into());
                let _ = DeleteObject(round.into());
            }
        }
        // The window takes ownership of the region.
        SetWindowRgn(hwnd, Some(body), false);
    }
}

/// Opens the Windows snipping overlay (same as Win+Shift+S).
pub fn screenshot() {
    open("ms-screenclip:");
}
