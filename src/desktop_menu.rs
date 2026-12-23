use super::*;

#[derive(Default)]
pub struct DesktopMenu {
    pub hwnd: isize,
    pub x: i32,
    pub y: i32,
    pub slider: u8,
    pub hover: i32,
}
pub const WIDTH: i32 = 330;
pub const HEIGHT: i32 = 468;
pub fn draw(c: &mut Surface, a: &App) {
    c.round(r(0, 0, WIDTH, HEIGHT), 22, 0xb5c2d4);
    c.round(r(1, 1, WIDTH - 2, HEIGHT - 2), 21, 0xf3f6fb);
    c.text(r(20, 12, 260, 26), "Masaüstü", 17, 600, INK);
    let rows = [
        ("Yenile", "\u{e72c}"),
        ("Yeni klasör", "\u{e8b7}"),
        ("Kişiselleştir", "\u{e771}"),
        ("Diğer seçenekler", "\u{e712}"),
    ];
    for (i, (label, glyph)) in rows.iter().enumerate() {
        let y = 44 + i as i32 * 42;
        c.round(
            r(12, y, WIDTH - 24, 38),
            12,
            if a.desktop_menu.hover == i as i32 {
                0xdce9fb
            } else {
                0xffffff
            },
        );
        c.round(r(19, y + 4, 32, 30), 9, 0xdce9fb);
        c.glyph(r(20, y + 4, 30, 30), glyph, 18, 0x315a9c);
        c.text(r(61, y + 4, 245, 30), label, 14, 500, INK);
    }
    c.fill(r(18, 218, WIDTH - 36, 1), 0xd3dce9);
    c.text(r(20, 226, 260, 25), "Hava efektleri", 15, 600, INK);
    for (i, label) in ["Oto", "Kar", "Yaprak", "Yağmur", "Kapalı"]
        .iter()
        .enumerate()
    {
        let mode = [1, 2, 3, 4, 0][i];
        let x = 12 + i as i32 * 61;
        c.round(
            r(x, 254, 58, 28),
            10,
            if a.effects.mode == mode {
                0x3167cd
            } else {
                0xffffff
            },
        );
        c.center(
            r(x, 254, 58, 28),
            label,
            11,
            500,
            if a.effects.mode == mode { WHITE } else { INK },
        );
    }
    for (i, (label, value)) in [("Hız", a.effects.speed), ("Yoğunluk", a.effects.density)]
        .iter()
        .enumerate()
    {
        let y = 290 + i as i32 * 60;
        c.text(r(20, y, 180, 22), label, 13, 600, INK);
        c.text(r(270, y, 44, 22), &format!("{}%", value), 12, 400, SUB);
        c.round(r(22, y + 29, WIDTH - 44, 7), 4, 0xc9d5e5);
        let width = (WIDTH - 44) * (*value as i32) / 100;
        if width > 0 {
            c.round(r(22, y + 29, width, 7), 4, 0x3167cd);
        }
        c.round(r(15 + width, y + 22, 21, 21), 11, 0x3167cd);
        c.round(r(20 + width, y + 27, 11, 11), 6, WHITE);
    }
    c.round(r(12, 414, WIDTH - 24, 40), 12, 0xffffff);
    c.glyph(r(20, 419, 30, 30), "\u{e713}", 18, 0x315a9c);
    c.text(r(61, 419, 245, 30), "Hava ayarları", 14, 500, INK);
}
pub fn slider(x: i32) -> u8 {
    ((x - 22) * 100 / (WIDTH - 44)).clamp(0, 100) as u8
}
