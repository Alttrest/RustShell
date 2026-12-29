//! The clock of the taskbar: whether it shows, with seconds or not, and dates and times written with
//! the formats the user has chosen in the system. The choices are where Windows keeps them.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Globalization::{
    GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, DATE_SHORTDATE, LOCALE_IFIRSTDAYOFWEEK,
    TIME_NOSECONDS,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

static SHOWN: AtomicBool = AtomicBool::new(true);
static SECONDS: AtomicBool = AtomicBool::new(false);

/// Reads the choices again: at the start and when a setting of the system changes.
pub fn refresh() {
    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    let read = |name: &str| unsafe {
        let (mut value, mut size) = (0u32, 4u32);
        let status = RegGetValueW(
            HKEY_CURRENT_USER,
            ui::wide(KEY).as_ptr(),
            ui::wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        );
        (status == 0).then_some(value)
    };
    SHOWN.store(
        read("ShowSystrayDateTimeValueName") != Some(0),
        Ordering::Relaxed,
    );
    SECONDS.store(
        read("ShowSecondsInSystemClock").is_some_and(|value| value != 0),
        Ordering::Relaxed,
    );
}
pub fn is_shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}
pub fn has_seconds() -> bool {
    SECONDS.load(Ordering::Relaxed)
}
fn text(write: impl Fn(*mut u16, i32) -> i32) -> String {
    let mut text = [0u16; 128];
    let size = write(text.as_mut_ptr(), text.len() as i32);
    // It counts the final null.
    String::from_utf16_lossy(&text[..(size.max(1) - 1) as usize])
}
/// What time it is now.
pub fn time() -> String {
    let flags = if has_seconds() { 0 } else { TIME_NOSECONDS };
    text(|to, size| unsafe { GetTimeFormatEx(null(), flags, null(), null(), to, size) })
}
/// The date of today, the short one.
pub fn date() -> String {
    text(|to, size| unsafe {
        GetDateFormatEx(null(), DATE_SHORTDATE, null(), null(), to, size, null())
    })
}
/// The first day of the week, from Monday, which is zero.
pub fn first_day() -> i64 {
    let day = text(|to, size| unsafe { GetLocaleInfoEx(null(), LOCALE_IFIRSTDAYOFWEEK, to, size) });
    day.parse().unwrap_or(0).clamp(0, 6)
}
/// How much of the right end of the taskbar is taken by the clock and the strip that shows the
/// desktop, which stays when the clock is hidden.
pub fn space() -> i32 {
    const DESKTOP: i32 = 8;
    if is_shown() {
        space_for(&time())
    } else {
        DESKTOP
    }
}
fn space_for(time: &str) -> i32 {
    const LETTER: i32 = 7;
    (time.chars().count() as i32 * LETTER + 18).max(86)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_grows_with_the_text() {
        assert_eq!(space_for("14:40"), 86);
        assert_eq!(space_for("14:40:07"), 86);
        assert!(space_for("02:40:07 p. m.") > 110);
    }
}
