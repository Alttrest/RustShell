//! What the pointer is over, to highlight it.
use super::*;

/// The taskbar while the pointer is over something, and over the active window.
pub const BAR: u32 = 0xccdaf6;
pub const ACTIVE: u32 = 0xbccbea;
/// The white parts of the panels.
pub const PANEL: u32 = 0xdce9fb;

impl App {
    pub fn is_hot(&self, window: isize, b: R) -> bool {
        self.hot == Some((window, b))
    }
    /// `normal`, unless the pointer is over it.
    pub fn shade(&self, window: isize, b: R, normal: u32) -> u32 {
        if self.is_hot(window, b) {
            PANEL
        } else {
            normal
        }
    }
    /// The part under the pointer, with its window.
    unsafe fn under_pointer(&self) -> Option<(isize, R)> {
        // While something is dragged nothing else reacts.
        if GetAsyncKeyState(VK_LBUTTON as i32) < 0 {
            return self.hot;
        }
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        let window = WindowFromPoint(pt);
        if window.is_null() {
            return None;
        }
        ScreenToClient(window, &mut pt);
        let mut client: RECT = zeroed();
        GetClientRect(window, &mut client);
        let (x, y, w) = (dip(pt.x), dip(pt.y), dip(client.right));
        let id = window as isize;
        let parts = if id == self.bar && !self.settings.options.mac_bar {
            self.bar_parts(w)
        } else if id == self.desk && !self.prefs.hide_desktop_icons {
            desktop_pos(&self.desktop, &self.prefs, w, dip(client.bottom))
        } else if id == self.menu {
            self.menu_parts(w)
        } else if id == self.search_window {
            self.search_parts(w)
        } else {
            return None;
        };
        let part = parts.into_iter().find(|b| b.has(x, y))?;
        Some((id, part))
    }
    /// Start, search, the tray, the clock and the windows.
    fn bar_parts(&self, w: i32) -> Vec<R> {
        let start = self.start(w);
        let slot = |i: usize| r(start + self.slot_offset() + i as i32 * 44, 4, 42, 42);
        let mut parts = vec![
            start_part(start),
            search_part(start),
            network_part(w),
            volume_part(w),
            clock_part(w),
        ];
        parts.extend((0..self.slots().len()).map(slot));
        parts
    }
    fn menu_parts(&self, w: i32) -> Vec<R> {
        let mut parts = vec![r(w - 52, 16, 34, 34), r(w - 96, 594, 76, 36)];
        if self.search.is_empty() {
            parts.extend((0..self.pins.len().min(12)).map(pin_part));
        } else {
            let found =
                platform::results(&self.search, &self.catalog, &self.desktop, &quick_items());
            parts.extend((0..found.len().min(9)).map(|i| result_part(i, w)));
        }
        parts
    }
    fn search_parts(&self, w: i32) -> Vec<R> {
        if self.search.is_empty() {
            let count = self.search_suggestions().len();
            (0..count).map(|i| suggestion_part(i, w)).collect()
        } else {
            let found =
                platform::results(&self.search, &self.catalog, &self.desktop, &quick_items());
            (0..found.len().min(6)).map(|i| found_part(i, w)).collect()
        }
    }
}
pub fn start_part(start: i32) -> R {
    r(start - 1, 4, 42, 42)
}
pub fn search_part(start: i32) -> R {
    r(start + 44, 8, 178, 32)
}
pub fn network_part(w: i32) -> R {
    r(w - 180, 6, 60, 38)
}
pub fn volume_part(w: i32) -> R {
    r(w - 120, 6, 30, 38)
}
pub fn clock_part(w: i32) -> R {
    r(w - 90, 4, 82, 41)
}
pub fn pin_part(i: usize) -> R {
    r(
        22 + (i % 5) as i32 * 114,
        150 + (i / 5) as i32 * 100,
        106,
        90,
    )
}
pub fn result_part(i: usize, w: i32) -> R {
    r(22, 144 + i as i32 * 48, w - 44, 44)
}
pub fn suggestion_part(i: usize, w: i32) -> R {
    r((w - 6 * 76) / 2 + i as i32 * 76, 88, 70, 88)
}
pub fn found_part(i: usize, w: i32) -> R {
    r(16, 76 + i as i32 * 51, w - 32, 47)
}
/// Asked for often: it repaints only when the pointer moves onto something else.
pub unsafe fn track(a: &mut App) {
    let now = a.under_pointer();
    if now == a.hot {
        return;
    }
    let old = std::mem::replace(&mut a.hot, now);
    for (window, part) in old.into_iter().chain(now) {
        InvalidateRect(window as HWND, &part.raw(), 0);
    }
}
