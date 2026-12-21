//! Thin wrappers over Windows: stats, volume, power actions, start with
//! Windows, keep-awake, efficiency mode and fullscreen detection.

use windows::core::{implement, w, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, GENERIC_READ, GENERIC_WRITE, HWND, LPARAM, PROPERTYKEY, RECT, WPARAM,
};
use windows::Win32::Globalization::{
    GetLocaleInfoEx, LOCALE_IFIRSTDAYOFWEEK, LOCALE_RETURN_NUMBER,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eConsole, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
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
    GetLocalTime, GetSystemTimeAsFileTime, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_BUSY, QUNS_PRESENTATION_MODE,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowLongW,
    GetWindowRect, PostMessageW, GWL_STYLE, SW_SHOWNORMAL, WS_CAPTION,
};

use crate::core::stats::{cpu_busy, History};

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// Current time as FILETIME ticks (100 ns since 1601), the clock WinRT media timelines use.
pub fn filetime_now() -> i64 {
    unsafe { ft(GetSystemTimeAsFileTime()) as i64 }
}

/// The wall clock.
#[derive(Debug, Clone, Copy)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    /// 0 = Sunday.
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

pub fn local_time() -> LocalTime {
    let t = unsafe { GetLocalTime() };
    LocalTime {
        year: t.wYear as i32,
        month: t.wMonth as u32,
        day: t.wDay as u32,
        weekday: t.wDayOfWeek as u32,
        hour: t.wHour as u32,
        minute: t.wMinute as u32,
        second: t.wSecond as u32,
    }
}

/// The day weeks start on in the user's region, 0 = Sunday.
pub fn first_day_of_week() -> u32 {
    let mut n = 0u32;
    let len = unsafe {
        let buf = std::slice::from_raw_parts_mut(&mut n as *mut u32 as *mut u16, 2);
        GetLocaleInfoEx(
            PCWSTR::null(),
            LOCALE_IFIRSTDAYOFWEEK | LOCALE_RETURN_NUMBER,
            Some(buf),
        )
    };
    // Windows counts from Monday.
    if len == 0 {
        0
    } else {
        (n + 1) % 7
    }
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
        }
        self.sample_battery();
    }

    pub fn sample_battery(&mut self) {
        unsafe {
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

/// The speaker's volume or mute changed; wParam is 1 if Brim did it.
pub const WM_APP_VOLUME: u32 = 0x8000 + 23;
/// Windows switched to another speaker.
pub const WM_APP_SPEAKER: u32 = 0x8000 + 24;

/// Marks volume changes made by Brim, so they aren't announced as news.
const OURS: GUID = GUID::from_u128(0x6c1d2f2e_7b0a_4d0c_9a55_b1a9e3d04c10);

fn post(host: isize, msg: u32, wp: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(host as *mut _)), msg, WPARAM(wp), LPARAM(0));
    }
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeEvents(isize);

impl IAudioEndpointVolumeCallback_Impl for VolumeEvents_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        // The struct is packed differently per channel count; only the fixed head is read.
        let ours = !data.is_null() && unsafe { (*data).guidEventContext } == OURS;
        post(self.0, WM_APP_VOLUME, ours as usize);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct SpeakerEvents(isize);

impl IMMNotificationClient_Impl for SpeakerEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && role == eConsole {
            post(self.0, WM_APP_SPEAKER, 0);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// The default speaker's volume. Changes arrive as messages, nothing is polled.
pub struct Volume {
    host: isize,
    devices: Option<IMMDeviceEnumerator>,
    ep: Option<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>,
}

impl Volume {
    pub fn open(host: HWND) -> Volume {
        let host = host.0 as isize;
        let devices: Option<IMMDeviceEnumerator> =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        if let Some(d) = &devices {
            let client: IMMNotificationClient = SpeakerEvents(host).into();
            // Registered for as long as Brim runs; Windows keeps the reference.
            let _ = unsafe { d.RegisterEndpointNotificationCallback(&client) };
            std::mem::forget(client);
        }
        let mut v = Volume {
            host,
            devices,
            ep: None,
        };
        v.follow_speaker();
        v
    }

    /// Switch to whatever the default speaker is now.
    pub fn follow_speaker(&mut self) {
        unsafe {
            if let Some((ep, events)) = self.ep.take() {
                let _ = ep.UnregisterControlChangeNotify(&events);
            }
            let Some(d) = &self.devices else { return };
            let ep = d
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
            if let Ok(ep) = ep {
                let events: IAudioEndpointVolumeCallback = VolumeEvents(self.host).into();
                let _ = ep.RegisterControlChangeNotify(&events);
                self.ep = Some((ep, events));
            }
        }
    }

    pub fn get(&self) -> Option<(f32, bool)> {
        let (ep, _) = self.ep.as_ref()?;
        unsafe {
            Some((
                ep.GetMasterVolumeLevelScalar().ok()?,
                ep.GetMute().ok()?.as_bool(),
            ))
        }
    }
    pub fn set(&self, v: f32) {
        if let Some((ep, _)) = &self.ep {
            unsafe {
                let _ = ep.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), &OURS);
                if v > 0.0 {
                    let _ = ep.SetMute(false, &OURS);
                }
            }
        }
    }
    pub fn toggle_mute(&self) {
        if let (Some((ep, _)), Some((_, muted))) = (&self.ep, self.get()) {
            unsafe {
                let _ = ep.SetMute(!muted, &OURS);
            }
        }
    }
}

/// Brightness of a laptop's own screen goes through the display driver's LCD
/// device. Desktops and external screens don't have one.
fn lcd(code: u32, input: &[u8], output: &mut [u8]) -> Option<u32> {
    unsafe {
        let h = CreateFileW(
            w!("\\\\.\\LCD"),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut n = 0u32;
        let ok = DeviceIoControl(
            h,
            code,
            (!input.is_empty()).then_some(input.as_ptr() as *const _),
            input.len() as u32,
            (!output.is_empty()).then_some(output.as_mut_ptr() as *mut _),
            output.len() as u32,
            Some(&mut n),
            None,
        );
        let _ = CloseHandle(h);
        ok.ok().map(|_| n)
    }
}

const IOCTL_QUERY_BRIGHTNESS: u32 = 0x0023_0498;
const IOCTL_SET_BRIGHTNESS: u32 = 0x0023_049C;

/// 0..1, or None without a built-in screen. `plugged_in` picks which of the
/// two levels Windows keeps is the one in use.
pub fn brightness(plugged_in: bool) -> Option<f32> {
    let mut b = [0u8; 3]; // which are valid, level on mains, level on battery
    let n = lcd(IOCTL_QUERY_BRIGHTNESS, &[], &mut b)?;
    (n == 3).then(|| (b[if plugged_in { 1 } else { 2 }] as f32 / 100.0).min(1.0))
}

pub fn set_brightness(v: f32) {
    let level = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
    const BOTH: u8 = 3;
    let _ = lcd(IOCTL_SET_BRIGHTNESS, &[BOTH, level, level], &mut []);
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

/// Keep the PC awake (no sleep, screen stays on) while `on`. The request
/// belongs to the UI thread, which lives as long as Brim. Returns false if
/// Windows refused it.
pub fn keep_awake(on: bool) -> bool {
    unsafe {
        let flags = if on {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        SetThreadExecutionState(flags).0 != 0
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
        // A maximized window also covers the screen (and a bit more), but it
        // keeps its title bar; games, videos and slideshows drop it.
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if style & WS_CAPTION.0 == WS_CAPTION.0 {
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

/// Opens the Windows snipping overlay (same as Win+Shift+S).
pub fn screenshot() {
    open("ms-screenclip:");
}
