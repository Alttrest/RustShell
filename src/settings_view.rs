use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub mac_bar: bool,
    pub bar: bar::Choices,
    pub grouped: bool,
    pub active_monitor: bool,
    pub minimal: bool,
    pub rounded: bool,
    pub delay: u64,
    pub english: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mac_bar: false,
            bar: bar::Choices::default(),
            grouped: false,
            active_monitor: false,
            minimal: false,
            rounded: true,
            delay: 120,
            english: true,
        }
    }
}
impl Options {
    fn path() -> PathBuf {
        platform::local().join("RustShell/settings.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        let path = Self::path();
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(v) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, v);
        }
    }
    pub fn apply(&self, sw: &mut switcher::Switcher) {
        sw.grouped = self.grouped;
        sw.active_monitor = self.active_monitor;
        sw.theme.quick_flip_ms = self.delay.clamp(50, 500);
        sw.theme.profile = if self.minimal {
            theme::Profile::MatMinimal
        } else {
            theme::Profile::LiquidGlass
        };
        sw.theme.radius = if self.rounded { 20 } else { 6 };
        sw.theme.opacity = if self.minimal { 100 } else { 76 };
        sw.theme.blur = if self.minimal { 0 } else { 3 };
    }
}
/// The tab of the taskbar.
pub const BAR_TAB: usize = 3;
/// Where the panel of a tab starts.
const PANEL: i32 = 205;
const QUESTIONS: i32 = 6;

/// The two styles, side by side.
fn style_part(i: usize, w: i32) -> R {
    let width = (w - PANEL - 18 - 32 - 8) / 2;
    r(PANEL + 16 + i as i32 * (width + 8), 114, width, 32)
}
/// A row under the styles. In a low window they are closer.
fn row(i: i32, h: i32) -> (i32, i32) {
    const FIRST: i32 = 160;
    const ROWS: i32 = QUESTIONS + 3;
    let step = ((h - 18 - 6 - FIRST) / ROWS).min(34);
    (FIRST + i * step, step - 4)
}
fn question_labels(bar: &bar::Choices, h: i32) -> Vec<(R, &'static str)> {
    let place = |i: usize| {
        let (y, height) = row(i as i32, h);
        r(PANEL + 22, y, 164, height)
    };
    let questions = bar.questions().into_iter().enumerate();
    questions.map(|(i, (label, _))| (place(i), label)).collect()
}
/// What can be clicked, and whether it is a switch.
fn bar_parts(bar: &bar::Choices, w: i32, h: i32) -> Vec<(R, bar::Choice, bool)> {
    const GAP: i32 = 6;
    let end = w - 18 - 16;
    let mut parts = Vec::new();
    for (i, (_, answers)) in bar.questions().into_iter().enumerate() {
        let (y, height) = row(i as i32, h);
        let start = PANEL + 190;
        let step = (end + GAP - start) / answers.len() as i32;
        for (n, answer) in answers.into_iter().enumerate() {
            let place = r(start + n as i32 * step, y, step - GAP, height);
            parts.push((place, answer, false));
        }
    }
    let half = (end - PANEL - 16 - GAP) / 2;
    for (i, switch) in bar.switches().into_iter().enumerate() {
        let i = i as i32;
        let (y, height) = row(QUESTIONS + i / 2, h);
        let x = PANEL + 16 + i % 2 * (half + GAP);
        parts.push((r(x, y, half, height), switch, true));
    }
    parts
}
fn paint_answer(c: &mut Surface, b: R, label: &str, is_on: bool) {
    c.round(b, b.h / 2, if is_on { 0xcfe2ff } else { 0xf0f3f8 });
    c.center(b, label, 12, if is_on { 600 } else { 400 }, INK);
}
fn paint_switch(c: &mut Surface, b: R, choice: &bar::Choice) {
    let is_enabled = choice.then.is_some();
    c.round(b, 12, 0xf0f3f8);
    let ink = if is_enabled { INK } else { 0xa6afbf };
    c.text(r(b.x + 10, b.y, b.w - 58, b.h), choice.label, 12, 400, ink);
    let track = r(b.x + b.w - 44, b.y + (b.h - 20) / 2, 34, 20);
    let color = match (is_enabled, choice.is_on) {
        (false, _) => 0xd5dae4,
        (true, true) => BLUE,
        (true, false) => 0xa6afbf,
    };
    c.round(track, 10, color);
    let at = if choice.is_on { 17 } else { 3 };
    c.round(r(track.x + at, track.y + 3, 14, 14), 7, WHITE);
}
pub struct Settings {
    pub hwnd: isize,
    pub tab: usize,
    pub options: Options,
}
impl Settings {
    pub fn new() -> Self {
        Self {
            hwnd: 0,
            tab: 0,
            options: Options::load(),
        }
    }
    pub fn paint(&self, c: &mut Surface, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xf1f4fa);
        c.text(r(22, 10, w - 75, 36), "Ayarlar", 23, 600, INK);
        c.round(r(w - 43, 12, 30, 30), 15, 0xe0e6f0);
        c.glyph(r(w - 43, 12, 30, 30), "\u{e8bb}", 14, INK);
        for (i, label) in ["Genel", "Alt+Tab", "Yazılım güncelleme", "Alt çubuk"]
            .iter()
            .enumerate()
        {
            let y = 60 + i as i32 * 45;
            c.round(
                r(14, y, 174, 37),
                18,
                if i == self.tab { 0xcfe2ff } else { 0xe4e9f2 },
            );
            c.text(
                r(27, y, 153, 37),
                label,
                13,
                if i == self.tab { 600 } else { 400 },
                INK,
            );
        }
        let x = 205;
        let width = w - x - 18;
        c.round(r(x, 58, width, h - 76), 20, WHITE);
        let title = ["Genel", "Alt+Tab", "Yazılım güncelleme", "Alt çubuk"][self.tab];
        c.text(r(x + 16, 72, width - 32, 36), title, 21, 600, INK);
        if self.tab == BAR_TAB {
            for (i, label) in ["Mac tarzı Dock", "Windows (mevcut)"].iter().enumerate() {
                let is_on = self.options.mac_bar == (i == 0);
                paint_answer(c, style_part(i, w), label, is_on);
            }
            if self.options.mac_bar {
                return;
            }
            for (place, label) in question_labels(&self.options.bar, h) {
                c.text(place, label, 13, 500, INK);
            }
            for (place, choice, is_switch) in bar_parts(&self.options.bar, w, h) {
                if is_switch {
                    paint_switch(c, place, &choice);
                } else {
                    paint_answer(c, place, choice.label, choice.is_on);
                }
            }
            return;
        }
        if self.tab == 2 {
            c.text(
                r(x + 16, 117, width - 32, 48),
                "Windows güncellemelerini denetle ve yükleme seçeneklerini yönet.",
                14,
                400,
                SUB,
            );
            c.round(r(x + 16, 180, (width - 32).min(240), 38), 19, BLUE);
            c.center(
                r(x + 16, 180, (width - 32).min(240), 38),
                "Windows Update'i aç",
                14,
                600,
                WHITE,
            );
            c.text(
                r(x + 16, 230, width - 32, 46),
                "Denetleme ve yükleme Windows Ayarları üzerinden yapılır.",
                12,
                400,
                SUB,
            );
            return;
        }
        let items = if self.tab == 0 {
            vec![
                ("Yuvarlak köşeler", self.options.rounded),
                ("Sade Alt+Tab teması", self.options.minimal),
            ]
        } else {
            vec![
                (
                    "Aynı uygulamanın pencerelerini grupla",
                    self.options.grouped,
                ),
                ("Yalnızca etkin monitör", self.options.active_monitor),
            ]
        };
        for (i, (label, on)) in items.iter().enumerate() {
            let y = 120 + i as i32 * 52;
            c.round(r(x + 12, y, width - 24, 44), 14, 0xf0f3f8);
            c.text(r(x + 22, y, width - 90, 44), label, 13, 500, INK);
            let tx = x + width - 66;
            c.round(r(tx, y + 10, 40, 24), 12, if *on { BLUE } else { 0xa6afbf });
            c.round(r(tx + if *on { 19 } else { 3 }, y + 13, 18, 18), 9, WHITE);
        }
        if self.tab == 1 {
            c.text(
                r(x + 20, 232, width - 40, 26),
                &format!("Açılma gecikmesi · {} ms", self.options.delay),
                13,
                600,
                INK,
            );
            c.round(r(x + 20, 270, width - 40, 8), 4, 0xd5ddeb);
            let offset = (width - 40) * (self.options.delay as i32 - 50) / 450;
            c.round(r(x + 14 + offset, 264, 20, 20), 10, BLUE);
        }
        if self.tab == 0 {
            c.round(r(x + 12, 224, width - 24, 44), 14, 0xf0f3f8);
            c.text(
                r(x + 22, 224, width - 90, 44),
                if self.options.english {
                    "Language · English"
                } else {
                    "Dil · Türkçe"
                },
                13,
                500,
                INK,
            );
            c.round(r(x + width - 66, 234, 40, 24), 12, BLUE);
            c.round(r(x + width - 47, 237, 18, 18), 9, WHITE);
        }
    }
    pub fn click(&mut self, x: i32, y: i32, w: i32, h: i32) -> bool {
        if (14..188).contains(&x) && (60..240).contains(&y) {
            let tab = ((y - 60) / 45) as usize;
            if tab < 4 {
                self.tab = tab;
            }
            return false;
        }
        if x < 205 {
            return false;
        }
        if self.tab == 0 && (224..268).contains(&y) {
            self.options.english = !self.options.english;
            ui::set_english(self.options.english);
            self.options.save();
            return true;
        }
        if self.tab == BAR_TAB {
            if let Some(i) = (0..2).find(|i| style_part(*i, w).has(x, y)) {
                self.options.mac_bar = i == 0;
            } else {
                let parts = bar_parts(&self.options.bar, w, h);
                let clicked = parts.into_iter().find(|(place, ..)| place.has(x, y));
                let chosen = clicked.and_then(|(_, choice, _)| choice.then);
                match chosen {
                    Some(then) if !self.options.mac_bar => self.options.bar = then,
                    _ => return false,
                }
            }
            self.options.save();
            return true;
        }
        if self.tab == 2 && y >= 180 && y < 220 {
            platform::shell_open("ms-settings:windowsupdate", "", "");
            return false;
        }
        if self.tab < 2 && (120..214).contains(&y) {
            let second = y >= 172;
            match (self.tab, second) {
                (0, false) => self.options.rounded = !self.options.rounded,
                (0, true) => self.options.minimal = !self.options.minimal,
                (1, false) => self.options.grouped = !self.options.grouped,
                (1, true) => self.options.active_monitor = !self.options.active_monitor,
                _ => (),
            }
            self.options.save();
            return true;
        }
        if self.tab == 1 && (255..295).contains(&y) {
            let width = (w - 205 - 18 - 40).max(1);
            self.options.delay = (50
                + ((x - 225).clamp(0, width) as u64 * 450 / width as u64) / 10 * 10)
                .clamp(50, 500);
            self.options.save();
            return true;
        }
        false
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn overlap(a: R, b: R) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }
    #[test]
    fn the_choices_of_the_taskbar_fit() {
        let bar = bar::Choices::default();
        for (w, h) in [(800, 500), (768, 500), (651, 448), (800, 416)] {
            let mut places: Vec<R> = (0..2).map(|i| style_part(i, w)).collect();
            places.extend(question_labels(&bar, h).into_iter().map(|(b, _)| b));
            places.extend(bar_parts(&bar, w, h).into_iter().map(|(b, ..)| b));
            for (i, b) in places.iter().enumerate() {
                assert!(b.x >= PANEL && b.x + b.w <= w - 18 && b.y + b.h <= h - 18);
                assert!(b.w > 0 && b.h >= 20);
                assert!(places[i + 1..].iter().all(|other| !overlap(*b, *other)));
            }
        }
    }
    #[test]
    fn a_choice_is_on_once_it_is_clicked() {
        let bar = bar::Choices::default();
        for (question, (label, answers)) in bar.questions().into_iter().enumerate() {
            assert_eq!(answers.iter().filter(|a| a.is_on).count(), 1, "{label}");
            for (i, answer) in answers.iter().enumerate() {
                let then = answer.then.unwrap().questions();
                assert!(then[question].1[i].is_on, "{label} {}", answer.label);
            }
        }
        for (i, switch) in bar.switches().into_iter().enumerate() {
            let then = switch.then.unwrap().switches();
            assert_ne!(then[i].is_on, switch.is_on, "{}", switch.label);
        }
    }
}
