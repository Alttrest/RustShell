use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    None,
    Snow,
    Leaves,
    Rain,
}
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Effects {
    #[serde(default)]
    version: u8,
    pub mode: u8,
    #[serde(default = "default_speed")]
    pub speed: u8,
    #[serde(default = "default_density")]
    pub density: u8,
    #[serde(skip)]
    motion_offset: f32,
    #[serde(skip)]
    particles: Vec<Particle>,
    #[serde(skip)]
    pub dirty: Vec<R>,
    #[serde(skip)]
    pub partial: bool,
    #[serde(skip)]
    deposit_stage: u8,
    #[serde(skip, default = "Instant::now")]
    start: Instant,
}
fn default_speed() -> u8 {
    40
}
fn default_density() -> u8 {
    25
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            version: 1,
            mode: 0,
            speed: default_speed(),
            density: default_density(),
            motion_offset: 0.0,
            particles: Vec::new(),
            dirty: Vec::new(),
            partial: false,
            deposit_stage: 0,
            start: Instant::now(),
        }
    }
}
impl Effects {
    fn path() -> PathBuf {
        platform::local().join("RustShell/desktop-effects.json")
    }
    pub fn load() -> Self {
        let mut value: Self = std::fs::read(Self::path())
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        if value.version == 0 {
            value.mode = 0;
            value.version = 1;
            value.save();
        }
        value
    }
    pub fn set(&mut self, mode: u8) {
        self.mode = mode.min(4);
        self.start = Instant::now();
        self.motion_offset = 0.0;
        self.particles.clear();
        self.dirty.clear();
        self.partial = false;
        self.deposit_stage = 0;
        let path = Self::path();
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(v) = serde_json::to_vec(self) {
            let _ = std::fs::write(path, v);
        }
    }
    fn speed_factor(&self) -> f32 {
        0.15 + self.speed as f32 * 0.01
    }
    pub fn adjust(&mut self, speed: Option<u8>, density: Option<u8>) {
        let elapsed = self.start.elapsed().as_secs_f32();
        let phase = elapsed * self.speed_factor() + self.motion_offset;
        if let Some(v) = speed {
            self.speed = v.min(100);
        }
        self.motion_offset = phase - elapsed * self.speed_factor();
        if let Some(v) = density {
            self.density = v.min(100);
        }
    }
    pub fn save(&self) {
        let path = Self::path();
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(v) = serde_json::to_vec(self) {
            let _ = std::fs::write(path, v);
        }
    }
    pub fn current(&self, weather: &weather::Weather) -> Effect {
        match self.mode {
            0 => Effect::None,
            2 => Effect::Snow,
            3 => Effect::Leaves,
            4 => Effect::Rain,
            _ => weather.code().map(from_weather).unwrap_or(Effect::None),
        }
    }
    pub fn clear_frame(&mut self) {
        self.particles.clear();
        self.dirty.clear();
        self.partial = false;
        self.deposit_stage = 0;
    }
    pub fn advance(&mut self, weather: &weather::Weather, w: i32, h: i32) -> Vec<R> {
        let mut dirty: Vec<R> = self.particles.iter().map(|p| p.bounds).collect();
        self.particles.clear();
        let effect = self.current(weather);
        if effect != Effect::None && w >= 40 && h >= 40 {
            let t = self.start.elapsed().as_secs_f32() * self.speed_factor() + self.motion_offset;
            for i in 0..(90 * self.density as u32 / 100) {
                let seed = i.wrapping_mul(2654435761).wrapping_add(19);
                let depth = (i % 3) as f32;
                let sx = (seed % 10007) as f32 / 10007.0 * w as f32;
                let sy = (seed.rotate_left(13) % 10009) as f32 / 10009.0 * h as f32;
                let speed = match effect {
                    Effect::Rain => 150.0 + depth * 65.0,
                    Effect::Snow => 12.0 + depth * 9.0,
                    _ => 20.0 + depth * 12.0,
                };
                let drift = match effect {
                    Effect::Rain => t * 18.0,
                    Effect::Leaves => t * 15.0 + (t * 1.4 + i as f32).sin() * 18.0,
                    _ => t * 5.0 + (t * 0.7 + i as f32).sin() * 9.0,
                };
                let x = (sx + drift).rem_euclid(w as f32) as i32;
                let y = (sy + t * speed).rem_euclid(h as f32) as i32;
                let (bounds, color, ellipse) = match effect {
                    Effect::Snow => {
                        let size = 2 + depth as i32;
                        (
                            r(x, y, size, size),
                            if depth > 0.0 { 0xe7f3ff } else { 0xa5bdd8 },
                            true,
                        )
                    }
                    Effect::Leaves => {
                        let width = 5 + ((t * 2.0 + i as f32).sin().abs() * 4.0) as i32;
                        (
                            r(x, y, width, 5),
                            [0xdf963d, 0xb9572d, 0xd4b343][i as usize % 3],
                            true,
                        )
                    }
                    _ => (r(x, y, 2, 9 + depth as i32 * 2), 0x8abce1, false),
                };
                self.particles.push(Particle {
                    bounds,
                    color,
                    ellipse,
                });
            }
        }
        dirty.extend(self.particles.iter().map(|p| p.bounds));
        let stage = (1 + (self.start.elapsed().as_secs() / 12).min(5) as u8).min(6);
        if stage != self.deposit_stage {
            self.deposit_stage = stage;
            self.partial = false;
            dirty.clear();
            dirty.push(r(0, 0, w, h));
        } else {
            self.partial = true;
        }
        self.dirty = dirty.clone();
        dirty
    }
    pub fn draw_falling(&self, c: &mut Surface, _weather: &weather::Weather, _w: i32, _h: i32) {
        if self.particles.is_empty() {
            return;
        }
        let mut pixels = Raster::new(c);
        for p in &self.particles {
            pixels.shape(p.bounds, p.color, p.ellipse);
        }
    }
    pub fn deposits(&self, c: &mut Surface, weather: &weather::Weather, spots: &[R], size: i32) {
        let effect = self.current(weather);
        if !matches!(effect, Effect::Snow | Effect::Leaves) {
            return;
        }
        let amount = (1 + (self.start.elapsed().as_secs() / 12).min(5) as i32).min(6);
        let mut pixels = Raster::new(c);
        for (index, b) in spots.iter().enumerate() {
            if b.x < 0 {
                continue;
            }
            let x = b.x + (b.w - size) / 2;
            let y = b.y + 9;
            match effect {
                Effect::Snow => {
                    pixels.ellipse(r(x + 2, y - amount / 2, size - 4, amount + 2), 0xe0edfa);
                    pixels.ellipse(
                        r(x + size / 5, y - amount / 2 - 1, size / 2, amount + 2),
                        0xf5f9ff,
                    );
                }
                Effect::Leaves => {
                    for j in 0..amount.min(4) {
                        let dx =
                            ((index * 17 + j as usize * 11) % ((size - 5).max(1) as usize)) as i32;
                        pixels.ellipse(
                            r(x + dx, y - 2 + (j % 2), 7, 4),
                            [0xd98a36, 0xb85c2c, 0xd2a845][j as usize % 3],
                        );
                    }
                }
                _ => (),
            }
        }
    }
}
struct Particle {
    bounds: R,
    color: u32,
    ellipse: bool,
}
// Flush GDI once per batch, then draw small particles directly into the DIB.
struct Raster<'a> {
    data: &'a mut [u8],
    w: i32,
    h: i32,
}
impl<'a> Raster<'a> {
    fn new(c: &'a mut Surface) -> Self {
        let (w, h) = (c.w, c.h);
        Self {
            data: c.bytes(),
            w,
            h,
        }
    }
    fn rect(&mut self, b: R, col: u32) {
        self.shape(b, col, false)
    }
    fn ellipse(&mut self, b: R, col: u32) {
        self.shape(b, col, true)
    }
    fn shape(&mut self, b: R, col: u32, ellipse: bool) {
        let v = b.raw();
        let (bw, bh) = (v.right - v.left, v.bottom - v.top);
        if bw <= 0 || bh <= 0 {
            return;
        }
        let rgb = [col as u8, (col >> 8) as u8, (col >> 16) as u8];
        for y in v.top.max(0)..v.bottom.min(self.h) {
            for x in v.left.max(0)..v.right.min(self.w) {
                if ellipse {
                    let dx = (2 * x + 1 - v.left - v.right) as f32 / bw as f32;
                    let dy = (2 * y + 1 - v.top - v.bottom) as f32 / bh as f32;
                    if dx * dx + dy * dy > 1.0 {
                        continue;
                    }
                }
                let i = ((y * self.w + x) * 4) as usize;
                self.data[i..i + 3].copy_from_slice(&rgb);
            }
        }
    }
}
fn from_weather(code: u32) -> Effect {
    match code {
        179 | 182 | 185 | 227 | 230 | 281 | 284 | 311 | 314 | 320 | 323 | 326 | 329 | 332 | 335
        | 338 | 350 | 362 | 365 | 368 | 371 | 374 | 377 => Effect::Snow,
        176 | 263 | 266 | 293 | 296 | 299 | 302 | 305 | 308 | 353 | 356 | 359 | 200 | 386 | 389
        | 392 | 395 => Effect::Rain,
        113 | 116 | 119 | 122 => Effect::Leaves,
        _ => Effect::None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_mapping() {
        assert_eq!(from_weather(338), Effect::Snow);
        assert_eq!(from_weather(308), Effect::Rain);
        assert_eq!(from_weather(113), Effect::Leaves);
        assert_eq!(from_weather(248), Effect::None);
    }
}
