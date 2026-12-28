//! Logical coordinates; the backing DIB and all glyphs are rendered at the monitor DPI.
use super::*;
use image::{imageops::FilterType, RgbaImage};
use std::collections::HashMap;
pub const INK: u32 = 0x181b21;
pub const SUB: u32 = 0x565c69;
pub const BLUE: u32 = 0x0067c0;
pub const LIGHT: u32 = 0xf8faff;
pub const WHITE: u32 = 0xffffff;
pub const FLUENT: &str = "Segoe Fluent Icons";
pub const FACE: &str = "Segoe UI";
pub fn color(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct R {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
pub fn r(x: i32, y: i32, w: i32, h: i32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(self, d: i32) -> Self {
        r(self.x + d, self.y + d, self.w - 2 * d, self.h - 2 * d)
    }
    pub fn center(self, s: i32) -> Self {
        r(self.x + (self.w - s) / 2, self.y + (self.h - s) / 2, s, s)
    }
    pub fn raw(self) -> RECT {
        RECT {
            left: px(self.x),
            top: px(self.y),
            right: px(self.x + self.w),
            bottom: px(self.y + self.h),
        }
    }
}
/// The font of the texts, for the controls of Windows.
pub fn text_font(sz: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -px(sz),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide(FACE).as_ptr(),
        )
    }
}
pub fn px(n: i32) -> i32 {
    ((n as f32) * scale()).round() as i32
}
pub fn dip(n: i32) -> i32 {
    ((n as f32) / scale()).round() as i32
}
pub fn scale() -> f32 {
    DPI.load(std::sync::atomic::Ordering::Relaxed) as f32 / 96.0
}
pub fn screen() -> (i32, i32) {
    unsafe {
        (
            dip(GetSystemMetrics(SM_CXSCREEN)),
            dip(GetSystemMetrics(SM_CYSCREEN)),
        )
    }
}
pub fn bitmap_info(w: i32, h: i32) -> BITMAPINFO {
    let mut bi: BITMAPINFO = unsafe { zeroed() };
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { zeroed() }
    };
    bi
}
/// BGRA, premultiplied alpha. Resample the premultiplied channels together to avoid dark edges.
#[derive(Clone)]
pub struct Pixels {
    pub w: i32,
    pub h: i32,
    pub bytes: Vec<u8>,
}
impl Pixels {
    pub fn resize(&self, s: i32) -> Self {
        if self.w == s && self.h == s {
            return self.clone();
        }
        let img = RgbaImage::from_raw(self.w as u32, self.h as u32, self.bytes.clone()).unwrap();
        let f = (s.max(1) as f64 / self.w.max(self.h) as f64).min(4.0);
        let (w, h) = (
            ((self.w as f64 * f).round() as i32).max(1),
            ((self.h as f64 * f).round() as i32).max(1),
        );
        let scaled = image::imageops::resize(&img, w as u32, h as u32, FilterType::Lanczos3);
        let mut bytes = scaled.into_raw();
        for p in bytes.chunks_exact_mut(4) {
            let alpha = p[3];
            for c in &mut p[..3] {
                *c = (*c).min(alpha);
            }
        }
        Self { w, h, bytes }
    }
    pub fn has_pixels(&self) -> bool {
        self.bytes.chunks_exact(4).any(|c| c[3] > 10)
    }
}
pub struct Surface {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
    bits: *mut u8,
    fonts: HashMap<(i32, i32, &'static str), HFONT>,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
            for f in self.fonts.values() {
                DeleteObject(*f);
            }
        }
    }
}
impl Surface {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            if w <= 0 || h <= 0 || w > 32768 || h > 32768 {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut bits = null_mut();
            let bmp = CreateDIBSection(
                dc,
                &bitmap_info(w, h),
                DIB_RGB_COLORS,
                &mut bits,
                null_mut(),
                0,
            );
            if bmp.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT as i32);
            Some(Self {
                dc,
                bmp,
                old,
                w,
                h,
                bits: bits.cast(),
                fonts: HashMap::new(),
            })
        }
    }
    pub fn bytes(&mut self) -> &mut [u8] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        }
    }
    pub fn bounds(&self) -> R {
        r(0, 0, dip(self.w), dip(self.h))
    }
    pub fn save(&mut self, path: &Path) {
        let mut v = self.bytes().to_vec();
        for p in v.chunks_exact_mut(4) {
            p.swap(0, 2);
            p[3] = 255
        }
        let _ = image::save_buffer(
            path,
            &v,
            self.w as u32,
            self.h as u32,
            image::ColorType::Rgba8,
        );
    }
    pub fn fill(&self, b: R, c: u32) {
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, color(c));
            FillRect(self.dc, &b.raw(), brush);
        }
    }
    pub fn round(&mut self, b: R, rad: i32, c: u32) {
        let v = b.raw();
        let (x0, y0, x1, y1) = (
            v.left.max(0),
            v.top.max(0),
            v.right.min(self.w),
            v.bottom.min(self.h),
        );
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let radius = px(rad)
            .max(0)
            .min((v.right - v.left) / 2)
            .min((v.bottom - v.top) / 2);
        if radius <= 0 {
            self.fill(b, c);
            return;
        }
        let width = self.w;
        let data = self.bytes();
        let col = [c as u8, (c >> 8) as u8, (c >> 16) as u8];
        let radius = radius as f32;
        for y in y0..y1 {
            for x in x0..x1 {
                let near_x =
                    (x as f32) < v.left as f32 + radius || (x as f32) >= v.right as f32 - radius;
                let near_y =
                    (y as f32) < v.top as f32 + radius || (y as f32) >= v.bottom as f32 - radius;
                let i = ((y * width + x) * 4) as usize;
                if !near_x || !near_y {
                    data[i..i + 3].copy_from_slice(&col);
                    data[i + 3] = 255;
                    continue;
                }
                let mut coverage = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                        let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                        let cx = fx.clamp(v.left as f32 + radius, v.right as f32 - radius);
                        let cy = fy.clamp(v.top as f32 + radius, v.bottom as f32 - radius);
                        if (fx - cx).powi(2) + (fy - cy).powi(2) <= radius * radius {
                            coverage += 1;
                        }
                    }
                }
                if coverage > 0 {
                    for k in 0..3 {
                        data[i + k] =
                            ((data[i + k] as u32 * (16 - coverage) + col[k] as u32 * coverage + 8)
                                / 16) as u8;
                    }
                    data[i + 3] = 255;
                }
            }
        }
    }
    pub fn blend_round(&mut self, b: R, rad: i32, c: u32, opacity: u32) {
        let v = b.raw();
        let radius = px(rad)
            .max(0)
            .min((v.right - v.left) / 2)
            .min((v.bottom - v.top) / 2);
        if radius < 0 {
            return;
        }
        let width = self.w;
        let height = self.h;
        let data = self.bytes();
        let col = [c as u8, (c >> 8) as u8, (c >> 16) as u8];
        for y in v.top.max(0)..v.bottom.min(height) {
            for x in v.left.max(0)..v.right.min(width) {
                let near_x = x < v.left + radius || x >= v.right - radius;
                let near_y = y < v.top + radius || y >= v.bottom - radius;
                let mut cover = 16u32;
                if near_x && near_y && radius > 0 {
                    cover = 0;
                    for sy in 0..4 {
                        for sx in 0..4 {
                            let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                            let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                            let cx = fx.clamp((v.left + radius) as f32, (v.right - radius) as f32);
                            let cy = fy.clamp((v.top + radius) as f32, (v.bottom - radius) as f32);
                            if (fx - cx).powi(2) + (fy - cy).powi(2) <= (radius * radius) as f32 {
                                cover += 1;
                            }
                        }
                    }
                }
                let a = opacity.min(100) * cover;
                let i = ((y * width + x) * 4) as usize;
                for k in 0..3 {
                    data[i + k] =
                        ((data[i + k] as u32 * (1600 - a) + col[k] as u32 * a + 800) / 1600) as u8;
                }
                data[i + 3] = 255;
            }
        }
    }
    pub fn shadow_round(&mut self, b: R, rad: i32, spread: i32) {
        if spread <= 0 {
            return;
        }
        let r = b.raw();
        let radius = px(rad).max(1) as f32;
        let spread = px(spread).max(1) as f32;
        let cx = (r.left + r.right) as f32 / 2.0;
        let cy = (r.top + r.bottom) as f32 / 2.0;
        let hx = (r.right - r.left) as f32 / 2.0 - radius;
        let hy = (r.bottom - r.top) as f32 / 2.0 - radius;
        let (w, h) = (self.w, self.h);
        let data = self.bytes();
        for y in (r.top - spread as i32).max(0)..(r.bottom + spread as i32).min(h) {
            for x in (r.left - spread as i32).max(0)..(r.right + spread as i32).min(w) {
                if x > r.left + px(rad) && x < r.right - px(rad) && y > r.top && y < r.bottom {
                    continue;
                }
                let qx = (x as f32 + 0.5 - cx).abs() - hx;
                let qy = (y as f32 + 0.5 - cy).abs() - hy;
                let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0)
                    - radius;
                if d < 0.0 || d >= spread {
                    continue;
                }
                let a = (55.0 * (1.0 - d / spread).powi(2)) as u32;
                let i = ((y * w + x) * 4) as usize;
                for k in 0..3 {
                    data[i + k] = (data[i + k] as u32 * (100 - a) / 100) as u8;
                }
            }
        }
    }
    pub fn sample_background(&mut self, img: &Pixels, bounds: R) {
        unsafe {
            let (sw, sh) = screen();
            SetStretchBltMode(self.dc, HALFTONE);
            StretchDIBits(
                self.dc,
                -px(bounds.x),
                -px(bounds.y),
                px(sw),
                px(sh),
                0,
                0,
                img.w,
                img.h,
                img.bytes.as_ptr().cast(),
                &bitmap_info(img.w, img.h),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    pub fn text_flags(
        &mut self,
        b: R,
        s: &str,
        sz: i32,
        weight: i32,
        c: u32,
        face: &'static str,
        flags: u32,
    ) {
        unsafe {
            if s.is_empty() || b.w <= 0 || b.h <= 0 {
                return;
            }
            let f = *self.fonts.entry((px(sz), weight, face)).or_insert_with(|| {
                CreateFontW(
                    -px(sz),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    DEFAULT_PITCH as u32,
                    wide(face).as_ptr(),
                )
            });
            let old = SelectObject(self.dc, f);
            let displayed = if face == FACE {
                ui::tr(s)
            } else {
                std::borrow::Cow::Borrowed(s)
            };
            let t = wide(&displayed);
            SetTextColor(self.dc, color(c));
            DrawTextW(
                self.dc,
                t.as_ptr(),
                (t.len() - 1) as i32,
                &mut b.raw(),
                flags | DT_NOPREFIX | DT_END_ELLIPSIS,
            );
            SelectObject(self.dc, old);
        }
    }
    pub fn text(&mut self, b: R, s: &str, sz: i32, weight: i32, c: u32) {
        self.text_flags(
            b,
            s,
            sz,
            weight,
            c,
            FACE,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT,
        )
    }
    pub fn input(&mut self, b: R, value: &str, placeholder: &str, sz: i32, focused: bool) {
        unsafe {
            let f = *self.fonts.entry((px(sz), 400, FACE)).or_insert_with(|| {
                CreateFontW(
                    -px(sz),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    DEFAULT_PITCH as u32,
                    wide(FACE).as_ptr(),
                )
            });
            let old = SelectObject(self.dc, f);
            let measure = |s: &str| {
                let t = wide(s);
                let mut size: SIZE = zeroed();
                GetTextExtentPoint32W(self.dc, t.as_ptr(), (t.len() - 1) as i32, &mut size);
                dip(size.cx)
            };
            let mut visible = value;
            while !visible.is_empty() && measure(visible) > b.w - 5 {
                let n = visible.chars().next().unwrap().len_utf8();
                visible = &visible[n..];
            }
            let width = measure(visible);
            SelectObject(self.dc, old);
            self.text(
                b,
                if value.is_empty() {
                    placeholder
                } else {
                    visible
                },
                sz,
                400,
                if value.is_empty() { SUB } else { INK },
            );
            if focused {
                self.fill(r(b.x + width + 1, b.y + 7, 2, (b.h - 14).max(4)), BLUE);
            }
        }
    }
    pub fn center(&mut self, b: R, s: &str, sz: i32, weight: i32, c: u32) {
        self.text_flags(
            b,
            s,
            sz,
            weight,
            c,
            FACE,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER,
        )
    }
    pub fn glyph(&mut self, b: R, s: &str, sz: i32, c: u32) {
        self.text_flags(
            b,
            s,
            sz,
            400,
            c,
            FLUENT,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER,
        )
    }
    pub fn bitmap(&mut self, b: R, img: &Pixels) {
        let cx = px(b.x) + px(b.w) / 2;
        let cy = px(b.y) + px(b.h) / 2;
        let (x0, y0) = (cx - img.w / 2, cy - img.h / 2);
        let (w, h) = (self.w, self.h);
        let data = self.bytes();
        for row in 0..img.h {
            let y = y0 + row;
            if y < 0 || y >= h {
                continue;
            }
            for col in 0..img.w {
                let x = x0 + col;
                if x < 0 || x >= w {
                    continue;
                }
                let off = ((row * img.w + col) * 4) as usize;
                let end = ((y * w + x) * 4) as usize;
                let a = img.bytes[off + 3] as u32;
                if a == 0 {
                    continue;
                }
                for k in 0..3 {
                    data[end + k] = (img.bytes[off + k] as u32
                        + (data[end + k] as u32 * (255 - a) + 127) / 255)
                        .min(255) as u8;
                }
            }
        }
    }
    pub fn tint(&mut self, b: R, col: u32, opacity: u32) {
        let rect = b.raw();
        let (w, h) = (self.w, self.h);
        let data = self.bytes();
        let rgb = [col as u8, (col >> 8) as u8, (col >> 16) as u8];
        for y in rect.top.max(0)..rect.bottom.min(h) {
            for x in rect.left.max(0)..rect.right.min(w) {
                let i = ((y * w + x) * 4) as usize;
                for k in 0..3 {
                    data[i + k] = ((data[i + k] as u32 * (100 - opacity) + rgb[k] as u32 * opacity)
                        / 100) as u8;
                }
            }
        }
    }
    pub fn backdrop(&mut self, img: &Pixels) {
        unsafe {
            SetStretchBltMode(self.dc, HALFTONE);
            StretchDIBits(
                self.dc,
                0,
                0,
                self.w,
                self.h,
                0,
                0,
                img.w,
                img.h,
                img.bytes.as_ptr().cast(),
                &bitmap_info(img.w, img.h),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    pub fn window_logo(&mut self, b: R) {
        let b = b.center(23);
        for row in 0..2 {
            for col in 0..2 {
                for v in 0..11 {
                    let t = (row * 12 + col * 6 + v) as u32;
                    self.fill(
                        r(b.x + col * 12, b.y + row * 12 + v, 11, 1),
                        ((3 + ((26 - t.min(26)) * 2)) << 16) | ((183 - t * 2) << 8) | (248 - t / 2),
                    );
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pixel_blending_and_clipping() {
        let mut c = Surface::new(40, 40).unwrap();
        c.fill(r(0, 0, 40, 40), WHITE);
        c.round(r(-5, -5, 10, 10), 6, BLUE);
        c.bitmap(
            r(0, 0, 1, 1),
            &Pixels {
                w: 1,
                h: 1,
                bytes: vec![0, 0, 255, 255],
            },
        );
        assert_eq!(&c.bytes()[..3], &[0, 0, 255]);
    }
    #[test]
    fn hit_is_half_open() {
        assert!(r(10, 10, 20, 20).has(10, 10));
        assert!(!r(10, 10, 20, 20).has(30, 10));
    }
}

#[cfg(test)]
mod render_bench {
    use super::*;
    #[test]
    #[ignore = "manual GDI render benchmark"]
    fn cached_wallpaper_copy() {
        let (w, h) = (1920, 1080);
        let image = Pixels {
            w,
            h,
            bytes: vec![128; (w * h * 4) as usize],
        };
        let mut base = Surface::new(w, h).unwrap();
        let mut frame = Surface::new(w, h).unwrap();
        base.backdrop(&image);
        let start = Instant::now();
        for _ in 0..30 {
            frame.backdrop(&image);
            unsafe {
                GdiFlush();
            }
        }
        let uncached = start.elapsed();
        let start = Instant::now();
        for _ in 0..30 {
            unsafe {
                BitBlt(frame.dc, 0, 0, w, h, base.dc, 0, 0, SRCCOPY);
                GdiFlush();
            }
        }
        let cached = start.elapsed();
        eprintln!(
            "30 x 1080p wallpaper draws: StretchDIBits {uncached:?}, cached BitBlt {cached:?}"
        );
    }
}
