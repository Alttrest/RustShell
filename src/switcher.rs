use super::*;
use std::sync::atomic::AtomicU8;
pub static PANEL_HANDLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
pub static MODE: AtomicU8 = AtomicU8::new(0);
pub static SEARCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static GENERATION: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static CAPTURE: OnceLock<Mutex<Option<(usize, Pixels)>>> = OnceLock::new();
pub static GAME_BLOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static CAPTURING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[derive(Clone)]
pub struct Card {
    pub members: Vec<tasks::Task>,
}
impl Card {
    pub fn task(&self) -> &tasks::Task {
        &self.members[0]
    }
}
pub struct Switcher {
    pub theme: theme::Theme,
    pub panel: isize,
    pub background: isize,
    pub visible: bool,
    pub sticky: bool,
    pub filtering: bool,
    pub same_app: Option<String>,
    pub query: String,
    pub grouped: bool,
    pub active_monitor: bool,
    pub expanded: Option<String>,
    pub cards: Vec<Card>,
    pub index: usize,
    pub cols: usize,
    pub first_row: usize,
    pub max_rows: usize,
    pub cell_w: i32,
    pub cell_h: i32,
    pub origin: isize,
    pub monitor: isize,
    pub started: Option<Instant>,
    pub capture_requested: bool,
    pub wall: Option<Pixels>,
    default_wall: Option<Pixels>,
    pub bounds: R,
    pub thumbs: HashMap<isize, (isize, RECT)>,
    pub hovered: Option<usize>,
}
use std::collections::HashMap;
impl Switcher {
    pub fn new() -> Self {
        Self {
            theme: theme::Theme::load(),
            panel: 0,
            background: 0,
            visible: false,
            sticky: false,
            filtering: false,
            same_app: None,
            query: String::new(),
            grouped: false,
            active_monitor: false,
            expanded: None,
            cards: vec![],
            index: 0,
            cols: 1,
            first_row: 0,
            max_rows: 1,
            cell_w: 248,
            cell_h: 178,
            origin: 0,
            monitor: 0,
            started: None,
            capture_requested: false,
            wall: None,
            default_wall: None,
            bounds: r(0, 0, 0, 0),
            thumbs: HashMap::new(),
            hovered: None,
        }
    }
    pub unsafe fn pool(&mut self, wall: Option<&Pixels>) {
        if self.panel != 0 {
            return;
        }
        self.wall = wall.and_then(|w| snipping::wallpaper_blur_with(w, self.theme.blur.max(1)));
        self.default_wall = self.wall.clone();
        for (kind, slot) in [(11, &mut self.background), (4, &mut self.panel)] {
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                wide("RustShellV1").as_ptr(),
                wide("RustShell Switcher").as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !h.is_null() {
                SetWindowLongPtrW(h, GWLP_USERDATA, kind);
                *slot = h as isize;
                if kind == 4 {
                    PANEL_HANDLE.store(h as isize, Ordering::Release);
                }
            }
        }
    }
    pub fn begin(&mut self, tasks: &[tasks::Task], recent: &[isize], flags: usize) {
        if self.started.is_some() || self.visible {
            self.step(if flags & 1 != 0 { -1 } else { 1 });
            return;
        }
        GENERATION.fetch_add(1, Ordering::AcqRel);
        self.wall = self.default_wall.clone();
        self.origin = tasks::foreground();
        self.monitor =
            unsafe { MonitorFromWindow(self.origin as HWND, MONITOR_DEFAULTTONEAREST) as isize };
        self.sticky = flags & 2 != 0;
        self.filtering = false;
        self.same_app = if flags & 4 != 0 {
            tasks.iter().find(|t| t.hwnd == self.origin).map(group_key)
        } else {
            None
        };
        self.query.clear();
        self.expanded = None;
        self.hovered = None;
        self.first_row = 0;
        self.rebuild(tasks, recent);
        if self.cards.is_empty() {
            return;
        }
        self.index = if self.cards.len() > 1 {
            if flags & 1 != 0 {
                self.cards.len() - 1
            } else {
                1
            }
        } else {
            0
        };
        self.started = Some(Instant::now());
        self.capture_requested = false;
        MODE.store(1, Ordering::Release);
        SEARCH.store(self.filtering, Ordering::Release);
        self.capture_requested = true;
        self.request_capture();
    }
    pub fn tick(&mut self) {
        if let Some(start) = self.started {
            if !self.sticky && unsafe { GetAsyncKeyState(VK_MENU as i32) >= 0 } {
                self.finish(true);
                return;
            }
            if !self.capture_requested && start.elapsed() >= std::time::Duration::from_millis(30) {
                self.capture_requested = true;
                self.request_capture();
            }
            if (self.sticky && start.elapsed() >= std::time::Duration::from_millis(30))
                || (!self.sticky
                    && start.elapsed()
                        >= std::time::Duration::from_millis(self.theme.quick_flip_ms))
            {
                unsafe {
                    self.show();
                }
            }
        }
        if self.visible {
            unsafe {
                if (!self.sticky && GetAsyncKeyState(VK_MENU as i32) >= 0)
                    || tasks::foreground() != self.origin
                {
                    self.finish(!self.sticky && GetAsyncKeyState(VK_MENU as i32) >= 0);
                    return;
                }
            }
        }
    }
    fn request_capture(&self) {
        if self.theme.profile == theme::Profile::MatMinimal {
            return;
        }
        let blur = self.theme.blur;
        let generation = GENERATION.load(Ordering::Acquire);
        std::thread::spawn(move || {
            let source = if MODE.load(Ordering::Acquire) == 1 {
                snipping::capture_small()
            } else {
                None
            };
            let source = if MODE.load(Ordering::Acquire) == 1 {
                source
            } else {
                None
            };
            let image = source.and_then(|p| snipping::wallpaper_blur_with(&p, blur));
            if MODE.load(Ordering::Acquire) != 0 && GENERATION.load(Ordering::Acquire) == generation
            {
                if let Some(img) = image {
                    *CAPTURE.get_or_init(|| Mutex::new(None)).lock().unwrap() =
                        Some((generation, img));
                    unsafe {
                        PostMessageW(
                            BAR_HANDLE.load(Ordering::Relaxed) as HWND,
                            WM_APP + 39,
                            0,
                            0,
                        );
                    }
                }
            }
        });
    }
    pub fn captured(&mut self) {
        if let Some((generation, img)) = CAPTURE
            .get_or_init(|| Mutex::new(None))
            .lock()
            .unwrap()
            .take()
        {
            if generation == GENERATION.load(Ordering::Acquire)
                && (self.started.is_some() || self.visible)
            {
                self.wall = Some(img);
                unsafe {
                    self.invalidate();
                }
            }
        }
    }
    pub fn step(&mut self, d: i32) {
        let n = self.cards.len();
        if n > 0 {
            self.index = (self.index as i32 + d).rem_euclid(n as i32) as usize;
            self.ensure_visible();
        }
    }
    pub fn rebuild(&mut self, tasks: &[tasks::Task], recent: &[isize]) {
        let selected = self.cards.get(self.index).map(|c| c.task().hwnd);
        let mut ordered = Vec::new();
        for id in std::iter::once(&self.origin)
            .chain(recent.iter())
            .chain(tasks.iter().map(|t| &t.hwnd))
        {
            if ordered.contains(id) {
                continue;
            }
            if let Some(t) = tasks.iter().find(|t| t.hwnd == *id) {
                ordered.push(t.hwnd);
            }
        }
        let mut cards: Vec<Card> = vec![];
        for id in ordered {
            let Some(t) = tasks.iter().find(|t| t.hwnd == id) else {
                continue;
            };
            if self.active_monitor
                && unsafe { MonitorFromWindow(id as HWND, MONITOR_DEFAULTTONEAREST) as isize }
                    != self.monitor
            {
                continue;
            }
            if !fuzzy(&format!("{} {}", t.title, t.icon.path), &self.query) {
                continue;
            }
            let key = group_key(t);
            if self.same_app.as_ref().is_some_and(|k| k != &key) {
                continue;
            }
            if self.grouped && self.expanded.as_ref() != Some(&key) {
                if let Some(c) = cards.iter_mut().find(|c| group_key(c.task()) == key) {
                    c.members.push(t.clone());
                    continue;
                }
            }
            cards.push(Card {
                members: vec![t.clone()],
            });
        }
        self.cards = cards;
        self.index = selected
            .and_then(|id| {
                self.cards
                    .iter()
                    .position(|c| c.members.iter().any(|t| t.hwnd == id))
            })
            .unwrap_or(0)
            .min(self.cards.len().saturating_sub(1));
    }
    fn layout(&mut self) -> (i32, i32, i32, i32) {
        let (sw, sh) = screen();
        self.cols = self
            .cards
            .len()
            .max(1)
            .min(4)
            .min(((sw - 50) / self.cell_w).max(1) as usize);
        self.max_rows =
            ((sh - 80 - if self.filtering { 42 } else { 0 }) / self.cell_h).max(1) as usize;
        let total = ((self.cards.len() + self.cols - 1) / self.cols).max(1);
        let row = self.index / self.cols;
        if row < self.first_row {
            self.first_row = row;
        }
        if row >= self.first_row + self.max_rows {
            self.first_row = row + 1 - self.max_rows;
        }
        self.first_row = self.first_row.min(total.saturating_sub(self.max_rows));
        let rows = total.min(self.max_rows);
        let width = self.cols as i32 * self.cell_w + 60;
        let height = rows as i32 * self.cell_h + 60 + if self.filtering { 42 } else { 0 };
        ((sw - width) / 2, (sh - height) / 2, width, height)
    }
    pub unsafe fn show(&mut self) {
        if self.visible || self.panel == 0 || self.cards.is_empty() {
            return;
        }

        let (sw, sh) = screen();
        let (x, y, width, height) = self.layout();
        self.bounds = r(x, y, width, height);
        SetWindowPos(
            self.panel as HWND,
            HWND_TOPMOST,
            px(x),
            px(y),
            px(width),
            px(height),
            SWP_NOACTIVATE,
        );
        if self.theme.profile == theme::Profile::LiquidGlass {
            SetWindowPos(
                self.background as HWND,
                HWND_TOPMOST,
                0,
                0,
                px(sw),
                px(sh),
                SWP_NOACTIVATE,
            );
            ShowWindow(self.background as HWND, SW_SHOWNOACTIVATE);
        }
        self.sync_thumbs();
        self.visible = true;
        self.started = None;
        MODE.store(if self.sticky { 3 } else { 2 }, Ordering::Release);
        ShowWindow(self.panel as HWND, SW_SHOWNOACTIVATE);
        SetWindowPos(
            self.panel as HWND,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        self.invalidate();
        InvalidateRect(self.background as HWND, null(), 0);
    }
    pub fn in_view(&self, i: usize) -> bool {
        let row = i / self.cols;
        row >= self.first_row && row < self.first_row + self.max_rows
    }
    pub fn card_rect(&self, i: usize) -> R {
        let row = i / self.cols;
        let count = (self.cards.len() - row * self.cols).min(self.cols);
        let offset = (self.cols - count) as i32 * self.cell_w / 2;
        r(
            30 + offset + (i % self.cols) as i32 * self.cell_w,
            30 + (row as i32 - self.first_row as i32) * self.cell_h
                + if self.filtering { 42 } else { 0 },
            self.cell_w - 14,
            self.cell_h - 10,
        )
    }
    fn ensure_visible(&mut self) {
        unsafe {
            if self.visible && self.index / self.cols >= self.first_row + self.max_rows
                || self.visible && self.index / self.cols < self.first_row
            {
                self.relayout();
            } else {
                self.invalidate();
            }
        }
    }
    pub unsafe fn sync_thumbs(&mut self) {
        let keep: Vec<isize> = self
            .cards
            .iter()
            .enumerate()
            .filter(|(i, _)| self.in_view(*i))
            .map(|(_, c)| c.task().hwnd)
            .collect();
        self.thumbs.retain(|id, (thumb, _)| {
            if keep.contains(id) {
                true
            } else {
                DwmUnregisterThumbnail(*thumb);
                false
            }
        });
        for i in 0..self.cards.len() {
            if !self.in_view(i) {
                continue;
            }
            let t = self.cards[i].task();
            let id = t.hwnd;
            if t.minimized {
                if let Some((thumb, _)) = self.thumbs.remove(&id) {
                    DwmUnregisterThumbnail(thumb);
                }
                continue;
            }
            let mut affinity = 0;
            if GetWindowDisplayAffinity(id as HWND, &mut affinity) != 0 && affinity != 0 {
                if let Some((thumb, _)) = self.thumbs.remove(&id) {
                    DwmUnregisterThumbnail(thumb);
                }
                continue;
            }
            let b = self.card_rect(i);
            // DWM is confined to the image well. Header, badges, and close button never overlap it.
            let dest = RECT {
                left: px(b.x + 5),
                top: px(b.y + 35),
                right: px(b.x + b.w - 5),
                bottom: px(b.y + b.h - 23),
            };
            if let Some((thumb, old)) = self.thumbs.get_mut(&id) {
                if thumbnail::place(*thumb, dest) {
                    *old = dest;
                }
            } else if let Some(thumb) = thumbnail::register(self.panel as HWND, id as HWND, dest) {
                self.thumbs.insert(id, (thumb, dest));
            }
        }
    }
    pub unsafe fn invalidate(&self) {
        if self.visible && self.panel != 0 {
            InvalidateRect(self.panel as HWND, null(), 0);
        }
    }
    pub fn finish(&mut self, commit: bool) {
        let target = if commit {
            self.cards.get(self.index).map(|c| c.task().hwnd)
        } else {
            None
        };
        unsafe {
            for (thumb, _) in self.thumbs.values() {
                let props = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_VISIBLE,
                    fVisible: 0,
                    ..zeroed()
                };
                DwmUpdateThumbnailProperties(*thumb, &props);
            }
            if self.panel != 0 {
                ShowWindow(self.panel as HWND, SW_HIDE);
            }
            if self.background != 0 {
                ShowWindow(self.background as HWND, SW_HIDE);
            }
        }
        self.visible = false;
        self.started = None;
        self.sticky = false;
        self.filtering = false;
        self.same_app = None;
        self.query.clear();
        self.expanded = None;
        MODE.store(0, Ordering::Release);
        SEARCH.store(false, Ordering::Release);
        if let Some(id) = target {
            tasks::switch(id, false);
        }
    }
    pub unsafe fn relayout(&mut self) {
        if !self.visible {
            return;
        }
        let (x, y, width, height) = self.layout();
        self.bounds = r(x, y, width, height);
        SetWindowPos(
            self.panel as HWND,
            HWND_TOPMOST,
            px(x),
            px(y),
            px(width),
            px(height),
            SWP_NOACTIVATE,
        );
        self.sync_thumbs();
        self.invalidate();
    }
    pub fn reload(&mut self, tasks: &[tasks::Task], recent: &[isize]) {
        self.rebuild(tasks, recent);
        unsafe {
            self.relayout();
        }
    }
    pub fn selected(&self) -> Option<tasks::Task> {
        self.cards.get(self.index).map(|c| c.task().clone())
    }
    pub fn close_selected(&mut self, tasks: &[tasks::Task], recent: &[isize], force: bool) {
        let Some(t) = self.selected() else { return };
        if !safe_target(&t) {
            return;
        }
        unsafe {
            if force {
                if IsHungAppWindow(t.hwnd as HWND) == 0 || !can_terminate(t.pid) {
                    return;
                }
                self.finish(false);
                std::thread::spawn(move || {
                    let msg = ui::wide(&format!(
                        "“{}” zorla sonlandırılsın mı? Kaydedilmemiş veriler kaybolabilir.",
                        t.title
                    ));
                    if MessageBoxW(
                        null_mut(),
                        msg.as_ptr(),
                        ui::wide("Zorla kapat").as_ptr(),
                        MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
                    ) == IDYES
                        && safe_target(&t)
                        && can_terminate(t.pid)
                    {
                        processes::end(t.pid);
                    }
                });
                return;
            } else if PostMessageW(t.hwnd as HWND, WM_CLOSE, 0, 0) == 0 {
                return;
            }
        }
        let remaining: Vec<_> = tasks.iter().filter(|x| x.hwnd != t.hwnd).cloned().collect();
        self.reload(&remaining, recent);
        if self.cards.is_empty() && !self.filtering {
            self.finish(false);
        }
    }
    pub fn key(&mut self, vk: u32, scan: u32, mods: u32, tasks: &[tasks::Task], recent: &[isize]) {
        if !self.visible && self.started.is_none() {
            return;
        }
        if vk == VK_ESCAPE as u32 {
            self.finish(false);
            return;
        }
        if vk == VK_RETURN as u32 {
            self.finish(true);
            return;
        }
        if vk == VK_TAB as u32 {
            self.step(if mods & 1 != 0 { -1 } else { 1 });
            return;
        }
        if vk == 0xBF || vk == VK_DIVIDE as u32 || (vk == 0x37 && mods & 1 != 0) {
            self.filtering = true;
            SEARCH.store(true, Ordering::Release);
            unsafe {
                self.relayout();
            }
            return;
        }
        if vk == 0x51 && mods & 2 != 0 {
            self.close_selected(tasks, recent, true);
            return;
        }
        if self.filtering {
            if vk == VK_BACK as u32 {
                self.query.pop();
            } else if let Some(ch) = typed_char(vk, scan, mods) {
                if !ch.is_control() {
                    self.query.push(ch);
                }
            } else {
                return;
            }
            self.reload(tasks, recent);
            return;
        }

        if vk == 0x51 || vk == VK_DELETE as u32 {
            self.close_selected(tasks, recent, false);
            return;
        }
        if let Some(t) = self.selected() {
            unsafe {
                let h = t.hwnd as HWND;
                if vk == 0x4d && safe_target(&t) {
                    ShowWindowAsync(
                        h,
                        if IsIconic(h) != 0 {
                            SW_RESTORE
                        } else {
                            SW_MINIMIZE
                        },
                    );
                    self.invalidate();
                    return;
                }
                if vk == 0x54 && safe_target(&t) {
                    let top = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
                    SetWindowPos(
                        h,
                        if top { HWND_NOTOPMOST } else { HWND_TOPMOST },
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    self.invalidate();
                    return;
                }
                if vk == 0x53 {
                    let pid = t.pid;
                    std::thread::spawn(move || {
                        let _co = Com::init();
                        let _ = audio::toggle_session(pid);
                    });
                    return;
                }
            }
        }
        if (0x31..=0x39).contains(&vk) {
            let i = (vk - 0x31) as usize;
            if i < self.cards.len() {
                self.index = i;
                self.ensure_visible();
            }
            return;
        }
        if vk == 0x47 {
            self.grouped = !self.grouped;
            self.expanded = None;
            self.reload(tasks, recent);
            return;
        }
        if vk == 0x46 {
            self.active_monitor = !self.active_monitor;
            self.reload(tasks, recent);
            return;
        }
        if vk == VK_HOME as u32 || vk == VK_END as u32 {
            self.index = if vk == VK_HOME as u32 {
                0
            } else {
                self.cards.len().saturating_sub(1)
            };
            self.ensure_visible();
            return;
        }
        if vk == VK_DOWN as u32 && self.grouped {
            if let Some(c) = self.cards.get(self.index) {
                if c.members.len() > 1 {
                    self.expanded = Some(group_key(c.task()));
                    self.reload(tasks, recent);
                    return;
                }
            }
        }
        if [
            VK_LEFT as u32,
            VK_RIGHT as u32,
            VK_UP as u32,
            VK_DOWN as u32,
        ]
        .contains(&vk)
        {
            let d = if vk == VK_LEFT as u32 {
                -1
            } else if vk == VK_RIGHT as u32 {
                1
            } else if vk == VK_UP as u32 {
                -(self.cols as i32)
            } else {
                self.cols as i32
            };
            self.step(d);
            return;
        }
        if self.sticky {
            if let Some(ch) = typed_char(vk, scan, mods) {
                if !ch.is_control() {
                    self.filtering = true;
                    SEARCH.store(true, Ordering::Release);
                    self.query.push(ch);
                    self.reload(tasks, recent);
                }
            }
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        (0..self.cards.len())
            .filter(|i| self.in_view(*i))
            .find_map(|i| {
                let b = self.card_rect(i);
                if b.has(x, y) {
                    Some((
                        i,
                        x >= b.x + b.w - 28
                            && y < b.y + 30
                            && (i == self.index || self.hovered == Some(i)),
                    ))
                } else {
                    None
                }
            })
    }
    pub fn mouse(&mut self, x: i32, y: i32, button: u32, tasks: &[tasks::Task], recent: &[isize]) {
        if let Some((i, close)) = self.hit(x, y) {
            self.index = i;
            if button == 2 || close {
                self.close_selected(tasks, recent, false);
            } else if button == 1 {
                self.finish(true);
            }
        }
    }
    pub fn paint(
        &self,
        c: &mut Surface,
        w: i32,
        h: i32,
        cache: &mut icons::Cache,
        audio: &[audio::Session],
    ) {
        let t = &self.theme;
        if t.profile == theme::Profile::LiquidGlass {
            if let Some(ref wall) = self.wall {
                c.sample_background(wall, self.bounds);
            } else {
                c.fill(r(0, 0, w, h), t.surface);
            }
            let b = r(26, 26, w - 52, h - 52);
            if t.shadow > 0 {
                c.shadow_round(b, t.radius, t.shadow);
            }
            c.blend_round(b, t.radius, t.border, 45);
            c.blend_round(b.inset(1), t.radius - 1, t.surface, t.opacity);
        } else {
            c.fill(r(0, 0, w, h), t.surface);
        }
        if self.filtering {
            c.blend_round(r(34, 28, w - 68, 35), 10, t.border, 32);
            c.glyph(r(41, 31, 25, 28), "\u{e721}", 16, t.text);
            c.text(
                r(71, 30, w - 106, 31),
                if self.query.is_empty() {
                    "Pencerelerde ara…"
                } else {
                    &self.query
                },
                14,
                400,
                t.text,
            );
        }
        for (i, card) in self.cards.iter().enumerate() {
            if !self.in_view(i) {
                continue;
            }
            let b = self.card_rect(i);
            let task = card.task();
            let selected = i == self.index;
            if selected {
                c.blend_round(b, 20, t.accent, 90);
                c.blend_round(b.inset(2), 18, t.surface, 94);
            } else {
                c.blend_round(b, 19, t.border, 16);
            }
            cache.draw(c, r(b.x + 7, b.y + 3, 22, 23), 16, &task.icon, &task.title);
            let badge = if i < 9 { 0 } else { -18 };
            c.text(
                r(b.x + 35, b.y + 2, b.w - 35 - 54 - badge, 30),
                &task.title,
                13,
                500,
                t.text,
            );
            if i < 9 {
                c.text(
                    r(b.x + b.w - 48, b.y + 4, 17, 22),
                    &(i + 1).to_string(),
                    11,
                    500,
                    t.text,
                );
            }
            if selected || self.hovered == Some(i) {
                c.glyph(r(b.x + b.w - 25, b.y + 2, 22, 25), "\u{e8bb}", 12, t.text);
            }
            let session = audio.iter().find(|a| a.pid == task.pid && a.active);
            let hung = unsafe { IsHungAppWindow(task.hwnd as HWND) != 0 };
            let top = unsafe {
                GetWindowLongW(task.hwnd as HWND, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
            };
            let mut bx = b.x + 8;
            let by = b.y + b.h - 22;
            if let Some(audio) = session {
                c.glyph(
                    r(bx, by, 19, 18),
                    if audio.muted { "\u{e74f}" } else { "\u{e767}" },
                    12,
                    t.text,
                );
                bx += 22;
            }
            if top {
                c.glyph(r(bx, by, 19, 18), "\u{e718}", 12, t.text);
                bx += 22;
            }
            if hung {
                c.text(
                    r(bx, by, b.w - (bx - b.x) - 8, 18),
                    "Yanıt yok",
                    10,
                    600,
                    0xffbf85,
                );
            } else if card.members.len() > 1 {
                c.text(
                    r(bx, by, 65, 18),
                    &format!("{} pencere", card.members.len()),
                    10,
                    500,
                    t.text,
                );
            } else if task.minimized {
                c.text(r(bx, by, 90, 18), "Küçültüldü", 10, 400, t.text);
            }
            let well = r(b.x + 7, b.y + 35, b.w - 14, b.h - 58);
            c.blend_round(well, 13, 0x101319, 55);
            if !self.thumbs.contains_key(&task.hwnd) || task.minimized {
                cache.draw(c, well, 38, &task.icon, &task.title);
            }
        }
    }
}
pub fn group_key(t: &tasks::Task) -> String {
    if t.icon.path.is_empty() {
        format!("pid:{}", t.pid)
    } else {
        t.icon.path.to_lowercase()
    }
}
fn normalized(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ş' => 's',
            'ç' => 'c',
            'ğ' => 'g',
            'ü' => 'u',
            'ö' => 'o',
            _ => c,
        })
        .collect()
}
pub fn fuzzy(text: &str, query: &str) -> bool {
    let text = normalized(text);
    let q = normalized(query);
    q.split_whitespace().all(|word| {
        let mut chars = word.chars();
        let mut next = chars.next();
        for c in text.chars() {
            if next == Some(c) {
                next = chars.next();
                if next.is_none() {
                    return true;
                }
            }
        }
        next.is_none()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fuzzy_turkish() {
        assert!(fuzzy("Firefox — İstanbul", "fr istanbul"));
        assert!(!fuzzy("Firefox", "edge"));
    }
}

fn safe_target(t: &tasks::Task) -> bool {
    if t.pid <= 4 || t.pid == std::process::id() {
        return false;
    }
    let name = std::path::Path::new(&t.icon.path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if [
        "csrss",
        "wininit",
        "winlogon",
        "services",
        "lsass",
        "smss",
        "dwm",
        "system",
        "explorer",
        "rust-shell",
        "rustshell",
    ]
    .contains(&name.as_str())
    {
        return false;
    }
    unsafe {
        IsWindow(t.hwnd as HWND) != 0
            && tasks::pid(t.hwnd as HWND) == t.pid
            && !matches!(
                tasks::class(t.hwnd as HWND).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
    }
}
fn typed_char(vk: u32, scan: u32, mods: u32) -> Option<char> {
    unsafe {
        let mut state = [0u8; 256];
        if mods & 1 != 0 {
            state[VK_SHIFT as usize] = 0x80;
        }
        let foreground = GetForegroundWindow();
        let thread = GetWindowThreadProcessId(foreground, null_mut());
        let layout = GetKeyboardLayout(thread);
        let mut buf = [0u16; 8];
        let n = ToUnicodeEx(
            vk,
            scan,
            state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            4,
            layout,
        );
        if n > 0 {
            char::decode_utf16(buf[..n as usize].iter().copied())
                .next()?
                .ok()
        } else {
            None
        }
    }
}
pub fn accepts(vk: u32, scan: u32, mods: u32) -> bool {
    if MODE.load(Ordering::Acquire) == 0 || vk == VK_LWIN as u32 || vk == VK_RWIN as u32 {
        return false;
    }
    if [
        VK_ESCAPE, VK_RETURN, VK_TAB, VK_BACK, VK_DELETE, VK_HOME, VK_END, VK_LEFT, VK_RIGHT,
        VK_UP, VK_DOWN, VK_DIVIDE,
    ]
    .iter()
    .any(|v| *v as u32 == vk)
    {
        return true;
    }
    if vk == 0x51 && mods & 2 != 0 {
        return true;
    }
    if SEARCH.load(Ordering::Acquire) {
        return vk >= 0x20 && vk < 0xff && mods & 2 == 0;
    }
    matches!(
        vk,
        0x31..=0x39 | 0xBF | 0x51 | 0x4D | 0x54 | 0x53 | 0x47 | 0x46
    ) || (vk == 0x37 && mods & 1 != 0)
        || (MODE.load(Ordering::Acquire) == 3
            && vk >= 0x20
            && vk < 0xff
            && scan != 0x29
            && mods & 2 == 0)
}

pub fn update_game_guard() {
    unsafe {
        let mut state = 0;
        let blocked =
            SHQueryUserNotificationState(&mut state) >= 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN;
        GAME_BLOCK.store(blocked, Ordering::Release);
    }
}
fn can_terminate(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut critical = 0;
        let ok = IsProcessCritical(h, &mut critical) != 0;
        CloseHandle(h);
        ok && critical == 0
    }
}

pub unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let mode = MODE.load(Ordering::Acquire);
    if code >= 0 && mode >= 2 {
        let event = &*(l as *const MSLLHOOKSTRUCT);
        let panel = PANEL_HANDLE.load(Ordering::Acquire) as HWND;
        let mut bounds = zeroed::<RECT>();
        if !panel.is_null() && GetWindowRect(panel, &mut bounds) != 0 {
            let inside = event.pt.x >= bounds.left
                && event.pt.x < bounds.right
                && event.pt.y >= bounds.top
                && event.pt.y < bounds.bottom;
            let bar = BAR_HANDLE.load(Ordering::Relaxed) as HWND;
            if w == WM_MOUSEWHEEL as usize {
                let delta = ((event.mouseData >> 16) as u16 as i16) as i32;
                PostMessageW(bar, WM_APP + 32, if delta > 0 { 0 } else { 1 }, 0);
                return 1;
            }
            if inside && (w == WM_MBUTTONDOWN as usize || w == WM_MBUTTONUP as usize) {
                if w == WM_MBUTTONUP as usize {
                    let mut pt = event.pt;
                    ScreenToClient(panel, &mut pt);
                    let packed = ((pt.y as u16 as u32) << 16) | (pt.x as u16 as u32);
                    PostMessageW(bar, WM_APP + 32, 2, packed as isize);
                }
                return 1;
            }
            if !inside && w == WM_LBUTTONDOWN as usize {
                PostMessageW(bar, WM_APP + 32, 3, 0);
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}
