use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Widget {
    pub mode: u8,
    pub x: i32,
    pub y: i32,
    #[serde(skip)]
    pub hwnd: isize,
    #[serde(skip, default = "Instant::now")]
    start: Instant,
}
impl Default for Widget {
    fn default() -> Self {
        Self {
            mode: 0,
            x: 80,
            y: 100,
            hwnd: 0,
            start: Instant::now(),
        }
    }
}
impl Widget {
    fn path() -> PathBuf {
        platform::local().join("RustShell/widget.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        let path = Self::path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_vec(self) {
            let _ = std::fs::write(path, data);
        }
    }
    pub unsafe fn remember(&mut self) {
        if self.hwnd == 0 {
            return;
        }
        let mut rect: RECT = zeroed();
        if GetWindowRect(self.hwnd as HWND, &mut rect) != 0 {
            self.x = dip(rect.left);
            self.y = dip(rect.top);
            self.save();
        }
    }
    pub fn draw(&self, c: &mut Surface, weather: &weather::Weather, w: i32, h: i32) {
        c.round(r(0, 0, w, h), 22, 0x172a48);
        c.round(r(2, 2, w - 4, h - 4), 20, 0x203b60);
        c.text(
            r(16, 8, w - 65, 26),
            if self.mode == 1 { "Kar" } else { "Hava durumu" },
            15,
            600,
            WHITE,
        );
        c.glyph(r(w - 34, 7, 26, 26), "\u{e8bb}", 14, 0xc6d8ef);
        c.fill(r(14, 37, w - 28, 1), 0x39577c);
        if self.mode == 1 {
            let t = self.start.elapsed().as_secs_f32();
            for i in 0..42u32 {
                let depth = (i % 3) as f32;
                let seed = ((i.wrapping_mul(73) + 19) % 251) as f32;
                let x = (12.0
                    + (seed * 1.37 + t * (4.0 + depth * 3.0) + ((t * 0.8 + i as f32).sin() * 7.0))
                        % ((w - 24) as f32)) as i32;
                let y = 43
                    + ((seed * 0.71 + t * (15.0 + depth * 11.0) + i as f32 * 13.0)
                        % ((h - 53) as f32)) as i32;
                let size = 2 + depth as i32;
                c.round(
                    r(x, y, size, size),
                    size / 2,
                    if depth == 0.0 { 0x8faed6 } else { 0xe8f5ff },
                );
            }
        } else {
            let (temp, desc, icon) = weather.label();
            c.glyph(r(16, 47, 45, 44), icon, 28, 0xb9dcff);
            c.text(r(67, 45, w - 80, 30), &temp, 20, 600, WHITE);
            c.text(r(67, 76, w - 80, 25), &desc, 12, 400, 0xb9dcff);
        }
    }
}
