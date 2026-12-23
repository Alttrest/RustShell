use super::*;
use icons::Source;
use std::collections::{HashMap, HashSet};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub icon: Source,
    pub minimized: bool,
}
pub fn class(h: HWND) -> String {
    unsafe {
        let mut s = [0u16; 260];
        let n = GetClassNameW(h, s.as_mut_ptr(), 260);
        from_wide(&s[..n.max(0) as usize])
    }
}
pub fn pid(h: HWND) -> u32 {
    unsafe {
        let mut p = 0;
        GetWindowThreadProcessId(h, &mut p);
        p
    }
}
pub fn title(h: HWND) -> String {
    unsafe {
        let mut buf = [0; 1024];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
        from_wide(&buf[..n.max(0) as usize])
    }
}
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}
unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 {
        return 1;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & WS_EX_TOOLWINDOW != 0 || ex & WS_EX_NOACTIVATE != 0 && ex & WS_EX_APPWINDOW == 0 {
        return 1;
    }
    if ex & WS_EX_APPWINDOW == 0 && !GetWindow(h, GW_OWNER).is_null() {
        return 1;
    }
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(
        h,
        DWMWA_CLOAKED as u32,
        (&mut cloaked as *mut u32).cast(),
        4,
    ) >= 0
        && cloaked != 0
    {
        return 1;
    }
    if pid(h) == std::process::id() {
        return 1;
    }
    let cls = class(h);
    if matches!(
        cls.as_str(),
        "WorkerW"
            | "Progman"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "ApplicationManager_DesktopShellWindow"
            | "RustShellClass"
    ) {
        return 1;
    }
    if GetWindowTextLengthW(h) == 0 && ex & WS_EX_APPWINDOW == 0 {
        return 1;
    }
    (*(out as *mut Vec<isize>)).push(h as isize);
    1
}
pub fn handles() -> Vec<isize> {
    unsafe {
        let mut list = Vec::new();
        EnumWindows(Some(collect), (&mut list as *mut Vec<isize>) as _);
        list
    }
}
pub fn scan(old: &[Task]) -> Vec<Task> {
    let mut active = handles();
    let mut seen = HashMap::new();
    for (i, t) in old.iter().enumerate() {
        seen.insert(t.hwnd, (i, t));
    }
    // Preserve button order as windows are raised and lowered.
    active.sort_by_key(|h| seen.get(h).map(|v| v.0).unwrap_or(usize::MAX));
    active
        .into_iter()
        .filter_map(|hwnd| {
            let h = hwnd as HWND;
            let process = pid(h);
            if process == 0 {
                return None;
            }
            let icon = if let Some((_, t)) = seen.get(&hwnd).filter(|(_, t)| t.pid == process) {
                t.icon.clone()
            } else {
                Source::for_window(h)
            };
            let mut name = title(h);
            if name.is_empty() {
                name = Path::new(&icon.path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
            }
            if name.is_empty() {
                return None;
            }
            Some(Task {
                hwnd,
                pid: process,
                title: name,
                icon,
                minimized: unsafe { IsIconic(h) != 0 },
            })
        })
        .collect()
}
pub fn switch(id: isize, toggle: bool) {
    unsafe {
        let h = id as HWND;
        if IsWindow(h) == 0 || pid(h) == std::process::id() {
            return;
        }
        if toggle && GetForegroundWindow() == h && IsIconic(h) == 0 {
            ShowWindowAsync(h, SW_MINIMIZE);
            return;
        }
        let foreground = GetForegroundWindow();
        let current = GetCurrentThreadId();
        let fg_thread = GetWindowThreadProcessId(foreground, null_mut());
        let target_thread = GetWindowThreadProcessId(h, null_mut());
        let fg_attached =
            fg_thread != 0 && fg_thread != current && AttachThreadInput(current, fg_thread, 1) != 0;
        let target_attached = target_thread != 0
            && target_thread != current
            && target_thread != fg_thread
            && AttachThreadInput(current, target_thread, 1) != 0;
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_RESTORE);
        }
        let popup = GetLastActivePopup(h);
        let target = if !popup.is_null() && IsWindowVisible(popup) != 0 {
            popup
        } else {
            h
        };
        BringWindowToTop(target);
        SetForegroundWindow(target);
        if target_attached {
            AttachThreadInput(current, target_thread, 0);
        }
        if fg_attached {
            AttachThreadInput(current, fg_thread, 0);
        }
    }
}
pub fn toggle_desktop(saved: &mut Vec<(isize, u32)>) {
    unsafe {
        if !saved.is_empty() {
            let mut top = None;
            for (id, p) in saved.drain(..).rev() {
                let h = id as HWND;
                if IsWindow(h) != 0 && pid(h) == p && IsIconic(h) != 0 {
                    ShowWindowAsync(h, SW_RESTORE);
                    top = Some(id)
                }
            }
            if let Some(w) = top {
                switch(w, false)
            }
        } else {
            for id in handles() {
                let h = id as HWND;
                if IsIconic(h) == 0 && GetWindowLongW(h, GWL_STYLE) as u32 & WS_MINIMIZEBOX != 0 {
                    saved.push((id, pid(h)));
                    ShowWindowAsync(h, SW_MINIMIZE);
                }
            }
        }
    }
}
pub fn fullscreen() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() || pid(h) == std::process::id() || IsIconic(h) != 0 {
            return false;
        }
        if matches!(
            class(h).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut info = zeroed::<MONITORINFO>();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let mut b = zeroed::<RECT>();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut b as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) < 0
            && GetWindowRect(h, &mut b) == 0
        {
            return false;
        }
        let m = info.rcMonitor;
        b.left <= m.left + 2
            && b.top <= m.top + 2
            && b.right >= m.right - 2
            && b.bottom >= m.bottom - 2
    }
}
#[derive(Clone)]
pub struct Slot {
    pub item: Item,
    pub hwnd: Option<isize>,
    pub pinned: bool,
}
pub fn slots(pins: &[Item], tasks: &[Task]) -> Vec<Slot> {
    let mut seen = HashSet::new();
    let mut list = Vec::new();
    for p in pins {
        let find = tasks.iter().find(|t| {
            if seen.contains(&t.hwnd) {
                return false;
            }
            let exe = t.icon.path.to_ascii_lowercase();
            let id = &t.icon.app;
            (!exe.is_empty() && p.target.to_ascii_lowercase() == exe)
                || (!id.is_empty()
                    && (p.icon.app.eq_ignore_ascii_case(id)
                        || p.target
                            .eq_ignore_ascii_case(&format!(r"shell:AppsFolder\{id}"))))
                || (p.target.eq_ignore_ascii_case(&terminal())
                    && exe.ends_with("\\windowsterminal.exe"))
                || (p.target.ends_with(".lnk")
                    && exe.ends_with("\\opera.exe")
                    && fold(&p.name).starts_with("opera"))
        });
        if let Some(t) = find {
            seen.insert(t.hwnd);
        }
        let mut item = p.clone();
        if let Some(t) = find {
            item.name = t.title.clone();
        }
        list.push(Slot {
            item,
            hwnd: find.map(|t| t.hwnd),
            pinned: true,
        });
    }
    for t in tasks {
        if seen.contains(&t.hwnd) {
            continue;
        }
        let target = if t.icon.app.is_empty() {
            t.icon.path.clone()
        } else {
            format!(r"shell:AppsFolder\{}", t.icon.app)
        };
        list.push(Slot {
            item: Item {
                name: t.title.clone(),
                target,
                icon: t.icon.clone(),
                folder: false,
            },
            hwnd: Some(t.hwnd),
            pinned: false,
        });
    }
    list
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_take_one_instance() {
        let p = Item::new("A", "Test.exe");
        let a = Task {
            hwnd: 10,
            pid: 10,
            title: "A1".into(),
            icon: Source::file("test.exe"),
            minimized: false,
        };
        let b = Task {
            hwnd: 11,
            ..a.clone()
        };
        let s = slots(&[p], &[a, b]);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].hwnd, Some(10));
        assert_eq!(s[1].hwnd, Some(11));
    }
}
