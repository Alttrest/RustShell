//! What the menu of a desktop icon does with its file: the clipboard, archives and shortcuts.
use super::*;
use std::{fs, io};

const CF_HDROP: u32 = 15;
const COPY: u32 = 1;
const MOVE: u32 = 2;

fn drop_effect() -> u32 {
    unsafe { RegisterClipboardFormatW(wide("Preferred DropEffect").as_ptr()) }
}
/// The clipboard has to be open.
unsafe fn set_data(format: u32, data: &[u8]) -> bool {
    let block = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if block.is_null() {
        return false;
    }
    let target = GlobalLock(block);
    if !target.is_null() {
        std::ptr::copy_nonoverlapping(data.as_ptr(), target.cast(), data.len());
        GlobalUnlock(block);
        if !SetClipboardData(format, block).is_null() {
            return true;
        }
    }
    GlobalFree(block);
    false
}
/// Puts files in the clipboard, as the file managers do.
pub unsafe fn copy(owner: HWND, paths: &[String], cut: bool) {
    if paths.is_empty() || OpenClipboard(owner) == 0 {
        return;
    }
    // DROPFILES: where the paths start, a point, and that they are UTF-16.
    let mut data = Vec::new();
    for field in [20u32, 0, 0, 0, 1] {
        data.extend(field.to_le_bytes());
    }
    for path in paths {
        data.extend(wide(path).iter().flat_map(|c| c.to_le_bytes()));
    }
    data.extend([0, 0]);
    EmptyClipboard();
    if set_data(CF_HDROP, &data) {
        let effect = if cut { MOVE } else { COPY };
        set_data(drop_effect(), &effect.to_le_bytes());
    }
    CloseClipboard();
}
pub fn can_paste() -> bool {
    unsafe { IsClipboardFormatAvailable(CF_HDROP) != 0 }
}
/// The files in the clipboard, and whether they are to be moved.
unsafe fn copied(owner: HWND) -> (Vec<String>, bool) {
    let mut paths = Vec::new();
    let mut cut = false;
    if OpenClipboard(owner) == 0 {
        return (paths, cut);
    }
    let files = GetClipboardData(CF_HDROP) as HDROP;
    if !files.is_null() {
        for i in 0..DragQueryFileW(files, u32::MAX, null_mut(), 0) {
            let mut path = vec![0; DragQueryFileW(files, i, null_mut(), 0) as usize + 1];
            DragQueryFileW(files, i, path.as_mut_ptr(), path.len() as u32);
            path.pop();
            paths.push(String::from_utf16_lossy(&path));
        }
    }
    let effect = GetClipboardData(drop_effect());
    if !effect.is_null() && GlobalSize(effect) >= 4 {
        let value: *const u32 = GlobalLock(effect).cast();
        if !value.is_null() {
            cut = value.read_unaligned() & MOVE != 0;
            GlobalUnlock(effect);
        }
    }
    CloseClipboard();
    (paths, cut)
}
/// Copies or moves the files in the clipboard to a folder.
pub unsafe fn paste(owner: HWND, folder: &str) {
    let (mut paths, cut) = copied(owner);
    let folder = PathBuf::from(folder);
    let is_here = |path: &String| Path::new(path).parent() == Some(folder.as_path());
    if cut {
        paths.retain(|path| !is_here(path));
    }
    if paths.is_empty() {
        return;
    }
    let again = paths.iter().any(is_here);
    let owner = owner as isize;
    std::thread::spawn(move || unsafe {
        let _co = Com::init();
        let mut from: Vec<u16> = paths.iter().flat_map(|path| wide(path)).collect();
        from.push(0);
        let mut to = wide(&folder.to_string_lossy());
        to.push(0);
        let mut op: SHFILEOPSTRUCTW = zeroed();
        op.wFunc = if cut { FO_MOVE } else { FO_COPY };
        op.pFrom = from.as_ptr();
        op.pTo = to.as_ptr();
        op.fFlags = FOF_ALLOWUNDO as u16;
        if again {
            // A copy next to the original.
            op.fFlags |= FOF_RENAMEONCOLLISION as u16;
        }
        let done = SHFileOperationW(&mut op) == 0;
        if cut && done && OpenClipboard(owner as HWND) != 0 {
            // They are no longer where it says.
            EmptyClipboard();
            CloseClipboard();
        }
        reload();
    });
}
/// Shows the desktop as it is now. Not for the thread of the windows.
unsafe fn reload() {
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        reload_desktop(&mut a);
        InvalidateRect(a.desk as HWND, null(), 0);
    }
}
/// A path with that name that nothing has.
fn free_path(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let mut path = folder.join(format!("{name}.{extension}"));
    let mut n = 2;
    while path.exists() {
        path = folder.join(format!("{name} ({n}).{extension}"));
        n += 1;
    }
    path
}
/// The name without the extension, which folders do not have.
fn stem(path: &Path) -> String {
    let name = if path.is_dir() {
        path.file_name()
    } else {
        path.file_stem()
    };
    name.unwrap_or_default().to_string_lossy().into_owned()
}
/// Makes a ZIP next to the first one.
pub fn compress(paths: Vec<String>) {
    std::thread::spawn(move || {
        let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        let Some((first, folder)) = paths.first().and_then(|p| Some((p, p.parent()?))) else {
            return;
        };
        let target = free_path(folder, &stem(first), "zip");
        let result = archive(&target, &paths);
        if result.is_err() {
            let _ = fs::remove_file(&target);
        }
        unsafe { reload() };
        if let Err(e) = result {
            message(&e.to_string());
        }
    });
}
fn archive(target: &Path, paths: &[PathBuf]) -> io::Result<()> {
    let mut zip = zip::ZipWriter::new(fs::File::create_new(target)?);
    let mut pending: Vec<(PathBuf, String)> = Vec::new();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        pending.push((path.clone(), name.into_owned()));
    }
    while let Some((path, name)) = pending.pop() {
        let found = fs::symlink_metadata(&path)?;
        if found.file_type().is_symlink() {
            continue;
        }
        let mut options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(found.len() >= u32::MAX as u64);
        if let Some(time) = found.modified().ok().and_then(zip_time) {
            options = options.last_modified_time(time);
        }
        if found.is_dir() {
            zip.add_directory(name.as_str(), options)?;
            for child in fs::read_dir(&path)? {
                let child = child?;
                let inside = format!("{name}/{}", child.file_name().to_string_lossy());
                pending.push((child.path(), inside));
            }
        } else {
            zip.start_file(name.as_str(), options)?;
            io::copy(&mut fs::File::open(&path)?, &mut zip)?;
        }
    }
    zip.finish()?;
    Ok(())
}
fn zip_time(time: std::time::SystemTime) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let t = chrono::DateTime::<chrono::Local>::from(time);
    zip::DateTime::from_date_and_time(
        u16::try_from(t.year()).ok()?,
        t.month() as u8,
        t.day() as u8,
        t.hour() as u8,
        t.minute() as u8,
        t.second() as u8,
    )
    .ok()
}
/// Makes a shortcut next to it.
pub fn shortcut(path: &str) -> Result<(), String> {
    let path = Path::new(path);
    let folder = path.parent().unwrap_or(path);
    let name = format!("{} - {}", stem(path), ui::tr("Kısayol"));
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    if extension == "lnk" || extension == "url" {
        // One to the same place.
        let target = free_path(folder, &name, &extension.to_string_lossy());
        return fs::copy(path, target)
            .map(|_| ())
            .map_err(|e| e.to_string());
    }
    let target = free_path(folder, &name, "lnk");
    unsafe { save_shortcut(path, folder, &target) }.map_err(|e| e.message())
}
unsafe fn save_shortcut(path: &Path, folder: &Path, target: &Path) -> windows::core::Result<()> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    let [path, folder, target] = [path, folder, target].map(|p| wide(&p.to_string_lossy()));
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    link.SetPath(PCWSTR(path.as_ptr()))?;
    link.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
    let file: IPersistFile = link.cast()?;
    file.Save(PCWSTR(target.as_ptr()), true)
}
pub unsafe fn properties(owner: HWND, path: &str) {
    const FILE_PATH: u32 = 2;
    SHObjectProperties(owner, FILE_PATH as _, wide(path).as_ptr(), null());
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn a_folder_is_archived_with_all_it_has() {
        let root = std::env::temp_dir().join(format!("rustshell-zip-{}", std::process::id()));
        let folder = root.join("My things");
        fs::create_dir_all(folder.join("empty")).unwrap();
        fs::create_dir_all(folder.join("inside")).unwrap();
        fs::write(folder.join("inside/café.txt"), "text".repeat(5000)).unwrap();
        let target = free_path(&root, &stem(&folder), "zip");
        archive(&target, &[folder]).unwrap();
        let size = fs::metadata(&target).unwrap().len();
        let mut zip = zip::ZipArchive::new(fs::File::open(&target).unwrap()).unwrap();
        let mut names: Vec<_> = zip.file_names().map(str::to_owned).collect();
        names.sort();
        let mut text = String::new();
        zip.by_name("My things/inside/café.txt")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        let next = free_path(&root, "My things", "zip");
        drop(zip);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            names,
            [
                "My things/",
                "My things/empty/",
                "My things/inside/",
                "My things/inside/café.txt"
            ]
        );
        assert_eq!(text, "text".repeat(5000));
        assert!(size < 2000);
        assert!(next.ends_with("My things (2).zip"));
    }
}
