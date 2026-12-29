//! Extract and resample artwork off the UI thread. No cross-process icon handles are retained.
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc, Mutex};
pub fn finder(size: i32) -> Pixels {
    static CACHE: OnceLock<Mutex<HashMap<i32, Pixels>>> = OnceLock::new();
    let mut cache = CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap();
    cache
        .entry(size)
        .or_insert_with(|| {
            let n = 128;
            let mut bytes = vec![0u8; n * n * 4];
            for y in 0..n {
                for x in 0..n {
                    let mut sum = [0u32; 4];
                    for sy in 0..3 {
                        for sx in 0..3 {
                            let u = (x as f32 + (sx as f32 + 0.5) / 3.0) / n as f32;
                            let v = (y as f32 + (sy as f32 + 0.5) / 3.0) / n as f32;
                            let dx = (u - 0.5).abs() - 0.30;
                            let dy = (v - 0.5).abs() - 0.30;
                            if dx.max(0.0).hypot(dy.max(0.0)) > 0.20 {
                                continue;
                            }
                            let split = 0.51 - 0.09 * (v * std::f32::consts::PI).sin();
                            let mut rgb = if u < split {
                                [38.0 + 24.0 * v, 137.0 + 31.0 * v, 236.0]
                            } else {
                                [132.0 + 35.0 * v, 205.0 + 20.0 * v, 255.0]
                            };
                            let eye = (v > 0.29
                                && v < 0.44
                                && ((u - 0.26).abs() < 0.018 || (u - 0.72).abs() < 0.018));
                            let nose = v > 0.29 && v < 0.60 && (u - split).abs() < 0.012;
                            let smile = u > 0.22
                                && u < 0.79
                                && (v - (0.66 + 0.10 * (1.0 - ((u - 0.505) / 0.285).powi(2))))
                                    .abs()
                                    < 0.012;
                            if eye || nose || smile {
                                rgb = [20.0, 55.0, 99.0];
                            }
                            for k in 0..3 {
                                sum[k] += rgb[k] as u32;
                            }
                            sum[3] += 255;
                        }
                    }
                    let i = (y * n + x) * 4;
                    bytes[i] = (sum[2] / 9) as u8;
                    bytes[i + 1] = (sum[1] / 9) as u8;
                    bytes[i + 2] = (sum[0] / 9) as u8;
                    bytes[i + 3] = (sum[3] / 9) as u8;
                }
            }
            Pixels {
                w: n as i32,
                h: n as i32,
                bytes,
            }
            .resize(size)
        })
        .clone()
}
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::SIZE,
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
            SIIGBF_ICONONLY,
        },
    },
};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct Source {
    pub path: String,
    pub app: String,
    pub hwnd: isize,
}
impl Source {
    pub fn file(s: impl Into<String>) -> Self {
        Self {
            path: s.into(),
            app: String::new(),
            hwnd: 0,
        }
    }
    pub fn key(&self) -> String {
        if !self.app.is_empty() {
            format!("app:{}", self.app)
        } else if !self.path.is_empty() {
            self.path.to_lowercase()
        } else {
            format!("win:{}", self.hwnd)
        }
    }
    pub fn for_window(hwnd: HWND) -> Self {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            let (mut path, mut app) = process_art(pid);
            if path
                .to_ascii_lowercase()
                .ends_with("\\applicationframehost.exe")
            {
                let mut pair = (pid, 0u32);
                unsafe extern "system" fn child(w: HWND, lp: LPARAM) -> BOOL {
                    let pair = &mut *(lp as *mut (u32, u32));
                    let mut id = 0;
                    GetWindowThreadProcessId(w, &mut id);
                    if id != pair.0 && id != 0 {
                        pair.1 = id;
                        0
                    } else {
                        1
                    }
                }
                EnumChildWindows(hwnd, Some(child), &mut pair as *mut _ as isize);
                if pair.1 != 0 {
                    (path, app) = process_art(pair.1);
                }
            }
            Self {
                path,
                app,
                hwnd: hwnd as isize,
            }
        }
    }
}
pub fn process_art(pid: u32) -> (String, String) {
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return Default::default();
        }
        let mut b = [0u16; 4096];
        let mut n = b.len() as u32;
        let path = if QueryFullProcessImageNameW(proc, 0, b.as_mut_ptr(), &mut n) != 0 {
            from_wide(&b[..n as usize])
        } else {
            String::new()
        };
        let mut id = [0u16; 512];
        n = id.len() as u32;
        let app = if GetApplicationUserModelId(proc, &mut n, id.as_mut_ptr()) == 0 {
            from_wide(&id)
        } else {
            String::new()
        };
        CloseHandle(proc);
        (path, app)
    }
}
unsafe fn as_pixels(bmp: HBITMAP) -> Option<Pixels> {
    let mut b: BITMAP = zeroed();
    if GetObjectW(bmp, size_of::<BITMAP>() as i32, &mut b as *mut _ as _) == 0 {
        return None;
    }
    let (w, h) = (b.bmWidth, b.bmHeight.abs());
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
        return None;
    }
    let mut bytes = vec![0; (w * h * 4) as usize];
    let dc = CreateCompatibleDC(null_mut());
    let n = GetDIBits(
        dc,
        bmp,
        0,
        h as u32,
        bytes.as_mut_ptr().cast(),
        &mut bitmap_info(w, h),
        DIB_RGB_COLORS,
    );
    DeleteDC(dc);
    if n != h {
        return None;
    }
    let mut result = Pixels { w, h, bytes };
    if !result.has_pixels() {
        return None;
    }
    // A few image providers return straight alpha instead of premultiplied BGRA.
    if result
        .bytes
        .chunks_exact(4)
        .any(|p| p[3] > 0 && p[3] < 225 && p[..3].iter().any(|&x| x > p[3].saturating_add(3)))
    {
        for p in result.bytes.chunks_exact_mut(4) {
            let a = p[3] as u32;
            for x in &mut p[..3] {
                *x = ((*x as u32 * a + 127) / 255) as u8
            }
        }
    }
    Some(result)
}
unsafe fn shell_image(path: &str, size: i32) -> Option<Pixels> {
    let s = wide(path);
    let factory: IShellItemImageFactory =
        SHCreateItemFromParsingName(PCWSTR(s.as_ptr()), None).ok()?;
    let b = factory
        .GetImage(
            SIZE { cx: size, cy: size },
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        )
        .ok()?
        .0;
    if b.is_null() {
        return None;
    }
    let pix = as_pixels(b);
    DeleteObject(b);
    pix
}
/// Copy into our own 32-bit buffer, including correct transparency for legacy AND-mask icons.
pub unsafe fn from_icon(h: HICON) -> Option<Pixels> {
    if h.is_null() {
        return None;
    }
    let mut info: ICONINFO = zeroed();
    if GetIconInfo(h, &mut info) == 0 {
        return None;
    }
    let mut b: BITMAP = zeroed();
    let color = !info.hbmColor.is_null();
    GetObjectW(
        if color { info.hbmColor } else { info.hbmMask },
        size_of::<BITMAP>() as i32,
        &mut b as *mut _ as _,
    );
    if color {
        DeleteObject(info.hbmColor);
    }
    if !info.hbmMask.is_null() {
        DeleteObject(info.hbmMask);
    }
    let (w, hg) = (b.bmWidth, if color { b.bmHeight } else { b.bmHeight / 2 });
    if !(1..=1024).contains(&w) || !(1..=1024).contains(&hg) {
        return None;
    }
    let mut canvas = Surface::new(w, hg)?;
    canvas.bytes().fill(0);
    if DrawIconEx(canvas.dc, 0, 0, h, w, hg, 0, null_mut(), DI_NORMAL) == 0 {
        return None;
    }
    let mut v = Pixels {
        w,
        h: hg,
        bytes: canvas.bytes().to_vec(),
    };
    if !v.has_pixels() {
        canvas.bytes().fill(255);
        DrawIconEx(canvas.dc, 0, 0, h, w, hg, 0, null_mut(), DI_NORMAL);
        for (p, q) in v
            .bytes
            .chunks_exact_mut(4)
            .zip(canvas.bytes().chunks_exact(4))
        {
            p[3] = 255 - q[0].saturating_sub(p[0]);
        }
    }
    v.has_pixels().then_some(v)
}
unsafe fn binary_icon(path: &str, index: i32) -> Option<Pixels> {
    let path = wide(path);
    let mut best = None;
    for n in [256, 64, 48, 32] {
        let mut ic = null_mut();
        if PrivateExtractIconsW(
            path.as_ptr(),
            index,
            n,
            n,
            &mut ic,
            null_mut(),
            1,
            LR_DEFAULTCOLOR,
        ) == 1
            && !ic.is_null()
        {
            let img = from_icon(ic);
            DestroyIcon(ic);
            if let Some(img) = img {
                if img.w >= 48 {
                    return Some(img);
                }
                best = Some(img)
            }
        }
    }
    best
}
unsafe fn stock_icon(id: SHSTOCKICONID) -> Option<Pixels> {
    let mut info: SHSTOCKICONINFO = zeroed();
    info.cbSize = size_of::<SHSTOCKICONINFO>() as u32;
    if SHGetStockIconInfo(id, SHGSI_ICON, &mut info) < 0 {
        return None;
    }
    // The handle is of a small one, but it also tells where the others are.
    let image = binary_icon(&from_wide(&info.szPath), info.iIcon).or_else(|| from_icon(info.hIcon));
    DestroyIcon(info.hIcon);
    image
}
unsafe fn shortcut_icon(path: &str) -> Option<Pixels> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let persist: IPersistFile = link.cast().ok()?;
    let path = wide(path);
    persist.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
    let mut buf = [0u16; 32768];
    let mut index = 0;
    if link.GetIconLocation(&mut buf, &mut index).is_ok() {
        let location = from_wide(&buf);
        if !location.is_empty() {
            let input = wide(&location);
            let mut expanded = [0u16; 32768];
            let n = windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
                input.as_ptr(),
                expanded.as_mut_ptr(),
                expanded.len() as u32,
            );
            let location = if n > 0 && n as usize <= expanded.len() {
                from_wide(&expanded)
            } else {
                location
            };
            if let Some(img) = binary_icon(&location, index) {
                return Some(img);
            }
        }
    }
    buf.fill(0);
    if link.GetPath(&mut buf, null_mut(), 0).is_ok() {
        let target = from_wide(&buf);
        if target.to_ascii_lowercase().ends_with(".exe") {
            return binary_icon(&target, 0);
        }
    }
    None
}
unsafe fn window_icon(h: HWND) -> Option<Pixels> {
    if h.is_null() || IsWindow(h) == 0 {
        return None;
    }
    for (id, class) in [(ICON_BIG, GCLP_HICON), (ICON_SMALL2, GCLP_HICONSM)] {
        let mut result = 0;
        SendMessageTimeoutW(
            h,
            WM_GETICON,
            id as usize,
            px(96) as isize,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            45,
            &mut result,
        );
        for ic in [result as HICON, GetClassLongPtrW(h, class) as HICON] {
            if !ic.is_null() {
                let own = CopyIcon(ic);
                if !own.is_null() {
                    let v = from_icon(own);
                    DestroyIcon(own);
                    if v.is_some() {
                        return v;
                    }
                }
            }
        }
    }
    None
}
pub fn read(src: &Source) -> Option<(Pixels, &'static str)> {
    unsafe {
        let path = &src.path;
        if !src.app.is_empty() {
            if let Some(v) = shell_image(&format!(r"shell:AppsFolder\{}", src.app), 256) {
                return Some((v, "AppsFolder"));
            }
        }
        if let Some(full) = BIN_ICONS.iter().position(|name| name == path) {
            return stock_icon([SIID_RECYCLER, SIID_RECYCLERFULL][full]).map(|v| (v, "Stock"));
        }
        let exe = path.to_ascii_lowercase().ends_with(".exe");
        if path.to_ascii_lowercase().ends_with(".lnk") {
            if let Some(v) = shortcut_icon(path) {
                return Some((v, "Shortcut"));
            }
        }
        if exe {
            if let Some(v) = binary_icon(path, 0) {
                return Some((v, "EXE"));
            }
        }
        if !path.is_empty() {
            if let Some(v) = shell_image(path, 256) {
                return Some((v, "ShellItem"));
            }
        }
        if let Some(v) = window_icon(src.hwnd as HWND) {
            return Some((v, "WM_GETICON"));
        }
        if !path.is_empty() {
            let mut info: SHFILEINFOW = zeroed();
            if SHGetFileInfoW(
                wide(path).as_ptr(),
                0,
                &mut info,
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            ) != 0
                && !info.hIcon.is_null()
            {
                let p = from_icon(info.hIcon);
                DestroyIcon(info.hIcon);
                if let Some(v) = p {
                    return Some((v, "SHGetFileInfo"));
                }
            }
        }
        // Shell-provided type icons also work for missing shortcuts and inaccessible files.
        let folder = std::path::Path::new(path).is_dir();
        let fallback = if folder {
            "folder".to_string()
        } else {
            let ext = std::path::Path::new(path)
                .extension()
                .unwrap_or_default()
                .to_string_lossy();
            if ext.is_empty() || ext.eq_ignore_ascii_case("lnk") {
                "file.exe".into()
            } else {
                format!("file.{ext}")
            }
        };
        let mut info: SHFILEINFOW = zeroed();
        if SHGetFileInfoW(
            wide(&fallback).as_ptr(),
            if folder { 0x10 } else { 0x80 },
            &mut info,
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        ) != 0
            && !info.hIcon.is_null()
        {
            let p = from_icon(info.hIcon);
            DestroyIcon(info.hIcon);
            if let Some(v) = p {
                return Some((v, "Shell type"));
            }
        }
        None
    }
}
struct Ready {
    key: String,
    pixels: Option<(Pixels, &'static str)>,
}
pub struct Cache {
    tx: mpsc::Sender<(String, Source)>,
    rx: mpsc::Receiver<Ready>,
    pending: HashSet<String>,
    pub originals: HashMap<String, (Pixels, &'static str)>,
    sizes: HashMap<(String, i32), Pixels>,
    fail: HashMap<String, Instant>,
}
impl Cache {
    pub fn dark_icon(&self, src: &Source) -> bool {
        let Some((img, _)) = self.originals.get(&src.key()) else {
            return false;
        };
        let mut light = 0u64;
        let mut count = 0u64;
        for p in img.bytes.chunks_exact(4).step_by(5) {
            if p[3] > 180 {
                light += p[2] as u64 * 54 + p[1] as u64 * 183 + p[0] as u64 * 19;
                count += 1;
            }
        }
        count > 0 && light < count * 256 * 85
    }
    pub fn new() -> Self {
        let (tx, todo) = mpsc::channel::<(String, Source)>();
        let (finished, rx) = mpsc::channel();
        let pool = Arc::new(Mutex::new(todo));
        for _ in 0..3 {
            let (queue, tx) = (pool.clone(), finished.clone());
            std::thread::spawn(move || {
                let _co = Com::init();
                loop {
                    let request = { queue.lock().unwrap().recv() };
                    let Ok((key, item)) = request else { break };
                    let pixels = read(&item);
                    if tx.send(Ready { key, pixels }).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            tx,
            rx,
            pending: HashSet::new(),
            originals: HashMap::new(),
            sizes: HashMap::new(),
            fail: HashMap::new(),
        }
    }
    pub fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Ok(done) = self.rx.try_recv() {
            self.pending.remove(&done.key);
            if let Some((img, source)) = done.pixels {
                self.originals.insert(done.key, (img, source));
                changed = true;
            } else {
                self.fail.insert(done.key, Instant::now());
            }
        }
        changed
    }
    pub fn waiting(&self) -> usize {
        self.pending.len()
    }
    pub fn request(&mut self, src: &Source) {
        let key = src.key();
        if self.originals.contains_key(&key) || self.pending.contains(&key) {
            return;
        }
        if let Some(t) = self.fail.get(&key) {
            if t.elapsed() < Duration::from_secs(90) {
                return;
            }
        }
        self.pending.insert(key.clone());
        let _ = self.tx.send((key, src.clone()));
    }
    pub fn draw(&mut self, c: &mut Surface, area: R, size: i32, src: &Source, label: &str) {
        self.request(src);
        let key = src.key();
        if let Some((img, _)) = self.originals.get(&key) {
            let n = px(size);
            let p = self.sizes.entry((key, n)).or_insert_with(|| img.resize(n));
            c.bitmap(area, p);
            return;
        }
        let b = area.center(size);
        let folder = std::path::Path::new(&src.path).is_dir();
        c.glyph(
            b,
            if folder { "\u{e8b7}" } else { "\u{e71d}" },
            size * 4 / 5,
            if folder { 0xe7a735 } else { BLUE },
        );
    }
    pub fn trim(&mut self, active: &HashSet<String>) {
        if self.originals.len() > 330 {
            self.originals.retain(|k, _| active.contains(k));
            self.sizes.retain(|(k, _), _| active.contains(k));
            self.fail.clear();
        }
    }
}
