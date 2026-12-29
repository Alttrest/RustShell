//! Keeps the desktop up to date when another program changes its folders.
use super::*;

/// What Windows sends to the desktop window with each change.
pub const CHANGED: u32 = WM_APP + 53;
/// The changes come in groups: the desktop is read again when they stop.
pub const TIMER: usize = 3;
const PAUSE: u32 = 200;

pub unsafe fn start(desk: HWND) {
    // SHCNRF_InterruptLevel, SHCNRF_ShellLevel and SHCNRF_NewDelivery.
    const SOURCES: i32 = 1 | 2 | 0x8000;
    const EVENTS: i32 = (SHCNE_CREATE
        | SHCNE_DELETE
        | SHCNE_RENAMEITEM
        | SHCNE_MKDIR
        | SHCNE_RMDIR
        | SHCNE_RENAMEFOLDER
        | SHCNE_UPDATEDIR
        | SHCNE_UPDATEITEM) as i32;
    let mut entries = Vec::new();
    for folder in [desktop_dir(), known(&FOLDERID_PublicDesktop)] {
        if folder.is_empty() {
            continue;
        }
        let pidl = ILCreateFromPathW(wide(&folder).as_ptr());
        if !pidl.is_null() {
            entries.push(SHChangeNotifyEntry {
                pidl,
                fRecursive: 0,
            });
        }
    }
    let count = entries.len() as i32;
    SHChangeNotifyRegister(desk, SOURCES, EVENTS, CHANGED, count, entries.as_ptr());
    for entry in entries {
        ILFree(entry.pidl);
    }
}
pub unsafe fn received(h: HWND, change: WPARAM, process: LPARAM) {
    let mut lists = null_mut();
    let mut event = 0;
    let lock = SHChangeNotification_Lock(change as HANDLE, process as u32, &mut lists, &mut event);
    if !lock.is_null() {
        SHChangeNotification_Unlock(lock);
    }
    SetTimer(h, TIMER, PAUSE, None);
}
/// Reads the desktop again. The timer goes on until it can be done.
pub unsafe fn refresh(h: HWND) {
    let Some(Ok(mut a)) = APP.get().map(|app| app.try_lock()) else {
        return;
    };
    // What is being dragged goes by the place of each icon.
    if a.drag.is_some() {
        return;
    }
    KillTimer(h, TIMER);
    if reload_desktop(&mut a) {
        InvalidateRect(h, null(), 0);
    }
}
