use super::*;
use icons::Source;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell as ws;
pub fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
}
pub fn roaming() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default())
}
pub fn windows() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
}
pub fn system(file: &str) -> String {
    windows()
        .join("System32")
        .join(file)
        .to_string_lossy()
        .into_owned()
}
pub fn arke() -> String {
    let bundled = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(r"RustFiles\rustfiles.exe")));
    bundled
        .filter(|p| p.is_file())
        .unwrap_or_else(|| local().join(r"Programs\RustFiles\rustfiles.exe"))
        .to_string_lossy()
        .into_owned()
}
pub fn use_arke() -> bool {
    fs::read_to_string(local().join(r"RustShell\file-manager.txt"))
        .is_ok_and(|v| v.trim() == "rustfiles")
}
pub fn terminal() -> String {
    let wt = local().join(r"Microsoft\WindowsApps\wt.exe");
    if wt.is_file() {
        wt.to_string_lossy().into_owned()
    } else {
        system("cmd.exe")
    }
}
pub fn known(id: &windows_sys::core::GUID) -> String {
    unsafe {
        let mut p = null_mut();
        if SHGetKnownFolderPath(id, 0, null_mut(), &mut p) < 0 || p.is_null() {
            return String::new();
        }
        let s = windows::core::PWSTR(p).to_string().unwrap_or_default();
        CoTaskMemFree(p.cast());
        s
    }
}
pub fn desktop_dir() -> String {
    known(&FOLDERID_Desktop)
}
pub fn profile() -> String {
    std::env::var("USERPROFILE").unwrap_or_default()
}
pub fn settings_file() -> PathBuf {
    local().join("RustShell").join("layout.json")
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub hide_desktop_icons: bool,
    pub desktop_sort: u8,
    pub large_desktop_icons: bool,
    pub desk: HashMap<String, (i32, i32)>,
    pub pins: Vec<(String, String)>,
    pub hide: bool,
    pub small: bool,
    pub align_left: bool,
    pub show_ext: bool,
    pub background: String,
    pub initialized: bool,
}
impl Preferences {
    pub fn load() -> Self {
        let mut prefs: Self = fs::read(settings_file())
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        if !prefs.initialized {
            prefs.initialized = true;
            if use_arke() {
                prefs.pins.push(("RustFiles".into(), arke()));
            } else {
                prefs
                    .pins
                    .push(("Dosya Gezgini".into(), system("explorer.exe")));
            }
            prefs.pins.push(("Terminal".into(), terminal()));
            let folder =
                roaming().join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
            for de in fs::read_dir(folder).into_iter().flatten().flatten() {
                let p = de.path();
                let title = label(&p, false);
                if p.extension().is_some_and(|s| s.eq_ignore_ascii_case("lnk"))
                    && !matches!(
                        fold(&title).as_str(),
                        "file explorer"
                            | "dosya gezgini"
                            | "arka"
                            | "arke"
                            | "terminal"
                            | "windows terminal"
                    )
                {
                    prefs.pins.push((title, p.to_string_lossy().to_string()))
                }
            }
        }
        prefs
    }
    /// Side of the desktop icons.
    pub fn icon_size(&self) -> i32 {
        if self.large_desktop_icons {
            58
        } else if self.small {
            32
        } else {
            40
        }
    }
    pub fn save(&self) {
        let p = settings_file();
        let _ = fs::create_dir_all(p.parent().unwrap());
        if let Ok(buf) = serde_json::to_vec_pretty(self) {
            let tmp = p.with_extension("new");
            if fs::write(&tmp, buf).is_ok() {
                let _ = fs::rename(&tmp, p);
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub target: String,
    pub icon: Source,
    pub folder: bool,
}
impl Item {
    pub fn new(name: &str, target: impl Into<String>) -> Self {
        let target = target.into();
        let mut icon = Source::file(target.clone());
        if let Some(id) = target.strip_prefix(r"shell:AppsFolder\") {
            icon.app = id.to_string();
        }
        if target.eq_ignore_ascii_case(&terminal()) && target.to_lowercase().ends_with("wt.exe") {
            icon.app = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()
        }
        if target.starts_with("ms-settings:") {
            icon.path = windows()
                .join(r"ImmersiveControlPanel\SystemSettings.exe")
                .to_string_lossy()
                .to_string();
        }
        Self {
            name: name.into(),
            target,
            icon,
            folder: false,
        }
    }
    pub fn dir(name: &str, path: String) -> Self {
        Self {
            folder: true,
            ..Self::new(name, path)
        }
    }
}
pub fn label(p: &Path, show_ext: bool) -> String {
    let ext = p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let strip = ext == "lnk" || ext == "url" || (!show_ext && !p.is_dir());
    (if strip { p.file_stem() } else { p.file_name() })
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .replace(['ı', 'İ'], "i")
        .replace('\u{307}', "")
        .replace('ü', "u")
        .replace('ö', "o")
        .replace('ç', "c")
        .replace('ş', "s")
        .replace('ğ', "g")
}
/// The Recycle Bin is on the desktop, but not in its folder.
const BIN: &str = "shell:RecycleBinFolder";
pub static BIN_FULL: AtomicBool = AtomicBool::new(false);
/// The paths its icon goes by, empty and full.
pub const BIN_ICONS: [&str; 2] = ["recycler:empty", "recycler:full"];
pub fn is_bin(item: &Item) -> bool {
    item.target == BIN
}
fn bin_item() -> Item {
    let mut item = Item::new("Geri Dönüşüm Kutusu", BIN);
    item.icon.path = BIN_ICONS[BIN_FULL.load(Ordering::Relaxed) as usize].into();
    item
}
pub fn read_desktop(show_ext: bool) -> Vec<Item> {
    let mut items = Vec::new();
    for folder in [desktop_dir(), known(&FOLDERID_PublicDesktop)] {
        if folder.is_empty() {
            continue;
        }
        for f in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(meta) = f.metadata() else { continue };
            if meta.file_attributes() & 6 != 0 {
                continue;
            }
            let p = f.path();
            let name = label(&p, show_ext);
            if name.is_empty() || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let mut item = Item::new(&name, p.to_string_lossy().into_owned());
            item.folder = meta.is_dir();
            items.push(item);
        }
    }
    items.push(bin_item());
    items.sort_by_key(|it| (!is_bin(it), !it.folder, fold(&it.name)));
    items
}
pub fn desktop_pos(items: &[Item], prefs: &Preferences, w: i32, h: i32) -> Vec<R> {
    let (cw, ch) = cell(prefs);
    let rows = ((h - BAR - 8) / ch).max(1);
    let cols = ((w - 8) / cw).max(1);
    let slots = rows * cols;
    let mut occupied = HashSet::new();
    let mut placed = vec![None; items.len()];
    for (i, item) in items.iter().enumerate() {
        if let Some(&(x, y)) = prefs.desk.get(&item.target) {
            if (0..cols).contains(&x) && (0..rows).contains(&y) && occupied.insert(x * rows + y) {
                placed[i] = Some(x * rows + y);
            }
        }
    }
    let mut next = 0;
    placed
        .into_iter()
        .map(|pos| {
            let slot = pos.unwrap_or_else(|| {
                while occupied.contains(&next) {
                    next += 1
                }
                let n = next;
                next += 1;
                n
            });
            if slot >= slots {
                return r(-cw, -ch, cw, ch);
            }
            r(6 + slot / rows * cw, 5 + slot % rows * ch, cw - 2, ch - 2)
        })
        .collect()
}
pub fn move_desktop(
    items: &[Item],
    prefs: &mut Preferences,
    selected: &[usize],
    dx: i32,
    dy: i32,
    w: i32,
    h: i32,
) {
    let (cw, ch) = cell(prefs);
    let cols = ((w - 8) / cw).max(1);
    let rows = ((h - BAR - 8) / ch).max(1);
    let positions = desktop_pos(items, prefs, w, h);
    let mut used = std::collections::HashSet::new();
    let mut moving = Vec::new();
    for (i, b) in positions.iter().enumerate() {
        if b.x < 0 {
            continue;
        }
        let pos = (
            ((b.x - 6) / cw).clamp(0, cols - 1),
            ((b.y - 5) / ch).clamp(0, rows - 1),
        );
        if selected.contains(&i) {
            moving.push((i, pos));
        } else {
            used.insert(pos);
            prefs.desk.insert(items[i].target.clone(), pos);
        }
    }
    let mut sx = dx;
    let mut sy = dy;
    for (_, (x, y)) in &moving {
        sx = sx.clamp(-*x, cols - 1 - *x);
        sy = sy.clamp(-*y, rows - 1 - *y);
    }
    for (i, (x, y)) in moving {
        let desired = (x + sx, y + sy);
        let mut dest = desired;
        if used.contains(&dest) {
            let mut best = None;
            for cx in 0..cols {
                for cy in 0..rows {
                    if !used.contains(&(cx, cy)) {
                        let distance = (cx - desired.0).abs() + (cy - desired.1).abs();
                        if best.is_none_or(|(d, _)| distance < d) {
                            best = Some((distance, (cx, cy)));
                        }
                    }
                }
            }
            let Some((_, free)) = best else { continue };
            dest = free;
        }
        used.insert(dest);
        prefs.desk.insert(items[i].target.clone(), dest);
    }
    prefs.save();
}
pub fn sort_desktop(items: &mut [Item], mode: u8) {
    items.sort_by_key(|it| {
        let meta = fs::metadata(&it.target).ok();
        let size = meta.as_ref().map_or(0, |m| m.len());
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        (
            !is_bin(it),
            !it.folder,
            match mode {
                1 => size,
                2 => u64::MAX - modified,
                _ => 0,
            },
            fold(&it.name),
        )
    });
}
pub fn cell(p: &Preferences) -> (i32, i32) {
    if p.large_desktop_icons {
        (116, 116)
    } else if p.small {
        (82, 78)
    } else {
        (98, 96)
    }
}
pub fn wallpaper(w: i32, h: i32, custom: &str) -> Option<Pixels> {
    let mut file = [0; 32768];
    unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            file.len() as u32,
            file.as_mut_ptr() as _,
            0,
        );
    }
    let paths = [
        PathBuf::from(custom),
        PathBuf::from(from_wide(&file)),
        roaming().join(r"Microsoft\Windows\Themes\TranscodedWallpaper"),
        windows().join(r"Web\Wallpaper\Windows\img0.jpg"),
    ];
    for p in paths {
        if !p.is_file() {
            continue;
        }
        let Ok(reader) = image::ImageReader::open(p).and_then(|r| r.with_guessed_format()) else {
            continue;
        };
        if let Ok(img) = reader.decode() {
            let mut pixels = img
                .resize_to_fill(w as u32, h as u32, image::imageops::FilterType::Triangle)
                .into_rgba8()
                .into_raw();
            for c in pixels.chunks_exact_mut(4) {
                c.swap(0, 2)
            }
            return Some(Pixels {
                w,
                h,
                bytes: pixels,
            });
        }
    }
    None
}
pub fn quick_items() -> Vec<Item> {
    vec![
        Item::new("RustFiles", arke()),
        Item::new("Terminal", terminal()),
        Item::new("Ayarlar", "ms-settings:"),
        Item::new("Görev Yöneticisi", system("Taskmgr.exe")),
        Item::new("Not Defteri", system("notepad.exe")),
        Item::new("Hesap Makinesi", system("calc.exe")),
        Item::dir("Masaüstü", desktop_dir()),
        Item::dir("İndirilenler", known(&FOLDERID_Downloads)),
        Item::dir("Belgeler", known(&FOLDERID_Documents)),
        Item::dir("Resimler", known(&FOLDERID_Pictures)),
        Item::dir("Müzik", known(&FOLDERID_Music)),
        Item::dir("Videolar", known(&FOLDERID_Videos)),
    ]
}
unsafe fn get_name(item: &ws::IShellItem, kind: ws::SIGDN) -> String {
    let Ok(p) = item.GetDisplayName(kind) else {
        return String::new();
    };
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(p.0.cast());
    s
}
pub fn app_catalog() -> Vec<Item> {
    let mut apps = Vec::new();
    unsafe {
        if let Ok(folder) = ws::SHGetKnownFolderItem::<_, ws::IShellItem>(
            &ws::FOLDERID_AppsFolder,
            ws::KF_FLAG_DEFAULT,
            None,
        ) {
            if let Ok(list) =
                folder.BindToHandler::<_, ws::IEnumShellItems>(None, &ws::BHID_EnumItems)
            {
                for _ in 0..4096 {
                    let mut next = [None];
                    let mut got = 0;
                    if list.Next(&mut next, Some(&mut got)).is_err() || got != 1 {
                        break;
                    }
                    let Some(it) = next[0].take() else { break };
                    let name = get_name(&it, ws::SIGDN_NORMALDISPLAY);
                    let id = get_name(&it, ws::SIGDN_PARENTRELATIVEPARSING);
                    if name.is_empty() || id.is_empty() {
                        continue;
                    }
                    let path = get_name(&it, ws::SIGDN_FILESYSPATH);
                    let target = if !path.is_empty() && Path::new(&path).is_file() {
                        path
                    } else {
                        format!(r"shell:AppsFolder\{id}")
                    };
                    if matches!(
                        fold(&name).as_str(),
                        "file explorer" | "dosya gezgini" | "windows explorer"
                    ) {
                        continue;
                    }
                    apps.push(Item::new(&name, target));
                }
            }
        }
    }
    let mut names: HashSet<_> = apps.iter().map(|a| fold(&a.name)).collect();
    for folder in [known(&FOLDERID_Programs), known(&FOLDERID_CommonPrograms)] {
        if folder.is_empty() {
            continue;
        }
        let mut stack = vec![(PathBuf::from(folder), 0)];
        while let Some((dir, depth)) = stack.pop() {
            for de in fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = de.path();
                let Ok(meta) = de.metadata() else { continue };
                if meta.file_attributes() & 0x406 != 0 {
                    continue;
                }
                if meta.is_dir() && depth < 6 {
                    stack.push((path, depth + 1));
                    continue;
                }
                if !path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("lnk"))
                {
                    continue;
                }
                let name = label(&path, false);
                let key = fold(&name);
                if matches!(
                    key.as_str(),
                    "file explorer" | "dosya gezgini" | "windows explorer"
                ) {
                    continue;
                }
                if names.insert(key) {
                    apps.push(Item::new(&name, path.to_string_lossy().to_string()))
                }
            }
        }
    }
    apps.sort_by_key(|it| fold(&it.name));
    apps.dedup_by(|a, b| a.target == b.target);
    apps
}
pub fn results(query: &str, apps: &[Item], desktop: &[Item], quick: &[Item]) -> Vec<Item> {
    if query.is_empty() {
        return apps.to_vec();
    }
    let q = fold(query.trim());
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for a in quick.iter().chain(apps).chain(desktop) {
        let n = fold(&a.name);
        let english_name = fold(&ui::tr(&a.name));
        if (q.split_whitespace().all(|word| n.contains(word))
            || q.split_whitespace().all(|word| english_name.contains(word)))
            && seen.insert(n.clone())
        {
            let rank = if n == q {
                0
            } else if n.starts_with(&q) {
                1
            } else {
                2
            };
            found.push((rank, n, a.clone()))
        }
    }
    found.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    found.into_iter().map(|v| v.2).collect()
}
pub fn arke_folder(path: &str) -> bool {
    if !use_arke() {
        return shell_open(&system("explorer.exe"), path, "");
    }
    let mut cmd = Command::new(arke());
    if !path.is_empty() {
        cmd.arg(path);
    }
    cmd.spawn().is_ok()
}
pub fn shell_open(path: &str, args: &str, verb: &str) -> bool {
    if path.trim().is_empty() {
        return false;
    }
    let (p, a, v) = (wide(path), wide(args), wide(verb));
    unsafe {
        (ShellExecuteW(
            null_mut(),
            if verb.is_empty() { null() } else { v.as_ptr() },
            p.as_ptr(),
            if args.is_empty() { null() } else { a.as_ptr() },
            null(),
            SW_SHOWNORMAL,
        ) as isize)
            > 32
    }
}
pub fn launch(item: &Item) -> bool {
    let target = &item.target;
    if item.folder || Path::new(target).is_dir() || (is_bin(item) && use_arke()) {
        return arke_folder(target);
    }
    if target.eq_ignore_ascii_case(&arke()) {
        return Command::new(arke()).spawn().is_ok();
    }
    if target.eq_ignore_ascii_case("explorer.exe")
        || target.eq_ignore_ascii_case(&windows().join("explorer.exe").to_string_lossy())
    {
        return arke_folder("");
    }
    if let Some(id) = target.strip_prefix(r"shell:AppsFolder\") {
        if id.contains('!') {
            unsafe {
                if let Ok(manager) = CoCreateInstance::<_, ws::IApplicationActivationManager>(
                    &ws::ApplicationActivationManager,
                    None,
                    CLSCTX_LOCAL_SERVER,
                ) {
                    if manager
                        .ActivateApplication(
                            windows::core::PCWSTR(wide(id).as_ptr()),
                            None,
                            ws::AO_NONE,
                        )
                        .is_ok()
                    {
                        return true;
                    }
                }
            }
        }
    }
    shell_open(target, "", "")
}
pub fn run_input(line: &str) -> bool {
    let input = line.trim();
    if input.is_empty() {
        return false;
    }
    if Path::new(input).exists() {
        return launch(&Item::new("", input));
    }
    let (exe, args) = if let Some(s) = input.strip_prefix('"') {
        s.split_once('"').unwrap_or((s, ""))
    } else {
        input.split_once(char::is_whitespace).unwrap_or((input, ""))
    };
    if args.trim().is_empty() {
        launch(&Item::new("", exe))
    } else {
        shell_open(exe, args.trim(), "open")
    }
}
pub fn launch_background(item: Item) {
    std::thread::spawn(move || {
        let _co = Com::init();
        if !launch(&item) {
            message(&format!(
                "{} açılamadı. Uygulama veya dosya taşınmış olabilir.",
                item.name
            ));
        }
    });
}
pub fn clipboard_text() -> String {
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return String::new();
        }
        let mut s = String::new();
        let data = GetClipboardData(13);
        if !data.is_null() {
            let p = GlobalLock(data);
            if !p.is_null() {
                s = from_wide(std::slice::from_raw_parts(
                    p.cast(),
                    (GlobalSize(data) / 2).min(4096),
                ));
                GlobalUnlock(data);
            }
        }
        CloseClipboard();
        s
    }
}
pub fn copy_text(owner: HWND, s: &str) {
    unsafe {
        let t = wide(s);
        if OpenClipboard(owner) == 0 {
            return;
        }
        let h = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h);
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p.cast(), t.len());
                GlobalUnlock(h);
                if EmptyClipboard() == 0 || SetClipboardData(13, h).is_null() {
                    GlobalFree(h);
                }
            } else {
                GlobalFree(h);
            }
        }
        CloseClipboard();
    }
}
pub fn command_hidden(exe: &Path, args: &[&str]) -> bool {
    Command::new(exe)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .is_ok()
}
pub fn message(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            ui::wide(s).as_ptr(),
            wide("RustShell").as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}
pub fn confirm(s: &str) -> bool {
    unsafe {
        MessageBoxW(
            null_mut(),
            ui::wide(s).as_ptr(),
            wide("RustShell").as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_SETFOREGROUND,
        ) == IDYES
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_turkish() {
        assert_eq!(fold("İNDİRİLENLER ı I"), "indirilenler i i");
        assert_eq!(
            results("gorev", &[Item::new("Görev Yöneticisi", "x")], &[], &[]).len(),
            1
        );
    }
    #[test]
    fn the_recycle_bin_goes_first() {
        for mode in 0..3 {
            let mut items = vec![
                Item::dir("A", "no such folder".into()),
                Item::new("B", "no such file"),
                bin_item(),
            ];
            sort_desktop(&mut items, mode);
            assert!(is_bin(&items[0]), "{mode}");
        }
    }
    #[test]
    fn grid_collisions() {
        let mut p = Preferences::default();
        p.desk.insert("a".into(), (0, 0));
        p.desk.insert("b".into(), (0, 0));
        let it = vec![Item::new("a", "a"), Item::new("b", "b")];
        let out = desktop_pos(&it, &p, 1920, 1080);
        assert_ne!(out[0], out[1]);
    }
}
