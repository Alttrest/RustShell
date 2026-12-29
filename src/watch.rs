//! Keeps the desktop up to date when another program changes its folders or the Recycle Bin.
use super::*;

/// What Windows sends to the desktop window with each change.
pub const CHANGED: u32 = WM_APP + 53;
/// Asks the desktop window to read it again, from any thread.
pub const ASKED: u32 = WM_APP + 54;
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
    let mut lists = Vec::new();
    for folder in [desktop_dir(), known(&FOLDERID_PublicDesktop)] {
        if !folder.is_empty() {
            lists.push(ILCreateFromPathW(wide(&folder).as_ptr()));
        }
    }
    let mut bin = null_mut();
    SHGetKnownFolderIDList(&FOLDERID_RecycleBinFolder, 0, null_mut(), &mut bin);
    lists.push(bin);
    lists.retain(|list| !list.is_null());
    let entries: Vec<_> = lists
        .iter()
        .map(|list| SHChangeNotifyEntry {
            pidl: *list,
            fRecursive: 0,
        })
        .collect();
    let count = entries.len() as i32;
    SHChangeNotifyRegister(desk, SOURCES, EVENTS, CHANGED, count, entries.as_ptr());
    for list in lists {
        ILFree(list);
    }
    look_at_bin(desk);
}
pub unsafe fn received(h: HWND, change: WPARAM, process: LPARAM) {
    let mut lists = null_mut();
    let mut event = 0;
    let lock = SHChangeNotification_Lock(change as HANDLE, process as u32, &mut lists, &mut event);
    if !lock.is_null() {
        SHChangeNotification_Unlock(lock);
    }
    wait(h);
}
pub unsafe fn wait(h: HWND) {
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
    look_at_bin(h);
}
/// Finds out whether the Recycle Bin has something, which may take a while.
fn look_at_bin(h: HWND) {
    let desk = h as isize;
    std::thread::spawn(move || unsafe {
        let _co = Com::init();
        let mut info: SHQUERYRBINFO = zeroed();
        info.cbSize = size_of::<SHQUERYRBINFO>() as u32;
        let known = SHQueryRecycleBinW(null(), &mut info) >= 0;
        let full = known && info.i64NumItems > 0;
        if BIN_FULL.swap(full, Ordering::Relaxed) != full {
            PostMessageW(desk as HWND, ASKED, 0, 0);
        }
    });
}
pub fn empty_bin(h: HWND) {
    let desk = h as isize;
    std::thread::spawn(move || unsafe {
        let _co = Com::init();
        // Without an owner: the question would bring the desktop in front of the windows.
        SHEmptyRecycleBinW(null_mut(), null(), 0);
        PostMessageW(desk as HWND, ASKED, 0, 0);
    });
}
