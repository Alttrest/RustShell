use super::*;
pub struct Fit {
    hwnd: isize,
    pid: u32,
    original: RECT,
    fitted: RECT,
}
fn close(a: RECT, b: RECT) -> bool {
    (a.left - b.left).abs() <= 3
        && (a.top - b.top).abs() <= 3
        && (a.right - b.right).abs() <= 3
        && (a.bottom - b.bottom).abs() <= 3
}
unsafe fn place(h: HWND, r: RECT) -> bool {
    SetWindowPos(
        h,
        null_mut(),
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
    ) != 0
}
pub fn restore(fit: &mut Option<Fit>) {
    unsafe {
        if let Some(f) = fit.take() {
            let mut rect: RECT = zeroed();
            let h = f.hwnd as HWND;
            if IsWindow(h) != 0
                && tasks::pid(h) == f.pid
                && GetWindowRect(h, &mut rect) != 0
                && close(rect, f.fitted)
            {
                place(h, f.original);
            }
        }
    }
}
pub fn update(fit: &mut Option<Fit>, bar: HWND, side: bar::Side, video: bool) {
    unsafe {
        let fg = GetForegroundWindow();
        if let Some(f) = fit.as_ref() {
            let mut rect: RECT = zeroed();
            let h = f.hwnd as HWND;
            if fg != h || video {
                restore(fit);
            } else if IsWindow(h) == 0
                || tasks::pid(h) != f.pid
                || GetWindowRect(h, &mut rect) == 0
                || !close(rect, f.fitted)
            {
                *fit = None;
            } else {
                return;
            }
        }
        if video
            || bar.is_null()
            || fg.is_null()
            || !tasks::fullscreen()
            || switcher::GAME_BLOCK.load(Ordering::Acquire)
        {
            return;
        }
        let mut bar_rect: RECT = zeroed();
        let mut original: RECT = zeroed();
        if GetWindowRect(bar, &mut bar_rect) == 0 || GetWindowRect(fg, &mut original) == 0 {
            return;
        }
        if original.bottom <= bar_rect.top
            || original.left >= bar_rect.right
            || original.right <= bar_rect.left
            || original.top >= bar_rect.bottom
        {
            return;
        }
        let mut fitted = original;
        match side {
            bar::Side::Bottom => fitted.bottom = bar_rect.top,
            bar::Side::Top => fitted.top = bar_rect.bottom,
            bar::Side::Left => fitted.left = bar_rect.right,
            bar::Side::Right => fitted.right = bar_rect.left,
        }
        if fitted.bottom - fitted.top < px(100) || fitted.right - fitted.left < px(100) {
            return;
        }
        let pid = tasks::pid(fg);
        if place(fg, fitted) {
            *fit = Some(Fit {
                hwnd: fg as isize,
                pid,
                original,
                fitted,
            });
        }
    }
}
