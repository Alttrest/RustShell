use super::*;

// Compose the search panel with a translucent tint and antialiased corners.
pub fn spotlight(hwnd: HWND, c: &mut Surface) {
    let (w, h) = (c.w, c.h);
    let radius = (22.0 * scale()).min(w as f32 / 2.0).min(h as f32 / 2.0);
    let data = c.bytes();
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let mut coverage = 16u32;
            if ((x as f32) < radius || x as f32 >= w as f32 - radius)
                && ((y as f32) < radius || y as f32 >= h as f32 - radius)
            {
                coverage = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                        let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                        let cx = fx.clamp(radius, w as f32 - radius);
                        let cy = fy.clamp(radius, h as f32 - radius);
                        if (fx - cx).powi(2) + (fy - cy).powi(2) <= radius * radius {
                            coverage += 1;
                        }
                    }
                }
            }
            if coverage == 0 {
                data[i..i + 4].fill(0);
                continue;
            }
            let base = [0xd5u8, 0xde, 0xe2];
            let diff = (0..3)
                .map(|k| (data[i + k] as i32 - base[k] as i32).abs())
                .max()
                .unwrap_or(0);
            let rim = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            let alpha = if rim {
                for k in 0..3 {
                    data[i + k] = ((base[k] as u32 + 255) / 2) as u8;
                }
                220
            } else if diff <= 2 {
                let light = (12.0 * (1.0 - y as f32 / h as f32)) as u8;
                for k in 0..3 {
                    data[i + k] = base[k].saturating_add(light);
                }
                176
            } else {
                255
            };
            let a = alpha * coverage / 16;
            for k in 0..3 {
                data[i + k] = ((data[i + k] as u32 * a + 127) / 255) as u8;
            }
            data[i + 3] = a as u8;
        }
    }
    let size = SIZE { cx: w, cy: h };
    let origin = POINT { x: 0, y: 0 };
    let blend = Blend {
        op: 0,
        flags: 0,
        alpha: 255,
        format: 1,
    };
    unsafe {
        UpdateLayeredWindow(hwnd, null_mut(), null(), &size, c.dc, &origin, 0, &blend, 2);
    }
}
#[repr(C)]
struct Blend {
    op: u8,
    flags: u8,
    alpha: u8,
    format: u8,
}
#[link(name = "user32")]
extern "system" {
    fn UpdateLayeredWindow(
        hwnd: HWND,
        dst: HDC,
        position: *const POINT,
        size: *const SIZE,
        src: HDC,
        origin: *const POINT,
        key: u32,
        blend: *const Blend,
        flags: u32,
    ) -> i32;
}
// Convert the dock's painted pixels to premultiplied alpha for desktop composition.
pub fn present(hwnd: HWND, c: &mut Surface, start: i32, end: i32) {
    let (w, h) = (c.w, c.h);
    let scale = scale();
    let left = (start - 12) as f32 * scale;
    let right = (end + 54) as f32 * scale;
    let top = 10.0 * scale;
    let bottom = (dip(h) - 7) as f32 * scale;
    let radius = 14.0 * scale;
    let data = c.bytes();
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            if fx < left - 1.0 || fx >= right + 1.0 || fy < top - 1.0 || fy >= bottom + 1.0 {
                data[i..i + 4].fill(0);
                continue;
            }
            let corner = (fx < left + radius || fx > right - radius)
                && (fy < top + radius || fy > bottom - radius);
            let mut coverage = if fx >= left && fx < right && fy >= top && fy < bottom {
                16
            } else {
                0
            };
            if corner {
                coverage = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let xx = x as f32 + (sx as f32 + 0.5) / 4.0;
                        let yy = y as f32 + (sy as f32 + 0.5) / 4.0;
                        if xx >= left && xx < right && yy >= top && yy < bottom {
                            let cx = xx.clamp(left + radius, right - radius);
                            let cy = yy.clamp(top + radius, bottom - radius);
                            if (xx - cx).powi(2) + (yy - cy).powi(2) <= radius * radius {
                                coverage += 1;
                            }
                        }
                    }
                }
            }
            let edge = coverage as f32 / 16.0;
            let mut rim = false;
            let alpha = if coverage == 0 {
                0
            } else {
                let lx = fx / scale;
                let ly = fy / scale;
                let icon_zone = (ly >= 18.0 && ly < 60.0)
                    && ((lx >= start as f32 && lx < end as f32 - 6.0)
                        || (lx >= end as f32 + 9.0 && lx < end as f32 + 47.0));
                let base = [0xf2, 0xf1, 0xef];
                let diff = (0..3)
                    .map(|k| (data[i + k] as i32 - base[k]).abs())
                    .max()
                    .unwrap_or(0);
                let cx = fx.clamp(left + radius, right - radius);
                let cy = fy.clamp(top + radius, bottom - radius);
                let distance = radius - ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                let inset = distance
                    .min(fx - left)
                    .min(right - fx)
                    .min(fy - top)
                    .min(bottom - fy);
                rim = inset < 1.5 * scale;
                let a = if rim {
                    85.0
                } else if icon_zone && diff > 12 {
                    255.0
                } else {
                    105.0
                };
                (a * edge) as u32
            };
            if rim {
                data[i] = 0x55;
                data[i + 1] = 0x50;
                data[i + 2] = 0x49;
            }
            for k in 0..3 {
                data[i + k] = ((data[i + k] as u32 * alpha + 127) / 255) as u8;
            }
            data[i + 3] = alpha as u8;
        }
    }
    let size = SIZE { cx: w, cy: h };
    let origin = POINT { x: 0, y: 0 };
    let blend = Blend {
        op: 0,
        flags: 0,
        alpha: 255,
        format: 1,
    };
    unsafe {
        UpdateLayeredWindow(hwnd, null_mut(), null(), &size, c.dc, &origin, 0, &blend, 2);
    }
}
