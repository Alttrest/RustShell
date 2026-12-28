//! The notification area: the icons that programs put next to the clock, their tips and their
//! notices.
//!
//! `Shell_NotifyIcon` looks for a window of the class `Shell_TrayWnd` and sends it each request
//! with `WM_COPYDATA`. While Windows Explorer is running, that window is its own; without it,
//! RustShell takes its place.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicIsize};

/// The windows of this module: the icons that do not fit, a tip and a notice.
pub const PANEL: isize = 18;
pub const TIP: isize = 19;
pub const BALLOON: isize = 20;
/// Icons the taskbar shows before the rest go behind the arrow.
const SHOWN: usize = 4;
const CELL: i32 = 40;
const COLUMNS: usize = 5;

const SIGNATURE: u32 = 0x3475_3423;
const SELECT: u32 = WM_USER;
const BALLOON_SHOWN: u32 = WM_USER + 2;
const BALLOON_HIDDEN: u32 = WM_USER + 3;
const BALLOON_TIMEOUT: u32 = WM_USER + 4;
const BALLOON_CLICKED: u32 = WM_USER + 5;

#[derive(Clone, PartialEq, Eq)]
struct Key {
    window: isize,
    id: u32,
    /// Programs may name an icon with this instead.
    guid: [u8; 16],
}
struct Icon {
    key: Key,
    message: u32,
    version: u32,
    tip: String,
    /// The program draws its own tip.
    own_tip: bool,
    hidden: bool,
    image: Option<Pixels>,
    sized: Option<Pixels>,
}
struct Balloon {
    key: Key,
    title: String,
    text: String,
    kind: u32,
    image: Option<Pixels>,
    since: Option<Instant>,
}
/// Whether the requests come to this program.
static OURS: AtomicBool = AtomicBool::new(false);
/// Apart from `APP`, which may be locked when a request arrives.
static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
static BALLOONS: Mutex<Vec<Balloon>> = Mutex::new(Vec::new());
/// What the pointer has been over, since when, and the window with its tip: 0 before it is
/// shown, and -1 once it is closed.
static HOVER: Mutex<Option<(Key, Instant, isize)>> = Mutex::new(None);
static PANEL_WINDOW: AtomicIsize = AtomicIsize::new(0);
static BALLOON_WINDOW: AtomicIsize = AtomicIsize::new(0);
/// The place of each icon in the screen, for `Shell_NotifyIconGetRect`.
static PLACES: Mutex<Vec<(Key, [i32; 4])>> = Mutex::new(Vec::new());

/// Takes requests, if nobody else does.
pub unsafe fn start() {
    let class = wide("Shell_TrayWnd");
    if !FindWindowW(class.as_ptr(), null()).is_null() {
        return;
    }
    let wc = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: class.as_ptr(),
        ..zeroed()
    };
    if RegisterClassW(&wc) == 0 {
        return;
    }
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        wc.hInstance,
        null(),
    );
    if !window.is_null() {
        OURS.store(true, Ordering::Relaxed);
        // The programs that were already running put their icons again.
        let created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        PostMessageW(HWND_BROADCAST, created, 0, 0);
    }
}
unsafe extern "system" fn procedure(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const NOTIFY: usize = 1;
    const PLACE: usize = 3;
    if m != WM_COPYDATA || l == 0 {
        return DefWindowProcW(h, m, w, l);
    }
    let copy = &*(l as *const COPYDATASTRUCT);
    if copy.lpData.is_null() {
        return 0;
    }
    let data = std::slice::from_raw_parts(copy.lpData as *const u8, copy.cbData as usize);
    let data = Data(data);
    if data.word(0) != SIGNATURE {
        return 0;
    }
    match copy.dwData {
        NOTIFY => request(&data) as LRESULT,
        PLACE => place(&data),
        _ => 0,
    }
}

/// A request, whose handles have 32 bits. What is missing counts as zero.
struct Data<'a>(&'a [u8]);
impl Data<'_> {
    fn word(&self, at: usize) -> u32 {
        let bytes = self.0.get(at..at + 4).unwrap_or(&[0; 4]);
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
    fn handle(&self, at: usize) -> isize {
        self.word(at) as i32 as isize
    }
    fn text(&self, at: usize, letters: usize) -> String {
        let bytes = self.0.get(at..at + letters * 2).unwrap_or_default();
        let units: Vec<u16> = bytes
            .chunks(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .take_while(|&unit| unit != 0)
            .collect();
        String::from_utf16_lossy(&units)
    }
    fn key(&self, window: usize, guid: Option<usize>) -> Key {
        let mut key = Key {
            window: self.handle(window),
            id: self.word(window + 4),
            guid: [0; 16],
        };
        if let Some(bytes) = guid.and_then(|at| self.0.get(at..at + 16)) {
            key.guid.copy_from_slice(bytes);
        }
        key
    }
}
fn same(a: &Key, b: &Key) -> bool {
    if a.guid != [0; 16] || b.guid != [0; 16] {
        a.guid == b.guid
    } else {
        a.window == b.window && a.id == b.id
    }
}
unsafe fn request(data: &Data) -> bool {
    const HIDDEN: u32 = 1;
    const USES_GUID: u32 = 0x20;
    const SHOWS_TIP: u32 = 0x80;
    let flags = data.word(20);
    let key = data.key(12, (flags & USES_GUID != 0).then_some(944));
    prune();
    let mut icons = ICONS.lock().unwrap();
    let found = icons.iter().position(|icon| same(&icon.key, &key));
    let at = match (data.word(4), found) {
        (NIM_ADD, None) if IsWindow(key.window as HWND) != 0 => {
            icons.push(Icon {
                key: key.clone(),
                message: 0,
                version: 0,
                tip: String::new(),
                own_tip: false,
                hidden: false,
                image: None,
                sized: None,
            });
            icons.len() - 1
        }
        (NIM_MODIFY, Some(at)) => at,
        (NIM_DELETE, Some(at)) => {
            icons.remove(at);
            drop(icons);
            BALLOONS.lock().unwrap().retain(|b| !same(&b.key, &key));
            changed();
            return true;
        }
        (NIM_SETVERSION, Some(at)) => {
            icons[at].version = data.word(808);
            return true;
        }
        (NIM_SETFOCUS, Some(_)) => return true,
        _ => return false,
    };
    let icon = &mut icons[at];
    if flags & NIF_MESSAGE != 0 {
        icon.message = data.word(24);
    }
    if flags & NIF_ICON != 0 {
        icon.image = icons::from_icon(data.handle(28) as HICON);
        icon.sized = None;
    }
    if flags & NIF_TIP != 0 {
        icon.tip = data.text(32, 128);
        icon.own_tip = flags & SHOWS_TIP == 0;
    }
    if flags & NIF_STATE != 0 && data.word(292) & HIDDEN != 0 {
        icon.hidden = data.word(288) & HIDDEN != 0;
    }
    if flags & NIF_INFO != 0 {
        let own = match data.handle(960) {
            0 => None,
            handle => icons::from_icon(handle as HICON),
        };
        let balloon = Balloon {
            key: icon.key.clone(),
            title: data.text(812, 64),
            text: data.text(296, 256),
            kind: data.word(940),
            image: own
                .or_else(|| icon.image.clone())
                .map(|image| image.resize(px(32))),
            since: None,
        };
        // An empty one takes away the one before.
        let mut balloons = BALLOONS.lock().unwrap();
        balloons.retain(|b| !same(&b.key, &key));
        if !balloon.text.is_empty() {
            balloons.push(balloon);
        }
    }
    drop(icons);
    changed();
    true
}
/// Half of where an icon is: its corner or its size.
fn place(data: &Data) -> LRESULT {
    const CORNER: u32 = 1;
    let key = data.key(12, Some(20));
    let places = PLACES.lock().unwrap();
    let Some((_, b)) = places.iter().find(|(other, _)| same(other, &key)) else {
        return 0;
    };
    let (x, y) = if data.word(4) == CORNER {
        (b[0], b[1])
    } else {
        (b[2] - b[0], b[3] - b[1])
    };
    pair(x, y) as LRESULT
}
fn pair(low: i32, high: i32) -> u32 {
    ((high as u32) << 16) | (low as u32 & 0xffff)
}
/// Forgets the icons of the programs that ended without taking them away.
fn prune() -> bool {
    let mut icons = ICONS.lock().unwrap();
    let before = icons.len();
    icons.retain(|icon| unsafe { IsWindow(icon.key.window as HWND) != 0 });
    before != icons.len()
}
unsafe fn changed() {
    let bar = BAR_HANDLE.load(Ordering::Relaxed);
    for window in [bar, PANEL_WINDOW.load(Ordering::Relaxed)] {
        if window != 0 {
            InvalidateRect(window as HWND, null(), 0);
        }
    }
}

fn visible() -> usize {
    ICONS.lock().unwrap().iter().filter(|i| !i.hidden).count()
}
/// How many go in the taskbar, and whether there are more behind the arrow. None if another
/// program has them.
pub fn split(arrow: bool) -> Option<(usize, bool)> {
    const MOST: usize = 8;
    if !OURS.load(Ordering::Relaxed) {
        return None;
    }
    let count = visible();
    Some(if arrow {
        (count.min(SHOWN), count > SHOWN)
    } else {
        (count.min(MOST), false)
    })
}
fn behind_arrow() -> usize {
    visible().saturating_sub(SHOWN)
}
/// The visible icon with that number, and the version its program expects.
fn nth(i: usize) -> Option<(Key, u32)> {
    let icons = ICONS.lock().unwrap();
    let icon = icons.iter().filter(|icon| !icon.hidden).nth(i)?;
    Some((icon.key.clone(), icon.version))
}
/// Draws the visible icon with that number.
pub fn draw(c: &mut Surface, b: R, i: usize) {
    let mut icons = ICONS.lock().unwrap();
    let Some(icon) = icons.iter_mut().filter(|icon| !icon.hidden).nth(i) else {
        return;
    };
    let side = px(16);
    if icon.sized.as_ref().is_none_or(|image| image.w != side) {
        icon.sized = icon.image.as_ref().map(|image| image.resize(side));
    }
    match &icon.sized {
        Some(image) => c.bitmap(b, image),
        None => c.glyph(b, "\u{e71d}", 14, SUB),
    }
}
fn panel_cell(i: usize) -> R {
    let (x, y) = ((i % COLUMNS) as i32, (i / COLUMNS) as i32);
    r(6 + x * CELL, 6 + y * CELL, CELL, CELL)
}
fn panel_size(count: usize) -> (i32, i32) {
    let columns = count.clamp(1, COLUMNS) as i32;
    let rows = count.div_ceil(COLUMNS).max(1) as i32;
    (12 + columns * CELL, 12 + rows * CELL)
}
pub fn is_panel_open() -> bool {
    PANEL_WINDOW.load(Ordering::Relaxed) != 0
}
/// `arrow` is where its button is.
pub unsafe fn toggle_panel(a: &App, arrow: R) {
    let old = PANEL_WINDOW.swap(0, Ordering::Relaxed);
    if old != 0 && IsWindow(old as HWND) != 0 {
        DestroyWindow(old as HWND);
        return;
    }
    let (w, h) = panel_size(behind_arrow());
    let along = if a.bar_side().is_vertical() {
        arrow.y + (arrow.h - h) / 2
    } else {
        arrow.x + (arrow.w - w) / 2
    };
    let (x, y) = a.beside_bar(w, h, along, 8);
    let panel = create(PANEL, x, y, w, h, true);
    PANEL_WINDOW.store(panel as isize, Ordering::Relaxed);
    SetForegroundWindow(panel);
    InvalidateRect(panel, null(), 0);
}
pub unsafe fn close_panel(h: HWND) {
    // Closing it takes the focus away, which asks to close it again.
    if PANEL_WINDOW
        .compare_exchange(h as isize, 0, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
    {
        DestroyWindow(h);
    }
}

impl App {
    /// The icon at a point of the taskbar or of the panel, and its place there.
    fn tray_at(&self, kind: isize, x: i32, y: i32) -> Option<(usize, R)> {
        if kind == PANEL {
            let mut cells = (0..behind_arrow()).map(|i| (i + SHOWN, panel_cell(i)));
            return cells.find(|(_, b)| b.has(x, y));
        }
        if self.settings.options.mac_bar {
            return None;
        }
        match self.bar_layout().part(x, y)? {
            (Part::Tray(i), b) => Some((i, b)),
            _ => None,
        }
    }
    pub fn paint_tray(&self, c: &mut Surface, kind: isize, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xeef1f8);
        if kind == PANEL {
            for i in 0..behind_arrow() {
                draw(c, panel_cell(i), i + SHOWN);
            }
            return;
        }
        if kind == TIP {
            if let Some((key, ..)) = &*HOVER.lock().unwrap() {
                let text = tip_of(key).unwrap_or_default();
                c.words(r(10, 6, w - 20, h - 10), &text, 12, 400, INK);
            }
            return;
        }
        if let Some(balloon) = BALLOONS.lock().unwrap().first() {
            const SIGN: u32 = 0xF;
            let sign = match balloon.kind & SIGN {
                1 => Some(("\u{e946}", BLUE)),
                2 => Some(("\u{e7ba}", 0xd88a00)),
                3 => Some(("\u{ea39}", 0xc42b1c)),
                _ => None,
            };
            let place = r(12, 12, 32, 32);
            match (sign, &balloon.image) {
                (Some((glyph, color)), _) => c.glyph(place, glyph, 26, color),
                (None, Some(image)) => c.bitmap(place, image),
                (None, None) => (),
            }
            c.text(r(56, 10, w - 68, 20), &balloon.title, 14, 600, INK);
            let top = balloon.top();
            c.words(r(56, top, w - 68, h - top - 8), &balloon.text, 12, 400, INK);
        }
    }
}
impl Balloon {
    /// Where its text starts.
    fn top(&self) -> i32 {
        if self.title.is_empty() {
            12
        } else {
            32
        }
    }
}
fn tip_of(key: &Key) -> Option<String> {
    let icons = ICONS.lock().unwrap();
    let icon = icons.iter().find(|icon| same(&icon.key, key))?;
    // From version 4 on, the program says whether it wants the usual tip.
    let is_own = icon.version >= 4 && icon.own_tip;
    (!is_own && !icon.tip.is_empty()).then(|| icon.tip.clone())
}

/// Tells the program of an icon what has happened to it.
unsafe fn tell(key: &Key, message: u32) {
    let (callback, version, id) = {
        let icons = ICONS.lock().unwrap();
        let Some(icon) = icons.iter().find(|icon| same(&icon.key, key)) else {
            return;
        };
        (icon.message, icon.version, icon.key.id)
    };
    if callback == 0 {
        return;
    }
    let (w, l) = if version >= 4 {
        let mut pt: POINT = zeroed();
        GetCursorPos(&mut pt);
        (pair(pt.x, pt.y), pair(message as i32, id as i32))
    } else {
        (id, message)
    };
    PostMessageW(key.window as HWND, callback, w as WPARAM, l as LPARAM);
}
/// Lets the program of an icon show a menu or a window in front.
unsafe fn allow_front(key: &Key) {
    let mut process = 0;
    GetWindowThreadProcessId(key.window as HWND, &mut process);
    AllowSetForegroundWindow(process);
}
/// Passes to its program what the mouse does on an icon.
pub unsafe fn mouse(h: HWND, kind: isize, m: u32, l: LPARAM) -> bool {
    if visible() == 0 {
        return false;
    }
    let x = dip((l as u32 & 65535) as i16 as i32);
    let y = dip(((l as u32 >> 16) & 65535) as i16 as i32);
    let found = {
        let Some(Ok(a)) = APP.get().map(|app| app.try_lock()) else {
            return false;
        };
        a.tray_at(kind, x, y)
    };
    let Some((key, version)) = found.and_then(|(i, _)| nth(i)) else {
        return false;
    };
    if m != WM_MOUSEMOVE {
        close_tip();
        allow_front(&key);
    }
    tell(&key, m);
    if version >= 3 {
        match m {
            WM_LBUTTONUP => tell(&key, SELECT),
            WM_RBUTTONUP => tell(&key, WM_CONTEXTMENU),
            _ => (),
        }
    }
    if kind == PANEL && (m == WM_LBUTTONUP || m == WM_RBUTTONUP) {
        close_panel(h);
    }
    true
}
unsafe fn close_tip() {
    if let Some((_, _, tip)) = &mut *HOVER.lock().unwrap() {
        if *tip > 0 {
            DestroyWindow(*tip as HWND);
        }
        *tip = -1;
    }
}
/// The icon under the pointer, and its place in the screen.
unsafe fn under_pointer(a: &App) -> Option<(Key, R)> {
    if visible() == 0 {
        return None;
    }
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let window = WindowFromPoint(pt);
    let kind = match window as isize {
        0 => return None,
        w if w == a.bar => 0,
        w if w == PANEL_WINDOW.load(Ordering::Relaxed) => PANEL,
        _ => return None,
    };
    let mut corner: POINT = zeroed();
    ClientToScreen(window, &mut corner);
    let (i, b) = a.tray_at(kind, dip(pt.x - corner.x), dip(pt.y - corner.y))?;
    let (key, _) = nth(i)?;
    Some((key, r(dip(corner.x) + b.x, dip(corner.y) + b.y, b.w, b.h)))
}
/// Shows the tip of the icon under the pointer when it has been there for a while.
pub unsafe fn hover(a: &App) {
    const WAIT: Duration = Duration::from_millis(500);
    let over = under_pointer(a);
    let mut state = HOVER.lock().unwrap();
    let is_same = match (&*state, &over) {
        (Some((old, ..)), Some((key, _))) => old == key,
        _ => false,
    };
    if !is_same {
        if let Some((_, _, tip)) = state.take() {
            if tip > 0 {
                DestroyWindow(tip as HWND);
            }
        }
        *state = over.map(|(key, _)| (key, Instant::now(), 0));
        return;
    }
    let (Some((key, since, tip)), Some((_, b))) = (&mut *state, over) else {
        return;
    };
    if *tip != 0 || since.elapsed() < WAIT {
        return;
    }
    let Some(text) = tip_of(key) else {
        return;
    };
    let (w, h) = graphics::measure(&text, 12, 400, 340);
    let (w, h) = (w + 22, h + 12);
    let (sw, _) = screen();
    let left = (b.x + b.w / 2 - w / 2).min(sw - w - 6).max(6);
    let (left, top) = match a.bar_side() {
        bar::Side::Top => (left, b.y + b.h + 8),
        bar::Side::Left => (b.x + b.w + 8, b.y),
        bar::Side::Right => (b.x - w - 8, b.y),
        bar::Side::Bottom => (left, b.y - h - 8),
    };
    *tip = create(TIP, left, top, w, h, true) as isize;
    // It is painted once `APP` is free.
    InvalidateRect(*tip as HWND, null(), 0);
}
/// Now and then: forgets the icons without a program, and shows and hides the notices.
pub unsafe fn tick(a: &App) {
    const LASTS: Duration = Duration::from_secs(6);
    const WIDTH: i32 = 360;
    if prune() {
        let is_alive = |b: &Balloon| IsWindow(b.key.window as HWND) != 0;
        BALLOONS.lock().unwrap().retain(is_alive);
        changed();
    }
    note_places(a);
    let shown = BALLOON_WINDOW.load(Ordering::Relaxed);
    let mut balloons = BALLOONS.lock().unwrap();
    let is_late = |b: &Balloon| b.since.is_some_and(|since| since.elapsed() > LASTS);
    let late = balloons
        .first()
        .is_some_and(is_late)
        .then(|| balloons.remove(0).key);
    // The one in the window is no longer the first one.
    let is_old = balloons.first().is_none_or(|b| b.since.is_none());
    let next = balloons
        .first_mut()
        .filter(|b| b.since.is_none())
        .map(|balloon| {
            balloon.since = Some(Instant::now());
            let (_, lines) = graphics::measure(&balloon.text, 12, 400, WIDTH - 68);
            (
                balloon.key.clone(),
                (balloon.top() + lines + 14).clamp(58, 320),
            )
        });
    drop(balloons);
    if shown != 0 && is_old {
        BALLOON_WINDOW.store(0, Ordering::Relaxed);
        DestroyWindow(shown as HWND);
    }
    if let Some(key) = late {
        tell(&key, BALLOON_TIMEOUT);
    }
    if let Some((key, height)) = next {
        let (sw, sh) = screen();
        let area = usable(sw, sh);
        let x = area.x + area.w - WIDTH - 12;
        let y = area.y + area.h - height - 12;
        let window = create(BALLOON, x, y, WIDTH, height, true);
        BALLOON_WINDOW.store(window as isize, Ordering::Relaxed);
        InvalidateRect(window, null(), 0);
        tell(&key, BALLOON_SHOWN);
    }
}
unsafe fn note_places(a: &App) {
    let mut places = Vec::new();
    if visible() > 0 && !a.settings.options.mac_bar {
        let mut corner: RECT = zeroed();
        GetWindowRect(a.bar as HWND, &mut corner);
        let layout = a.bar_layout();
        let arrow = layout.place(Part::Hidden);
        let icons = ICONS.lock().unwrap();
        for (i, icon) in icons.iter().filter(|icon| !icon.hidden).enumerate() {
            // Those behind the arrow are where it is.
            if let Some(b) = layout.place(Part::Tray(i)).or(arrow) {
                let b = b.raw();
                let (x, y) = (corner.left, corner.top);
                let place = [b.left + x, b.top + y, b.right + x, b.bottom + y];
                places.push((icon.key.clone(), place));
            }
        }
    }
    *PLACES.lock().unwrap() = places;
}
/// The notice has been clicked: `accept` if it was to open it.
pub unsafe fn click_balloon(h: HWND, accept: bool) {
    let _ = BALLOON_WINDOW.compare_exchange(h as isize, 0, Ordering::Relaxed, Ordering::Relaxed);
    let first = {
        let mut balloons = BALLOONS.lock().unwrap();
        // Another one may have taken its place since.
        let is_shown = balloons.first().is_some_and(|b| b.since.is_some());
        is_shown.then(|| balloons.remove(0))
    };
    DestroyWindow(h);
    if let Some(balloon) = first {
        allow_front(&balloon.key);
        let what = if accept {
            BALLOON_CLICKED
        } else {
            BALLOON_HIDDEN
        };
        tell(&balloon.key, what);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_request_is_read() {
        let mut bytes = vec![0; 964];
        let words = [
            (0, SIGNATURE),
            (12, 0x1234),
            (16, 7),
            (32, 'H' as u32 | ('i' as u32) << 16),
        ];
        for (at, value) in words {
            bytes[at..at + 4].copy_from_slice(&u32::to_le_bytes(value));
        }
        let data = Data(&bytes);
        let key = data.key(12, None);
        assert_eq!(data.text(32, 128), "Hi");
        assert_eq!((key.window, key.id), (0x1234, 7));
        // Shorter ones come from older programs.
        assert_eq!(Data(&bytes[..40]).word(808), 0);
    }
    #[test]
    fn a_name_of_its_own_wins() {
        let key = |window, guid| Key {
            window,
            id: 1,
            guid: [guid; 16],
        };
        assert!(same(&key(1, 0), &key(1, 0)));
        assert!(!same(&key(1, 0), &key(2, 0)));
        assert!(same(&key(1, 5), &key(2, 5)));
        assert!(!same(&key(1, 5), &key(1, 6)));
    }
}
