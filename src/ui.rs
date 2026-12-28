use super::{en, es};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    sync::atomic::{AtomicU8, Ordering},
};
/// The texts in the source are Turkish; each other language has its own file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Turkish,
    English,
    Spanish,
}
impl Language {
    pub fn next(self) -> Self {
        match self {
            Self::Turkish => Self::English,
            Self::English => Self::Spanish,
            Self::Spanish => Self::Turkish,
        }
    }
    /// Label of the language setting, always in the language itself.
    pub fn title(self) -> &'static str {
        match self {
            Self::Turkish => "Dil · Türkçe",
            Self::English => "Language · English",
            Self::Spanish => "Idioma · Español",
        }
    }
}
static LANGUAGE: AtomicU8 = AtomicU8::new(Language::English as u8);
pub fn set_language(value: Language) {
    LANGUAGE.store(value as u8, Ordering::Relaxed);
}
const MONTHS: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];
pub fn wide(s: &str) -> Vec<u16> {
    super::wide(&tr(s))
}
pub fn tr(s: &str) -> Cow<'_, str> {
    match LANGUAGE.load(Ordering::Relaxed) {
        v if v == Language::Turkish as u8 => Cow::Borrowed(s),
        v if v == Language::Spanish as u8 => translate(s, es::word, es::PARTS, es::WINDOWS),
        _ => translate(s, en::word, en::PARTS, en::WINDOWS),
    }
}
fn translate<'a>(
    s: &'a str,
    word: fn(&str) -> Option<&'static str>,
    parts: &[(&str, &str)],
    windows: &str,
) -> Cow<'a, str> {
    if let Some(translated) = word(s) {
        return Cow::Borrowed(translated);
    }
    let mut out = s.to_string();
    for (a, b) in parts {
        out = out.replace(a, b);
    }
    for month in MONTHS {
        if let Some(rest) = out.strip_prefix(month) {
            if rest.starts_with(' ') {
                out = format!("{}{rest}", word(month).unwrap_or(month));
                break;
            }
        }
    }
    if let Some(n) = out.strip_suffix(" pencere") {
        if n.parse::<usize>().is_ok() {
            out = format!("{n} {windows}");
        }
    }
    if out == s {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Every text with letters that only Turkish has must be translated, and a text translated
    /// into one language must be in the others too.
    #[test]
    fn nothing_stays_in_turkish() {
        let sources = [
            include_str!("audio.rs"),
            include_str!("calendar.rs"),
            include_str!("desktop_menu.rs"),
            include_str!("main.rs"),
            include_str!("manager_view.rs"),
            include_str!("platform.rs"),
            include_str!("recording.rs"),
            include_str!("settings_view.rs"),
            include_str!("snipping.rs"),
            include_str!("switcher.rs"),
            include_str!("weather.rs"),
            include_str!("widget.rs"),
        ];
        let is_turkish = |s: &str| s.contains(['ğ', 'ı', 'ş', 'Ğ', 'İ', 'Ş']);
        for line in sources.iter().flat_map(|source| source.lines()) {
            // The search tests compare Turkish letters on purpose.
            if line.contains("assert") {
                continue;
            }
            for text in line.split('"').skip(1).step_by(2) {
                assert_eq!(en::word(text).is_some(), es::word(text).is_some(), "{text}");
                for (word, parts) in [
                    (en::word as fn(&str) -> _, en::PARTS),
                    (es::word, es::PARTS),
                ] {
                    let done = translate(text, word, parts, "");
                    assert!(!is_turkish(&done), "{text} -> {done}");
                }
            }
        }
    }
    #[test]
    fn texts_with_data() {
        let en = |s| translate(s, en::word, en::PARTS, en::WINDOWS).into_owned();
        let es = |s| translate(s, es::word, es::PARTS, es::WINDOWS).into_owned();
        assert_eq!(en("Mayıs 2026"), "May 2026");
        assert_eq!(es("Mayıs 2026"), "Mayo 2026");
        assert_eq!(en("3 pencere"), "3 windows");
        assert_eq!(es("3 pencere"), "3 ventanas");
        assert_eq!(en("1.5 MB/sn"), "1.5 MB/s");
        assert_eq!(es("Bellek  %40"), "Memoria  %40");
        assert_eq!(en("Firefox"), "Firefox");
    }
}
