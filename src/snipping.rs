use super::*;
pub fn capture() -> Option<Pixels> {
    unsafe {
        DwmFlush();
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        let mut surface = Surface::new(w, h)?;
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let ok = BitBlt(surface.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY | CAPTUREBLT);
        ReleaseDC(null_mut(), dc);
        if ok == 0 {
            return None;
        }
        let mut bytes = surface.bytes().to_vec();
        for p in bytes.chunks_exact_mut(4) {
            p[3] = 255;
        }
        Some(Pixels { w, h, bytes })
    }
}
pub fn draw(c: &mut Surface, img: &Pixels, selection: Option<(i32, i32, i32, i32)>) {
    unsafe {
        StretchDIBits(
            c.dc,
            0,
            0,
            c.w,
            c.h,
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
    let (w, h) = (c.w, c.h);
    let bounds = selection.map(|(a, b, x, y)| (a.min(x), b.min(y), a.max(x), b.max(y)));
    let data = c.bytes();
    for y in 0..h {
        for x in 0..w {
            if bounds.is_some_and(|(l, t, r, b)| x >= l && x < r && y >= t && y < b) {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            for v in &mut data[i..i + 3] {
                *v = (*v as u16 * 65 / 100) as u8;
            }
        }
    }
    if let Some((l, t, r, b)) = bounds {
        unsafe {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(c.dc, color(BLUE));
            for rect in [
                RECT {
                    left: l,
                    top: t,
                    right: r,
                    bottom: t + 2,
                },
                RECT {
                    left: l,
                    top: b - 2,
                    right: r,
                    bottom: b,
                },
                RECT {
                    left: l,
                    top: t,
                    right: l + 2,
                    bottom: b,
                },
                RECT {
                    left: r - 2,
                    top: t,
                    right: r,
                    bottom: b,
                },
            ] {
                FillRect(c.dc, &rect, brush);
            }
        }
    }
}
pub fn copy(img: &Pixels, area: (i32, i32, i32, i32), owner: HWND) {
    unsafe {
        let (a, b, x, y) = area;
        let l = a.min(x).clamp(0, img.w);
        let t = b.min(y).clamp(0, img.h);
        let r = a.max(x).clamp(0, img.w);
        let bot = b.max(y).clamp(0, img.h);
        let w = r - l;
        let h = bot - t;
        if w < 2 || h < 2 {
            return;
        }
        let header = size_of::<BITMAPINFOHEADER>();
        let len = header + (w * h * 4) as usize;
        let mem = GlobalAlloc(GMEM_MOVEABLE, len);
        if mem.is_null() {
            return;
        }
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            GlobalFree(mem);
            return;
        }
        let info = bitmap_info(w, h);
        std::ptr::copy_nonoverlapping(
            (&info.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
            ptr,
            header,
        );
        for row in 0..h {
            let start = (((t + row) * img.w + l) * 4) as usize;
            std::ptr::copy_nonoverlapping(
                img.bytes.as_ptr().add(start),
                ptr.add(header + (row * w * 4) as usize),
                (w * 4) as usize,
            );
        }
        GlobalUnlock(mem);
        if OpenClipboard(owner) == 0 {
            GlobalFree(mem);
            return;
        }
        if EmptyClipboard() == 0 || SetClipboardData(8, mem).is_null() {
            GlobalFree(mem);
        }
        CloseClipboard();
    }
}
pub fn save(img: Pixels, area: (i32, i32, i32, i32)) -> Option<std::path::PathBuf> {
    let (a, b, x, y) = area;
    let l = a.min(x).clamp(0, img.w);
    let t = b.min(y).clamp(0, img.h);
    let w = a.max(x).clamp(0, img.w) - l;
    let h = b.max(y).clamp(0, img.h) - t;
    if w < 2 || h < 2 {
        return None;
    }
    let home = std::env::var_os("USERPROFILE")?;
    let dir = std::path::PathBuf::from(home)
        .join("Pictures")
        .join("Screenshots");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!(
        "Screenshot_{}.png",
        chrono::Local::now().format("%Y%m%d_%H%M%S_%3f")
    ));
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for row in t..t + h {
        let start = ((row * img.w + l) * 4) as usize;
        for p in img.bytes[start..start + (w * 4) as usize].chunks_exact(4) {
            bytes.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    image::save_buffer(&path, &bytes, w as u32, h as u32, image::ColorType::Rgba8).ok()?;
    Some(path)
}
pub fn load(path: &Path) -> Option<Pixels> {
    let img = image::open(path).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let mut bytes = img.into_raw();
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Some(Pixels {
        w: w as i32,
        h: h as i32,
        bytes,
    })
}
pub fn thumbnail(path: &Path) -> Option<Pixels> {
    let img = image::open(path)
        .ok()?
        .thumbnail(px(96) as u32, px(70) as u32)
        .into_rgba8();
    let (w, h) = img.dimensions();
    let mut bytes = img.into_raw();
    for p in bytes.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    Some(Pixels {
        w: w as i32,
        h: h as i32,
        bytes,
    })
}
pub fn save_as(path: &Path) {
    unsafe {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetSaveFileNameW, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let mut filename = vec![0u16; 32768];
        if let Some(name) = path.file_name() {
            for (i, c) in name
                .to_string_lossy()
                .encode_utf16()
                .take(32766)
                .enumerate()
            {
                filename[i] = c;
            }
        }
        let video = path.extension().is_some_and(|e| e == "mp4");
        let filter = if video {
            wide("MP4 video\0*.mp4\0")
        } else {
            wide(if ui::english() {
                "PNG image\0*.png\0"
            } else {
                "PNG görüntüsü\0*.png\0"
            })
        };
        let ext = wide(if video { "mp4" } else { "png" });
        let title = ui::wide("Ekran alıntısını farklı kaydet");
        let mut dlg = zeroed::<OPENFILENAMEW>();
        dlg.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrFile = filename.as_mut_ptr();
        dlg.nMaxFile = filename.len() as u32;
        dlg.lpstrDefExt = ext.as_ptr();
        dlg.lpstrTitle = title.as_ptr();
        dlg.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
        if GetSaveFileNameW(&mut dlg) != 0 {
            let dest = PathBuf::from(from_wide(&filename));
            if dest != path {
                let _ = std::fs::copy(path, dest);
            }
        }
    }
}
pub fn glass(x: i32, y: i32, w: i32, h: i32) -> Option<Pixels> {
    let screen = capture()?;
    let x = px(x).clamp(0, screen.w - 1);
    let y = px(y).clamp(0, screen.h - 1);
    let w = px(w).min(screen.w - x);
    let h = px(h).min(screen.h - y);
    if w < 1 || h < 1 {
        return None;
    }
    let mut cropped = image::RgbaImage::new(w as u32, h as u32);
    for row in 0..h {
        let start = (((y + row) * screen.w + x) * 4) as usize;
        let dst = (row * w * 4) as usize;
        cropped.as_mut()[dst..dst + (w * 4) as usize]
            .copy_from_slice(&screen.bytes[start..start + (w * 4) as usize]);
    }
    let small = image::imageops::resize(
        &cropped,
        (w / 8).max(1) as u32,
        (h / 8).max(1) as u32,
        image::imageops::FilterType::Triangle,
    );
    let blur = image::imageops::blur(&small, 3.0);
    let mut img = image::imageops::resize(
        &blur,
        w as u32,
        h as u32,
        image::imageops::FilterType::Triangle,
    );
    for p in img.pixels_mut() {
        for (i, tint) in [59u16, 46, 39].iter().enumerate() {
            p[i] = ((p[i] as u16 * 48 + *tint * 52) / 100) as u8;
        }
        p[3] = 255;
    }
    Some(Pixels {
        w,
        h,
        bytes: img.into_raw(),
    })
}
pub fn wallpaper_blur(source: &Pixels) -> Option<Pixels> {
    let img = image::RgbaImage::from_raw(source.w as u32, source.h as u32, source.bytes.clone())?;
    let small = image::imageops::resize(&img, 240, 135, image::imageops::FilterType::Triangle);
    let mut blurred = image::imageops::blur(&small, 3.5);
    for p in blurred.pixels_mut() {
        for c in &mut p.0[..3] {
            *c = ((*c as u16 * 86 + 22 * 14) / 100) as u8;
        }
        p[3] = 255;
    }
    Some(Pixels {
        w: 240,
        h: 135,
        bytes: blurred.into_raw(),
    })
}

pub fn fit_wall(source: &Pixels, w: i32, h: i32) -> Option<Pixels> {
    let img = image::RgbaImage::from_raw(source.w as u32, source.h as u32, source.bytes.clone())?;
    let fitted = image::imageops::resize(
        &img,
        w as u32,
        h as u32,
        image::imageops::FilterType::Triangle,
    );
    Some(Pixels {
        w,
        h,
        bytes: fitted.into_raw(),
    })
}
pub fn crop_wall(source: &Pixels, x: i32, y: i32, w: i32, h: i32) -> Option<Pixels> {
    let (x, y, w, h) = (px(x), px(y), px(w), px(h));
    if x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > source.w || y + h > source.h {
        return None;
    }
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * source.w + x) * 4) as usize;
        bytes.extend_from_slice(&source.bytes[start..start + (w * 4) as usize]);
    }
    Some(Pixels { w, h, bytes })
}

pub fn wallpaper_blur_with(source: &Pixels, radius: i32) -> Option<Pixels> {
    let (w, h) = (240usize, 135usize);
    let img = image::RgbaImage::from_raw(source.w as u32, source.h as u32, source.bytes.clone())?;
    let small = if source.w == w as i32 && source.h == h as i32 {
        img
    } else {
        image::imageops::resize(
            &img,
            w as u32,
            h as u32,
            image::imageops::FilterType::Triangle,
        )
    };
    let mut data = small.into_raw();
    let rad = radius.clamp(1, 8) as usize;
    let mut tmp = vec![0u8; data.len()];
    // Three separable box passes approximate a Gaussian at thumbnail resolution.
    for _ in 0..3 {
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 3];
                let l = x.saturating_sub(rad);
                let r = (x + rad + 1).min(w);
                for xx in l..r {
                    let i = (y * w + xx) * 4;
                    for k in 0..3 {
                        sum[k] += data[i + k] as u32;
                    }
                }
                let i = (y * w + x) * 4;
                for k in 0..3 {
                    tmp[i + k] = (sum[k] / (r - l) as u32) as u8;
                }
                tmp[i + 3] = 255;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 3];
                let t = y.saturating_sub(rad);
                let b = (y + rad + 1).min(h);
                for yy in t..b {
                    let i = (yy * w + x) * 4;
                    for k in 0..3 {
                        sum[k] += tmp[i + k] as u32;
                    }
                }
                let i = (y * w + x) * 4;
                for k in 0..3 {
                    data[i + k] = (sum[k] / (b - t) as u32) as u8;
                }
                data[i + 3] = 255;
            }
        }
    }
    Some(Pixels {
        w: w as i32,
        h: h as i32,
        bytes: data,
    })
}
pub fn capture_small() -> Option<Pixels> {
    unsafe {
        let (w, h) = (240, 135);
        let mut dst = Surface::new(w, h)?;
        let dc = GetDC(null_mut());
        if dc.is_null() {
            return None;
        }
        SetStretchBltMode(dst.dc, HALFTONE);
        let ok = StretchBlt(
            dst.dc,
            0,
            0,
            w,
            h,
            dc,
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(null_mut(), dc);
        if ok == 0 {
            return None;
        }
        let mut bytes = dst.bytes().to_vec();
        for p in bytes.chunks_exact_mut(4) {
            p[3] = 255;
        }
        Some(Pixels { w, h, bytes })
    }
}
