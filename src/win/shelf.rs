//! Drag and drop for the shelf, and copying shelf items to the clipboard.
//!
//! Dropping works through OLE: the hover strips and the island register a
//! drop target. Drops are queued and handled by the app on its next message,
//! because OLE can call us while we're busy (for example during our own drag).

use std::cell::RefCell;
use std::path::PathBuf;

use windows::core::{implement, Ref, BOOL, HRESULT, HSTRING};
use windows::Win32::Foundation::{
    DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HANDLE, HGLOBAL, HWND,
    LPARAM, POINT, POINTL, S_OK, WPARAM,
};
use windows::Win32::System::Com::{
    IDataObject, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    BHID_DataObject, DragQueryFileW, IShellItem, SHCreateDataObject, SHCreateItemFromParsingName,
    DROPFILES, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::core::shelf::Item;

pub const WM_APP_SHELF_DROP: u32 = 0x8000 + 14;
/// Something is being dragged over the top edge: open on the shelf.
pub const WM_APP_SHELF_HOVER: u32 = 0x8000 + 15;
/// The drag left without dropping.
pub const WM_APP_SHELF_LEAVE: u32 = 0x8000 + 16;

const CF_HDROP: u16 = 15;
const CF_UNICODETEXT: u16 = 13;

thread_local! {
    static DROPPED: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
}

/// Items dropped since the last call.
pub fn take_dropped() -> Vec<Item> {
    DROPPED.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

fn fmt(cf: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn has_format(d: &IDataObject, cf: u16) -> bool {
    unsafe { d.QueryGetData(&fmt(cf)) == S_OK }
}

fn read_items(d: &IDataObject) -> Vec<Item> {
    let mut out = Vec::new();
    unsafe {
        if let Ok(mut m) = d.GetData(&fmt(CF_HDROP)) {
            let drop = HDROP(m.u.hGlobal.0);
            let n = DragQueryFileW(drop, u32::MAX, None);
            for i in 0..n {
                let len = DragQueryFileW(drop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(drop, i, Some(&mut buf));
                out.push(Item::File(PathBuf::from(String::from_utf16_lossy(
                    &buf[..len],
                ))));
            }
            ReleaseStgMedium(&mut m);
            return out;
        }
        if let Ok(mut m) = d.GetData(&fmt(CF_UNICODETEXT)) {
            let p = GlobalLock(m.u.hGlobal) as *const u16;
            if !p.is_null() {
                let mut len = 0;
                while *p.add(len) != 0 && len < 1_000_000 {
                    len += 1;
                }
                out.push(Item::Text(String::from_utf16_lossy(
                    std::slice::from_raw_parts(p, len),
                )));
                let _ = GlobalUnlock(m.u.hGlobal);
            }
            ReleaseStgMedium(&mut m);
        }
    }
    out
}

/// One drop target per window. `opens_shelf` is true for the hover strips
/// and the resting pill: dragging over them opens the panel on the shelf.
#[implement(IDropTarget)]
pub struct DropTarget {
    host: isize,
    accept: RefCell<bool>,
}

impl DropTarget {
    pub fn register(hwnd: HWND, host: HWND) {
        let t: IDropTarget = DropTarget {
            host: host.0 as isize,
            accept: RefCell::new(false),
        }
        .into();
        unsafe {
            let _ = RegisterDragDrop(hwnd, &t);
        }
    }

    fn post(&self, msg: u32) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.host as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let ok = data
            .as_ref()
            .map(|d| has_format(d, CF_HDROP) || has_format(d, CF_UNICODETEXT))
            .unwrap_or(false);
        *self.accept.borrow_mut() = ok;
        unsafe {
            *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
        }
        if ok {
            self.post(WM_APP_SHELF_HOVER);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            *effect = if *self.accept.borrow() {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            };
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if std::mem::replace(&mut *self.accept.borrow_mut(), false) {
            self.post(WM_APP_SHELF_LEAVE);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let items = data.as_ref().map(read_items).unwrap_or_default();
        unsafe {
            *effect = if items.is_empty() {
                DROPEFFECT_NONE
            } else {
                DROPEFFECT_COPY
            };
        }
        if !items.is_empty() {
            DROPPED.with(|d| d.borrow_mut().extend(items));
            self.post(WM_APP_SHELF_DROP);
        }
        Ok(())
    }
}

#[implement(IDropSource)]
struct DropSource;

impl IDropSource_Impl for DropSource_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (keys.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }
    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn hglobal_text(t: &str) -> Option<HGLOBAL> {
    let w: Vec<u16> = t.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2).ok()?;
        let p = GlobalLock(h) as *mut u16;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        let _ = GlobalUnlock(h);
        Some(h)
    }
}

fn hglobal_files(paths: &[PathBuf]) -> Option<HGLOBAL> {
    // DROPFILES header, then each path NUL-terminated, then a final NUL.
    let mut list: Vec<u16> = Vec::new();
    for p in paths {
        list.extend(p.as_os_str().to_string_lossy().encode_utf16());
        list.push(0);
    }
    list.push(0);
    let header = std::mem::size_of::<DROPFILES>();
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, header + list.len() * 2).ok()?;
        let base = GlobalLock(h) as *mut u8;
        if base.is_null() {
            return None;
        }
        let df = DROPFILES {
            pFiles: header as u32,
            pt: POINT::default(),
            fNC: false.into(),
            fWide: true.into(),
        };
        std::ptr::write_unaligned(base as *mut DROPFILES, df);
        std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, base.add(header), list.len() * 2);
        let _ = GlobalUnlock(h);
        Some(h)
    }
}

/// Copy an item to the clipboard: files as files (paste into Explorer,
/// mail, chat), text as text.
pub fn copy(owner: HWND, item: &Item) -> bool {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = match item {
            Item::File(p) => hglobal_files(std::slice::from_ref(p))
                .map(|h| SetClipboardData(CF_HDROP as u32, Some(HANDLE(h.0))).is_ok()),
            Item::Text(t) => hglobal_text(t)
                .map(|h| SetClipboardData(CF_UNICODETEXT as u32, Some(HANDLE(h.0))).is_ok()),
        }
        .unwrap_or(false);
        let _ = CloseClipboard();
        ok
    }
}

fn data_object(item: &Item) -> Option<IDataObject> {
    unsafe {
        match item {
            Item::File(p) => {
                // The shell builds a full data object (file contents, shortcuts, the works).
                let path = HSTRING::from(p.as_os_str());
                let shell: IShellItem = SHCreateItemFromParsingName(&path, None).ok()?;
                shell.BindToHandler(None, &BHID_DataObject).ok()
            }
            Item::Text(t) => {
                let d: IDataObject = SHCreateDataObject(None, None, None).ok()?;
                let h = hglobal_text(t)?;
                let medium = STGMEDIUM {
                    tymed: TYMED_HGLOBAL.0 as u32,
                    u: STGMEDIUM_0 { hGlobal: h },
                    pUnkForRelease: std::mem::ManuallyDrop::new(None),
                };
                d.SetData(&fmt(CF_UNICODETEXT), &medium, true).ok()?;
                Some(d)
            }
        }
    }
}

/// Drag an item out of the shelf. Blocks in OLE's own loop until dropped.
/// Returns true if it was dropped somewhere.
pub fn drag_out(item: &Item) -> bool {
    let Some(data) = data_object(item) else {
        return false;
    };
    let source: IDropSource = DropSource.into();
    let mut effect = DROPEFFECT_NONE;
    unsafe {
        let hr = DoDragDrop(
            &data,
            &source,
            DROPEFFECT_COPY | DROPEFFECT_LINK,
            &mut effect,
        );
        hr == DRAGDROP_S_DROP && effect != DROPEFFECT_NONE
    }
}
