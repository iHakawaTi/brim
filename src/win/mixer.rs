//! Per-app volume: the apps currently making sound on the default speaker.
//! Only read while the Sound page is showing.

use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, MAX_PATH};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

pub struct AppVolume {
    pub name: String,
    pub level: f32,
    pub muted: bool,
    control: ISimpleAudioVolume,
}

impl AppVolume {
    pub fn set(&self, v: f32) {
        unsafe {
            let _ = self
                .control
                .SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
            if v > 0.0 {
                let _ = self.control.SetMute(false, std::ptr::null());
            }
        }
    }
    pub fn toggle_mute(&self) {
        unsafe {
            let _ = self.control.SetMute(!self.muted, std::ptr::null());
        }
    }
    pub fn refresh(&mut self) {
        unsafe {
            self.level = self.control.GetMasterVolume().unwrap_or(self.level);
            self.muted = self
                .control
                .GetMute()
                .map(|b| b.as_bool())
                .unwrap_or(self.muted);
        }
    }
}

fn process_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(crate::core::fmt::app_name(&path))
    }
}

/// Apps with an active or paused audio session, loudest first, at most `max`.
pub fn list(max: usize) -> Vec<AppVolume> {
    let mut out = Vec::new();
    unsafe {
        let Ok(e) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(dev) = e.GetDefaultAudioEndpoint(eRender, eConsole) else {
            return out;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return out;
        };
        let Ok(sessions) = mgr.GetSessionEnumerator() else {
            return out;
        };
        let n = sessions.GetCount().unwrap_or(0);
        for i in 0..n {
            let Ok(ctl) = sessions.GetSession(i) else {
                continue;
            };
            if ctl
                .GetState()
                .map(|s| s == AudioSessionStateExpired)
                .unwrap_or(true)
            {
                continue;
            }
            let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(vol) = ctl.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let name = if ctl2.IsSystemSoundsSession().0 == 0 {
                "System sounds".to_string()
            } else {
                let pid = ctl2.GetProcessId().unwrap_or(0);
                let display = ctl.GetDisplayName().ok().map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                });
                match display.filter(|s| !s.is_empty() && !s.starts_with('@')) {
                    Some(s) => s,
                    None => process_name(pid).unwrap_or_else(|| "App".into()),
                }
            };
            // The same app can open several sessions; show it once.
            if out.iter().any(|a: &AppVolume| a.name == name) {
                continue;
            }
            let mut a = AppVolume {
                name,
                level: 1.0,
                muted: false,
                control: vol,
            };
            a.refresh();
            out.push(a);
            if out.len() >= max {
                break;
            }
        }
    }
    out
}
