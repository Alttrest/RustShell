//! The Windows style taskbar: where it is, where each part goes, how it looks and its menu.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Bottom,
    Top,
    Left,
    Right,
}
impl Side {
    pub fn is_vertical(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Search {
    Hidden,
    Icon,
    Label,
    Box,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum When {
    Never,
    Always,
    Full,
}
/// What the user chooses in the settings of the taskbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    pub side: Side,
    pub search: Search,
    pub left: bool,
    pub small: bool,
    pub hide: bool,
    pub combine: When,
    pub labels: bool,
    pub small_icons: When,
    pub network: bool,
    pub volume: bool,
    pub hidden_icons: bool,
}
impl Default for Choices {
    fn default() -> Self {
        Self {
            side: Side::Bottom,
            search: Search::Box,
            left: false,
            small: false,
            hide: false,
            combine: When::Never,
            labels: false,
            small_icons: When::Full,
            network: true,
            volume: true,
            hidden_icons: true,
        }
    }
}
impl Choices {
    pub fn thickness(&self) -> i32 {
        match (self.side.is_vertical(), self.small) {
            (false, false) => BAR,
            (false, true) => 34,
            (true, false) => 70,
            (true, true) => 48,
        }
    }
    /// The whole taskbar in a screen of that size.
    pub fn place(&self, w: i32, h: i32) -> R {
        let t = self.thickness();
        match self.side {
            Side::Bottom => r(0, h - t, w, t),
            Side::Top => r(0, 0, w, t),
            Side::Left => r(0, 0, t, h),
            Side::Right => r(w - t, 0, t, h),
        }
    }
    /// What it leaves for the windows.
    pub fn usable(&self, w: i32, h: i32) -> R {
        let t = self.thickness();
        match self.side {
            _ if self.hide => r(0, 0, w, h),
            Side::Bottom => r(0, 0, w, h - t),
            Side::Top => r(0, t, w, h - t),
            Side::Left => r(t, 0, w - t, h),
            Side::Right => r(0, 0, w - t, h),
        }
    }
}

/// Something to click in the settings.
pub struct Choice {
    pub label: &'static str,
    pub is_on: bool,
    /// What it leaves chosen. Nothing if it makes no difference now.
    pub then: Option<Choices>,
}
impl Choices {
    /// Those with several answers, of which one is on.
    pub fn questions(self) -> [(&'static str, Vec<Choice>); 6] {
        fn answers<T: Copy + PartialEq>(
            now: Choices,
            field: fn(&mut Choices) -> &mut T,
            all: &[(&'static str, T)],
        ) -> Vec<Choice> {
            let answer = |&(label, value): &(&'static str, T)| {
                let mut then = now;
                *field(&mut then) = value;
                Choice {
                    label,
                    is_on: then == now,
                    then: Some(then),
                }
            };
            all.iter().map(answer).collect()
        }
        let sides = [
            ("Alt", Side::Bottom),
            ("Üst", Side::Top),
            ("Sol", Side::Left),
            ("Sağ", Side::Right),
        ];
        // In a vertical one, what is to the left is above.
        let first = if self.side.is_vertical() {
            "Üst"
        } else {
            "Sol"
        };
        let searches = [
            ("Gizle", Search::Hidden),
            ("Simge", Search::Icon),
            ("Etiket", Search::Label),
            ("Kutu", Search::Box),
        ];
        let whens = [
            ("Asla", When::Never),
            ("Her zaman", When::Always),
            ("Dolunca", When::Full),
        ];
        let sizes = [("Varsayılan", false), ("Küçük", true)];
        [
            ("Konum", answers(self, |o| &mut o.side, &sides)),
            (
                "Simge hizalaması",
                answers(self, |o| &mut o.left, &[(first, true), ("Orta", false)]),
            ),
            (
                "Görev çubuğu boyutu",
                answers(self, |o| &mut o.small, &sizes),
            ),
            ("Ara", answers(self, |o| &mut o.search, &searches)),
            (
                "Düğmeleri birleştir",
                answers(self, |o| &mut o.combine, &whens),
            ),
            (
                "Küçük simgeler",
                answers(self, |o| &mut o.small_icons, &whens),
            ),
        ]
    }
    /// Those that are on or off.
    pub fn switches(self) -> [Choice; 5] {
        let switch = |label, field: fn(&mut Choices) -> &mut bool| {
            let mut then = self;
            let value = field(&mut then);
            let is_on = *value;
            *value = !is_on;
            Choice {
                label,
                is_on,
                then: Some(then),
            }
        };
        let mut labels = switch("Düğme etiketlerini göster", |o| &mut o.labels);
        if self.side.is_vertical() || self.combine == When::Always {
            // There is no place for them.
            labels.then = None;
        }
        [
            switch("Görev çubuğunu otomatik gizle", |o| &mut o.hide),
            labels,
            switch("Ağ", |o| &mut o.network),
            switch("Ses", |o| &mut o.volume),
            switch("Gizli simgeler", |o| &mut o.hidden_icons),
        ]
    }
}

/// Whether the taskbar is at the top, so its panels grow down from it.
static AT_TOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_side(side: Side) {
    AT_TOP.store(side == Side::Top, Ordering::Relaxed);
}
pub fn grows_down() -> bool {
    AT_TOP.load(Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Weather,
    Start,
    Search,
    Slot(usize),
    /// The arrow of the icons that do not fit.
    Hidden,
    /// An icon of the notification area.
    Tray(usize),
    Network,
    Volume,
    Clock,
    Desktop,
}
pub struct Layout {
    /// Each part takes the whole thickness, so clicks at the edge of the screen count.
    pub parts: Vec<(Part, R)>,
    pub slots: Vec<tasks::Slot>,
    /// Side of the icons.
    pub icon: i32,
    pub labels: bool,
    /// Whether a slot stands for all the windows of its program.
    pub combined: bool,
    /// Whether the network shares its part with an arrow, when the icons are of another program.
    pub arrow: bool,
}
impl Layout {
    /// `length` is the long side, `tray` what `tray::split` gives and `combined` has one slot
    /// for each program.
    pub fn new(
        o: &Choices,
        length: i32,
        tray: Option<(usize, bool)>,
        separate: Vec<tasks::Slot>,
        combined: Vec<tasks::Slot>,
    ) -> Self {
        const LABEL: i32 = 160;
        let vertical = o.side.is_vertical();
        let t = o.thickness();
        let at = |from: i32, size: i32| {
            if vertical {
                r(0, from, t, size)
            } else {
                r(from, 0, size, t)
            }
        };
        let mut parts = Vec::new();
        // From the end: the desktop, the clock and the tray.
        let mut end = length - 8;
        parts.push((Part::Desktop, at(end, 8)));
        let clock = match (vertical, o.small) {
            (false, false) => 78,
            (false, true) => 46,
            (true, false) => 42,
            (true, true) => 26,
        };
        end -= clock;
        parts.push((Part::Clock, at(end, clock)));
        end -= 4;
        if o.volume {
            end -= 30;
            parts.push((Part::Volume, at(end, 30)));
        }
        let arrow = o.hidden_icons && tray.is_none();
        let network = 30 * (o.network as i32 + arrow as i32);
        if network > 0 {
            end -= network;
            parts.push((Part::Network, at(end, network)));
        }
        let (icons, more) = tray.unwrap_or_default();
        for i in (0..icons).rev() {
            end -= 26;
            parts.push((Part::Tray(i), at(end, 26)));
        }
        if more {
            end -= 24;
            parts.push((Part::Hidden, at(end, 24)));
        }
        let weather = match (vertical, o.small) {
            (false, false) => 141,
            (false, true) => 82,
            (true, false) => 52,
            (true, true) => 44,
        };
        let mut limit = 4;
        if o.left {
            end -= weather + 4;
            parts.push((Part::Weather, at(end, weather)));
        } else {
            parts.push((Part::Weather, at(0, weather)));
            limit += weather;
        }
        // The rest: start, search and the windows.
        let button = if o.small { 34 } else { 44 };
        let search = match o.search {
            Search::Hidden => 0,
            _ if vertical => button,
            Search::Icon => button,
            Search::Label => 104,
            Search::Box => 180,
        };
        let gap = if search > 0 { 6 } else { 0 };
        let fixed = button + search + gap;
        let room = end - limit - fixed;
        let tight = if o.small { 30 } else { 34 };
        let mut cell = if o.small_icons == When::Always {
            tight
        } else {
            button
        };
        let mut label = if vertical || !o.labels || o.combine == When::Always {
            0
        } else {
            LABEL
        };
        let size_of = |slot: &tasks::Slot, cell: i32, label: i32| {
            if slot.hwnd.is_some() {
                label.max(cell)
            } else {
                cell
            }
        };
        let total = |slots: &[tasks::Slot], cell, label| -> i32 {
            slots.iter().map(|slot| size_of(slot, cell, label)).sum()
        };
        let is_combined = match o.combine {
            When::Never => false,
            When::Always => true,
            When::Full => total(&separate, cell, label) > room,
        };
        let mut slots = if is_combined {
            label = 0;
            combined
        } else {
            separate
        };
        if label > 0 && total(&slots, cell, label) > room {
            // As narrow as it takes, while the text says something.
            let open = slots.iter().filter(|slot| slot.hwnd.is_some()).count() as i32;
            let others = (slots.len() as i32 - open) * cell;
            label = (room - others) / open.max(1);
            if label < cell + 24 {
                label = 0;
            }
        }
        if o.small_icons == When::Full && total(&slots, cell, label) > room {
            cell = tight;
        }
        while total(&slots, cell, label) > room && slots.pop().is_some() {}
        let used = fixed + total(&slots, cell, label);
        let mut from = if o.left {
            limit
        } else {
            ((length + gap - used) / 2).min(end - used).max(limit)
        };
        parts.push((Part::Start, at(from, button)));
        from += button;
        if search > 0 {
            parts.push((Part::Search, at(from, search)));
            from += search + gap;
        }
        for (i, slot) in slots.iter().enumerate() {
            let size = size_of(slot, cell, label);
            parts.push((Part::Slot(i), at(from, size)));
            from += size;
        }
        Self {
            parts,
            slots,
            icon: if cell == tight || o.small { 20 } else { 26 },
            labels: label > 0,
            combined: is_combined,
            arrow,
        }
    }
    pub fn part(&self, x: i32, y: i32) -> Option<(Part, R)> {
        self.parts.iter().find(|(_, b)| b.has(x, y)).copied()
    }
    pub fn place(&self, part: Part) -> Option<R> {
        self.parts.iter().find(|(p, _)| *p == part).map(|(_, b)| *b)
    }
}
/// Where the button of a window is drawn in its part.
fn slot_area(b: R, vertical: bool) -> R {
    if vertical {
        r(b.x + 3, b.y, b.w - 6, b.h - 2)
    } else {
        r(b.x, b.y + 4, b.w - 2, b.h - 6)
    }
}
/// The part of a window that is in the screen, from its corner, when it is moved to `x`, `y`.
fn inside(x: i32, y: i32, window: RECT, (sw, sh): (i32, i32)) -> RECT {
    let (w, h) = (window.right - window.left, window.bottom - window.top);
    RECT {
        left: (-x).max(0),
        top: (-y).max(0),
        right: w.min(sw - x),
        bottom: h.min(sh - y),
    }
}
fn sound_badge(area: R) -> R {
    r(area.x + area.w - 15, area.y + area.h - 24, 17, 18)
}
/// Where a panel goes, `gap` away from a taskbar of thickness `t`. `along` is where it would
/// start in the direction of the taskbar.
fn beside(side: Side, t: i32, screen: (i32, i32), size: (i32, i32), along: i32, gap: i32) -> R {
    let ((sw, sh), (w, h)) = (screen, size);
    let across = along.min(sw - w).max(0);
    let down = along.min(sh - h).max(0);
    match side {
        Side::Bottom => r(across, sh - t - h - gap, w, h),
        Side::Top => r(across, t + gap, w, h),
        Side::Left => r(t + gap, down, w, h),
        Side::Right => r(sw - t - w - gap, down, w, h),
    }
}

impl App {
    pub fn choices(&self) -> Choices {
        self.settings.options.bar
    }
    /// The Dock is always at the bottom.
    pub fn bar_side(&self) -> Side {
        if self.settings.options.mac_bar {
            Side::Bottom
        } else {
            self.choices().side
        }
    }
    pub fn bar_layout(&self) -> Layout {
        let (w, h) = screen();
        let choices = self.choices();
        let separate = self.slots();
        let mut seen = std::collections::HashSet::new();
        let combined = separate
            .iter()
            .filter(|slot| {
                let task = self.tasks.iter().find(|t| Some(t.hwnd) == slot.hwnd);
                task.is_none_or(|t| seen.insert(switcher::group_key(t)))
            })
            .cloned()
            .collect();
        let length = if choices.side.is_vertical() { h } else { w };
        let tray = tray::split(choices.hidden_icons);
        Layout::new(&choices, length, tray, separate, combined)
    }
    pub fn beside_bar(&self, w: i32, h: i32, along: i32, gap: i32) -> (i32, i32) {
        let side = self.bar_side();
        let b = beside(side, self.bar_height(), screen(), (w, h), along, gap);
        (b.x, b.y)
    }
    /// Puts the taskbar where it was chosen, if it is not there.
    pub fn place_bar(&mut self) {
        let choices = self.choices();
        let (w, h) = screen();
        if self.bar_place == Some((choices, (w, h))) {
            return;
        }
        let before = self.bar_place.replace((choices, (w, h)));
        let usable = choices.usable(w, h);
        set_side(choices.side);
        set_usable(Some(usable));
        // The usual taskbar leaves the work area as it was found.
        let usual = usable == Choices::default().usable(w, h);
        set_workarea((!usual).then_some(usable));
        self.dock_progress = 1.0;
        self.dock_activity = Instant::now();
        let b = choices.place(w, h).raw();
        unsafe {
            let win = self.bar as HWND;
            SetWindowRgn(win, null_mut(), 1);
            let ex = GetWindowLongPtrW(win, GWL_EXSTYLE);
            SetWindowLongPtrW(win, GWL_EXSTYLE, ex & !(WS_EX_LAYERED as isize));
            SetWindowPos(
                win,
                HWND_TOPMOST,
                b.left,
                b.top,
                b.right - b.left,
                b.bottom - b.top,
                SWP_NOACTIVATE,
            );
            InvalidateRect(win, null(), 0);
            if before.is_some_and(|(old, (w, h))| old.usable(w, h) != usable) {
                self.move_windows(choices, usable.raw());
                if self.desk != 0 {
                    InvalidateRect(self.desk as HWND, null(), 0);
                }
            }
        }
    }
    /// Takes the windows out of the way of the taskbar, that could cover their titles.
    unsafe fn move_windows(&self, choices: Choices, area: RECT) {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        for task in self.tasks.iter().filter(|t| !t.minimized) {
            let win = task.hwnd as HWND;
            if MonitorFromWindow(win, MONITOR_DEFAULTTONEAREST) != primary {
                continue;
            }
            if IsZoomed(win) != 0 {
                ShowWindowAsync(win, SW_RESTORE);
                ShowWindowAsync(win, SW_MAXIMIZE);
                continue;
            }
            let mut b: RECT = zeroed();
            if choices.hide || GetWindowRect(win, &mut b) == 0 {
                continue;
            }
            let (w, h) = (b.right - b.left, b.bottom - b.top);
            let (x, y) = match choices.side {
                Side::Bottom => (b.left, b.top.min(area.bottom - h).max(area.top)),
                Side::Top => (b.left, b.top.max(area.top)),
                Side::Left => (b.left.max(area.left), b.top),
                Side::Right => (b.left.min(area.right - w).max(area.left), b.top),
            };
            if (x, y) != (b.left, b.top) {
                let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
                SetWindowPos(win, null_mut(), x, y, 0, 0, flags);
            }
        }
    }
    /// Slides it out of the screen when it is not needed, if that was chosen.
    pub fn slide_bar(&mut self) {
        const SEEN: i32 = 2;
        const WAIT: Duration = Duration::from_millis(700);
        let choices = self.choices();
        if !choices.hide || self.bar == 0 || self.bar_hidden {
            return;
        }
        let (w, h) = screen();
        let b = choices.place(w, h);
        unsafe {
            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let on_screen = (0..sw).contains(&pt.x) && (0..sh).contains(&pt.y);
            let at_edge = match choices.side {
                Side::Bottom => pt.y >= sh - px(SEEN),
                Side::Top => pt.y < px(SEEN),
                Side::Left => pt.x < px(SEEN),
                Side::Right => pt.x >= sw - px(SEEN),
            };
            let needed = on_screen && at_edge
                || self.dock_progress > 0.1 && b.has(dip(pt.x), dip(pt.y))
                || self.menu != 0
                || self.popup != 0
                || self.calendar.hwnd != 0
                || self.preview != 0
                || tray::is_panel_open();
            if needed {
                self.dock_activity = Instant::now();
            }
            let target = if self.dock_activity.elapsed() < WAIT {
                1.0
            } else {
                0.0
            };
            let next = dock_step(self.dock_progress, target);
            if next == self.dock_progress {
                return;
            }
            self.dock_progress = next;
            let eased = next * next * (3.0 - 2.0 * next);
            let away = ((1.0 - eased) * (choices.thickness() - SEEN) as f32).round() as i32;
            let (dx, dy) = match choices.side {
                Side::Bottom => (0, away),
                Side::Top => (0, -away),
                Side::Left => (-away, 0),
                Side::Right => (away, 0),
            };
            let win = self.bar as HWND;
            let (x, y) = (px(b.x + dx), px(b.y + dy));
            // Another monitor may start where this one ends.
            let seen = inside(x, y, b.raw(), (sw, sh));
            SetWindowRgn(
                win,
                CreateRectRgn(seen.left, seen.top, seen.right, seen.bottom),
                1,
            );
            SetWindowPos(
                win,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }
    pub fn paint_windows_bar(&mut self, c: &mut Surface, w: i32, h: i32) {
        let choices = self.choices();
        let layout = self.bar_layout();
        let (vertical, small) = (choices.side.is_vertical(), choices.small);
        self.marked = tasks::foreground();
        c.fill(r(0, 0, w, h), 0xe9ecf5);
        c.fill(
            match choices.side {
                Side::Bottom => r(0, 0, w, 1),
                Side::Top => r(0, h - 1, w, 1),
                Side::Left => r(w - 1, 0, 1, h),
                Side::Right => r(0, 0, 1, h),
            },
            0xc8cdd7,
        );
        for (part, b) in &layout.parts {
            let (part, b) = (*part, *b);
            let button = if vertical {
                b
            } else {
                r(b.x, b.y + 7, b.w, b.h - 12)
            };
            match part {
                Part::Weather => self.paint_weather(c, b, vertical, small),
                Part::Start if vertical => c.window_logo(b),
                Part::Start => c.window_logo(r(b.x, b.y + 5, b.w - 4, b.h - 8)),
                Part::Search => paint_search(c, b, choices.search, vertical),
                Part::Slot(i) => self.paint_slot(c, b, &layout, i, choices.side),
                Part::Network => {
                    let mut icon = if vertical {
                        r(b.x, b.y, b.w, 30)
                    } else {
                        r(b.x + 2, b.y + 7, 28, b.h - 12)
                    };
                    if choices.network {
                        let color = if network::online() { INK } else { SUB };
                        c.glyph(icon, network::glyph(), 17, color);
                        if vertical {
                            icon.y += 30;
                        } else {
                            icon.x += 31;
                        }
                    }
                    if layout.arrow {
                        c.glyph(icon, "\u{e70d}", 15, INK);
                    }
                }
                Part::Hidden => c.glyph(button, "\u{e70d}", 15, INK),
                Part::Tray(i) => tray::draw(c, button, i),
                Part::Volume => c.glyph(button, self.sound.glyph(), 18, INK),
                Part::Clock => {
                    let now = chrono::Local::now();
                    let time = now.format("%H:%M").to_string();
                    let date = now.format("%d.%m.%Y").to_string();
                    if small {
                        c.center(b, &time, 12, 400, INK);
                    } else if vertical {
                        c.center(r(b.x, b.y, b.w, 21), &time, 12, 400, INK);
                        c.center(r(b.x, b.y + 20, b.w, 19), &date, 11, 400, INK);
                    } else {
                        c.text(r(b.x, 4, 79, 21), &time, 12, 400, INK);
                        c.text(r(b.x, 24, 79, 19), &date, 11, 400, INK);
                    }
                }
                Part::Desktop if vertical => c.fill(r(5, b.y + 1, w - 10, 1), 0xb4bac8),
                Part::Desktop => c.fill(r(b.x + 1, 5, 1, h - 10), 0xb4bac8),
            }
        }
    }
    fn paint_weather(&self, c: &mut Surface, b: R, vertical: bool, small: bool) {
        const SUN: u32 = 0xf4a32d;
        let (temperature, description, icon) = self.weather.label();
        // Without a reading it is a text, that only fits in the usual size.
        let known = temperature.contains('°');
        if vertical {
            let height = if known { b.h - 18 } else { b.h };
            c.glyph(r(b.x, b.y, b.w, height), icon, 22, SUN);
            if known {
                let text = r(b.x, b.y + height, b.w, 16);
                c.center(text, &temperature, 11, 600, INK);
            }
        } else if small {
            c.glyph(r(b.x + 4, b.y, 28, b.h), icon, 18, SUN);
            if known {
                c.text(r(b.x + 34, b.y, b.w - 36, b.h), &temperature, 11, 600, INK);
            }
        } else {
            c.glyph(r(b.x + 11, 5, 34, 38), icon, 27, SUN);
            c.text(r(b.x + 47, 5, 94, 20), &temperature, 12, 600, INK);
            c.text(r(b.x + 47, 24, 94, 17), &description, 11, 400, SUB);
        }
    }
    fn paint_slot(&mut self, c: &mut Surface, b: R, layout: &Layout, i: usize, side: Side) {
        let slot = &layout.slots[i];
        let b = slot_area(b, side.is_vertical());
        let windows = self.slot_windows(slot, layout.combined);
        let active = windows.contains(&self.marked);
        if active {
            let radius = if layout.labels {
                8
            } else {
                b.w.min(b.h) * 3 / 7
            };
            c.round(b, radius, 0xd6dbe8);
        }
        let labelled = layout.labels && slot.hwnd.is_some();
        let icon = if labelled {
            r(b.x + 2, b.y, 36, b.h)
        } else {
            b
        };
        self.cache
            .draw(c, icon, layout.icon, &slot.item.icon, &slot.item.name);
        if labelled {
            let text = r(b.x + 40, b.y, b.w - 46, b.h);
            c.text(text, &slot.item.name, 12, 400, INK);
        }
        let Some(hwnd) = slot.hwnd else {
            return;
        };
        let long = if windows.len() > 1 { 18 } else { 10 };
        let mark = match side {
            Side::Left => r(b.x - 2, b.y + (b.h - long) / 2, 3, long),
            Side::Right => r(b.x + b.w - 1, b.y + (b.h - long) / 2, 3, long),
            _ => r(b.x + (b.w - long) / 2, b.y + b.h - 3, long, 3),
        };
        c.round(mark, 2, if active { BLUE } else { 0x8998af });
        let pid = tasks::pid(hwnd as HWND);
        if let Some(session) = self.sessions.iter().find(|v| v.pid == pid) {
            let badge = sound_badge(b);
            let glyph = if session.muted {
                "\u{e74f}"
            } else {
                "\u{e767}"
            };
            c.round(badge, 8, 0xe9ecf5);
            c.glyph(badge, glyph, 12, BLUE);
        }
    }
    /// The windows a slot stands for.
    fn slot_windows(&self, slot: &tasks::Slot, combined: bool) -> Vec<isize> {
        match slot.hwnd {
            Some(hwnd) if combined => self.dock_windows(hwnd),
            Some(hwnd) => vec![hwnd],
            None => Vec::new(),
        }
    }
    pub unsafe fn click_bar(&mut self, h: HWND, x: i32, y: i32) {
        let layout = self.bar_layout();
        let Some((part, b)) = layout.part(x, y) else {
            return;
        };
        match part {
            // `tray::mouse` tells the program of an icon.
            Part::Weather | Part::Tray(_) => (),
            Part::Hidden => tray::toggle_panel(self, b),
            Part::Start => show_menu(self),
            Part::Search => show_search(self),
            Part::Network => show_network(h),
            Part::Volume => show_volume(self),
            Part::Clock => show_calendar(self),
            Part::Desktop => tasks::toggle_desktop(&mut self.saved),
            Part::Slot(i) => {
                let slot = &layout.slots[i];
                let Some(hwnd) = slot.hwnd else {
                    // So that Windows lets the program open in front.
                    SetForegroundWindow(h);
                    launch_item(slot.item.clone());
                    return;
                };
                let vertical = self.bar_side().is_vertical();
                let badge = sound_badge(slot_area(b, vertical));
                let on_badge = x >= badge.x && (!vertical || y >= badge.y);
                let pid = tasks::pid(hwnd as HWND);
                if on_badge && self.sessions.iter().any(|v| v.pid == pid) {
                    show_volume(self);
                } else if self.slot_windows(slot, layout.combined).len() > 1 {
                    // Which one is chosen in the preview.
                    show_preview(self, hwnd, slot_middle(b, vertical));
                } else {
                    tasks::switch(hwnd, true);
                }
            }
        }
    }
}
/// The middle of a slot along the taskbar, for its preview.
pub fn slot_middle(b: R, vertical: bool) -> i32 {
    let area = slot_area(b, vertical);
    if vertical {
        area.y + area.h / 2
    } else {
        area.x + area.w / 2
    }
}
fn paint_search(c: &mut Surface, b: R, search: Search, vertical: bool) {
    const GLYPH: &str = "\u{e721}";
    if vertical || search == Search::Icon {
        c.glyph(b, GLYPH, 18, INK);
        return;
    }
    let height = (b.h - 8).min(32);
    let b = r(b.x, b.y + (b.h - height) / 2, b.w - 2, height);
    if search == Search::Box {
        c.round(b, 17, WHITE);
    }
    c.glyph(r(b.x + 8, b.y + 3, 22, b.h - 5), GLYPH, 18, SUB);
    c.text(r(b.x + 33, b.y + 3, b.w - 48, b.h - 6), "Ara", 13, 400, INK);
}

/// The menu of the taskbar itself.
pub unsafe fn show_context(a: &mut App) {
    const MANAGER: usize = 1;
    const SETTINGS: usize = 2;
    let bar = a.bar as HWND;
    let menu = CreatePopupMenu();
    for (id, label) in [
        (MANAGER, "Görev Yöneticisi"),
        (SETTINGS, "Görev çubuğu ayarları"),
    ] {
        AppendMenuW(menu, MF_STRING, id, ui::wide(label).as_ptr());
    }
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(bar);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        pt.x,
        pt.y,
        0,
        bar,
        null(),
    ) as usize;
    DestroyMenu(menu);
    match choice {
        MANAGER => {
            PostMessageW(bar, WM_APP + 20, 0, 0);
        }
        SETTINGS => {
            a.settings.tab = settings_view::BAR_TAB;
            if a.settings.hwnd != 0 {
                InvalidateRect(a.settings.hwnd as HWND, null(), 0);
            }
            PostMessageW(bar, WM_APP + 40, 0, 0);
        }
        _ => (),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slots(pins: usize, windows: usize) -> Vec<tasks::Slot> {
        (0..pins + windows)
            .map(|i| tasks::Slot {
                item: Item::new("A", "a.exe"),
                hwnd: (i >= pins).then_some(i as isize),
                pinned: i < pins,
            })
            .collect()
    }
    fn overlap(a: R, b: R) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }
    #[test]
    fn default_parts_are_where_they_always_were() {
        let (w, n) = (1920, 7);
        let layout = Layout::new(&Choices::default(), w, None, slots(3, 4), slots(3, 1));
        let start = (w - (224 + n * 44)) / 2;
        for (part, x, width) in [
            (Part::Weather, 0, 141),
            (Part::Start, start, 44),
            (Part::Search, start + 44, 180),
            (Part::Slot(0), start + 230, 44),
            (Part::Slot(6), start + 230 + 6 * 44, 44),
            (Part::Network, w - 180, 60),
            (Part::Volume, w - 120, 30),
            (Part::Clock, w - 86, 78),
            (Part::Desktop, w - 8, 8),
        ] {
            assert_eq!(layout.place(part), Some(r(x, 0, width, BAR)), "{part:?}");
        }
        assert_eq!(layout.slots.len(), 7);
        assert!(!layout.labels && !layout.combined);
        assert_eq!(layout.icon, 26);
        let slot = slot_area(r(500, 0, 44, BAR), false);
        assert_eq!(slot, r(500, 4, 42, 42));
        assert_eq!(sound_badge(slot), r(527, 22, 17, 18));
    }
    #[test]
    fn nothing_is_on_top_of_anything() {
        let whens = [When::Never, When::Always, When::Full];
        let cases = [
            (0, None),
            (3, Some((4, true))),
            (40, None),
            (40, Some((8, false))),
        ]
        .map(|(windows, tray)| (slots(5, windows), tray));
        let combined = slots(5, 2);
        for (w, h) in [(1024, 768), (800, 600), (1920, 1080)] {
            for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
                for search in [Search::Hidden, Search::Icon, Search::Label, Search::Box] {
                    for (combine, small_icons) in
                        whens.iter().flat_map(|a| whens.iter().map(|b| (*a, *b)))
                    {
                        for flags in 0..16 {
                            for (separate, tray) in &cases {
                                let o = Choices {
                                    side,
                                    search,
                                    combine,
                                    small_icons,
                                    left: flags & 1 != 0,
                                    small: flags & 2 != 0,
                                    volume: flags & 4 != 0,
                                    labels: flags & 8 != 0,
                                    ..Default::default()
                                };
                                let place = o.place(w, h);
                                let length = place.w.max(place.h);
                                let layout = Layout::new(
                                    &o,
                                    length,
                                    *tray,
                                    separate.clone(),
                                    combined.clone(),
                                );
                                for (i, (part, b)) in layout.parts.iter().enumerate() {
                                    assert!(
                                        b.x >= 0
                                            && b.y >= 0
                                            && b.x + b.w <= place.w
                                            && b.y + b.h <= place.h,
                                        "{part:?} {o:?}"
                                    );
                                    for (other, c) in &layout.parts[i + 1..] {
                                        assert!(!overlap(*b, *c), "{part:?} {other:?} {o:?}");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn the_icons_go_before_the_network() {
        let o = Choices::default();
        let layout = Layout::new(&o, 1920, Some((4, true)), slots(3, 4), slots(3, 1));
        assert!(!layout.arrow);
        for (part, x, width) in [
            (Part::Network, 1770, 30),
            (Part::Tray(3), 1744, 26),
            (Part::Tray(0), 1666, 26),
            (Part::Hidden, 1642, 24),
        ] {
            assert_eq!(layout.place(part), Some(r(x, 0, width, BAR)), "{part:?}");
        }
    }
    #[test]
    fn labels_last_until_it_is_full() {
        let o = Choices {
            combine: When::Full,
            labels: true,
            ..Default::default()
        };
        assert!(Layout::new(&o, 1024, None, slots(2, 2), slots(2, 1)).labels);
        let full = Layout::new(&o, 1024, None, slots(2, 9), slots(2, 1));
        assert!(!full.labels && full.combined);
        assert_eq!(full.slots.len(), 3);
    }
    #[test]
    fn the_windows_get_the_rest_of_the_screen() {
        for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
            let mut o = Choices {
                side,
                ..Default::default()
            };
            let (bar, rest) = (o.place(1024, 768), o.usable(1024, 768));
            assert!(!overlap(bar, rest));
            assert_eq!(bar.w * bar.h + rest.w * rest.h, 1024 * 768);
            o.hide = true;
            assert_eq!(o.usable(1024, 768), r(0, 0, 1024, 768));
        }
    }
    #[test]
    fn panels_open_beside_the_bar() {
        let screen = (1024, 768);
        // The calendar, as it always was.
        let calendar = beside(Side::Bottom, BAR, screen, (340, 366), 1024 - 354, 8);
        assert_eq!(calendar, r(670, 768 - 48 - 374, 340, 366));
        for side in [Side::Bottom, Side::Top, Side::Left, Side::Right] {
            let o = Choices {
                side,
                ..Default::default()
            };
            for along in [-50, 300, 2000] {
                let panel = beside(side, o.thickness(), screen, (430, 500), along, 10);
                assert!(!overlap(panel, o.place(1024, 768)));
                assert!(panel.x >= 0 && panel.x + panel.w <= 1024);
                assert!(panel.y >= 0 && panel.y + panel.h <= 768);
            }
        }
    }
    #[test]
    fn a_hidden_bar_stays_in_its_screen() {
        let bar = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let (upright, flat) = (bar(0, 0, 70, 768), bar(0, 0, 1024, 48));
        for (x, y, window, seen) in [
            (0, 0, upright, (0, 0, 70, 768)),
            (-68, 0, upright, (68, 0, 70, 768)),
            (1022, 0, upright, (0, 0, 2, 768)),
            (0, -46, flat, (0, 46, 1024, 48)),
            (0, 766, flat, (0, 0, 1024, 2)),
            (0, 720, flat, (0, 0, 1024, 48)),
        ] {
            let b = inside(x, y, window, (1024, 768));
            assert_eq!((b.left, b.top, b.right, b.bottom), seen);
        }
    }
    #[test]
    fn old_settings_keep_the_usual_bar() {
        let options: settings_view::Options =
            serde_json::from_str(r#"{"mac_bar":false,"english":true}"#).unwrap();
        assert_eq!(options.bar, Choices::default());
    }
}
