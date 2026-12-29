use super::*;
use chrono::{Datelike, Days, Local, NaiveDate};
const MONTHS: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];
pub struct Calendar {
    pub hwnd: isize,
    pub month: NaiveDate,
    pub selected: NaiveDate,
}
impl Calendar {
    pub fn new() -> Self {
        let today = Local::now().date_naive();
        Self {
            hwnd: 0,
            month: today.with_day(1).unwrap(),
            selected: today,
        }
    }
    pub fn open(&mut self) {
        let today = Local::now().date_naive();
        self.selected = today;
        self.month = today.with_day(1).unwrap();
    }
    pub fn shift(&mut self, d: i32) {
        let n = self.month.year() * 12 + self.month.month0() as i32 + d;
        if let Some(date) =
            NaiveDate::from_ymd_opt(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, 1)
        {
            self.month = date;
        }
    }
    pub fn day_at(&self, cell: i32) -> Option<NaiveDate> {
        if !(0..42).contains(&cell) {
            return None;
        }
        let day = self.month.weekday().num_days_from_monday() as i64;
        let offset = (day - clock::first_day()).rem_euclid(7);
        self.month
            .checked_add_signed(chrono::Duration::days(cell as i64 - offset))
    }
    pub fn paint(&self, c: &mut Surface, w: i32, h: i32) {
        c.fill(r(0, 0, w, h), 0xf2f4fa);
        c.text(
            r(18, 10, w - 90, 35),
            &format!(
                "{} {}",
                MONTHS[self.month.month0() as usize],
                self.month.year()
            ),
            19,
            600,
            INK,
        );
        c.round(r(w - 106, 12, 27, 28), 14, WHITE);
        c.glyph(r(w - 106, 12, 27, 28), "", 13, INK);
        for (x, g) in [(w - 72, "\u{e76b}"), (w - 38, "\u{e76c}")] {
            c.round(r(x, 12, 27, 28), 14, WHITE);
            c.glyph(r(x, 12, 27, 28), g, 13, INK);
        }
        let cell = (w - 28) / 7;
        let days = ["Pzt", "Sal", "Çar", "Per", "Cum", "Cmt", "Paz"];
        let first = clock::first_day() as usize;
        for (i, d) in days.iter().cycle().skip(first).take(7).enumerate() {
            c.center(r(14 + i as i32 * cell, 51, cell, 24), d, 12, 600, SUB);
        }
        let today = Local::now().date_naive();
        for i in 0..42 {
            if let Some(day) = self.day_at(i) {
                let x = 14 + i % 7 * cell;
                let y = 78 + i / 7 * 39;
                if day == self.selected {
                    c.round(r(x + 3, y + 2, cell - 6, 34), 17, BLUE);
                } else if day == today {
                    c.round(r(x + 3, y + 2, cell - 6, 34), 17, 0xc9dcf5);
                }
                c.center(
                    r(x, y, cell, 38),
                    &day.day().to_string(),
                    14,
                    if day == today { 600 } else { 400 },
                    if day == self.selected {
                        WHITE
                    } else if day.month() != self.month.month() {
                        0x9298a5
                    } else {
                        INK
                    },
                );
            }
        }
        c.fill(r(16, h - 43, w - 32, 1), 0xcdd3df);
        c.text(
            r(18, h - 39, w - 110, 32),
            &format!("Bugün · {}", clock::date()),
            13,
            500,
            SUB,
        );
        c.round(r(w - 78, h - 35, 62, 27), 14, WHITE);
        c.center(r(w - 78, h - 35, 62, 27), "Bugün", 12, 600, BLUE);
    }
    pub fn click(&mut self, x: i32, y: i32, w: i32, h: i32) {
        if y < 46 && x >= w - 76 {
            self.shift(if x < w - 40 { -1 } else { 1 });
        } else if y >= h - 42 {
            let today = Local::now().date_naive();
            self.selected = today;
            self.month = today.with_day(1).unwrap();
        } else if y >= 78 && y < 312 && x >= 14 {
            let cell = (w - 28) / 7;
            let col = (x - 14) / cell;
            if col < 7 {
                if let Some(day) = self.day_at((y - 78) / 39 * 7 + col) {
                    self.selected = day;
                    self.month = day.with_day(1).unwrap();
                }
            }
        }
    }
}
