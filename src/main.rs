#![windows_subsystem = "windows"]
use std::{
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{
        Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        DataExchange::*,
        LibraryLoader::*,
        Memory::*,
        Threading::*,
    },
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
mod audio;
mod calendar;
mod desktop_menu;
mod effects;
mod files;
mod glass;
mod graphics;
mod icons;
mod manager_view;
mod media;
mod metrics;
mod network;
mod platform;
mod processes;
mod recording;
mod rename;
mod settings_view;
mod snipping;
mod switcher;
mod tasks;
mod theme;
mod thumbnail;
mod ui;
mod watch;
mod weather;
mod widget;
mod workarea;
use graphics::*;
use platform::*;
const BAR: i32 = 48;
static DPI: AtomicU32 = AtomicU32::new(96);
static LAST_MOUSE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static VOLUME_DRAG: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-2);
static APP: OnceLock<Mutex<App>> = OnceLock::new();
static MAC_BAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ORIGINAL_WORKAREA: OnceLock<Mutex<RECT>> = OnceLock::new();
static DOCK_AREA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn set_dock_workarea(mac: bool) {
    unsafe {
        if DOCK_AREA.swap(mac, Ordering::Relaxed) == mac {
            return;
        }
        let original = ORIGINAL_WORKAREA.get_or_init(|| {
            let mut rect: RECT = zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0);
            Mutex::new(rect)
        });
        let mut rect = *original.lock().unwrap();
        if mac {
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                rect = info.rcMonitor;
            }
        }
        SystemParametersInfoW(SPI_SETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 2);
    }
}
fn dock_step(progress: f32, target: f32) -> f32 {
    if target > progress {
        (progress + 0.16).min(target)
    } else if target < progress {
        (progress - 0.12).max(target)
    } else {
        progress
    }
}
#[cfg(test)]
mod dock_tests {
    use super::dock_step;
    #[test]
    fn endpoints_remain_still() {
        for target in [0.0, 1.0] {
            let mut p = 1.0 - target;
            for _ in 0..30 {
                p = dock_step(p, target);
            }
            assert_eq!(p, target);
            for _ in 0..30 {
                assert_eq!(dock_step(p, target), target);
            }
        }
    }
}
// GDI surfaces stay on the UI thread that created them.
thread_local! {
    static DESKTOP_BASE:std::cell::RefCell<Option<(u64,Surface)>>=const{std::cell::RefCell::new(None)};
    static DESKTOP_FRAME:std::cell::RefCell<Option<Surface>>=const{std::cell::RefCell::new(None)};
}
static CLOSING: OnceLock<Mutex<std::collections::HashSet<isize>>> = OnceLock::new();
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}
pub struct Com(bool);
impl Com {
    pub fn init() -> Self {
        Self(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 })
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
struct App {
    fullscreen_fit: Option<workarea::Fit>,
    settings: settings_view::Settings,
    weather: weather::Weather,
    widget: widget::Widget,
    effects: effects::Effects,
    desktop_menu: desktop_menu::DesktopMenu,
    weather_panel: isize,
    weather_city_edit: String,
    calendar: calendar::Calendar,
    switch_state: switcher::Switcher,
    capture_panel: isize,
    capture_delay: u64,
    record_duration: u64,
    capture_due: Option<(Instant, bool)>,
    preview_group: Vec<isize>,
    preview_thumbs: Vec<isize>,
    preview_cell: i32,
    metrics: metrics::Metrics,
    process_query: String,
    notice: isize,
    notice_time: Instant,
    notice_path: Option<PathBuf>,
    notice_thumb: Option<Pixels>,
    snip: isize,
    snip_image: Option<Pixels>,
    snip_drag: Option<(i32, i32, i32, i32)>,
    manager_view: manager_view::View,
    manager: isize,
    process_all: Vec<processes::Entry>,
    processes: Vec<processes::Entry>,
    process_last: Instant,
    cache: icons::Cache,
    catalog: Vec<Item>,
    prefs: Preferences,
    tasks: Vec<tasks::Task>,
    pins: Vec<Item>,
    desktop: Vec<Item>,
    wallpaper: Option<Pixels>,
    sound: audio::Audio,
    sessions: Vec<audio::Session>,
    media: media::Track,
    bar: isize,
    bar_hidden: bool,
    bar_shape: (bool, i32, i32),
    dock_progress: f32,
    dock_activity: Instant,
    dock_dirty: bool,
    dock_hover: Option<usize>,
    desk: isize,
    menu: isize,
    popup: isize,
    recent: Vec<isize>,
    preview: isize,
    thumb: isize,
    preview_task: isize,
    hover_task: isize,
    hover_since: Instant,
    selection: Option<usize>,
    selected: Vec<usize>,
    drag: Option<(i32, i32, i32, i32)>,
    search: String,
    menu_focus: Option<usize>,
    drag_item: Option<usize>,
    undo_desktop: Option<std::collections::HashMap<String, (i32, i32)>>,
    search_window: isize,
    saved: Vec<(isize, u32)>,
    last: Instant,
    clock_minute: i64,
    /// The active window when the bar was last painted.
    marked: isize,
    desktop_drag_frame: bool,
}
impl App {
    fn new() -> Self {
        let mut prefs = Preferences::load();
        for (name, target) in &mut prefs.pins {
            if matches!(
                fold(name).as_str(),
                "arke" | "rustfiles" | "file explorer" | "dosya gezgini"
            ) {
                if use_arke() {
                    *name = "RustFiles".into();
                    *target = arke();
                } else {
                    *name = "Dosya Gezgini".into();
                    *target = system("explorer.exe");
                }
            }
        }
        let catalog = app_catalog();
        let mut desktop = read_desktop(prefs.show_ext);
        sort_desktop(&mut desktop, prefs.desktop_sort);
        let mut pins: Vec<Item> = prefs
            .pins
            .iter()
            .map(|(n, p)| Item::new(n, p.clone()))
            .collect();
        if !pins.iter().any(|p| fold(&p.name).starts_with("firefox")) {
            if let Some(firefox) = catalog.iter().find(|p| fold(&p.name) == "firefox") {
                pins.push(firefox.clone());
            }
        }
        let (w, h) = screen();
        Self {
            fullscreen_fit: None,
            settings: settings_view::Settings::new(),
            weather: weather::Weather::new(),
            widget: widget::Widget::load(),
            effects: effects::Effects::load(),
            desktop_menu: Default::default(),
            weather_panel: 0,
            weather_city_edit: String::new(),
            calendar: calendar::Calendar::new(),
            switch_state: switcher::Switcher::new(),
            capture_panel: 0,
            capture_delay: 0,
            record_duration: 0,
            capture_due: None,
            preview_group: Vec::new(),
            preview_thumbs: Vec::new(),
            preview_cell: 196,
            metrics: metrics::Metrics::default(),
            process_query: String::new(),
            notice: 0,
            notice_time: Instant::now(),
            notice_path: None,
            notice_thumb: None,
            snip: 0,
            snip_image: None,
            snip_drag: None,
            manager_view: Default::default(),
            manager: 0,
            process_all: Vec::new(),
            processes: Vec::new(),
            process_last: Instant::now(),
            cache: icons::Cache::new(),
            catalog,
            desktop,
            wallpaper: wallpaper(px(w), px(h), &prefs.background),
            prefs,
            tasks: tasks::scan(&[]),
            pins,
            sound: audio::read(),
            sessions: audio::sessions(),
            media: media::Track::default(),
            bar: 0,
            bar_hidden: false,
            bar_shape: (false, 0, 0),
            dock_progress: 1.0,
            dock_activity: Instant::now(),
            dock_dirty: true,
            dock_hover: None,
            desk: 0,
            menu: 0,
            popup: 0,
            recent: Vec::new(),
            preview: 0,
            thumb: 0,
            preview_task: 0,
            hover_task: 0,
            hover_since: Instant::now(),
            selection: None,
            selected: Vec::new(),
            drag: None,
            search: String::new(),
            menu_focus: None,
            drag_item: None,
            undo_desktop: None,
            search_window: 0,
            saved: Vec::new(),
            last: Instant::now(),
            clock_minute: 0,
            marked: 0,
            desktop_drag_frame: false,
        }
    }
    fn slots(&self) -> Vec<tasks::Slot> {
        let slots = tasks::slots(&self.pins, &self.tasks);
        if !self.settings.options.mac_bar {
            return slots;
        }
        let mut seen = std::collections::HashSet::new();
        let mut slots: Vec<_> = slots
            .into_iter()
            .filter(|slot| {
                let key = slot
                    .hwnd
                    .and_then(|h| self.tasks.iter().find(|t| t.hwnd == h))
                    .map(switcher::group_key);
                key.is_none_or(|k| seen.insert(k))
            })
            .collect();
        slots.retain(|s| !s.item.target.eq_ignore_ascii_case(&arke()));
        let middle = slots.len() / 2;
        slots.insert(
            middle,
            tasks::Slot {
                item: Item::new("Başlat", "rustshell:start"),
                hwnd: None,
                pinned: true,
            },
        );
        slots
    }
    fn dock_windows(&self, hwnd: isize) -> Vec<isize> {
        let Some(task) = self.tasks.iter().find(|t| t.hwnd == hwnd) else {
            return vec![hwnd];
        };
        let key = switcher::group_key(task);
        self.tasks
            .iter()
            .filter(|t| switcher::group_key(t) == key)
            .map(|t| t.hwnd)
            .collect()
    }
    fn search_suggestions(&self) -> Vec<Item> {
        let mut seen = std::collections::HashSet::new();
        self.pins
            .iter()
            .chain(self.catalog.iter())
            .filter(|it| !it.target.is_empty() && seen.insert(it.target.to_lowercase()))
            .take(6)
            .cloned()
            .collect()
    }
    fn bar_height(&self) -> i32 {
        if self.settings.options.mac_bar {
            76
        } else {
            BAR
        }
    }
    fn slot_offset(&self) -> i32 {
        if self.settings.options.mac_bar {
            88
        } else {
            230
        }
    }
    fn start(&self, w: i32) -> i32 {
        let n = self.slots().len() as i32;
        ((w - (self.slot_offset() - 6
            + n * 44
            + if self.settings.options.mac_bar { 54 } else { 0 }))
            / 2)
        .max(if self.settings.options.mac_bar {
            18
        } else {
            145
        })
    }
    fn update_bar_shape(&mut self) {
        if self.bar == 0 {
            return;
        }
        let (w, sh) = screen();
        let mac = self.settings.options.mac_bar;
        let start = self.start(w);
        let end = start + self.slot_offset() + self.slots().len() as i32 * 44;
        MAC_BAR.store(mac, Ordering::Relaxed);
        set_dock_workarea(mac);
        let shape = (mac, start, end);
        if self.bar_shape == shape {
            return;
        }
        self.bar_shape = shape;
        unsafe {
            let win = self.bar as HWND;
            let height = self.bar_height();
            let (left, width) = if mac {
                (start - 12, end - start + 66)
            } else {
                (0, w)
            };
            SetWindowPos(
                win,
                HWND_TOPMOST,
                px(left),
                px(sh - height),
                px(width),
                px(height),
                SWP_NOACTIVATE,
            );
            let ex = GetWindowLongPtrW(win, GWL_EXSTYLE);
            SetWindowRgn(win, null_mut(), 1);
            SetWindowLongPtrW(
                win,
                GWL_EXSTYLE,
                if mac {
                    ex | WS_EX_LAYERED as isize
                } else {
                    ex & !(WS_EX_LAYERED as isize)
                },
            );
            self.dock_progress = if mac { 0.0 } else { 1.0 };
            self.dock_activity = Instant::now() - Duration::from_secs(2);
            self.dock_dirty = true;
            self.dock_hover = None;
            if mac {
                SetWindowPos(
                    win,
                    null_mut(),
                    px(left),
                    px(sh - 2),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            InvalidateRect(win, null(), 0);
            let _ = sh;
        }
    }
    fn animate_dock(&mut self) {
        if !self.settings.options.mac_bar || self.bar == 0 || self.bar_hidden {
            return;
        }
        unsafe {
            let (sw, sh) = screen();
            let height = self.bar_height();
            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            let mut b: RECT = zeroed();
            GetWindowRect(self.bar as HWND, &mut b);
            let (_, start, end) = self.bar_shape;
            let slot_count = ((end - start - self.slot_offset()) / 44).max(0);
            let near = pt.y >= px(sh - 2)
                || (self.dock_progress > 0.1
                    && pt.y >= b.top + px(8)
                    && pt.y < b.bottom
                    && pt.x >= px(start - 14)
                    && pt.x < px(end + 56));
            let slot_x = dip(pt.x) - start - self.slot_offset();
            let hover = if self.dock_progress > 0.95
                && pt.y >= b.top + px(13)
                && pt.y < b.top + px(62)
                && slot_x >= 0
                && (slot_x / 44) < slot_count
            {
                Some((slot_x / 44) as usize)
            } else {
                None
            };
            if hover != self.dock_hover {
                self.dock_hover = hover;
                self.dock_dirty = true;
                InvalidateRect(self.bar as HWND, null(), 0);
            }
            let keep = near
                || self.menu != 0
                || self.popup != 0
                || self.calendar.hwnd != 0
                || self.preview != 0;
            if keep {
                self.dock_activity = Instant::now();
            }
            let target = if self.dock_activity.elapsed() < Duration::from_millis(1200) {
                1.0
            } else {
                0.0
            };
            let next = dock_step(self.dock_progress, target);
            if next != self.dock_progress {
                self.dock_progress = next;
                let eased = next * next * (3.0 - 2.0 * next);
                let y = sh - height + ((1.0 - eased) * (height - 2) as f32).round() as i32;
                SetWindowPos(
                    self.bar as HWND,
                    null_mut(),
                    b.left,
                    px(y),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING,
                );
            }
        }
    }
    fn paint(&mut self, kind: isize, w: i32, h: i32) -> Surface {
        let mut c = Surface::new(px(w), px(h)).unwrap();
        match kind {
            1 => self.paint_desktop(&mut c, w, h),
            15 => self.widget.draw(&mut c, &self.weather, w, h),
            16 => desktop_menu::draw(&mut c, self),
            17 => {
                c.round(r(0, 0, w, h), 20, 0xc5d2e3);
                c.round(r(1, 1, w - 2, h - 2), 19, 0xf3f6fb);
                c.text(r(20, 12, w - 65, 30), "Hava ayarları", 18, 600, INK);
                c.glyph(r(w - 40, 12, 28, 28), "\u{e8bb}", 16, INK);
                c.text(
                    r(20, 48, w - 40, 22),
                    "Şehir · boş bırakılırsa otomatik",
                    12,
                    400,
                    SUB,
                );
                c.round(r(18, 74, w - 36, 34), 10, 0xffffff);
                c.input(
                    r(26, 74, w - 52, 34),
                    &self.weather_city_edit,
                    "Otomatik konum",
                    14,
                    true,
                );
                c.round(r(w - 118, 120, 100, 32), 10, 0x3167cd);
                c.center(r(w - 118, 120, 100, 32), "Kaydet", 13, 600, WHITE);
            }
            2 => self.paint_menu(&mut c, w, h),
            3 => self.paint_volume(&mut c, w, h),
            7 => {
                if let Some(ref img) = self.snip_image {
                    snipping::draw(&mut c, img, self.snip_drag);
                }
            }
            9 => {
                c.fill(r(0, 0, w, h), 0xf1f4f9);
                c.glyph(r(14, 3, 28, 32), "\u{e722}", 17, BLUE);
                c.text(r(46, 3, w - 95, 32), "Ekran Alıntısı", 15, 600, INK);
                c.glyph(r(w - 38, 3, 28, 32), "\u{e8bb}", 14, INK);
                c.fill(r(12, 37, w - 24, 1), 0xd3dae5);
                if let Some((due, _)) = self.capture_due {
                    let secs = due
                        .saturating_duration_since(Instant::now())
                        .as_secs_f64()
                        .ceil() as u64;
                    c.center(
                        r(12, 42, w - 24, 66),
                        &format!("Çekim başlıyor · {secs} sn   × İptal"),
                        19,
                        600,
                        INK,
                    );
                } else if recording::active() {
                    c.round(r(14, 47, 130, 52), 12, 0xb52c37);
                    c.center(r(14, 47, 130, 52), "■ Kaydı durdur", 15, 600, WHITE);
                    c.text(r(158, 47, w - 180, 52), "Ekran kaydı sürüyor", 16, 600, INK);
                } else {
                    for (i, (glyph, label)) in [
                        ("\u{e722}", "Görüntü"),
                        ("\u{e714}", "Video"),
                        ("\u{e823}", "Süre"),
                        ("\u{e916}", "Geri sayım"),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let x = 12 + i as i32 * 134;
                        c.round(r(x, 47, 128, 62), 12, if i == 0 { 0xd6e8ff } else { WHITE });
                        c.glyph(r(x + 8, 57, 28, 38), glyph, 19, BLUE);
                        let text = match i {
                            2 => {
                                if self.record_duration == 0 {
                                    "Süre · ∞".to_string()
                                } else {
                                    format!("Süre · {}s", self.record_duration)
                                }
                            }
                            3 => {
                                if self.capture_delay == 0 {
                                    "Geri sayım".to_string()
                                } else {
                                    format!("Geri · {}s", self.capture_delay)
                                }
                            }
                            _ => label.to_string(),
                        };
                        c.text(r(x + 39, 55, 86, 47), &text, 12, 600, INK);
                    }
                }
            }
            8 => {
                c.fill(r(0, 0, w, h), 0xf4f6fb);
                c.round(r(10, 10, 100, 76), 8, 0xd7deea);
                if let Some(ref thumb) = self.notice_thumb {
                    c.bitmap(r(12, 12, 96, 72), thumb);
                } else {
                    c.glyph(r(30, 23, 60, 48), "\u{e91b}", 24, BLUE);
                }
                c.text(
                    r(120, 10, w - 132, 26),
                    if self
                        .notice_path
                        .as_ref()
                        .is_some_and(|p| p.extension().is_some_and(|e| e == "mp4"))
                    {
                        "Video kaydedildi"
                    } else {
                        "Ekran alıntısı kaydedildi"
                    },
                    15,
                    600,
                    INK,
                );
                c.text(
                    r(120, 38, w - 132, 23),
                    if self
                        .notice_path
                        .as_ref()
                        .is_some_and(|p| p.extension().is_some_and(|e| e == "mp4"))
                    {
                        "Videos / RustShell"
                    } else {
                        "Panoya kopyalandı"
                    },
                    12,
                    400,
                    SUB,
                );
                c.text(
                    r(120, 63, w - 132, 25),
                    "Sağ tık · seçenekler",
                    12,
                    400,
                    BLUE,
                );
            }
            6 => {
                self.manager_view.paint(
                    &mut c,
                    &mut self.cache,
                    w,
                    h,
                    &self.processes,
                    &self.tasks,
                    &self.process_query,
                    &self.metrics,
                );
            }
            5 => {
                c.fill(r(0, 0, w, h), 0xeef1f8);
                c.text(
                    r(12, 5, w - 48, 28),
                    self.tasks
                        .iter()
                        .find(|t| t.hwnd == self.preview_task)
                        .map(|t| t.title.as_str())
                        .unwrap_or("Pencere"),
                    13,
                    600,
                    INK,
                );
                c.glyph(r(w - 34, 4, 28, 28), "\u{e8bb}", 13, INK);
                c.round(r(10, 37, w - 20, h - 47), 8, 0x303744);
            }
            10 => {
                c.fill(r(0, 0, w, h), 0xf3f3f3);
                for (i, id) in self.preview_group.iter().enumerate() {
                    if let Some(t) = self.tasks.iter().find(|t| t.hwnd == *id) {
                        let x = 8 + i as i32 * self.preview_cell;
                        self.cache
                            .draw(&mut c, r(x + 3, 5, 23, 26), 16, &t.icon, &t.title);
                        c.text(
                            r(x + 30, 4, self.preview_cell - 38, 29),
                            &t.title,
                            12,
                            400,
                            INK,
                        );
                        c.round(r(x + 2, 38, self.preview_cell - 10, 112), 3, 0xb5b5b5);
                        for line in 0..108 {
                            let shade = 245 - (line * 92 / 108);
                            let col = ((shade << 16) | (shade << 8) | shade) as u32;
                            c.fill(r(x + 4, 40 + line, self.preview_cell - 14, 1), col);
                        }
                        self.cache.draw(
                            &mut c,
                            r(x + 4, 40, self.preview_cell - 14, 108),
                            30,
                            &t.icon,
                            &t.title,
                        );
                    }
                }
            }
            11 => {
                c.fill(r(0, 0, w, h), 0x222630);
                if let Some(ref wall) = self.switch_state.wall {
                    c.sample_background(wall, r(0, 0, w, h));
                }
            }
            12 => {
                self.calendar.paint(&mut c, w, h);
            }
            13 => {
                self.settings.paint(&mut c, w, h);
            }
            15 => {
                static BACKDROP: OnceLock<Pixels> = OnceLock::new();
                let img = BACKDROP.get_or_init(|| {
                    let rgb = image::load_from_memory(include_bytes!("../docs/demo-backdrop.jpg"))
                        .unwrap()
                        .to_rgba8();
                    let (w, h) = rgb.dimensions();
                    let mut bytes = rgb.into_raw();
                    for p in bytes.chunks_exact_mut(4) {
                        p.swap(0, 2);
                    }
                    Pixels {
                        w: w as i32,
                        h: h as i32,
                        bytes,
                    }
                });
                c.sample_background(img, r(0, 0, w, h));
            }
            14 => {
                c.fill(r(0, 0, w, h), 0xe2ded5);
                c.round(r(14, 14, w - 28, 50), 23, WHITE);
                c.glyph(r(26, 20, 34, 38), "\u{e721}", 22, 0x111111);
                c.input(
                    r(70, 18, w - 100, 42),
                    &self.search,
                    "Uygulama ve dosya ara",
                    17,
                    true,
                );
                if !self.search.is_empty() {
                    let list = platform::results(
                        &self.search,
                        &self.catalog,
                        &self.desktop,
                        &quick_items(),
                    );
                    for (i, it) in list.iter().take(6).enumerate() {
                        let y = 76 + i as i32 * 51;
                        c.round(
                            r(16, y, w - 32, 47),
                            12,
                            if i == 0 { 0xd5e5fc } else { WHITE },
                        );
                        self.cache
                            .draw(&mut c, r(25, y + 4, 39, 39), 32, &it.icon, &it.name);
                        c.text(r(76, y, w - 96, 47), &it.name, 15, 500, INK);
                    }
                } else {
                    for (i, it) in self.search_suggestions().iter().enumerate() {
                        let x = (w - 6 * 76) / 2 + i as i32 * 76;
                        self.cache
                            .draw(&mut c, r(x, 92, 68, 55), 40, &it.icon, &it.name);
                        c.center(r(x, 148, 68, 24), &it.name, 11, 400, INK);
                    }
                    c.center(
                        r(30, 194, w - 60, 44),
                        "Uygulama, dosya ve klasörleri arayın",
                        15,
                        400,
                        SUB,
                    );
                }
            }
            4 => {
                self.switch_state
                    .paint(&mut c, w, h, &mut self.cache, &self.sessions);
            }
            _ => self.paint_bar(&mut c, w, h),
        }
        c
    }
    fn paint_mac_bar(&mut self, c: &mut Surface, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xeff1f2);
        let start = 12;
        let slots = self.slots();
        let end = start + self.slot_offset() + slots.len() as i32 * 44;
        let dock = r(start - 12, 10, end - start + 66, h - 17);
        c.round(dock, 14, 0xeff1f2);
        c.bitmap(r(start, 18, 40, 40), &icons::finder(px(40)));
        c.glyph(r(start + 45, 18, 37, 40), "\u{e721}", 22, 0x111111);
        c.round(r(start + 84, 22, 1, 32), 1, 0x90909b);
        for (i, slot) in slots.iter().enumerate() {
            let x = start + self.slot_offset() + i as i32 * 44;
            let size = if self.dock_hover == Some(i) { 44 } else { 38 };
            if self.dock_hover == Some(i) {
                c.blend_round(r(x - 3, 12, 48, 48), 18, 0x95c9ff, 24);
            }
            if slot.item.target == "rustshell:start" {
                let y = if size == 44 { 11 } else { 17 };
                c.round(r(x + 2, y, 38, 38), 10, 0x4e80d8);
                for row in 0..3 {
                    for col in 0..3 {
                        let colors = [
                            0xffc65d, 0xff795f, 0x80d9ff, 0x96e788, 0xbc9dff, 0xff92c2, 0x79baff,
                            0xffffff, 0x8de3d7,
                        ];
                        c.round(
                            r(x + 7 + col * 9, y + 7 + row * 9, 7, 7),
                            2,
                            colors[(row * 3 + col) as usize],
                        );
                    }
                }
            } else {
                let area = r(x, if size == 44 { 11 } else { 17 }, 42, 42);
                if self.cache.dark_icon(&slot.item.icon) {
                    c.round(area.center(size - 2), 9, 0xe5e7eb);
                }
                self.cache
                    .draw(c, area, size, &slot.item.icon, &slot.item.name);
            }
            if slot.hwnd.is_some() {
                c.round(r(x + 19, h - 13, 5, 5), 3, 0xf2f2f5);
            }
        }
        c.round(r(end + 2, 22, 1, 32), 1, 0x90909b);
        let date = chrono::Local::now();
        c.round(r(end + 9, 19, 38, 38), 9, WHITE);
        c.round(r(end + 9, 19, 38, 12), 6, 0xf35a50);
        c.center(
            r(end + 9, 30, 38, 26),
            &date.format("%d").to_string(),
            17,
            600,
            INK,
        );
    }
    fn paint_bar(&mut self, c: &mut Surface, w: i32, h: i32) {
        if self.settings.options.mac_bar {
            self.paint_mac_bar(c, w, h);
            return;
        }
        let mac = self.settings.options.mac_bar;
        if mac {
            let (_, sh) = screen();
            if let Some(ref wall) = self.wallpaper {
                c.sample_background(wall, r(0, sh - BAR, w, BAR));
            } else {
                c.fill(r(0, 0, w, h), 0x34425b);
            }
            let start = self.start(w);
            let end = start + self.slot_offset() + self.slots().len() as i32 * 44;
            c.blend_round(r(start - 10, 2, end - start + 18, h - 2), 15, 0x343745, 83);
            c.blend_round(r(4, 2, 136, h - 2), 14, 0x343745, 83);
            c.blend_round(r(w - 152, 2, 149, h - 2), 14, 0x343745, 83);
        } else {
            c.fill(r(0, 0, w, h), 0xe9ecf5);
            c.fill(r(0, 0, w, 1), 0xc8cdd7);
        }
        let bar_ink = if mac { WHITE } else { INK };
        let bar_sub = if mac { 0xe0e3eb } else { SUB };
        let (temperature, description, icon) = self.weather.label();
        c.glyph(r(11, 5, 34, 38), icon, 27, 0xf4a32d);
        c.text(r(47, 5, 94, 20), &temperature, 12, 600, bar_ink);
        c.text(r(47, 24, 94, 17), &description, 11, 400, bar_sub);
        let start = self.start(w);
        c.window_logo(r(start, 5, 40, 40));
        if mac {
            c.glyph(r(start + 45, 5, 37, 38), "", 20, WHITE);
            c.fill(r(start + 84, 12, 1, 24), 0x858895);
        } else {
            c.round(r(start + 44, 8, 178, 32), 17, WHITE);
            c.glyph(r(start + 52, 11, 22, 27), "", 18, SUB);
            c.text(r(start + 77, 11, 130, 26), "Ara", 13, 400, INK);
        }
        let slots = self.slots();
        self.marked = tasks::foreground();
        for (i, slot) in slots.iter().enumerate() {
            let b = r(start + self.slot_offset() + i as i32 * 44, 4, 42, 42);
            let active = slot.hwnd == Some(self.marked);
            if active {
                c.round(b, 18, 0xd6dbe8)
            }
            self.cache.draw(c, b, 26, &slot.item.icon, &slot.item.name);
            if slot.hwnd.is_some() {
                c.round(
                    r(b.x + 16, 43, 10, 3),
                    2,
                    if active { BLUE } else { 0x8998af },
                );
            }
            if let Some(hwnd) = slot.hwnd {
                let pid = tasks::pid(hwnd as HWND);
                if let Some(session) = self.sessions.iter().find(|v| v.pid == pid) {
                    c.round(r(b.x + 27, 22, 17, 18), 8, 0xe9ecf5);
                    c.glyph(
                        r(b.x + 27, 22, 17, 18),
                        if session.muted {
                            "\u{e74f}"
                        } else {
                            "\u{e767}"
                        },
                        12,
                        BLUE,
                    );
                }
            }
        }
        c.glyph(r(w - 147, 7, 28, 36), "\u{e70d}", 15, INK);
        c.glyph(
            r(w - 178, 7, 28, 36),
            network::glyph(),
            17,
            if network::online() { bar_ink } else { SUB },
        );
        c.glyph(r(w - 120, 7, 30, 36), self.sound.glyph(), 18, bar_ink);
        let now = chrono::Local::now();
        c.text(
            r(w - 86, 4, 79, 21),
            &now.format("%H:%M").to_string(),
            12,
            400,
            bar_ink,
        );
        c.text(
            r(w - 86, 24, 79, 19),
            &now.format("%d.%m.%Y").to_string(),
            11,
            400,
            bar_ink,
        );
        if !mac {
            c.fill(r(w - 7, 5, 1, h - 10), 0xb4bac8);
        }
    }
    fn paint_desktop(&mut self, c: &mut Surface, w: i32, h: i32) {
        use std::hash::{Hash, Hasher};
        if self.drag.is_some() || self.desktop_drag_frame {
            self.effects.partial = false;
        }
        self.desktop_drag_frame = self.drag.is_some();
        let spots = if self.prefs.hide_desktop_icons {
            Vec::new()
        } else {
            desktop_pos(&self.desktop, &self.prefs, w, h)
        };
        let size = self.prefs.icon_size();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (w, h, px(w), px(h), size, self.prefs.hide_desktop_icons).hash(&mut hash);
        self.wallpaper
            .as_ref()
            .map(|v| v.bytes.as_ptr() as usize)
            .hash(&mut hash);
        self.selection.hash(&mut hash);
        self.selected.hash(&mut hash);
        for (it, b) in self.desktop.iter().zip(&spots) {
            (&it.name, &it.icon, b.x, b.y, b.w, b.h).hash(&mut hash);
        }
        let key = hash.finish();
        DESKTOP_BASE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_none_or(|(old, _)| *old != key) {
                if let Some(mut base) = Surface::new(px(w), px(h)) {
                    base.fill(r(0, 0, w, h), 0x253956);
                    if let Some(ref img) = self.wallpaper {
                        base.backdrop(img);
                    }
                    for (i, (it, b)) in self.desktop.iter().zip(&spots).enumerate() {
                        if b.x < 0 {
                            continue;
                        }
                        if self.selected.contains(&i) || self.selection == Some(i) {
                            base.round(*b, 6, 0x4077bd);
                        }
                        self.cache.draw(
                            &mut base,
                            r(b.x, b.y + 5, b.w, size + 10),
                            size,
                            &it.icon,
                            &it.name,
                        );
                        base.center(
                            r(b.x + 2, b.y + size + 14, b.w - 4, 30),
                            &it.name,
                            12,
                            400,
                            WHITE,
                        );
                    }
                    *slot = Some((key, base));
                    self.effects.partial = false;
                }
            }
            if let Some((_, base)) = slot.as_ref() {
                unsafe {
                    if self.effects.partial && self.drag.is_none() {
                        for b in &self.effects.dirty {
                            let v = b.raw();
                            let l = v.left.max(0);
                            let t = v.top.max(0);
                            let r = v.right.min(c.w);
                            let bot = v.bottom.min(c.h);
                            if r > l && bot > t {
                                BitBlt(c.dc, l, t, r - l, bot - t, base.dc, l, t, SRCCOPY);
                            }
                        }
                    } else {
                        BitBlt(c.dc, 0, 0, c.w, c.h, base.dc, 0, 0, SRCCOPY);
                    }
                }
            } else {
                c.fill(r(0, 0, w, h), 0x253956);
            }
        });
        self.effects.draw_falling(c, &self.weather, w, h);
        self.effects.deposits(c, &self.weather, &spots, size);
        self.effects.partial = false;
        if self.prefs.hide_desktop_icons {
            return;
        }
        if let Some((x0, y0, x1, y1)) = self.drag {
            if self.drag_item.is_some() && ((x1 - x0).abs() > 5 || (y1 - y0).abs() > 5) {
                for &i in &self.selected {
                    if let (Some(b), Some(it)) = (spots.get(i), self.desktop.get(i)) {
                        let ghost = r(b.x + x1 - x0, b.y + y1 - y0, b.w, b.h);
                        c.round(ghost, 6, 0x4077bd);
                        self.cache.draw(
                            c,
                            r(ghost.x, ghost.y + 5, ghost.w, 50),
                            40,
                            &it.icon,
                            &it.name,
                        );
                        c.center(
                            r(ghost.x + 2, ghost.y + 54, ghost.w - 4, 30),
                            &it.name,
                            12,
                            400,
                            WHITE,
                        );
                    }
                }
                return;
            }
            let b = r(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            let rr = b.raw();
            let sw = c.w;
            let sh = c.h;
            let data = c.bytes();
            for y in rr.top.max(0)..rr.bottom.min(sh) {
                for x in rr.left.max(0)..rr.right.min(sw) {
                    let i = ((y * sw + x) * 4) as usize;
                    let edge =
                        x == rr.left || x == rr.right - 1 || y == rr.top || y == rr.bottom - 1;

                    let tint = if edge {
                        [0xe6u32, 0xa0, 0x44]
                    } else {
                        [0xc5, 0x85, 0x36]
                    };
                    let alpha = if edge { 220 } else { 65 };
                    for k in 0..3 {
                        data[i + k] =
                            ((data[i + k] as u32 * (255 - alpha) + tint[k] * alpha) / 255) as u8;
                    }
                }
            }
        }
    }
    fn paint_menu(&mut self, c: &mut Surface, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xeef1f8);
        c.text(r(28, 18, w - 80, 30), "Başlat", 23, 600, INK);
        c.round(r(w - 52, 16, 34, 34), 17, WHITE);
        c.glyph(r(w - 52, 16, 34, 34), "", 17, INK);
        c.round(r(22, 58, w - 44, 40), 20, WHITE);
        c.glyph(r(32, 62, 28, 32), "\u{e721}", 18, SUB);
        c.input(
            r(65, 60, w - 100, 36),
            &self.search,
            "Uygulama ara",
            14,
            self.menu_focus.is_none_or(|i| i == 0),
        );
        if self.search.is_empty() {
            c.text(r(28, 112, 300, 30), "Sabitlenenler", 15, 600, INK);
            let pinned = self.pins.iter().take(12).cloned().collect::<Vec<_>>();
            for (i, it) in pinned.iter().enumerate() {
                let x = 22 + (i % 5) as i32 * 114;
                let y = 150 + (i / 5) as i32 * 100;
                c.round(r(x, y, 106, 90), 24, WHITE);
                self.cache
                    .draw(c, r(x + 27, y + 7, 46, 45), 38, &it.icon, &it.name);
                c.center(r(x + 6, y + 55, 94, 22), &it.name, 11, 400, INK);
            }
            c.text(
                r(28, 451, 450, 30),
                "Tüm uygulamalar için aramaya yaz",
                13,
                400,
                SUB,
            );
            c.round(r(22, 488, w - 44, 112), 25, WHITE);
            c.round(r(35, 497, 92, 92), 46, 0x22252c);
            for size in [84, 72, 60, 48] {
                c.round(
                    r(81 - size / 2, 543 - size / 2, size, size),
                    size / 2,
                    if size % 24 == 0 { 0x30343c } else { 0x292d35 },
                );
            }
            if let Some(ref cover) = self.media.cover {
                c.bitmap(r(59, 521, 44, 44), cover);
            } else {
                c.glyph(r(59, 521, 44, 44), "\u{e189}", 22, WHITE);
            }
            c.text(r(138, 510, w - 310, 26), "Şimdi çalıyor", 15, 600, INK);
            c.text(
                r(138, 538, w - 310, 30),
                if self.media.title.is_empty() {
                    "Medya oturumu yok"
                } else {
                    &self.media.title
                },
                12,
                400,
                SUB,
            );
            for (i, g) in [
                "\u{e892}",
                if self.media.playing {
                    "\u{e769}"
                } else {
                    "\u{e768}"
                },
                "\u{e893}",
            ]
            .iter()
            .enumerate()
            {
                c.glyph(r(w - 160 + i as i32 * 44, 516, 38, 45), g, 20, INK);
            }
        } else {
            let results =
                platform::results(&self.search, &self.catalog, &self.desktop, &quick_items());
            c.text(r(28, 112, 300, 28), "Sonuçlar", 15, 600, INK);
            for (i, it) in results.iter().take(9).enumerate() {
                let b = r(22, 144 + i as i32 * 48, w - 44, 44);
                c.round(b, 20, WHITE);
                self.cache
                    .draw(c, r(30, b.y + 4, 38, 36), 30, &it.icon, &it.name);
                c.text(r(78, b.y + 4, w - 100, 36), &it.name, 14, 400, INK);
            }
        }
        c.fill(r(22, 580, w - 44, 1), 0xd1d7e3);
        c.round(r(w - 96, 594, 76, 36), 10, WHITE);
        c.glyph(r(w - 90, 598, 28, 28), "\u{e7e8}", 16, INK);
        c.text(r(w - 66, 600, 46, 24), "Güç", 12, 500, INK);
        if let Some(i) = self.menu_focus {
            if let Some(b) = self.menu_focus_rect(i, w) {
                c.round(b, 18, 0x4385ef);
                let inner = r(b.x + 3, b.y + 3, b.w - 6, b.h - 6);
                c.round(inner, 16, WHITE);
                // Repaint the focused contents above the highlight in a separate overlay.
                if i == 0 {
                    c.glyph(r(32, 62, 28, 32), "\u{e721}", 18, SUB);
                    c.input(
                        r(65, 60, w - 100, 36),
                        &self.search,
                        "Uygulama ara",
                        14,
                        true,
                    );
                } else if i == 1 {
                    c.glyph(r(w - 52, 16, 34, 34), "", 17, INK);
                } else if self.search.is_empty() {
                    let n = self.pins.len().min(12);
                    if i < 2 + n {
                        let it = &self.pins[i - 2];
                        let x = 22 + ((i - 2) % 5) as i32 * 114;
                        let y = 150 + ((i - 2) / 5) as i32 * 100;
                        self.cache
                            .draw(c, r(x + 27, y + 7, 46, 45), 38, &it.icon, &it.name);
                        c.center(r(x + 6, y + 55, 94, 22), &it.name, 11, 400, INK);
                    } else if i == 2 + n + 3 {
                        c.glyph(r(b.x + 6, b.y + 4, 28, 28), "\u{e7e8}", 16, INK);
                        c.text(r(b.x + 30, b.y + 6, 46, 24), "Güç", 12, 500, INK);
                    } else if i < 2 + n + 3 {
                        let g = [
                            "\u{e892}",
                            if self.media.playing {
                                "\u{e769}"
                            } else {
                                "\u{e768}"
                            },
                            "\u{e893}",
                        ][i - 2 - n];
                        c.glyph(b, g, 20, INK);
                    }
                } else if i == self.menu_count() - 1 {
                    c.glyph(r(b.x + 6, b.y + 4, 28, 28), "\u{e7e8}", 16, INK);
                    c.text(r(b.x + 30, b.y + 6, 46, 24), "Güç", 12, 500, INK);
                } else if let Some(it) =
                    platform::results(&self.search, &self.catalog, &self.desktop, &quick_items())
                        .get(i - 2)
                {
                    c.glyph(r(30, b.y + 4, 38, 36), "\u{e8b7}", 20, INK);
                    c.text(r(78, b.y + 4, w - 100, 36), &it.name, 14, 400, INK);
                }
            }
        }
    }
    fn paint_volume(&mut self, c: &mut Surface, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xf3f5fa);
        c.text(r(24, 12, w - 80, 28), "Hızlı ayarlar", 18, 600, INK);
        c.round(r(w - 48, 10, 34, 32), 10, WHITE);
        c.glyph(r(w - 48, 10, 34, 32), "\u{e713}", 17, INK);
        let net = network::status();
        c.round(
            r(18, 46, w - 36, 48),
            12,
            if net.level == 3 { 0xd9eaff } else { WHITE },
        );
        c.glyph(r(24, 53, 32, 34), network::glyph(), 20, BLUE);
        c.text(r(64, 49, w - 110, 20), "Ağ ve internet", 12, 600, INK);
        let netlabel = match net.level {
            3 => {
                if net.name.is_empty() {
                    "İnternet bağlı"
                } else {
                    &net.name
                }
            }
            2 => "Sınırlı erişim",
            1 => "Yalnızca yerel ağ",
            _ => "Bağlantı yok",
        };
        c.text(r(64, 68, w - 110, 20), netlabel, 12, 400, SUB);
        c.glyph(r(w - 48, 54, 24, 32), "\u{e76c}", 15, INK);
        c.round(
            r(18, 105, 38, 38),
            12,
            if self.sound.muted { 0xdde3ed } else { 0xd9eaff },
        );
        c.glyph(r(20, 107, 34, 34), self.sound.glyph(), 21, BLUE);
        c.text(r(64, 104, w - 135, 20), "Ses çıkışı", 11, 500, SUB);
        c.text(
            r(64, 124, w - 135, 22),
            if self.sound.available {
                &self.sound.name
            } else {
                "Ses çıkışı bulunamadı"
            },
            13,
            600,
            INK,
        );
        c.center(
            r(w - 60, 109, 44, 28),
            &format!("{}%", self.sound.level),
            13,
            600,
            INK,
        );
        c.round(r(24, 150, w - 48, 9), 5, 0xcad0dc);
        c.round(
            r(24, 150, ((w - 48) * self.sound.level / 100).max(1), 9),
            5,
            BLUE,
        );
        c.round(
            r(16 + (w - 48) * self.sound.level / 100, 142, 24, 24),
            12,
            BLUE,
        );
        c.round(
            r(20 + (w - 48) * self.sound.level / 100, 146, 16, 16),
            8,
            WHITE,
        );
        c.text(r(24, 178, w - 160, 24), "Uygulama sesleri", 13, 600, SUB);
        c.glyph(r(w - 145, 174, 32, 30), "\u{e892}", 18, INK);
        c.glyph(r(w - 105, 174, 32, 30), "\u{e768}", 18, INK);
        c.glyph(r(w - 65, 174, 32, 30), "\u{e893}", 18, INK);
        if self.sessions.is_empty() {
            c.text(
                r(24, 210, w - 48, 25),
                "Şu anda ses kullanan uygulama yok",
                12,
                400,
                SUB,
            );
        }
        for (i, session) in self.sessions.iter().take(7).enumerate() {
            let y = 209 + i as i32 * 64;
            c.round(r(20, y + 1, 26, 25), 7, 0xdce7f8);
            if let Some(t) = self
                .tasks
                .iter()
                .find(|t| tasks::pid(t.hwnd as HWND) == session.pid)
            {
                self.cache
                    .draw(c, r(20, y + 1, 26, 25), 20, &t.icon, &session.title);
            } else {
                c.glyph(r(20, y + 1, 26, 25), "\u{e8d6}", 14, BLUE);
            }
            c.text(r(53, y, w - 125, 25), &session.title, 13, 600, INK);
            c.text(
                r(w - 66, y, 50, 25),
                &format!("{}%", session.level),
                12,
                400,
                SUB,
            );
            c.round(r(24, y + 34, w - 48, 8), 4, 0xcad0dc);
            c.round(
                r(24, y + 34, ((w - 48) * session.level / 100).max(1), 8),
                4,
                if session.title.to_lowercase().contains("firefox") {
                    0xf36c21
                } else {
                    BLUE
                },
            );
            c.round(
                r(16 + (w - 48) * session.level / 100, y + 26, 24, 24),
                12,
                BLUE,
            );
            c.round(
                r(20 + (w - 48) * session.level / 100, y + 30, 16, 16),
                8,
                WHITE,
            );
        }
    }
    fn menu_count(&self) -> usize {
        if self.search.is_empty() {
            2 + self.pins.len().min(12) + 4
        } else {
            3 + platform::results(&self.search, &self.catalog, &self.desktop, &quick_items())
                .len()
                .min(9)
        }
    }
    fn menu_focus_rect(&self, i: usize, w: i32) -> Option<R> {
        if i == 0 {
            return Some(r(22, 58, w - 44, 40));
        }
        if i == 1 {
            return Some(r(w - 52, 16, 34, 34));
        }
        if i == self.menu_count() - 1 {
            return Some(r(w - 96, 594, 76, 36));
        }
        let n = if self.search.is_empty() {
            self.pins.len().min(12)
        } else {
            0
        };
        if self.search.is_empty() {
            if i < 2 + n {
                return Some(r(
                    22 + ((i - 2) % 5) as i32 * 114,
                    150 + ((i - 2) / 5) as i32 * 100,
                    106,
                    90,
                ));
            }
            if i < 2 + n + 3 {
                return Some(r(w - 160 + (i - 2 - n) as i32 * 44, 516, 38, 45));
            }
        } else if i < self.menu_count() {
            return Some(r(22, 144 + (i - 2) as i32 * 48, w - 44, 44));
        }
        None
    }
    fn refresh(&mut self) {
        self.update_bar_shape();
        let video_fullscreen = !self.settings.options.mac_bar
            && tasks::fullscreen()
            && media::foreground_video(&self.media);
        if !self.settings.options.mac_bar {
            workarea::update(&mut self.fullscreen_fit, self.bar as HWND, video_fullscreen);
        } else {
            workarea::restore(&mut self.fullscreen_fit);
        }
        let full =
            video_fullscreen && self.menu == 0 && self.popup == 0 && !self.switch_state.visible;
        if full != self.bar_hidden && self.bar != 0 {
            unsafe {
                ShowWindow(
                    self.bar as HWND,
                    if full { SW_HIDE } else { SW_SHOWNOACTIVATE },
                );
                if full {
                    clear_preview(self);
                }
            }
            self.bar_hidden = full;
        }

        let next_tasks = tasks::scan(&self.tasks);
        let tasks_changed = self.tasks != next_tasks;
        self.tasks = next_tasks;
        self.update_bar_shape();
        if !self.switch_state.visible {
            let fg = tasks::foreground();
            if fg != 0 && self.tasks.iter().any(|t| t.hwnd == fg) {
                self.recent.retain(|id| *id != fg);
                self.recent.insert(0, fg);
            }
            self.recent
                .retain(|id| self.tasks.iter().any(|t| t.hwnd == *id));
        }
        let icons_changed = self.cache.drain();
        if icons_changed {
            DESKTOP_BASE.with(|slot| *slot.borrow_mut() = None);
            unsafe {
                if self.desk != 0 {
                    InvalidateRect(self.desk as HWND, null(), 0);
                }
            }
        }
        if let Some(catalog) = NEW_CATALOG.lock().unwrap().take() {
            self.catalog = catalog;
            for id in [self.menu, self.search_window] {
                if id != 0 {
                    unsafe { InvalidateRect(id as HWND, null(), 0) };
                }
            }
        }
        let mut content_changed = false;
        let poll_ms = if self.menu != 0 || self.popup != 0 {
            750
        } else {
            1500
        };
        if self.last.elapsed() > Duration::from_millis(poll_ms) {
            if let Some((sound, sessions)) = audio::poll_background() {
                content_changed |= self.sound != sound || self.sessions != sessions;
                self.sound = sound;
                self.sessions = sessions;
            }
            let next = media::read();
            let same_cover = match (&self.media.cover, &next.cover) {
                (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            content_changed |= self.media.title != next.title
                || self.media.playing != next.playing
                || self.media.source != next.source
                || self.media.video != next.video
                || !same_cover;
            self.media = next;
            self.last = Instant::now();
        }
        let minute = chrono::Utc::now().timestamp() / 60;
        let clock_changed = self.clock_minute != minute;
        self.clock_minute = minute;
        // The dock does not mark the active window.
        let active_changed = !self.settings.options.mac_bar && self.marked != tasks::foreground();
        if self.settings.options.mac_bar && (tasks_changed || icons_changed) {
            self.dock_dirty = true;
        }
        unsafe {
            if self.bar != 0
                && (tasks_changed
                    || icons_changed
                    || content_changed
                    || clock_changed
                    || active_changed
                    || (self.settings.options.mac_bar && self.dock_dirty))
            {
                if self.settings.options.mac_bar {
                    self.dock_dirty = true;
                }
                InvalidateRect(self.bar as HWND, null(), 0);
            }
            if content_changed && self.menu != 0 {
                InvalidateRect(self.menu as HWND, null(), 0);
            }
            if content_changed && self.popup != 0 {
                InvalidateRect(self.popup as HWND, null(), 0);
            }
            if icons_changed && self.search_window != 0 {
                InvalidateRect(self.search_window as HWND, null(), 0);
            }
        }
    }
}
static NEW_CATALOG: Mutex<Option<Vec<Item>>> = Mutex::new(None);
/// Reads the installed apps off the UI thread; `refresh` picks them up.
fn reload_catalog() {
    static READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if READING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        let _co = Com::init();
        let catalog = app_catalog();
        *NEW_CATALOG.lock().unwrap() = Some(catalog);
        READING.store(false, Ordering::Relaxed);
    });
}
fn a_selected_empty() -> bool {
    APP.get()
        .and_then(|a| a.try_lock().ok().map(|v| v.selected.is_empty()))
        .unwrap_or(true)
}
unsafe fn recycle(paths: &[String]) {
    if paths.is_empty() {
        return;
    }
    let mut from: Vec<u16> = paths.iter().flat_map(|path| wide(path)).collect();
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = zeroed();
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) as u16;
    SHFileOperationW(&mut op);
}
unsafe fn set_drag_volume(h: HWND, x: i32, width: i32, index: i32) {
    if index < -1 {
        return;
    }
    let level = ((x - 24) * 100 / (width - 48)).clamp(0, 100);
    if let Some(app) = APP.get() {
        if let Ok(mut a) = app.try_lock() {
            if index == -1 {
                if a.sound.level != level {
                    let _ = audio::set(level);
                    a.sound.level = level;
                    a.sound.muted = false;
                }
            } else if let Some(session) = a.sessions.get_mut(index as usize) {
                if session.level != level {
                    let _ = audio::set_session(session.pid, level);
                    session.level = level;
                    session.muted = false;
                }
            }
            InvalidateRect(h, null(), 0);
        }
    }
}
static BAR_HANDLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static SAVED_SNIP: OnceLock<Mutex<Option<(PathBuf, Option<Pixels>)>>> = OnceLock::new();
fn filter_processes(list: Vec<processes::Entry>, query: &str) -> Vec<processes::Entry> {
    let q = query.to_lowercase();
    let mut filtered: Vec<_> = list
        .into_iter()
        .filter(|e| e.name.to_lowercase().contains(&q) || e.pid.to_string().contains(&q))
        .collect();
    filtered.sort_by(|a, b| b.memory.cmp(&a.memory).then_with(|| a.name.cmp(&b.name)));
    filtered
}
static WIN_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WIN_USED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn launch_item(item: Item) {
    if item.target == "ms-settings:" || item.name == "Ayarlar" {
        unsafe {
            PostMessageW(
                BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                WM_APP + 40,
                0,
                0,
            );
        }
        return;
    }
    if item.target.to_ascii_lowercase().ends_with("taskmgr.exe")
        || item.name.eq_ignore_ascii_case("Görev Yöneticisi")
        || item.name.eq_ignore_ascii_case("Task Manager")
    {
        let bar = BAR_HANDLE.load(Ordering::Relaxed);
        unsafe {
            PostMessageW(bar as HWND, WM_APP + 20, 0, 0);
        }
    } else {
        platform::launch_background(item);
    }
}
static ALT_SWITCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
unsafe extern "system" fn keyboard_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let key = &*(l as *const KBDLLHOOKSTRUCT);
        let down = w == WM_SYSKEYDOWN as usize || w == WM_KEYDOWN as usize;
        let up = w == WM_SYSKEYUP as usize || w == WM_KEYUP as usize;
        let bar = BAR_HANDLE.load(Ordering::Relaxed) as HWND;
        if key.vkCode == VK_SNAPSHOT as u32 && up {
            return 1;
        }
        let win = key.vkCode == VK_LWIN as u32 || key.vkCode == VK_RWIN as u32;
        if win && down {
            if !WIN_DOWN.swap(true, Ordering::Relaxed) {
                WIN_USED.store(false, Ordering::Relaxed);
            }
        } else if win && up {
            if WIN_DOWN.swap(false, Ordering::Relaxed) && !WIN_USED.load(Ordering::Relaxed) {
                PostMessageW(bar, WM_APP + 21, 0, 0);
            }
        } else if down {
            if WIN_DOWN.load(Ordering::Relaxed) {
                WIN_USED.store(true, Ordering::Relaxed);
            }
            if key.vkCode == VK_SNAPSHOT as u32 {
                PostMessageW(bar, WM_APP + 26, 0, 0);
                return 1;
            }
            if key.vkCode == 0x53
                && GetAsyncKeyState(VK_SHIFT as i32) < 0
                && (WIN_DOWN.load(Ordering::Relaxed)
                    || GetAsyncKeyState(VK_LWIN as i32) < 0
                    || GetAsyncKeyState(VK_RWIN as i32) < 0)
            {
                PostMessageW(bar, WM_APP + 22, 0, 0);
                return 1;
            }
            if key.vkCode == VK_ESCAPE as u32
                && GetAsyncKeyState(VK_CONTROL as i32) < 0
                && GetAsyncKeyState(VK_SHIFT as i32) < 0
            {
                PostMessageW(bar, WM_APP + 20, 0, 0);
                return 1;
            }
        }
        let mods = (if GetAsyncKeyState(VK_SHIFT as i32) < 0 {
            1
        } else {
            0
        }) | (if GetAsyncKeyState(VK_CONTROL as i32) < 0 {
            2
        } else {
            0
        });
        let alt = key.flags & LLKHF_ALTDOWN != 0
            || GetAsyncKeyState(VK_LMENU as i32) < 0
            || GetAsyncKeyState(VK_RMENU as i32) < 0;
        let mode = switcher::MODE.load(Ordering::Acquire);
        if down && mode != 0 && switcher::accepts(key.vkCode, key.scanCode, mods) {
            PostMessageW(
                bar,
                WM_APP + 31,
                key.vkCode as usize,
                ((mods as isize) << 16) | (key.scanCode as isize & 0xffff),
            );
            return 1;
        }
        if down && alt && switcher::GAME_BLOCK.load(Ordering::Acquire) && mode == 0 {
            return CallNextHookEx(null_mut(), code, w, l);
        }
        if down && alt && (key.vkCode == VK_TAB as u32 || key.scanCode == 0x29) && mods & 2 == 0 {
            ALT_SWITCH.store(true, Ordering::Release);
            let flags = (mods & 1) | if key.scanCode == 0x29 { 4 } else { 0 };
            PostMessageW(bar, WM_APP + 10, flags as usize, 0);
            return 1;
        }
        if down && alt && key.vkCode == VK_TAB as u32 && mods & 2 != 0 {
            ALT_SWITCH.store(false, Ordering::Release);
            PostMessageW(bar, WM_APP + 10, (2 | (mods & 1)) as usize, 0);
            return 1;
        }
        if (key.vkCode == VK_MENU as u32
            || key.vkCode == VK_LMENU as u32
            || key.vkCode == VK_RMENU as u32)
            && up
            && ALT_SWITCH.swap(false, Ordering::Relaxed)
        {
            PostMessageW(bar, WM_APP + 11, 0, 0);
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
unsafe fn clear_preview(a: &mut App) {
    for thumb in a.preview_thumbs.drain(..) {
        DwmUnregisterThumbnail(thumb);
    }
    if a.thumb != 0 {
        DwmUnregisterThumbnail(a.thumb);
        a.thumb = 0;
    }
    if a.preview != 0 {
        DestroyWindow(a.preview as HWND);
        a.preview = 0;
    }
    a.preview_task = 0;
    a.preview_group.clear();
}
unsafe fn show_preview(a: &mut App, task: isize, center: i32) {
    clear_preview(a);
    let (sw, sh) = screen();
    let source = a
        .tasks
        .iter()
        .find(|t| t.hwnd == task)
        .map(|t| t.icon.path.clone())
        .unwrap_or_default();
    let mut group: Vec<isize> = if source.is_empty() {
        vec![task]
    } else {
        a.tasks
            .iter()
            .filter(|t| t.icon.path.eq_ignore_ascii_case(&source))
            .map(|t| t.hwnd)
            .collect()
    };
    if group.is_empty() {
        group.push(task);
    }
    let max_count = ((sw - 24) / 150).clamp(1, 6) as usize;
    group.truncate(max_count);
    a.preview_cell = 196.min((sw - 24) / (group.len() as i32)).max(100);
    let width = 16 + group.len() as i32 * a.preview_cell;
    let height = 158;
    let x = (center - width / 2).clamp(0, (sw - width).max(0));
    let win = create(10, x, sh - a.bar_height() - height - 8, width, height, true);
    if win.is_null() {
        return;
    }
    a.preview = win as isize;
    a.preview_task = task;
    a.preview_group = group;
    for (i, id) in a.preview_group.iter().enumerate() {
        let x = 8 + i as i32 * a.preview_cell;
        let rect = RECT {
            left: px(x + 4),
            top: px(40),
            right: px(x + a.preview_cell - 8),
            bottom: px(148),
        };
        if let Some(thumb) = thumbnail::register(win, *id as HWND, rect) {
            a.preview_thumbs.push(thumb);
        }
    }
    SetWindowPos(
        win,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    InvalidateRect(win, null(), 0);
}
unsafe fn hover_preview(a: &mut App) {
    if a.settings.options.mac_bar {
        if a.preview != 0 {
            clear_preview(a);
        }
        return;
    }
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let mut bar: RECT = zeroed();
    GetWindowRect(a.bar as HWND, &mut bar);
    if a.preview != 0 {
        let mut p: RECT = zeroed();
        GetWindowRect(a.preview as HWND, &mut p);
        if pt.x >= p.left && pt.x < p.right && pt.y >= p.top && pt.y <= p.bottom + px(12) {
            return;
        }
    }
    let mut target = 0;
    let mut center = 0;
    if pt.y >= bar.top && pt.y < bar.bottom {
        let (_, start, _) = a.bar_shape;
        let dx = dip(pt.x - bar.left) - start - a.slot_offset();
        if dx >= 0 {
            let index = (dx / 44) as usize;
            if let Some(slot) = a.slots().get(index) {
                if let Some(id) = slot.hwnd {
                    target = id;
                    center = start + a.slot_offset() + index as i32 * 44 + 21;
                }
            }
        }
    }
    if target != a.hover_task {
        a.hover_task = target;
        a.hover_since = Instant::now();
        if target == 0 {
            clear_preview(a);
        }
        return;
    }
    if target != 0
        && a.preview_task != target
        && a.hover_since.elapsed() > Duration::from_millis(400)
    {
        show_preview(a, target, center);
    }
}
unsafe fn show_weather_settings(a: &mut App) {
    if a.weather_panel != 0 {
        SetForegroundWindow(a.weather_panel as HWND);
        return;
    }
    a.weather_city_edit = weather::Weather::city();
    let (w, h) = screen();
    let win = create(17, (w - 380) / 2, (h - 170) / 2, 380, 170, true);
    a.weather_panel = win as isize;
    SetForegroundWindow(win);
    SetFocus(win);
    InvalidateRect(win, null(), 0);
}
unsafe fn save_weather_settings(a: &mut App, h: HWND) {
    match a.weather.set_city(&a.weather_city_edit) {
        Ok(()) => {
            a.weather_panel = 0;
            DestroyWindow(h);
            if a.desk != 0 {
                InvalidateRect(a.desk as HWND, null(), 0);
            }
        }
        Err(e) => {
            message(&e.to_string());
        }
    }
}
/// Keeps the desktop behind every window.
unsafe fn send_desktop_back(h: HWND) {
    SetWindowPos(
        h,
        HWND_BOTTOM,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
}
/// Gives the desktop the keyboard, but keeps it behind every window.
unsafe fn activate_desktop(h: HWND) {
    SetForegroundWindow(h);
    send_desktop_back(h);
}
unsafe fn show_desktop_menu(a: &mut App, x: i32, y: i32) {
    if a.desktop_menu.hwnd != 0 {
        DestroyWindow(a.desktop_menu.hwnd as HWND);
        a.desktop_menu.hwnd = 0;
    }
    let (sw, sh) = screen();
    let left = x.clamp(0, (sw - desktop_menu::WIDTH).max(0));
    let top = y.clamp(0, (sh - desktop_menu::HEIGHT - a.bar_height()).max(0));
    a.desktop_menu.x = x;
    a.desktop_menu.y = y;
    a.desktop_menu.slider = 0;
    a.desktop_menu.hover = -1;
    let menu = create(
        16,
        left,
        top,
        desktop_menu::WIDTH,
        desktop_menu::HEIGHT,
        true,
    );
    a.desktop_menu.hwnd = menu as isize;
    SetForegroundWindow(menu);
    // Creation can synchronously validate the first paint while App is locked.
    InvalidateRect(menu, null(), 0);
}
unsafe fn show_desktop_widget(a: &mut App, mode: u8) {
    if a.widget.hwnd != 0 {
        DestroyWindow(a.widget.hwnd as HWND);
        a.widget.hwnd = 0;
    }
    a.widget.mode = mode;
    if mode != 0 {
        let (sw, sh) = screen();
        a.widget.x = a.widget.x.clamp(0, (sw - 260).max(0));
        a.widget.y = a.widget.y.clamp(0, (sh - 120).max(0));
        a.widget.hwnd = create(15, a.widget.x, a.widget.y, 260, 120, false) as isize;
        if a.widget.hwnd == 0 {
            a.widget.mode = 0;
        }
    }
    a.widget.save();
}
unsafe fn rename_icon(a: &App, h: HWND, i: usize) {
    let (sw, sh) = screen();
    let spots = desktop_pos(&a.desktop, &a.prefs, sw, sh);
    if let (Some(item), Some(b)) = (a.desktop.get(i), spots.get(i)) {
        if is_bin(item) {
            return;
        }
        let top = b.y + a.prefs.icon_size() + 18;
        rename::start(h, item, r(b.x, top, b.w, 22));
    }
}
/// Reads the desktop again, with the same icons selected. Returns whether something changed.
fn reload_desktop(a: &mut App) -> bool {
    let mut items = read_desktop(a.prefs.show_ext);
    sort_desktop(&mut items, a.prefs.desktop_sort);
    if items == a.desktop {
        return false;
    }
    let old = std::mem::replace(&mut a.desktop, items);
    let now = |i: &usize| {
        let target = &old.get(*i)?.target;
        a.desktop.iter().position(|item| item.target == *target)
    };
    a.selected = a.selected.iter().filter_map(now).collect();
    a.selection = a.selection.as_ref().and_then(now);
    true
}
/// The paths of the chosen files. The Recycle Bin is not one.
fn selected_paths(a: &App) -> Vec<String> {
    a.selected
        .iter()
        .filter_map(|i| a.desktop.get(*i))
        .filter(|item| !is_bin(item))
        .map(|item| item.target.clone())
        .collect()
}
fn copy_selected_paths(a: &App, h: HWND) {
    let paths = selected_paths(a);
    if !paths.is_empty() {
        copy_text(h, &paths.join("\r\n"));
    }
}
/// It may ask, so it does not stop the desktop, which sees the change by itself.
fn delete_selected(a: &App) {
    let paths = selected_paths(a);
    std::thread::spawn(move || unsafe {
        let _co = Com::init();
        recycle(&paths);
    });
}
fn icon_at(a: &App, x: i32, y: i32) -> Option<usize> {
    if a.prefs.hide_desktop_icons {
        return None;
    }
    let (sw, sh) = screen();
    desktop_pos(&a.desktop, &a.prefs, sw, sh)
        .iter()
        .position(|b| b.has(x, y))
}
/// Selects the icon at that point, or none.
fn pick_for_menu(a: &mut App, x: i32, y: i32) -> Option<usize> {
    let hit = icon_at(a, x, y);
    if let Some(i) = hit {
        if !a.selected.contains(&i) {
            a.selected = vec![i];
            a.selection = Some(i);
        }
    } else {
        a.selected.clear();
        a.selection = None;
    }
    hit
}
unsafe fn desktop_context(a: &mut App, h: HWND, x: i32, y: i32) {
    let hit = pick_for_menu(a, x, y);
    let menu = CreatePopupMenu();
    let view = CreatePopupMenu();
    let sort = CreatePopupMenu();
    let new = CreatePopupMenu();
    for (id, label) in [
        (11, "Büyük simgeler"),
        (12, "Orta simgeler"),
        (13, "Küçük simgeler"),
        (14, "Masaüstü simgelerini göster"),
    ] {
        let checked = match id {
            11 => a.prefs.large_desktop_icons,
            12 => !a.prefs.small && !a.prefs.large_desktop_icons,
            13 => a.prefs.small,
            14 => !a.prefs.hide_desktop_icons,
            _ => false,
        };
        AppendMenuW(
            view,
            MF_STRING | if checked { MF_CHECKED } else { 0 },
            id,
            wide(label).as_ptr(),
        );
    }
    for (id, label) in [(21, "Ad"), (22, "Boyut"), (23, "Değiştirilme tarihi")] {
        AppendMenuW(
            sort,
            MF_STRING
                | if a.prefs.desktop_sort as usize == id - 21 {
                    MF_CHECKED
                } else {
                    0
                },
            id,
            wide(label).as_ptr(),
        );
    }
    AppendMenuW(new, MF_STRING, 31, wide("Klasör").as_ptr());
    AppendMenuW(new, MF_STRING, 32, wide("Metin belgesi").as_ptr());
    if hit.is_none() {
        AppendMenuW(menu, MF_POPUP, view as usize, wide("Görünüm").as_ptr());
        AppendMenuW(
            menu,
            MF_POPUP,
            sort as usize,
            wide("Sıralama ölçütü").as_ptr(),
        );
        AppendMenuW(menu, MF_STRING, 2, wide("Yenile").as_ptr());
        let state = if files::can_paste() { 0 } else { MF_GRAYED };
        AppendMenuW(menu, MF_STRING | state, 25, ui::wide("Yapıştır").as_ptr());
        if a.undo_desktop.is_some() {
            AppendMenuW(menu, MF_STRING, 7, wide("Taşımayı geri al").as_ptr());
        }
        AppendMenuW(menu, MF_POPUP, new as usize, wide("Yeni").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 3, wide("Görüntü ayarları").as_ptr());
        AppendMenuW(menu, MF_STRING, 8, wide("Kişiselleştir").as_ptr());
        AppendMenuW(menu, MF_STRING, 9, wide("Terminalde aç").as_ptr());
        let widgets = CreatePopupMenu();
        AppendMenuW(
            widgets,
            MF_STRING | if a.widget.mode == 1 { MF_CHECKED } else { 0 },
            41,
            wide("Kar animasyonu").as_ptr(),
        );
        AppendMenuW(
            widgets,
            MF_STRING | if a.widget.mode == 2 { MF_CHECKED } else { 0 },
            42,
            wide("Hava durumu").as_ptr(),
        );
        if a.widget.mode != 0 {
            AppendMenuW(widgets, MF_STRING, 43, wide("Widget'ı kapat").as_ptr());
        }
        AppendMenuW(
            menu,
            MF_POPUP,
            widgets as usize,
            wide("Masaüstü widget'ı").as_ptr(),
        );
        let effects = CreatePopupMenu();
        for (id, label) in [
            (0, "Kapalı"),
            (1, "Hava durumuna göre"),
            (2, "Kar"),
            (3, "Yaprak"),
            (4, "Yağmur"),
        ] {
            AppendMenuW(
                effects,
                MF_STRING | if a.effects.mode == id { MF_CHECKED } else { 0 },
                50 + id as usize,
                wide(label).as_ptr(),
            );
        }
        AppendMenuW(
            menu,
            MF_POPUP,
            effects as usize,
            wide("Masaüstü hava efektleri").as_ptr(),
        );
    } else {
        DestroyMenu(view);
        DestroyMenu(sort);
        DestroyMenu(new);
        AppendMenuW(menu, MF_STRING, 1, ui::wide("Aç").as_ptr());
        if hit.is_some_and(|i| is_bin(&a.desktop[i])) {
            let is_full = BIN_FULL.load(Ordering::Relaxed);
            let state = if is_full { 0 } else { MF_GRAYED };
            let label = ui::wide("Geri Dönüşüm Kutusunu Boşalt");
            AppendMenuW(menu, MF_STRING | state, 10, label.as_ptr());
        } else {
            let single = a.selected.len() == 1;
            let is_folder = hit.is_some_and(|i| a.desktop[i].folder);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 17, ui::wide("Kes").as_ptr());
            AppendMenuW(menu, MF_STRING, 18, ui::wide("Kopyala").as_ptr());
            if single && is_folder && files::can_paste() {
                AppendMenuW(menu, MF_STRING, 25, ui::wide("Yapıştır").as_ptr());
            }
            AppendMenuW(menu, MF_STRING, 5, ui::wide("Yolları kopyala").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 19, ui::wide("Sıkıştır").as_ptr());
            AppendMenuW(menu, MF_STRING, 20, ui::wide("Kısayol oluştur").as_ptr());
            AppendMenuW(
                menu,
                MF_STRING,
                6,
                ui::wide("Geri dönüşüm kutusuna taşı").as_ptr(),
            );
            if single {
                AppendMenuW(menu, MF_STRING, 16, ui::wide("Yeniden adlandır").as_ptr());
                AppendMenuW(menu, MF_STRING, 24, ui::wide("Özellikler").as_ptr());
            }
        }
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, 4, ui::wide("Tümünü seç").as_ptr());
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    activate_desktop(h);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        h,
        null(),
    );
    DestroyMenu(menu);
    match cmd {
        1 => {
            if let Some(i) = hit {
                launch_item(a.desktop[i].clone());
            }
        }
        2 => {
            reload_desktop(a);
        }
        3 => {
            shell_open("ms-settings:display", "", "");
        }
        4 => {
            a.selected = (0..a.desktop.len()).collect();
        }
        5 => copy_selected_paths(a, h),
        6 => delete_selected(a),
        10 => watch::empty_bin(h),
        16 => {
            if let Some(i) = hit {
                rename_icon(a, h, i);
            }
        }
        17 | 18 => files::copy(h, &selected_paths(a), cmd == 17),
        19 => {
            // The one under the pointer gives its name.
            let mut paths = selected_paths(a);
            if let Some(at) = hit.and_then(|i| paths.iter().position(|p| *p == a.desktop[i].target))
            {
                paths.swap(0, at);
            }
            files::compress(paths);
        }
        20 => {
            for path in selected_paths(a) {
                if let Err(e) = files::shortcut(&path) {
                    message(&e);
                }
            }
            reload_desktop(a);
        }
        24 => {
            if let Some(i) = hit {
                files::properties(h, &a.desktop[i].target);
            }
        }
        25 => {
            let folder = match hit {
                Some(i) => a.desktop[i].target.clone(),
                None => desktop_dir(),
            };
            files::paste(h, &folder);
        }
        7 => {
            if let Some(old) = a.undo_desktop.take() {
                a.prefs.desk = old;
                a.prefs.save();
            }
        }
        8 => {
            shell_open("ms-settings:personalization-background", "", "");
        }
        9 => {
            let mut command = std::process::Command::new(terminal());
            command.current_dir(desktop_dir());
            if terminal().to_ascii_lowercase().ends_with("wt.exe") {
                command.arg("-d").arg(desktop_dir());
            }
            let _ = command.spawn();
        }
        50..=54 => {
            a.effects.set((cmd - 50) as u8);
        }
        41 | 42 => {
            show_desktop_widget(a, if cmd == 41 { 1 } else { 2 });
        }
        43 => {
            show_desktop_widget(a, 0);
        }
        11..=13 => {
            a.prefs.small = cmd == 13;
            a.prefs.large_desktop_icons = cmd == 11;
            a.prefs.desk.clear();
            a.prefs.save();
        }
        14 => {
            a.prefs.hide_desktop_icons = !a.prefs.hide_desktop_icons;
            a.prefs.save();
        }
        21..=23 => {
            a.prefs.desktop_sort = (cmd - 21) as u8;
            a.prefs.desk.clear();
            sort_desktop(&mut a.desktop, a.prefs.desktop_sort);
            a.prefs.save();
        }
        31 | 32 => {
            let root = PathBuf::from(desktop_dir());
            for n in 0..1000 {
                let base = if cmd == 31 {
                    "Yeni klasör"
                } else {
                    "Yeni metin belgesi"
                };
                let name = if n == 0 {
                    base.to_string()
                } else {
                    format!("{base} ({n})")
                };
                let path = root.join(if cmd == 32 {
                    format!("{name}.txt")
                } else {
                    name
                });
                let result = if cmd == 31 {
                    std::fs::create_dir(&path)
                } else {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&path)
                        .map(|_| ())
                };
                match result {
                    Ok(()) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => {
                        message(&e.to_string());
                        break;
                    }
                }
            }
            reload_desktop(a);
        }
        _ => (),
    }
    InvalidateRect(h, null(), 0);
}
unsafe fn pin_context(a: &mut App, item: Item, task: Option<isize>, owner: HWND) {
    if item.target.is_empty() || item.target == "rustshell:start" {
        return;
    }
    let pinned = a
        .pins
        .iter()
        .any(|p| p.target.eq_ignore_ascii_case(&item.target));
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let menu = CreatePopupMenu();
    AppendMenuW(
        menu,
        MF_STRING,
        1,
        wide(if pinned {
            "Sabitlemeyi kaldır"
        } else {
            "Görev çubuğuna sabitle"
        })
        .as_ptr(),
    );
    if task.is_some() {
        AppendMenuW(menu, MF_STRING, 2, wide("Pencereyi kapat").as_ptr());
    }
    AppendMenuW(
        menu,
        MF_STRING,
        3,
        wide("Yüklü uygulamaları yönet").as_ptr(),
    );
    SetForegroundWindow(owner);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        owner,
        null(),
    );
    DestroyMenu(menu);
    if cmd == 1 {
        if pinned {
            a.pins
                .retain(|p| !p.target.eq_ignore_ascii_case(&item.target));
        } else {
            a.pins.push(item);
        }
        a.prefs.pins = a
            .pins
            .iter()
            .map(|p| (p.name.clone(), p.target.clone()))
            .collect();
        a.prefs.save();
        a.dock_dirty = true;
        a.update_bar_shape();
        for id in [a.bar, a.menu] {
            if id != 0 {
                InvalidateRect(id as HWND, null(), 0);
            }
        }
    } else if cmd == 2 {
        if let Some(id) = task {
            PostMessageW(id as HWND, WM_CLOSE, 0, 0);
        }
    } else if cmd == 3 {
        platform::shell_open("ms-settings:appsfeatures", "", "");
    }
}
unsafe fn task_context(a: &mut App, task: isize) {
    clear_preview(a);
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let menu = CreatePopupMenu();
    if a.settings.options.mac_bar {
        let windows = a.dock_windows(task);
        for (i, id) in windows.iter().enumerate() {
            let title = a
                .tasks
                .iter()
                .find(|t| t.hwnd == *id)
                .map(|t| t.title.as_str())
                .unwrap_or("Pencere");
            AppendMenuW(menu, MF_STRING, i + 1, wide(title).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING,
            1000,
            ui::wide("Seçili pencereyi küçült").as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            1001,
            ui::wide("Seçili pencereyi kapat").as_ptr(),
        );
        SetForegroundWindow(a.bar as HWND);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            a.bar as HWND,
            null(),
        );
        DestroyMenu(menu);
        if cmd > 0 && (cmd as usize) <= windows.len() {
            tasks::switch(windows[cmd as usize - 1], false);
        } else if cmd == 1000 {
            ShowWindowAsync(task as HWND, SW_MINIMIZE);
        } else if cmd == 1001 {
            PostMessageW(task as HWND, WM_CLOSE, 0, 0);
        }
        return;
    }
    AppendMenuW(menu, MF_STRING, 1, ui::wide("Pencereyi göster").as_ptr());
    AppendMenuW(
        menu,
        MF_STRING,
        2,
        ui::wide("Simge durumuna küçült").as_ptr(),
    );
    AppendMenuW(menu, MF_STRING, 3, ui::wide("Pencereyi kapat").as_ptr());
    SetForegroundWindow(a.bar as HWND);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        a.bar as HWND,
        null(),
    );
    DestroyMenu(menu);
    match cmd {
        1 => tasks::switch(task, false),
        2 => {
            ShowWindowAsync(task as HWND, SW_MINIMIZE);
        }
        3 => {
            PostMessageW(task as HWND, WM_CLOSE, 0, 0);
        }
        _ => (),
    }
}
unsafe extern "system" fn wnd(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let kind = GetWindowLongPtrW(h, GWLP_USERDATA);
    match m {
        // Activated by a click, the bar would never find active the window to minimize, and the
        // desktop would cover the others.
        WM_MOUSEACTIVATE if kind == 0 || kind == 1 => MA_NOACTIVATE as LRESULT,
        m if m == WM_APP + 40 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    if a.settings.hwnd != 0 {
                        SetForegroundWindow(a.settings.hwnd as HWND);
                    } else {
                        let (sw, sh) = screen();
                        let width = (sw - 32).min(800).max(400);
                        let height = (sh - 64).min(500).max(360);
                        let win = create(
                            13,
                            (sw - width) / 2,
                            (sh - height) / 2,
                            width,
                            height,
                            false,
                        );
                        a.settings.hwnd = win as isize;
                        SetForegroundWindow(win);
                    }
                }
            }
            0
        }
        m if m == WM_APP + 20 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    if a.manager != 0 {
                        SetForegroundWindow(a.manager as HWND);
                    } else {
                        a.process_query.clear();
                        a.metrics.sample();
                        a.process_all = processes::scan();
                        a.processes = filter_processes(a.process_all.clone(), "");
                        a.process_last = Instant::now();
                        let (w, h) = screen();
                        let mw = (w - 32).min(1080).max(400);
                        let mh = (h - 64).min(690).max(400);
                        a.manager_view = Default::default();
                        a.manager = create(6, (w - mw) / 2, (h - mh) / 2, mw, mh, true) as isize;
                        SetForegroundWindow(a.manager as HWND);
                    }
                }
            }
            0
        }
        m if m == WM_APP + 23 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    let path = SAVED_SNIP
                        .get_or_init(|| Mutex::new(None))
                        .lock()
                        .unwrap()
                        .take();
                    if let Some((path, thumb)) = path {
                        if a.notice != 0 {
                            DestroyWindow(a.notice as HWND);
                        }
                        let (w, h) = screen();
                        a.notice_path = Some(path);
                        a.notice_thumb = thumb;
                        a.notice_time = Instant::now();
                        a.notice = create(8, w - 386, h - BAR - 106, 370, 90, true) as isize;
                    }
                }
            }
            0
        }
        m if m == WM_APP + 21 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    show_menu(&mut a);
                }
            }
            0
        }
        m if m == WM_APP + 26 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    if a.capture_panel != 0 {
                        DestroyWindow(a.capture_panel as HWND);
                        a.capture_panel = 0;
                        a.capture_due = None;
                    } else {
                        let (w, _) = screen();
                        a.capture_panel = create(9, (w - 558) / 2, 24, 558, 120, true) as isize;
                        SetForegroundWindow(a.capture_panel as HWND);
                    }
                }
            }
            0
        }
        m if m == WM_APP + 27 && kind == 0 => {
            MessageBoxW(h,ui::wide("Ekran kaydı başlatılamadı. FFmpeg kurulumunu ve Video klasörü erişimini kontrol edin.").as_ptr(),wide("RustShell").as_ptr(),MB_OK|MB_ICONWARNING);
            0
        }
        m if m == WM_APP + 22 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    if a.snip == 0 {
                        if let Some(img) = snipping::capture() {
                            let (w, h) = screen();
                            a.snip_image = Some(img);
                            a.snip_drag = None;
                            a.snip = create(7, 0, 0, w, h, true) as isize;
                            SetForegroundWindow(a.snip as HWND);
                        }
                    }
                }
            }
            0
        }
        WM_APP if kind == 0 => 0,
        m if m == WM_APP + 10 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    let App {
                        switch_state,
                        tasks,
                        recent,
                        ..
                    } = &mut *a;
                    switch_state.begin(tasks, recent, w);
                }
            }
            0
        }
        m if m == WM_APP + 11 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    if !a.switch_state.sticky {
                        a.switch_state.finish(true);
                    }
                }
            }
            0
        }
        m if m == WM_APP + 31 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    let App {
                        switch_state,
                        tasks,
                        recent,
                        ..
                    } = &mut *a;
                    switch_state.key(
                        w as u32,
                        l as u32 & 0xffff,
                        (l as usize >> 16) as u32,
                        tasks,
                        recent,
                    );
                }
            }
            0
        }
        m if m == WM_APP + 32 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    let App {
                        switch_state,
                        tasks,
                        recent,
                        ..
                    } = &mut *a;
                    match w {
                        0 => switch_state.step(-1),
                        1 => switch_state.step(1),
                        2 => switch_state.mouse(
                            dip((l as u32 & 65535) as i16 as i32),
                            dip(((l as u32 >> 16) & 65535) as i16 as i32),
                            2,
                            tasks,
                            recent,
                        ),
                        3 => switch_state.finish(false),
                        _ => (),
                    }
                }
            }
            0
        }
        m if m == WM_APP + 39 && kind == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.lock() {
                    a.switch_state.captured();
                }
            }
            0
        }
        WM_ERASEBKGND => 1,
        watch::CHANGED if kind == 1 => {
            watch::received(h, w, l);
            0
        }
        watch::ASKED if kind == 1 => {
            watch::wait(h);
            0
        }
        WM_TIMER if kind == 1 && w == watch::TIMER => {
            watch::refresh(h);
            0
        }
        WM_TIMER => {
            if kind == 0 && w == 1 {
                switcher::update_game_guard();
                if network::refresh() {
                    InvalidateRect(h, null(), 0);
                }
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        if a.weather.tick() {
                            a.effects.clear_frame();
                            InvalidateRect(h, null(), 0);
                            if a.desk != 0 {
                                InvalidateRect(a.desk as HWND, null(), 0);
                            }
                            if a.widget.hwnd != 0 {
                                InvalidateRect(a.widget.hwnd as HWND, null(), 0);
                            }
                        }
                    }
                }
            }
            if kind == 0 && w == 1 {
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        if let Some((due, video)) = a.capture_due {
                            if Instant::now() >= due {
                                a.capture_due = None;
                                if a.capture_panel != 0 {
                                    DestroyWindow(a.capture_panel as HWND);
                                    a.capture_panel = 0;
                                }
                                if video {
                                    recording::start(a.record_duration);
                                } else {
                                    PostMessageW(h, WM_APP + 22, 0, 0);
                                }
                            } else if a.capture_panel != 0 {
                                InvalidateRect(a.capture_panel as HWND, null(), 0);
                            }
                        }
                        if a.notice != 0 && a.notice_time.elapsed() > Duration::from_secs(4) {
                            DestroyWindow(a.notice as HWND);
                            a.notice = 0;
                        }
                        if a.manager != 0 {
                            a.metrics.sample();
                            InvalidateRect(a.manager as HWND, null(), 0);
                        }
                        if a.manager != 0 && a.process_last.elapsed() > Duration::from_secs(3) {
                            a.process_all = processes::scan();
                            a.processes = filter_processes(a.process_all.clone(), &a.process_query);
                            a.process_last = Instant::now();

                            InvalidateRect(a.manager as HWND, null(), 0);
                        }
                    }
                }
            }

            if kind == 0 && w == 2 {
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        a.switch_state.tick();
                    }
                }
            }
            if w == 2 {
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        a.animate_dock();
                        if a.widget.mode == 1 && a.widget.hwnd != 0 {
                            static LAST_FLAKE: OnceLock<Mutex<Instant>> = OnceLock::new();
                            let mut last = LAST_FLAKE
                                .get_or_init(|| Mutex::new(Instant::now()))
                                .lock()
                                .unwrap();
                            if last.elapsed() >= Duration::from_millis(80) {
                                InvalidateRect(a.widget.hwnd as HWND, null(), 0);
                                *last = Instant::now();
                            }
                        }
                        if !a.bar_hidden {
                            hover_preview(&mut a);
                        }
                    }
                }
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        if a.desk != 0
                            && a.desktop_menu.hwnd == 0
                            && a.menu == 0
                            && a.popup == 0
                            && a.effects.current(&a.weather) != effects::Effect::None
                        {
                            static LAST_EFFECT: OnceLock<Mutex<Instant>> = OnceLock::new();
                            let mut last = LAST_EFFECT
                                .get_or_init(|| Mutex::new(Instant::now()))
                                .lock()
                                .unwrap();
                            if last.elapsed() >= Duration::from_millis(75) {
                                let fg = GetForegroundWindow();
                                if fg == a.desk as HWND || fg == a.bar as HWND || fg.is_null() {
                                    let (w, h) = screen();
                                    let App {
                                        effects, weather, ..
                                    } = &mut *a;
                                    let regions = effects.advance(weather, w, h);
                                    let region = CreateRectRgn(0, 0, 0, 0);
                                    if !region.is_null() {
                                        for b in regions {
                                            let v = b.raw();
                                            let part =
                                                CreateRectRgn(v.left, v.top, v.right, v.bottom);
                                            if !part.is_null() {
                                                CombineRgn(region, region, part, RGN_OR);
                                                DeleteObject(part);
                                            }
                                        }
                                        InvalidateRgn(a.desk as HWND, region, 0);
                                        DeleteObject(region);
                                    }
                                }
                                *last = Instant::now();
                            }
                        }
                    }
                }
                let down = GetAsyncKeyState(VK_LBUTTON as i32) < 0;
                let right = GetAsyncKeyState(VK_RBUTTON as i32) < 0;
                static RIGHT_DOWN: std::sync::atomic::AtomicBool =
                    std::sync::atomic::AtomicBool::new(false);
                let right_before = RIGHT_DOWN.swap(right, Ordering::Relaxed);
                let before = LAST_MOUSE.swap(down, Ordering::Relaxed);
                if (down && !before) || (right && !right_before) {
                    if let Some(app) = APP.get() {
                        if let Ok(mut a) = app.try_lock() {
                            let mut point: POINT = zeroed();
                            GetCursorPos(&mut point);
                            for id in [
                                a.menu,
                                a.popup,
                                a.calendar.hwnd,
                                a.desktop_menu.hwnd,
                                a.search_window,
                            ] {
                                if id == 0 {
                                    continue;
                                }
                                let mut b: RECT = zeroed();
                                GetWindowRect(id as HWND, &mut b);
                                if point.x < b.left
                                    || point.x >= b.right
                                    || point.y < b.top
                                    || point.y >= b.bottom
                                {
                                    if a.calendar.hwnd == id {
                                        let mut bar: RECT = zeroed();
                                        GetWindowRect(a.bar as HWND, &mut bar);
                                        let (sw, _) = screen();
                                        let end = a.start(sw)
                                            + a.slot_offset()
                                            + a.slots().len() as i32 * 44;
                                        let clock = point.y >= bar.top
                                            && point.y < bar.bottom
                                            && if a.settings.options.mac_bar {
                                                point.x >= px(end + 5) && point.x < px(end + 52)
                                            } else {
                                                point.x >= bar.right - px(86) && point.x < bar.right
                                            };
                                        if clock {
                                            continue;
                                        }
                                        a.calendar.hwnd = 0;
                                        close_panel(id as HWND);
                                    } else {
                                        close_panel(id as HWND);
                                    }
                                    if a.menu == id {
                                        a.menu = 0
                                    }
                                    if a.popup == id {
                                        a.popup = 0
                                    }
                                    if a.calendar.hwnd == id {
                                        a.calendar.hwnd = 0
                                    }
                                    if a.search_window == id {
                                        a.search_window = 0
                                    }
                                }
                            }
                        }
                    }
                }
            } else if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.refresh()
                }
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut b: RECT = zeroed();
            GetClientRect(h, &mut b);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if kind == 1 {
                        let (w, h) = (dip(b.right), dip(b.bottom));
                        DESKTOP_FRAME.with(|slot| {
                            let mut slot = slot.borrow_mut();
                            if slot.as_ref().is_none_or(|c| c.w != px(w) || c.h != px(h)) {
                                *slot = Surface::new(px(w), px(h));
                            }
                            if let Some(c) = slot.as_mut() {
                                a.paint_desktop(c, w, h);
                                BitBlt(dc, 0, 0, b.right, b.bottom, c.dc, 0, 0, SRCCOPY);
                            }
                        });
                    } else if kind == 0 && a.settings.options.mac_bar && !a.dock_dirty {
                        // The compositor retains the last layered image during slide animation.
                    } else if kind == 0 && a.settings.options.mac_bar {
                        a.dock_dirty = false;
                        let mut c = a.paint(kind, dip(b.right), dip(b.bottom));
                        let start = 12;
                        let end = start + a.slot_offset() + a.slots().len() as i32 * 44;
                        glass::present(h, &mut c, start, end);
                    } else if kind == 14 {
                        let mut c = a.paint(kind, dip(b.right), dip(b.bottom));
                        glass::spotlight(h, &mut c);
                    } else {
                        let c = a.paint(kind, dip(b.right), dip(b.bottom));
                        BitBlt(dc, 0, 0, b.right, b.bottom, c.dc, 0, 0, SRCCOPY);
                    }
                }
            }
            EndPaint(h, &ps);
            0
        }
        WM_MOUSEMOVE if kind == 4 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let sw = &mut a.switch_state;
                    let hit = sw.hit(x, y).map(|v| v.0);
                    if sw.hovered != hit {
                        sw.hovered = hit;
                        sw.invalidate();
                    }
                }
            }
            0
        }
        WM_LBUTTONUP | WM_MBUTTONUP if kind == 4 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let App {
                        switch_state,
                        tasks,
                        recent,
                        ..
                    } = &mut *a;
                    switch_state.mouse(x, y, if m == WM_MBUTTONUP { 2 } else { 1 }, tasks, recent);
                }
            }
            0
        }
        WM_MOUSEWHEEL if kind == 4 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let delta = ((w >> 16) as u16 as i16) as i32;
                    a.switch_state.step(if delta > 0 { -1 } else { 1 });
                }
            }
            0
        }
        WM_LBUTTONDOWN if kind == 7 => {
            let x = (l as u32 & 65535) as i16 as i32;
            let y = ((l as u32 >> 16) & 65535) as i16 as i32;
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.snip_drag = Some((x, y, x, y));
                    SetCapture(h);
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_MOUSEMOVE if kind == 7 => {
            let x = (l as u32 & 65535) as i16 as i32;
            let y = ((l as u32 >> 16) & 65535) as i16 as i32;
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if let Some((sx, sy, _, _)) = a.snip_drag {
                        a.snip_drag = Some((sx, sy, x, y));
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_LBUTTONUP if kind == 7 => {
            let x = (l as u32 & 65535) as i16 as i32;
            let y = ((l as u32 >> 16) & 65535) as i16 as i32;
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if let (Some((sx, sy, _, _)), Some(img)) = (a.snip_drag, a.snip_image.as_ref())
                    {
                        snipping::copy(img, (sx, sy, x, y), h);
                        let image = img.clone();
                        std::thread::spawn(move || {
                            if let Some(path) = snipping::save(image, (sx, sy, x, y)) {
                                let thumb = snipping::thumbnail(&path);
                                *SAVED_SNIP.get_or_init(|| Mutex::new(None)).lock().unwrap() =
                                    Some((path, thumb));
                                unsafe {
                                    PostMessageW(
                                        BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                                        WM_APP + 23,
                                        0,
                                        0,
                                    );
                                }
                            }
                        });
                    }
                    a.snip_drag = None;
                    a.snip_image = None;
                    a.snip = 0;
                    ReleaseCapture();
                    DestroyWindow(h);
                }
            }
            0
        }
        WM_KEYDOWN if kind == 9 && w == 27 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.capture_due = None;
                    a.capture_panel = 0;
                    DestroyWindow(h);
                }
            }
            0
        }
        WM_KEYDOWN if kind == 7 && w == 27 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.snip = 0;
                    a.snip_image = None;
                    a.snip_drag = None;
                    ReleaseCapture();
                    DestroyWindow(h);
                }
            }
            0
        }
        WM_LBUTTONDOWN if kind == 3 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            let mut b: RECT = zeroed();
            GetClientRect(h, &mut b);
            let width = dip(b.right);
            let index = if (135..=172).contains(&y) {
                -1
            } else if y >= 209 && (y - 209) % 64 >= 20 {
                (y - 209) / 64
            } else {
                -2
            };
            if index >= -1 {
                VOLUME_DRAG.store(index, Ordering::Relaxed);
                SetCapture(h);
                set_drag_volume(h, x, width, index);
            }
            0
        }
        WM_MOUSEMOVE if kind == 3 && GetCapture() == h => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let mut b: RECT = zeroed();
            GetClientRect(h, &mut b);
            set_drag_volume(h, x, dip(b.right), VOLUME_DRAG.load(Ordering::Relaxed));
            0
        }
        WM_LBUTTONUP if kind == 3 && VOLUME_DRAG.load(Ordering::Relaxed) >= -1 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let mut b: RECT = zeroed();
            GetClientRect(h, &mut b);
            set_drag_volume(h, x, dip(b.right), VOLUME_DRAG.swap(-2, Ordering::Relaxed));
            ReleaseCapture();
            0
        }
        WM_CAPTURECHANGED if kind == 3 => {
            VOLUME_DRAG.store(-2, Ordering::Relaxed);
            0
        }
        WM_LBUTTONDOWN if kind == 15 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if x >= 222 && y < 38 {
                if let Some(app) = APP.get() {
                    if let Ok(mut a) = app.try_lock() {
                        a.widget.hwnd = 0;
                        a.widget.mode = 0;
                        a.widget.save();
                    }
                }
                DestroyWindow(h);
            } else if y < 40 {
                ReleaseCapture();
                SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            }
            0
        }
        WM_EXITSIZEMOVE if kind == 15 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.widget.remember();
                }
            }
            0
        }
        WM_LBUTTONDOWN if kind == 1 => {
            activate_desktop(h);
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let (sw, sh) = screen();
                    let hit = if a.prefs.hide_desktop_icons {
                        None
                    } else {
                        desktop_pos(&a.desktop, &a.prefs, sw, sh)
                            .iter()
                            .position(|b| b.has(x, y))
                    };
                    a.drag_item = hit;
                    if let Some(i) = hit {
                        if !a.selected.contains(&i) && GetAsyncKeyState(VK_CONTROL as i32) >= 0 {
                            a.selected = vec![i];
                            a.selection = Some(i);
                        }
                    }
                    a.drag = Some((x, y, x, y));
                    SetCapture(h);
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_MOUSEMOVE if kind == 1 && GetCapture() == h => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if let Some((x0, y0, _, _)) = a.drag {
                        a.drag = Some((x0, y0, x, y));
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_CHAR if kind == 6 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let ch = char::from_u32(w as u32).unwrap_or('\0');
                    if !matches!(a.manager_view.tab, 0 | 2) {
                        return 0;
                    }
                    if ch == '\u{8}' {
                        a.process_query.pop();
                    } else if !ch.is_control() {
                        a.process_query.push(ch);
                    }
                    a.processes = filter_processes(a.process_all.clone(), &a.process_query);
                    a.manager_view.selected = 0;
                    a.manager_view.scroll = 0;
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_RBUTTONUP if kind == 8 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let mut pt: POINT = zeroed();
                    GetCursorPos(&mut pt);
                    let menu = CreatePopupMenu();
                    AppendMenuW(menu, MF_STRING, 1, ui::wide("Klasörde aç").as_ptr());
                    let video = a
                        .notice_path
                        .as_ref()
                        .is_some_and(|p| p.extension().is_some_and(|e| e == "mp4"));
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        2,
                        ui::wide(if video {
                            "Dosya yolunu kopyala"
                        } else {
                            "Görüntüyü kopyala"
                        })
                        .as_ptr(),
                    );
                    AppendMenuW(menu, MF_STRING, 3, ui::wide("Farklı kaydet").as_ptr());
                    AppendMenuW(menu, MF_STRING, 4, ui::wide("Bildirimi kapat").as_ptr());
                    SetForegroundWindow(h);
                    let cmd = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        h,
                        null(),
                    );
                    DestroyMenu(menu);
                    if cmd == 1 {
                        if let Some(path) = a.notice_path.as_ref().and_then(|p| p.parent()) {
                            platform::arke_folder(&path.to_string_lossy());
                        }
                    }
                    if cmd == 2 || cmd == 3 {
                        if let Some(path) = a.notice_path.clone() {
                            if cmd == 2 {
                                if video {
                                    copy_text(h, &path.to_string_lossy());
                                } else if let Some(img) = snipping::load(&path) {
                                    snipping::copy(&img, (0, 0, img.w, img.h), h);
                                }
                            } else {
                                std::thread::spawn(move || {
                                    let _co = Com::init();
                                    snipping::save_as(&path);
                                });
                            }
                        }
                    }
                    a.notice = 0;
                    DestroyWindow(h);
                }
            }
            0
        }
        WM_LBUTTONUP if kind == 8 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if let Some(path) = a.notice_path.as_ref() {
                        let p = path.to_string_lossy().into_owned();
                        std::thread::spawn(move || {
                            let _co = Com::init();
                            platform::shell_open(&p, "", "");
                        });
                    }
                    a.notice = 0;
                    DestroyWindow(h);
                }
            }
            0
        }
        WM_MOUSEWHEEL if kind == 6 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let delta = ((w >> 16) as u16 as i16) as i32;
                    let mut rect: RECT = zeroed();
                    GetClientRect(h, &mut rect);
                    let cap = manager_view::View::capacity(dip(rect.bottom));
                    let n = if a.manager_view.tab >= 3 {
                        a.manager_view.extras.len()
                    } else {
                        a.manager_view
                            .rows(&a.processes, &a.tasks, &a.process_query)
                            .len()
                    };
                    if delta < 0 {
                        a.manager_view.scroll =
                            (a.manager_view.scroll + 3).min(n.saturating_sub(cap));
                    } else {
                        a.manager_view.scroll = a.manager_view.scroll.saturating_sub(3);
                    }
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP if kind != 16 && kind != 17 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    match kind {
                        14 => {
                            if a.search.is_empty() && (92..172).contains(&y) {
                                let index = (x - (660 - 6 * 76) / 2) / 76;
                                if index >= 0 {
                                    if let Some(it) = a.search_suggestions().get(index as usize) {
                                        launch_item(it.clone());
                                        a.search_window = 0;
                                        close_panel(h);
                                    }
                                }
                            } else if (76..382).contains(&y) {
                                let list = platform::results(
                                    &a.search,
                                    &a.catalog,
                                    &a.desktop,
                                    &quick_items(),
                                );
                                if let Some(it) = list.get(((y - 76) / 51) as usize) {
                                    launch_item(it.clone());
                                    a.search_window = 0;
                                    close_panel(h);
                                }
                            }
                        }
                        13 => {
                            let mut b: RECT = zeroed();
                            GetClientRect(h, &mut b);
                            let width = dip(b.right);
                            if y < 45 && x > width - 48 {
                                a.settings.hwnd = 0;
                                close_panel(h);
                                return 0;
                            }
                            if a.settings.click(x, y, width) {
                                let App {
                                    settings,
                                    switch_state,
                                    ..
                                } = &mut *a;
                                settings.options.apply(switch_state);
                            }
                            a.update_bar_shape();
                            if a.bar != 0 {
                                InvalidateRect(a.bar as HWND, null(), 0);
                            }
                            InvalidateRect(h, null(), 0);
                        }
                        12 => {
                            let mut b: RECT = zeroed();
                            GetClientRect(h, &mut b);
                            if y < 46 && x >= dip(b.right) - 110 && x < dip(b.right) - 78 {
                                a.calendar.hwnd = 0;
                                close_panel(h);
                                return 0;
                            }
                            a.calendar.click(x, y, dip(b.right), dip(b.bottom));
                            InvalidateRect(h, null(), 0);
                        }
                        10 => {
                            if let Some(id) = a
                                .preview_group
                                .get(((x - 8).max(0) / a.preview_cell) as usize)
                                .copied()
                            {
                                clear_preview(&mut a);
                                tasks::switch(id, false);
                            }
                        }
                        9 => {
                            if a.capture_due.is_some() {
                                a.capture_due = None;
                                if a.capture_panel != 0 {
                                    DestroyWindow(h);
                                    a.capture_panel = 0;
                                }
                            } else if recording::active() {
                                recording::stop();
                                DestroyWindow(h);
                                a.capture_panel = 0;
                            } else if y < 38 && x >= 520 {
                                DestroyWindow(h);
                                a.capture_panel = 0;
                            } else if (47..=109).contains(&y) {
                                let col = ((x - 12) / 134).clamp(0, 3);
                                if col == 0 || col == 1 {
                                    if a.capture_delay > 0 {
                                        a.capture_due = Some((
                                            Instant::now() + Duration::from_secs(a.capture_delay),
                                            col == 1,
                                        ));
                                    } else {
                                        DestroyWindow(h);
                                        a.capture_panel = 0;
                                        if col == 1 {
                                            recording::start(a.record_duration);
                                        } else {
                                            PostMessageW(a.bar as HWND, WM_APP + 22, 0, 0);
                                        }
                                    }
                                } else {
                                    let mut pt: POINT = zeroed();
                                    GetCursorPos(&mut pt);
                                    let menu = CreatePopupMenu();
                                    let options = if col == 2 {
                                        vec![
                                            (0, "Sınırsız"),
                                            (15, "15 saniye"),
                                            (30, "30 saniye"),
                                            (60, "60 saniye"),
                                            (300, "5 dakika"),
                                        ]
                                    } else {
                                        vec![
                                            (0, "Kapalı"),
                                            (3, "3 saniye"),
                                            (5, "5 saniye"),
                                            (10, "10 saniye"),
                                        ]
                                    };
                                    for (i, (_, label)) in options.iter().enumerate() {
                                        AppendMenuW(menu, MF_STRING, i + 1, wide(label).as_ptr());
                                    }
                                    let cmd = TrackPopupMenu(
                                        menu,
                                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                                        pt.x,
                                        pt.y,
                                        0,
                                        h,
                                        null(),
                                    );
                                    DestroyMenu(menu);
                                    if cmd > 0 {
                                        if col == 2 {
                                            a.record_duration = options[cmd as usize - 1].0;
                                        } else {
                                            a.capture_delay = options[cmd as usize - 1].0;
                                        }
                                    }
                                }
                            }
                            if a.capture_panel != 0 {
                                InvalidateRect(h, null(), 0);
                            }
                        }
                        6 => {
                            let mut rect: RECT = zeroed();
                            GetClientRect(h, &mut rect);
                            let (mw, mh) = (dip(rect.right), dip(rect.bottom));
                            if y < 40 && x > mw - 46 {
                                a.manager = 0;
                                DestroyWindow(h);
                                return 0;
                            }
                            if (42..73).contains(&y) && x >= 12 {
                                let tab = ((x - 12) / 120) as usize;
                                if tab < manager_view::TABS.len() {
                                    a.manager_view.set_tab(tab);
                                    a.process_query.clear();
                                    a.processes = filter_processes(a.process_all.clone(), "");
                                }
                            } else if y >= 99
                                && y < 119
                                && a.manager_view.tab != 1
                                && a.manager_view.tab < 3
                            {
                                let cols = manager_view::View::columns(mw);
                                if let Some(col) =
                                    (0..7).find(|i| x >= cols[*i] && (*i == 6 || x < cols[*i + 1]))
                                {
                                    if col < 5 {
                                        if a.manager_view.sort == col {
                                            a.manager_view.descending = !a.manager_view.descending
                                        } else {
                                            a.manager_view.sort = col;
                                            a.manager_view.descending = col != 0;
                                        }
                                        a.manager_view.scroll = 0;
                                        a.manager_view.selected = 0;
                                    }
                                }
                            } else if y >= manager_view::TOP
                                && y < mh - 43
                                && matches!(a.manager_view.tab, 0 | 2)
                            {
                                let i = a.manager_view.scroll
                                    + ((y - manager_view::TOP) / manager_view::ROW) as usize;
                                let rows =
                                    a.manager_view
                                        .rows(&a.processes, &a.tasks, &a.process_query);
                                if let Some(row) = rows.get(i) {
                                    if row.header {
                                        return 0;
                                    }
                                    a.manager_view.selected = i;
                                    if x < 42 && row.count > 1 {
                                        if let Some(key) = row.group.clone() {
                                            if !a.manager_view.expanded.remove(&key) {
                                                a.manager_view.expanded.insert(key);
                                            }
                                        }
                                    }
                                }
                            } else if y >= mh - 40
                                && x >= mw - 165
                                && matches!(a.manager_view.tab, 0 | 2)
                            {
                                let rows =
                                    a.manager_view
                                        .rows(&a.processes, &a.tasks, &a.process_query);
                                if let Some(row) = rows.get(a.manager_view.selected) {
                                    if row.count > 1 {
                                        if let Some(key) = row.group.clone() {
                                            a.manager_view.expanded.insert(key);
                                        }
                                    } else if row.pid > 4 && row.pid != std::process::id() {
                                        let msg = ui::wide(&format!(
                                            "{} (PID {}) işlemi sonlandırılsın mı?",
                                            row.name, row.pid
                                        ));
                                        if MessageBoxW(
                                            h,
                                            msg.as_ptr(),
                                            ui::wide("Görev Yöneticisi").as_ptr(),
                                            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                                        ) == IDYES
                                        {
                                            processes::end(row.pid);
                                            a.process_all = processes::scan();
                                            a.processes = filter_processes(
                                                a.process_all.clone(),
                                                &a.process_query,
                                            );
                                            a.manager_view.selected = 0;
                                        }
                                    }
                                }
                            }
                            InvalidateRect(h, null(), 0);
                        }
                        0 => {
                            let (sw, _) = screen();
                            let start = a.start(sw);
                            let offset = a.slot_offset();
                            let x = if a.settings.options.mac_bar {
                                x + start - 12
                            } else {
                                x
                            };
                            let end = start + offset + a.slots().len() as i32 * 44;
                            if a.settings.options.mac_bar && x >= end + 5 && x < end + 52 {
                                show_calendar(&mut a)
                            } else if a.settings.options.mac_bar && (x < start || x >= end) {
                            } else if a.settings.options.mac_bar && x >= start && x < start + 44 {
                                if let Some(t) = a
                                    .tasks
                                    .iter()
                                    .find(|t| t.icon.path.eq_ignore_ascii_case(&arke()))
                                {
                                    tasks::switch(t.hwnd, false);
                                } else {
                                    SetForegroundWindow(h);
                                    launch_item(Item::new("Arke", arke()));
                                }
                            } else if x >= sw - 8 {
                                tasks::toggle_desktop(&mut a.saved)
                            } else if x >= sw - 86 {
                                show_calendar(&mut a)
                            } else if x >= start && x < start + 44 {
                                show_menu(&mut a)
                            } else if x >= start + 44 && x < start + offset - 6 {
                                show_search(&mut a)
                            } else if x >= start + offset
                                && x < start + offset + a.slots().len() as i32 * 44
                            {
                                let id = ((x - start - offset) / 44) as usize;
                                if let Some(slot) = a.slots().get(id) {
                                    let offset = (x - start - offset) % 44;
                                    if slot.item.target == "rustshell:start" {
                                        show_menu(&mut a)
                                    } else if a.settings.options.mac_bar && slot.hwnd.is_some() {
                                        let windows = a.dock_windows(slot.hwnd.unwrap());
                                        let fg = tasks::foreground();
                                        let next = windows
                                            .iter()
                                            .position(|id| *id == fg)
                                            .map(|i| windows[(i + 1) % windows.len()])
                                            .or_else(|| windows.first().copied());
                                        if let Some(id) = next {
                                            tasks::switch(id, false);
                                        }
                                    } else if offset >= 27
                                        && a.sessions.iter().any(|v| {
                                            slot.hwnd
                                                .is_some_and(|h| tasks::pid(h as HWND) == v.pid)
                                        })
                                    {
                                        show_volume(&mut a)
                                    } else if let Some(hwnd) = slot.hwnd {
                                        tasks::switch(hwnd, true)
                                    } else {
                                        // So that Windows lets the program open in front.
                                        SetForegroundWindow(h);
                                        launch_item(slot.item.clone())
                                    }
                                }
                            } else if x >= sw - 120 && x < sw - 90 {
                                show_volume(&mut a)
                            } else if x >= sw - 180 && x < sw - 120 {
                                show_network(h)
                            }
                        }
                        1 => {
                            ReleaseCapture();
                            let (sw, sh) = screen();
                            let b = desktop_pos(&a.desktop, &a.prefs, sw, sh);
                            if let Some((x0, y0, _, _)) = a.drag.take() {
                                let dragging = a.drag_item.take();
                                if dragging.is_some() && ((x0 - x).abs() > 5 || (y0 - y).abs() > 5)
                                {
                                    if let Some(i) = dragging {
                                        if !a.selected.contains(&i) {
                                            a.selected = vec![i];
                                        }
                                    }
                                    let bin = a.desktop.iter().position(is_bin);
                                    if bin
                                        .is_some_and(|i| b[i].has(x, y) && !a.selected.contains(&i))
                                    {
                                        delete_selected(&a);
                                        InvalidateRect(h, null(), 0);
                                        return 0;
                                    }
                                    let (cw, ch) = cell(&a.prefs);
                                    let dx = ((x - x0) as f32 / cw as f32).round() as i32;
                                    let dy = ((y - y0) as f32 / ch as f32).round() as i32;
                                    let selected = a.selected.clone();
                                    a.undo_desktop = Some(a.prefs.desk.clone());
                                    let App { desktop, prefs, .. } = &mut *a;
                                    move_desktop(desktop, prefs, &selected, dx, dy, sw, sh);
                                } else if (x - x0).abs() > 5 || (y - y0).abs() > 5 {
                                    let boxx =
                                        r(x0.min(x), y0.min(y), (x - x0).abs(), (y - y0).abs());
                                    let hits: Vec<usize> = b
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, v)| {
                                            v.x < boxx.x + boxx.w
                                                && v.x + v.w > boxx.x
                                                && v.y < boxx.y + boxx.h
                                                && v.y + v.h > boxx.y
                                        })
                                        .map(|(i, _)| i)
                                        .collect();
                                    if GetAsyncKeyState(VK_CONTROL as i32) < 0 {
                                        for i in hits {
                                            if !a.selected.contains(&i) {
                                                a.selected.push(i)
                                            }
                                        }
                                    } else {
                                        a.selected = hits;
                                    }
                                    a.selection = None;
                                } else {
                                    let hit = b.iter().position(|v| v.has(x, y));
                                    if GetAsyncKeyState(VK_CONTROL as i32) < 0 {
                                        if let Some(i) = hit {
                                            if a.selected.contains(&i) {
                                                a.selected.retain(|v| *v != i)
                                            } else {
                                                a.selected.push(i)
                                            }
                                        }
                                    } else if GetAsyncKeyState(VK_SHIFT as i32) < 0 {
                                        if let (Some(first), Some(last)) = (a.selection, hit) {
                                            a.selected =
                                                (first.min(last)..=first.max(last)).collect();
                                        }
                                    } else {
                                        a.selection = hit;
                                        a.selected = hit.into_iter().collect();
                                    }
                                }
                            }
                            InvalidateRect(h, null(), 0);
                        }
                        2 => {
                            let list = platform::results(
                                &a.search,
                                &a.catalog,
                                &a.desktop,
                                &quick_items(),
                            );
                            let mut client: RECT = zeroed();
                            GetClientRect(h, &mut client);
                            let width = dip(client.right);
                            if y >= 588 && x >= width - 104 {
                                show_power_menu(h);
                                close_panel(h);
                                a.menu = 0;
                            } else if a.search.is_empty() && y >= 510 && y < 570 && x >= width - 160
                            {
                                let key = if x < width - 116 {
                                    VK_MEDIA_PREV_TRACK
                                } else if x < width - 72 {
                                    VK_MEDIA_PLAY_PAUSE
                                } else {
                                    VK_MEDIA_NEXT_TRACK
                                };
                                media::control(if key == VK_MEDIA_PREV_TRACK {
                                    0
                                } else if key == VK_MEDIA_PLAY_PAUSE {
                                    if a.media.playing {
                                        3
                                    } else {
                                        1
                                    }
                                } else {
                                    2
                                });
                                if key == VK_MEDIA_PLAY_PAUSE {
                                    a.media.playing = !a.media.playing;
                                    InvalidateRect(h, null(), 0);
                                }
                            } else if y >= 16 && y < 50 && x >= width - 56 {
                                unsafe {
                                    PostMessageW(
                                        BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                                        WM_APP + 40,
                                        0,
                                        0,
                                    );
                                }
                                close_panel(h);
                                a.menu = 0;
                            } else if a.search.is_empty() {
                                if y >= 150 && y < 432 {
                                    let col = (x - 22) / 114;
                                    let row = (y - 150) / 100;
                                    if x >= 22 && col >= 0 && col < 5 {
                                        if let Some(it) = a.pins.get((row * 5 + col) as usize) {
                                            launch_item(it.clone());
                                            close_panel(h);
                                            a.menu = 0
                                        }
                                    }
                                }
                            } else if y >= 144 {
                                if let Some(it) = list.get(((y - 144) / 48) as usize) {
                                    launch_item(it.clone());
                                    close_panel(h);
                                    a.menu = 0
                                }
                            }
                        }
                        3 => {
                            let mut b: RECT = zeroed();
                            GetClientRect(h, &mut b);
                            let width = dip(b.right);
                            if y < 44 && x >= width - 55 {
                                platform::shell_open("ms-settings:sound", "", "");
                            } else if (46..=94).contains(&y) {
                                show_network(h);
                            } else if y >= 135 && y < 172 {
                                let level = ((x - 24) * 100 / (width - 48)).clamp(0, 100);
                                let _ = audio::set(level);
                                a.sound = audio::read();
                                InvalidateRect(h, null(), 0);
                            } else if y >= 172 && y < 204 && x > width - 155 {
                                let key = if x < width - 110 {
                                    VK_MEDIA_PREV_TRACK
                                } else if x < width - 70 {
                                    VK_MEDIA_PLAY_PAUSE
                                } else {
                                    VK_MEDIA_NEXT_TRACK
                                };
                                media::control(if key == VK_MEDIA_PREV_TRACK {
                                    0
                                } else if key == VK_MEDIA_PLAY_PAUSE {
                                    if a.media.playing {
                                        3
                                    } else {
                                        1
                                    }
                                } else {
                                    2
                                });
                                if key == VK_MEDIA_PLAY_PAUSE {
                                    a.media.playing = !a.media.playing;
                                    InvalidateRect(h, null(), 0);
                                }
                            } else if y >= 209 {
                                let index = ((y - 209) / 64).max(0) as usize;
                                if let Some(session) = a.sessions.get(index) {
                                    let pid = session.pid;
                                    let level = ((x - 24) * 100 / (width - 48)).clamp(0, 100);
                                    let _ = audio::set_session(pid, level);
                                    a.sessions = audio::sessions();
                                    InvalidateRect(h, null(), 0);
                                }
                            } else if x < 55 && (105..=145).contains(&y) {
                                let _ = audio::toggle();
                                a.sound = audio::read();
                                InvalidateRect(h, null(), 0);
                            }
                        }
                        _ => (),
                    }
                }
            }
            0
        }
        WM_KEYDOWN if kind == 1 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if GetAsyncKeyState(VK_CONTROL as i32) < 0 && w == 65 {
                        a.selected = (0..a.desktop.len()).collect();
                        InvalidateRect(h, null(), 0);
                    }
                    if GetAsyncKeyState(VK_CONTROL as i32) < 0 {
                        match w as u8 {
                            b'C' | b'X' => files::copy(h, &selected_paths(&a), w == 88),
                            b'V' => files::paste(h, &desktop_dir()),
                            _ => (),
                        }
                    }
                    if w == VK_DELETE as usize && !a.selected.is_empty() {
                        delete_selected(&a);
                    }
                    if w == VK_F2 as usize && a.selected.len() == 1 {
                        rename_icon(&a, h, a.selected[0]);
                    }
                    if w == 27 {
                        a.drag = None;
                        a.selected.clear();
                        a.selection = None;
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_RBUTTONUP if kind == 0 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let (sw, _) = screen();
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let x = if a.settings.options.mac_bar {
                        x + a.start(sw) - 12
                    } else {
                        x
                    };
                    let dx = x - a.start(sw) - a.slot_offset();
                    if dx >= 0 {
                        if let Some(slot) = a.slots().get((dx / 44) as usize).cloned() {
                            pin_context(&mut a, slot.item, slot.hwnd, h);
                        }
                    }
                }
            }
            0
        }
        WM_RBUTTONUP if kind == 2 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if a.search.is_empty() && x >= 22 && y >= 150 && y < 432 {
                        let col = (x - 22) / 114;
                        let row = (y - 150) / 100;
                        if col < 5 {
                            if let Some(item) = a.pins.get((row * 5 + col) as usize).cloned() {
                                pin_context(&mut a, item, None, h);
                            }
                        }
                    } else if !a.search.is_empty() && y >= 144 {
                        let results =
                            platform::results(&a.search, &a.catalog, &a.desktop, &quick_items());
                        if let Some(item) = results.get(((y - 144) / 48) as usize).cloned() {
                            pin_context(&mut a, item, None, h);
                        }
                    }
                }
            }
            0
        }
        WM_RBUTTONUP if kind == 5 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let id = a.preview_task;
                    task_context(&mut a, id);
                }
            }
            0
        }
        rename::DONE if kind == 1 => {
            if let Some(app) = APP.get() {
                let Ok(mut a) = app.try_lock() else {
                    PostMessageW(h, rename::DONE, 0, 0);
                    return 0;
                };
                let result = rename::apply(a.prefs.show_ext);
                if let Ok(Some((before, after))) = &result {
                    // It stays where it was.
                    if let Some(place) = a.prefs.desk.remove(before) {
                        a.prefs.desk.insert(after.clone(), place);
                        a.prefs.save();
                    }
                    reload_desktop(&mut a);
                    a.selection = a.desktop.iter().position(|it| it.target == *after);
                    a.selected = a.selection.into_iter().collect();
                }
                drop(a);
                InvalidateRect(h, null(), 0);
                if let Err(e) = result {
                    message(&e);
                }
            }
            0
        }
        WM_RBUTTONDOWN if kind == 1 => {
            rename::close(true);
            PostMessageW(h, WM_APP + 51, 0, l);
            0
        }
        m if m == WM_APP + 51 && kind == 1 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                let Ok(mut a) = app.try_lock() else {
                    PostMessageW(h, WM_APP + 51, 0, l);
                    return 0;
                };
                if icon_at(&a, x, y).is_none() {
                    show_desktop_menu(&mut a, x, y);
                    return 0;
                }
                pick_for_menu(&mut a, x, y);
                drop(a);
                // Nothing is painted while the menu is open.
                InvalidateRect(h, null(), 0);
                UpdateWindow(h);
                if let Ok(mut a) = app.try_lock() {
                    desktop_context(&mut a, h, x, y);
                }
            }
            0
        }
        WM_CONTEXTMENU if kind == 1 => {
            let mut pt = POINT {
                x: (l as u32 & 65535) as i16 as i32,
                y: ((l as u32 >> 16) & 65535) as i16 as i32,
            };
            if l == -1 {
                GetCursorPos(&mut pt);
            }
            ScreenToClient(h, &mut pt);
            let packed = ((pt.y as u32 & 65535) << 16) | (pt.x as u32 & 65535);
            PostMessageW(h, WM_APP + 51, 0, packed as isize);
            0
        }
        WM_LBUTTONDOWN if kind == 16 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if (290..350).contains(&y) || (350..410).contains(&y) {
                        a.desktop_menu.slider = if y < 350 { 1 } else { 2 };
                        let v = desktop_menu::slider(x);
                        if y < 350 {
                            a.effects.adjust(Some(v), None)
                        } else {
                            a.effects.adjust(None, Some(v))
                        }
                        SetCapture(h);
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE if kind == 16 && GetCapture() != h => {
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let row = if (44..212).contains(&y) {
                        (y - 44) / 42
                    } else {
                        -1
                    };
                    if a.desktop_menu.hover != row {
                        a.desktop_menu.hover = row;
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEMOVE if kind == 16 && GetCapture() == h => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let v = desktop_menu::slider(x);
                    if a.desktop_menu.slider == 1 {
                        a.effects.adjust(Some(v), None)
                    } else if a.desktop_menu.slider == 2 {
                        a.effects.adjust(None, Some(v))
                    }
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP if kind == 16 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if a.desktop_menu.slider != 0 {
                        a.desktop_menu.slider = 0;
                        ReleaseCapture();
                        a.effects.save();
                        return 0;
                    }
                    if (414..454).contains(&y) {
                        a.desktop_menu.hwnd = 0;
                        DestroyWindow(h);
                        show_weather_settings(&mut a);
                    } else if (254..282).contains(&y) {
                        let idx = ((x - 12) / 61).clamp(0, 4) as usize;
                        a.effects.set([1, 2, 3, 4, 0][idx]);
                        InvalidateRect(h, null(), 0);
                        InvalidateRect(a.desk as HWND, null(), 0);
                    } else if (44..212).contains(&y) {
                        let row = (y - 44) / 42;
                        let dx = a.desktop_menu.x;
                        let dy = a.desktop_menu.y;
                        let desk = a.desk as HWND;
                        a.desktop_menu.hwnd = 0;
                        DestroyWindow(h);
                        match row {
                            0 => {
                                reload_desktop(&mut a);
                                InvalidateRect(desk, null(), 0);
                            }
                            1 => {
                                let root = PathBuf::from(desktop_dir());
                                for n in 0..1000 {
                                    let name = if n == 0 {
                                        "Yeni klasör".to_string()
                                    } else {
                                        format!("Yeni klasör ({n})")
                                    };
                                    match std::fs::create_dir(root.join(name)) {
                                        Ok(()) => break,
                                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                                            continue
                                        }
                                        Err(e) => {
                                            message(&e.to_string());
                                            break;
                                        }
                                    }
                                }
                                reload_desktop(&mut a);
                                InvalidateRect(desk, null(), 0);
                            }
                            2 => {
                                shell_open("ms-settings:personalization", "", "");
                            }
                            _ => {
                                desktop_context(&mut a, desk, dx, dy);
                            }
                        }
                    }
                }
            }
            0
        }
        WM_RBUTTONUP if kind == 1 => 0,
        WM_LBUTTONDBLCLK if kind == 1 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(a) = app.try_lock() {
                    let (sw, sh) = screen();
                    let b = desktop_pos(&a.desktop, &a.prefs, sw, sh);
                    if let Some(i) = b.iter().position(|v| v.has(x, y)) {
                        launch_item(a.desktop[i].clone())
                    }
                }
            }
            0
        }
        WM_LBUTTONUP if kind == 17 => {
            let x = dip((l as u32 & 65535) as i16 as i32);
            let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let mut b: RECT = zeroed();
                    GetClientRect(h, &mut b);
                    let width = dip(b.right);
                    if y < 44 && x >= width - 44 {
                        a.weather_panel = 0;
                        DestroyWindow(h);
                    } else if y >= 116 && x >= width - 128 {
                        save_weather_settings(&mut a, h);
                    }
                }
            }
            0
        }
        WM_CHAR if kind == 17 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let ch = char::from_u32(w as u32).unwrap_or('\0');
                    if ch == '\r' {
                        save_weather_settings(&mut a, h);
                    } else if ch == '\u{8}' {
                        a.weather_city_edit.pop();
                        InvalidateRect(h, null(), 0);
                    } else if !ch.is_control() && a.weather_city_edit.chars().count() < 80 {
                        a.weather_city_edit.push(ch);
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_KEYDOWN if kind == 17 && w == 27 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.weather_panel = 0;
                }
            }
            DestroyWindow(h);
            0
        }
        WM_CHAR if kind == 14 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let ch = char::from_u32(w as u32).unwrap_or('\0');
                    if ch == '\u{8}' {
                        a.search.pop();
                    } else if ch == '\r' {
                        let list =
                            platform::results(&a.search, &a.catalog, &a.desktop, &quick_items());
                        if let Some(it) = list.first() {
                            launch_item(it.clone());
                            a.search_window = 0;
                            close_panel(h);
                        }
                    } else if !ch.is_control() {
                        a.search.push(ch);
                    }
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_KEYDOWN if w == 27 && kind == 14 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.search_window = 0;
                }
            }
            close_panel(h);
            0
        }
        WM_ACTIVATE if kind == 14 && (w & 0xffff) == 0 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.search_window = 0;
                }
            }
            close_panel(h);
            0
        }
        WM_KEYDOWN
            if kind == 2 && (w == 9 || w == 37 || w == 38 || w == 39 || w == 40 || w == 13) =>
        {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let count = a.menu_count();
                    let current = a.menu_focus.unwrap_or(0);
                    if w == 13 {
                        if current == count - 1 {
                            show_power_menu(h);
                            close_panel(h);
                            a.menu = 0;
                        } else if current == 0 && !a.search.is_empty() {
                            let list = platform::results(
                                &a.search,
                                &a.catalog,
                                &a.desktop,
                                &quick_items(),
                            );
                            if let Some(it) = list.first() {
                                launch_item(it.clone());
                                close_panel(h);
                                a.menu = 0;
                            }
                        } else if current == 1 {
                            PostMessageW(
                                BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                                WM_APP + 40,
                                0,
                                0,
                            );
                            close_panel(h);
                            a.menu = 0;
                        } else if current >= 2 {
                            if a.search.is_empty() {
                                let n = a.pins.len().min(12);
                                if current < 2 + n {
                                    launch_item(a.pins[current - 2].clone());
                                    close_panel(h);
                                    a.menu = 0;
                                } else {
                                    let k = current - 2 - n;
                                    media::control(if k == 0 {
                                        0
                                    } else if k == 2 {
                                        2
                                    } else if a.media.playing {
                                        3
                                    } else {
                                        1
                                    });
                                }
                            } else {
                                let list = platform::results(
                                    &a.search,
                                    &a.catalog,
                                    &a.desktop,
                                    &quick_items(),
                                );
                                if let Some(it) = list.get(current - 2) {
                                    launch_item(it.clone());
                                    close_panel(h);
                                    a.menu = 0;
                                }
                            }
                        }
                    } else {
                        let reverse = GetAsyncKeyState(VK_SHIFT as i32) < 0;
                        let next = if w == 9 {
                            if reverse {
                                (current + count - 1) % count
                            } else if a.menu_focus.is_none() {
                                0
                            } else {
                                (current + 1) % count
                            }
                        } else if w == 37 {
                            (current + count - 1) % count
                        } else if w == 39 {
                            (current + 1) % count
                        } else if w == 38 {
                            if a.search.is_empty()
                                && current >= 7
                                && current < 2 + a.pins.len().min(12)
                            {
                                current - 5
                            } else {
                                current.saturating_sub(1)
                            }
                        } else if a.search.is_empty()
                            && current >= 2
                            && current < 2 + a.pins.len().min(12)
                        {
                            (current + 5).min(count - 1)
                        } else {
                            (current + 1).min(count - 1)
                        };
                        a.menu_focus = Some(next);
                    }
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_CHAR if kind == 2 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    let c = char::from_u32(w as u32).unwrap_or('\0');
                    if c == '\u{8}' {
                        a.search.pop();
                        a.menu_focus = Some(0);
                    } else if !c.is_control() {
                        a.search.push(c);
                        a.menu_focus = Some(0);
                    }
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_ACTIVATE if (kind == 2 || kind == 3 || kind == 16) && (w & 0xffff) == 0 => {
            close_panel(h);
            0
        }
        WM_KEYDOWN if w == 27 && kind == 13 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.settings.hwnd = 0;
                }
            }
            close_panel(h);
            0
        }
        WM_KEYDOWN if w == 27 && kind == 12 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.calendar.hwnd = 0;
                }
            }
            close_panel(h);
            0
        }
        WM_KEYDOWN if kind == 6 && (w == 38 || w == 40) => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if matches!(a.manager_view.tab, 0 | 2) {
                        let rows = a
                            .manager_view
                            .rows(&a.processes, &a.tasks, &a.process_query);
                        let mut i = a.manager_view.selected;
                        loop {
                            let next = if w == 38 {
                                i.saturating_sub(1)
                            } else {
                                (i + 1).min(rows.len().saturating_sub(1))
                            };
                            if next == i {
                                break;
                            }
                            i = next;
                            if !rows[i].header {
                                break;
                            }
                        }
                        a.manager_view.selected = i;
                        let mut rect: RECT = zeroed();
                        GetClientRect(h, &mut rect);
                        let cap = manager_view::View::capacity(dip(rect.bottom));
                        if i < a.manager_view.scroll {
                            a.manager_view.scroll = i
                        } else if i >= a.manager_view.scroll + cap {
                            a.manager_view.scroll = i + 1 - cap
                        }
                        InvalidateRect(h, null(), 0);
                    }
                }
            }
            0
        }
        WM_KEYDOWN if w == 27 && kind == 6 => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    a.manager = 0;
                }
            }
            DestroyWindow(h);
            0
        }
        WM_KEYDOWN if w == 27 && (kind == 2 || kind == 3) => {
            close_panel(h);
            0
        }
        WM_DESTROY => {
            if let Some(app) = APP.get() {
                if let Ok(mut a) = app.try_lock() {
                    if kind == 17 {
                        a.weather_panel = 0
                    } else if kind == 16 {
                        a.desktop_menu.hwnd = 0;
                        a.desktop_menu.slider = 0
                    } else if kind == 2 {
                        a.menu = 0
                    } else if kind == 3 {
                        a.popup = 0
                    } else if kind == 12 {
                        a.calendar.hwnd = 0
                    } else if kind == 13 {
                        a.settings.hwnd = 0
                    } else if kind == 14 && a.search_window == h as isize {
                        a.search_window = 0
                    }
                }
            }
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
unsafe fn close_panel(handle: HWND) {
    if handle.is_null() || IsWindow(handle) == 0 {
        return;
    }
    let queue = CLOSING.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    if !queue.lock().unwrap().insert(handle as isize) {
        return;
    }
    let mut bounds: RECT = zeroed();
    GetWindowRect(handle, &mut bounds);
    let (left, bottom, width, height) = (
        bounds.left,
        bounds.bottom,
        bounds.right - bounds.left,
        bounds.bottom - bounds.top,
    );
    let id = handle as isize;
    let kind = GetWindowLongPtrW(handle, GWLP_USERDATA);
    let mac_motion = MAC_BAR.load(Ordering::Relaxed) && matches!(kind, 2 | 3 | 12 | 13);
    std::thread::spawn(move || unsafe {
        let win = id as HWND;
        for step in 1..=12 {
            if IsWindow(win) == 0 {
                break;
            }
            let t = step as f32 / 12.0;
            let eased = t * t * (3.0 - 2.0 * t);
            if mac_motion {
                let rise = (px(46) as f32 * eased).round() as i32;
                SetWindowPos(
                    win,
                    HWND_TOPMOST,
                    left,
                    bottom - height - rise,
                    width,
                    height,
                    SWP_NOACTIVATE,
                );
            } else {
                let new_height = ((height as f32) * (1.0 - eased)).round().max(1.0) as i32;
                SetWindowPos(
                    win,
                    HWND_TOPMOST,
                    left,
                    bottom - new_height,
                    width,
                    new_height,
                    SWP_NOACTIVATE,
                );
                let radius = px(18).min(new_height);
                let shape = CreateRoundRectRgn(0, 0, width + 1, new_height + 1, radius, radius);
                SetWindowRgn(win, shape, 1);
            }
            std::thread::sleep(Duration::from_millis(11));
        }
        if IsWindow(win) != 0 {
            PostMessageW(win, WM_CLOSE, 0, 0);
        }
        if let Some(q) = CLOSING.get() {
            q.lock().unwrap().remove(&id);
        }
    });
}
unsafe fn create(kind: isize, x: i32, y: i32, w: i32, h: i32, top: bool) -> HWND {
    let ex = WS_EX_TOOLWINDOW
        | if kind == 14 { WS_EX_LAYERED } else { 0 }
        | if top { WS_EX_TOPMOST } else { 0 }
        | if kind == 5 || kind == 4 || kind == 8 || kind == 10 || kind == 11 || kind == 15 {
            WS_EX_NOACTIVATE
        } else {
            0
        };
    let animated =
        kind == 2 || kind == 3 || kind == 12 || (kind == 13 && MAC_BAR.load(Ordering::Relaxed));
    let mac_motion = animated && MAC_BAR.load(Ordering::Relaxed);
    let initial_y = if mac_motion {
        y - 46
    } else if animated {
        y + h - 1
    } else {
        y
    };
    let initial_h = if animated && !mac_motion { 1 } else { h };
    let handle = CreateWindowExW(
        ex,
        wide("RustShellV1").as_ptr(),
        wide("RustShell").as_ptr(),
        WS_POPUP,
        px(x),
        px(initial_y),
        px(w),
        px(initial_h),
        null_mut(),
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if handle.is_null() {
        return handle;
    }
    if kind == 8
        || kind == 9
        || kind == 10
        || kind == 12
        || kind == 13
        || kind == 15
        || kind == 16
        || kind == 17
    {
        let region = CreateRoundRectRgn(0, 0, px(w) + 1, px(h) + 1, px(42), px(42));
        SetWindowRgn(handle, region, 1);
    }
    SetWindowLongPtrW(handle, GWLP_USERDATA, kind);
    ShowWindow(
        handle,
        if kind == 5 || kind == 4 || kind == 8 || kind == 10 || kind == 11 || kind == 15 {
            SW_SHOWNOACTIVATE
        } else {
            SW_SHOW
        },
    );
    if animated {
        let window_id = handle as isize;
        std::thread::spawn(move || unsafe {
            let window = window_id as HWND;
            for step in 1..=12 {
                if IsWindow(window) == 0 {
                    break;
                }
                if CLOSING
                    .get()
                    .is_some_and(|q| q.lock().unwrap().contains(&window_id))
                {
                    break;
                }
                let t = step as f32 / 12.0;
                let eased = 1.0 - (1.0 - t).powi(3);
                if mac_motion {
                    let offset = ((1.0 - eased) * 46.0).round() as i32;
                    SetWindowPos(
                        window,
                        HWND_TOPMOST,
                        px(x),
                        px(y - offset),
                        px(w),
                        px(h),
                        SWP_NOACTIVATE,
                    );
                } else {
                    let height = (h as f32 * eased).round().max(1.0) as i32;
                    SetWindowPos(
                        window,
                        HWND_TOPMOST,
                        px(x),
                        px(y + h - height),
                        px(w),
                        px(height),
                        SWP_NOACTIVATE,
                    );
                    let radius = px(18).min(px(height));
                    let shape = CreateRoundRectRgn(0, 0, px(w) + 1, px(height) + 1, radius, radius);
                    SetWindowRgn(window, shape, 1);
                }
                RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE);
                std::thread::sleep(Duration::from_millis(11));
            }
        });
    }
    handle
}
unsafe fn show_power_menu(owner: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(menu, MF_STRING, 1, ui::wide("Bilgisayarı kapat").as_ptr());
    AppendMenuW(menu, MF_STRING, 2, ui::wide("Yeniden başlat").as_ptr());
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        owner,
        null(),
    );
    DestroyMenu(menu);
    if choice != 1 && choice != 2 {
        return;
    }
    let prompt = if choice == 1 {
        "Bilgisayar kapatılsın mı? Açık çalışmalarınızı kaydedin."
    } else {
        "Bilgisayar yeniden başlatılsın mı? Açık çalışmalarınızı kaydedin."
    };
    if MessageBoxW(
        null_mut(),
        ui::wide(prompt).as_ptr(),
        ui::wide("Güç").as_ptr(),
        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
    ) != IDYES
    {
        return;
    }
    let exe = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("System32")
        .join("shutdown.exe");
    if let Err(e) = std::process::Command::new(exe)
        .args([if choice == 1 { "/s" } else { "/r" }, "/t", "0"])
        .spawn()
    {
        let msg = ui::wide(&format!("Güç işlemi başlatılamadı. {e}"));
        MessageBoxW(
            owner,
            msg.as_ptr(),
            wide("RustShell").as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}
unsafe fn show_menu(a: &mut App) {
    if a.menu != 0 {
        close_panel(a.menu as HWND);
        a.menu = 0;
        return;
    }
    a.menu_focus = None;
    a.search.clear();
    reload_catalog();
    let (w, h) = screen();
    let start = a.start(w);
    let handle = create(
        2,
        start.min(w - 610),
        h - a.bar_height() - 656,
        600,
        650,
        true,
    );
    a.menu = handle as isize;
    SetForegroundWindow(handle);
}
unsafe fn show_search(a: &mut App) {
    if a.search_window != 0 {
        SetForegroundWindow(a.search_window as HWND);
        return;
    }
    if a.menu != 0 {
        close_panel(a.menu as HWND);
        a.menu = 0;
    }
    a.search.clear();
    let (w, h) = screen();
    let handle = create(
        14,
        ((w - 660) / 2).max(0),
        ((h - 390) / 2).max(0),
        660,
        390,
        true,
    );
    a.search_window = handle as isize;
    SetForegroundWindow(handle);
    InvalidateRect(handle, null(), 0);
}
unsafe fn show_calendar(a: &mut App) {
    if a.calendar.hwnd != 0 {
        close_panel(a.calendar.hwnd as HWND);
        a.calendar.hwnd = 0;
        return;
    }
    let (w, h) = screen();
    a.calendar.open();
    let x = if a.settings.options.mac_bar {
        (a.start(w) + a.slot_offset() + a.slots().len() as i32 * 44 + 28 - 170)
            .clamp(0, (w - 340).max(0))
    } else {
        w - 354
    };
    let hwnd = create(12, x, (h - a.bar_height() - 374).max(0), 340, 366, true);
    a.calendar.hwnd = hwnd as isize;
    SetForegroundWindow(hwnd);
}
unsafe fn show_volume(a: &mut App) {
    if a.popup != 0 {
        close_panel(a.popup as HWND);
        a.popup = 0;
        return;
    }
    let (w, h) = screen();
    let height = 248 + (a.sessions.len().min(7) as i32) * 64;
    let handle = create(
        3,
        w - 460,
        (h - a.bar_height() - height - 10).max(0),
        430,
        height,
        true,
    );
    a.popup = handle as isize;
    SetForegroundWindow(handle);
}
unsafe fn show_network(hwnd: HWND) {
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let menu = CreatePopupMenu();
    let state = network::status();
    AppendMenuW(
        menu,
        MF_STRING | MF_GRAYED,
        0,
        ui::wide("Ağ bağlantısı").as_ptr(),
    );
    if !state.name.is_empty() {
        AppendMenuW(
            menu,
            MF_STRING | MF_GRAYED,
            0,
            wide(&state.name.replace('&', "&&")).as_ptr(),
        );
        let kind = match state.kind {
            1 => "Wi-Fi",
            2 => "Mobil ağ",
            3 => "Ethernet / VPN",
            _ => "Diğer",
        };
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, ui::wide(kind).as_ptr());
    }
    let label = match state.level {
        3 => "İnternet bağlı",
        2 => "Sınırlı erişim",
        1 => "Yalnızca yerel ağ",
        _ => "İnternet bağlantısı yok",
    };
    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, ui::wide(label).as_ptr());
    if let Some(bars) = state.bars {
        let signal = if ui::english() {
            format!("Wi-Fi signal: {}/4", bars.min(4))
        } else {
            format!("Wi-Fi sinyali: {}/4", bars.min(4))
        };
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, wide(&signal).as_ptr());
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, 1, ui::wide("Ağ ayarları").as_ptr());
    AppendMenuW(menu, MF_STRING, 2, ui::wide("Wi-Fi ayarları").as_ptr());
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if cmd == 1 {
        platform::shell_open("ms-settings:network-status", "", "");
    }
    if cmd == 2 {
        platform::shell_open("ms-settings:network-wifi", "", "");
    }
}
unsafe fn switcher_probe() {
    let _co = Com::init();
    let class = wide("RustShellV1");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd),
        hInstance: GetModuleHandleW(null()),
        hIcon: LoadIconW(GetModuleHandleW(null()), 1usize as *const u16),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return;
    }
    APP.set(Mutex::new(App::new())).ok();
    let app = APP.get().unwrap();
    let mut a = app.lock().unwrap();
    if platform::local().join("RustShell/settings.json").is_file() {
        let App {
            settings,
            switch_state,
            ..
        } = &mut *a;
        settings.options.apply(switch_state);
    }
    if a.widget.mode != 0 {
        let mode = a.widget.mode;
        show_desktop_widget(&mut a, mode);
    }
    a.update_bar_shape();
    let wall = a.wallpaper.clone();
    a.switch_state.pool(wall.as_ref());
    drop(a);
    let memory = || -> usize {
        processes::scan()
            .iter()
            .find(|p| p.pid == std::process::id())
            .map(|p| p.memory)
            .unwrap_or(0)
    };
    let idle = memory();
    let mut a = app.lock().unwrap();
    let App {
        switch_state,
        tasks,
        recent,
        ..
    } = &mut *a;
    switch_state.begin(tasks, recent, 0);
    let start = Instant::now();
    switch_state.show();
    let show_ms = start.elapsed().as_secs_f64() * 1000.0;
    let visible = switch_state.visible;
    let cards = switch_state.cards.len();
    drop(a);
    let mut msg: MSG = zeroed();
    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    DwmFlush();
    let composition_ms = start.elapsed().as_secs_f64() * 1000.0;
    let until = Instant::now() + Duration::from_millis(700);
    let mut msg: MSG = zeroed();
    while Instant::now() < until {
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let open = memory();
    let mut a = app.lock().unwrap();
    a.switch_state.finish(false);
    let report=format!("idle_working_set_mib={:.1}\nopen_working_set_mib={:.1}\nshow_call_ms={:.2}\npaint_and_dwm_flush_ms={:.2}\nvisible={}\nwindow_cards={}\n",idle as f64/1048576.0,open as f64/1048576.0,show_ms,composition_ms,visible,cards);
    if let Some(path) = std::env::args_os().nth(2) {
        let _ = std::fs::write(path, report);
    }
}
unsafe fn spotlight_demo(windows: bool) {
    let _co = Com::init();
    let class = wide("RustShellV1");
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd),
        hInstance: GetModuleHandleW(null()),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return;
    }
    APP.set(Mutex::new(App::new())).ok();
    let (w, h) = screen();
    let backdrop = create(15, 0, 0, w, h, true);
    if let Some(app) = APP.get() {
        let mut a = app.lock().unwrap();
        network::refresh();
        if windows {
            a.settings.options.mac_bar = false;
            a.tasks.clear();
            a.pins = quick_items();
            a.bar = create(0, 0, h - BAR, w, BAR, true) as isize;
            show_menu(&mut a);
            InvalidateRect(a.bar as HWND, null(), 0);
        } else {
            show_search(&mut a);
        }
    }
    let until = Instant::now() + Duration::from_secs(15);
    let mut msg: MSG = zeroed();
    while Instant::now() < until {
        if let Some(app) = APP.get() {
            if let Ok(mut a) = app.try_lock() {
                if a.cache.drain() {
                    for id in [a.search_window, a.bar, a.menu] {
                        if id != 0 {
                            InvalidateRect(id as HWND, null(), 0);
                        }
                    }
                }
            }
        }
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    DestroyWindow(backdrop);
}
fn main() {
    unsafe {
        ui::set_english(settings_view::Options::load().english);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if std::env::args().any(|a| a == "--spotlight-demo" || a == "--windows-demo") {
            let windows = std::env::args().any(|a| a == "--windows-demo");
            DPI.store(GetDpiForSystem().max(96), Ordering::Relaxed);
            spotlight_demo(windows);
            return;
        }
        if std::env::args().any(|a| a == "--switcher-probe") {
            DPI.store(GetDpiForSystem().max(96), Ordering::Relaxed);
            switcher_probe();
            return;
        }
        DPI.store(GetDpiForSystem().max(96), Ordering::Relaxed);
        let instance = CreateMutexW(null(), 0, wide("Local\\RustShellSession").as_ptr());
        if instance.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        let _co = Com::init();
        let class = wide("RustShellV1");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
            lpfnWndProc: Some(wnd),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        APP.set(Mutex::new(App::new())).ok();
        let (w, h) = screen();
        let desk = create(1, 0, 0, w, h, false);
        SetWindowPos(
            desk,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let bar = create(0, 0, h - BAR, w, BAR, true);
        if let Some(app) = APP.get() {
            let mut a = app.lock().unwrap();
            a.bar = bar as isize;
            a.desk = desk as isize
        }
        BAR_HANDLE.store(bar as isize, Ordering::Relaxed);
        if let Some(app) = APP.get() {
            if let Ok(mut a) = app.lock() {
                if platform::local().join("RustShell/settings.json").is_file() {
                    let App {
                        settings,
                        switch_state,
                        ..
                    } = &mut *a;
                    settings.options.apply(switch_state);
                }
                a.update_bar_shape();
                let wall = a.wallpaper.clone();
                a.switch_state.pool(wall.as_ref());
            }
        }
        let hook = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_hook),
            GetModuleHandleW(null()),
            0,
        );
        let mouse_hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(switcher::mouse_hook),
            GetModuleHandleW(null()),
            0,
        );
        watch::start(desk);
        SetTimer(bar, 1, 500, None);
        SetTimer(bar, 2, 25, None);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if let Some(app) = APP.get() {
            if let Ok(mut a) = app.lock() {
                workarea::restore(&mut a.fullscreen_fit);
            }
        }
        set_dock_workarea(false);
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        if !mouse_hook.is_null() {
            UnhookWindowsHookEx(mouse_hook);
        }
    }
}
