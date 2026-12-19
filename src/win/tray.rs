//! The notification-area icon and its menu.

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_TRAY: u32 = 0x8000 + 1;

pub const ID_OPEN: usize = 1;
pub const ID_SETTINGS: usize = 2;
pub const ID_AUTOSTART: usize = 3;
pub const ID_EXIT: usize = 4;
pub const ID_LOG: usize = 5;

fn icon() -> HICON {
    unsafe {
        let inst = GetModuleHandleW(None).unwrap_or_default();
        // Resource id 1 is embedded by build.rs; fall back to the stock icon.
        LoadIconW(
            Some(inst.into()),
            PCWSTR(std::ptr::without_provenance::<u16>(1)),
        ) // MAKEINTRESOURCE(1)
        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
        .unwrap_or_default()
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: icon(),
        ..Default::default()
    };
    let tip: Vec<u16> = "Brim".encode_utf16().collect();
    d.szTip[..tip.len()].copy_from_slice(&tip);
    d
}

pub fn add(hwnd: HWND) {
    unsafe {
        let d = data(hwnd);
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
    }
}

pub fn remove(hwnd: HWND) {
    unsafe {
        let d = data(hwnd);
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
    }
}

/// Shows the menu and returns the chosen command id (0 if dismissed).
pub fn menu(hwnd: HWND, autostart: bool) -> usize {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        let _ = AppendMenuW(m, MF_STRING, ID_OPEN, w!("Open Brim"));
        let _ = AppendMenuW(m, MF_STRING, ID_SETTINGS, w!("Settings…"));
        let _ = AppendMenuW(
            m,
            MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
            ID_AUTOSTART,
            w!("Start with Windows"),
        );
        let _ = AppendMenuW(m, MF_STRING, ID_LOG, w!("Open log"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, MF_STRING, ID_EXIT, w!("Exit"));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            m,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        let _ = DestroyMenu(m);
        cmd.0 as usize
    }
}
