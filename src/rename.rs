//! Changing the name of a desktop icon, in a box over its text.
use super::*;

const EM_SETSEL: u32 = 0xB1;
/// Posted to the desktop when the box closes with a new name.
pub const DONE: u32 = WM_APP + 52;

/// The box, and the path of what it renames.
static OPEN: Mutex<Option<(isize, PathBuf)>> = Mutex::new(None);
/// The path, and the name written for it.
static WRITTEN: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);
static EDIT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// `text` is where the name of the icon is, in the desktop.
pub unsafe fn start(desk: HWND, item: &Item, text: R) {
    close(false);
    let place = text.raw();
    let handle = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        wide("EDIT").as_ptr(),
        wide(&item.name).as_ptr(),
        WS_POPUP | WS_BORDER | (ES_CENTER | ES_AUTOHSCROLL) as u32,
        place.left,
        place.top,
        place.right - place.left,
        place.bottom - place.top,
        desk,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if handle.is_null() {
        return;
    }
    static FONT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
    if FONT.load(Ordering::Relaxed) == 0 {
        FONT.store(graphics::text_font(12) as isize, Ordering::Relaxed);
    }
    SendMessageW(handle, WM_SETFONT, FONT.load(Ordering::Relaxed) as usize, 0);
    // All of it, without the extension.
    let stem = match Path::new(&item.name).file_stem() {
        Some(stem) if !item.folder => stem.to_string_lossy().encode_utf16().count() as isize,
        _ => -1,
    };
    SendMessageW(handle, EM_SETSEL, 0, stem);
    let old = SetWindowLongPtrW(handle, GWLP_WNDPROC, procedure as *const () as isize);
    EDIT.store(old, Ordering::Relaxed);
    *OPEN.lock().unwrap() = Some((handle as isize, PathBuf::from(&item.target)));
    ShowWindow(handle, SW_SHOW);
    SetForegroundWindow(handle);
    SetFocus(handle);
    // Activating the box raises its owner too.
    send_desktop_back(desk);
}
/// Closes the box, if it is open.
pub unsafe fn close(accept: bool) {
    // Destroying it takes the focus away, which calls this again.
    let Some((handle, path)) = OPEN.lock().unwrap().take() else {
        return;
    };
    let handle = handle as HWND;
    let mut text = [0u16; 512];
    let length = GetWindowTextW(handle, text.as_mut_ptr(), text.len() as i32).max(0);
    let desk = GetWindow(handle, GW_OWNER);
    DestroyWindow(handle);
    send_desktop_back(desk);
    if accept {
        let name = String::from_utf16_lossy(&text[..length as usize]);
        *WRITTEN.lock().unwrap() = Some((path, name));
        PostMessageW(desk, DONE, 0, 0);
    }
}
/// Gives the written name. Returns the path before and after, if it changed.
pub fn apply(show_ext: bool) -> Result<Option<(String, String)>, String> {
    let Some((path, name)) = WRITTEN.lock().unwrap().take() else {
        return Ok(None);
    };
    let real = path.file_name().unwrap_or_default().to_string_lossy();
    // What is shown may hide the extension.
    let shown = label(&path, show_ext);
    let hidden = real.strip_prefix(shown.as_str()).unwrap_or_default();
    let name = name.trim().trim_end_matches('.');
    if name.is_empty() || name == shown {
        return Ok(None);
    }
    if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("Bu ad kullanılamaz".into());
    }
    let new = path.with_file_name(format!("{name}{hidden}"));
    let (before, after) = (path.to_string_lossy(), new.to_string_lossy());
    // Renaming would replace a file.
    if new.exists() && before.to_lowercase() != after.to_lowercase() {
        return Err("Bu adda başka bir öğe var".into());
    }
    std::fs::rename(&path, &new).map_err(|e| e.to_string())?;
    Ok(Some((before.into_owned(), after.into_owned())))
}
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const ENTER: usize = 13;
    const ESCAPE: usize = 27;
    match m {
        WM_KEYDOWN if w == ENTER || w == ESCAPE => {
            close(w == ENTER);
            return 0;
        }
        WM_CHAR if w == ENTER || w == ESCAPE => return 0,
        WM_KILLFOCUS => {
            close(true);
            if IsWindow(h) == 0 {
                return 0;
            }
        }
        _ => (),
    }
    let old = std::mem::transmute::<isize, WNDPROC>(EDIT.load(Ordering::Relaxed));
    CallWindowProcW(old, h, m, w, l)
}
