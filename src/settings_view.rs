use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub mac_bar: bool,
    pub grouped: bool,
    pub active_monitor: bool,
    pub minimal: bool,
    pub rounded: bool,
    pub delay: u64,
    pub language: ui::Language,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            mac_bar: false,
            grouped: false,
            active_monitor: false,
            minimal: false,
            rounded: true,
            delay: 120,
            language: ui::Language::English,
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
            .and_then(|v| Self::parse(&v))
            .unwrap_or_default()
    }
    fn parse(data: &[u8]) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_slice(data).ok()?;
        // Older versions had two languages and saved `english: bool`.
        let turkish = value.get("language").is_none()
            && value.get("english").and_then(|v| v.as_bool()) == Some(false);
        let mut options: Self = serde_json::from_value(value).ok()?;
        if turkish {
            options.language = ui::Language::Turkish;
        }
        Some(options)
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
        if self.tab == 3 {
            c.text(
                r(x + 16, 115, width - 32, 36),
                "Alt çubuk görünümünü seç",
                14,
                400,
                SUB,
            );
            for (i, label) in ["Mac tarzı Dock", "Windows (mevcut)"].iter().enumerate() {
                let y = 160 + i as i32 * 62;
                let selected = if i == 0 {
                    self.options.mac_bar
                } else {
                    !self.options.mac_bar
                };
                c.round(
                    r(x + 16, y, width - 32, 50),
                    16,
                    if selected { 0xcfe2ff } else { 0xe8edf5 },
                );
                c.round(
                    r(x + 28, y + 14, 22, 22),
                    11,
                    if selected { BLUE } else { 0xaab5c5 },
                );
                if selected {
                    c.round(r(x + 34, y + 20, 10, 10), 5, WHITE);
                }
                c.text(r(x + 62, y, width - 90, 50), label, 15, 500, INK);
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
                self.options.language.title(),
                13,
                500,
                INK,
            );
            c.round(r(x + width - 66, 234, 40, 24), 12, BLUE);
            c.round(r(x + width - 47, 237, 18, 18), 9, WHITE);
        }
    }
    pub fn click(&mut self, x: i32, y: i32, w: i32) -> bool {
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
            self.options.language = self.options.language.next();
            ui::set_language(self.options.language);
            self.options.save();
            return true;
        }
        if self.tab == 3 && (160..272).contains(&y) {
            self.options.mac_bar = y < 216;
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
    #[test]
    fn language_from_saved_settings() {
        let language = |json: &str| Options::parse(json.as_bytes()).unwrap().language;
        assert_eq!(language("{}"), ui::Language::English);
        assert_eq!(language(r#"{"english": true}"#), ui::Language::English);
        assert_eq!(language(r#"{"english": false}"#), ui::Language::Turkish);
        assert_eq!(
            language(r#"{"language": "spanish"}"#),
            ui::Language::Spanish
        );
        let old = Options::parse(br#"{"mac_bar": true, "delay": 200, "english": false}"#).unwrap();
        assert!(old.mac_bar && old.delay == 200);
        let saved = serde_json::to_string(&old).unwrap();
        assert_eq!(language(&saved), ui::Language::Turkish);
    }
}
