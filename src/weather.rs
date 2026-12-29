use super::*;
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::{
    os::windows::process::CommandExt,
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Reading {
    date: String,
    temp: i32,
    code: u32,
    city: String,
}
pub struct Weather {
    reading: Option<Reading>,
    /// Whether there is a city. Without one, nothing is requested.
    chosen: bool,
    rx: Receiver<(u64, Option<Reading>)>,
    tx: Sender<(u64, Option<Reading>)>,
    generation: u64,
    pending: bool,
    next: Instant,
}
impl Weather {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let chosen = !Self::city().is_empty();
        let reading = std::fs::read(platform::local().join("RustShell/weather.json"))
            .ok()
            .filter(|_| chosen)
            .and_then(|v| serde_json::from_slice(&v).ok());
        Self {
            reading,
            chosen,
            rx,
            tx,
            generation: 0,
            pending: false,
            next: Instant::now(),
        }
    }
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        if let Ok((generation, result)) = self.rx.try_recv() {
            if generation != self.generation {
                return false;
            }
            self.pending = false;
            if let Some(reading) = result {
                let path = platform::local().join("RustShell/weather.json");
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Ok(data) = serde_json::to_vec(&reading) {
                    let _ = std::fs::write(path, data);
                }
                self.reading = Some(reading);
                changed = true;
                self.next = Instant::now() + Duration::from_secs(600);
            } else {
                self.next = Instant::now() + Duration::from_secs(1800);
            }
        }
        let today = Local::now().date_naive();
        if self.chosen && !self.pending && Instant::now() >= self.next {
            self.pending = true;
            let tx = self.tx.clone();
            let generation = self.generation;
            std::thread::spawn(move || {
                let _ = tx.send((generation, fetch(today)));
            });
            changed = true;
        }
        changed
    }
    pub fn city() -> String {
        std::fs::read_to_string(platform::local().join("RustShell/weather-city.txt"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
    pub fn set_city(&mut self, city: &str) -> std::io::Result<()> {
        let dir = platform::local().join("RustShell");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("weather-city.txt"), city.trim())?;
        let _ = std::fs::remove_file(dir.join("weather.json"));
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.reading = None;
        self.chosen = !city.trim().is_empty();
        self.next = Instant::now();
        Ok(())
    }
    pub fn code(&self) -> Option<u32> {
        self.reading
            .as_ref()
            .filter(|v| v.date == Local::now().date_naive().to_string())
            .map(|v| v.code)
    }
    pub fn label(&self) -> (String, String, &'static str) {
        if let Some(v) = &self.reading {
            let (desc, icon) = condition(v.code);
            let fresh = v.date == Local::now().date_naive().to_string();
            (
                format!("{}°C", v.temp),
                if fresh {
                    desc.into()
                } else {
                    format!("{desc} · eski")
                },
                icon,
            )
        } else {
            (
                "Hava durumu".into(),
                if !self.chosen {
                    "Şehir seçin"
                } else if self.pending {
                    "Yükleniyor…"
                } else {
                    "Çevrimdışı"
                }
                .into(),
                "\u{e753}",
            )
        }
    }
}
fn fetch(today: NaiveDate) -> Option<Reading> {
    let city = std::fs::read_to_string(platform::local().join("RustShell/weather-city.txt"))
        .unwrap_or_default();
    let encoded: String = city
        .trim()
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let url = format!("https://wttr.in/{encoded}?format=j1");
    let output = Command::new(platform::system("curl.exe"))
        .args([
            "--silent",
            "--show-error",
            "--fail",
            "--max-time",
            "15",
            &url,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let current = json.get("current_condition")?.get(0)?;
    let temp = current.get("temp_C")?.as_str()?.parse().ok()?;
    let code = current.get("weatherCode")?.as_str()?.parse().ok()?;
    let city = json
        .pointer("/nearest_area/0/areaName/0/value")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Some(Reading {
        date: today.to_string(),
        temp,
        code,
        city,
    })
}
fn condition(code: u32) -> (&'static str, &'static str) {
    match code {
        113 => ("Güneşli", "\u{e706}"),
        116 | 119 | 122 => ("Bulutlu", "\u{e9bd}"),
        143 | 248 | 260 => ("Sisli", "\u{e9bd}"),
        200 | 386 | 389 | 392 | 395 => ("Fırtınalı", "\u{e945}"),
        179 | 182 | 185 | 227 | 230 | 281 | 284 | 311 | 314 | 320 | 323 | 326 | 329 | 332 | 335
        | 338 | 350 | 362 | 365 | 368 | 371 | 374 | 377 => ("Karlı", "\u{e9bd}"),
        _ => ("Yağmurlu", "\u{e9bd}"),
    }
}
