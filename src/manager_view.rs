use super::*;
pub const ROW: i32 = 27;
pub const TOP: i32 = 119;
pub const TABS: [&str; 5] = [
    "İşlemler",
    "Performans",
    "Ayrıntılar",
    "Başlangıç",
    "Hizmetler",
];
#[derive(Clone)]
pub struct Row {
    pub name: String,
    pub pid: u32,
    pub memory: usize,
    pub cpu: f64,
    pub io: f64,
    pub group: Option<String>,
    pub count: usize,
    pub child: bool,
    pub app: bool,
    pub header: bool,
}
pub struct View {
    pub tab: usize,
    pub sort: usize,
    pub descending: bool,
    pub expanded: std::collections::HashSet<String>,
    pub selected: usize,
    pub scroll: usize,
    pub extras: Vec<(String, String)>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            tab: 0,
            sort: 2,
            descending: true,
            expanded: Default::default(),
            selected: 0,
            scroll: 0,
            extras: Vec::new(),
        }
    }
}
impl View {
    pub fn set_tab(&mut self, tab: usize) {
        self.tab = tab;
        self.scroll = 0;
        self.selected = 0;
        self.extras = match tab {
            3 => startup(),
            4 => services(),
            _ => Vec::new(),
        };
    }

    pub fn rows(
        &self,
        entries: &[processes::Entry],
        tasks: &[tasks::Task],
        query: &str,
    ) -> Vec<Row> {
        let q = query.to_lowercase();
        let mut rows = Vec::<Row>::new();
        for e in entries {
            if !e.name.to_lowercase().contains(&q) && !e.pid.to_string().contains(&q) {
                continue;
            }
            let app = tasks.iter().any(|t| t.pid == e.pid);
            let key = e.name.to_lowercase();
            if self.tab == 0 {
                if let Some(g) = rows.iter_mut().find(|g| g.group.as_ref() == Some(&key)) {
                    g.count += 1;
                    g.memory = g.memory.saturating_add(e.memory);
                    g.cpu += e.cpu;
                    g.io += e.io;
                    g.app |= app;
                    continue;
                }
            }
            rows.push(Row {
                name: e.name.clone(),
                pid: e.pid,
                memory: e.memory,
                cpu: e.cpu,
                io: e.io,
                group: if self.tab == 0 { Some(key) } else { None },
                count: 1,
                child: false,
                app,
                header: false,
            });
        }
        rows.sort_by(|a, b| {
            let order = match self.sort {
                1 => a.cpu.total_cmp(&b.cpu),
                2 => a.memory.cmp(&b.memory),
                3 => a.io.total_cmp(&b.io),
                4 => a.pid.cmp(&b.pid),
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            let order = if self.descending {
                order.reverse()
            } else {
                order
            };
            if self.tab == 0 {
                b.app.cmp(&a.app).then(order)
            } else {
                order
            }
        });
        let mut out = Vec::new();
        let mut last = None;
        for row in rows {
            if self.tab == 0 && last != Some(row.app) {
                last = Some(row.app);
                let count = rows_count(entries, tasks, &q, row.app);
                out.push(Row {
                    name: if row.app {
                        format!("Uygulamalar ({count})")
                    } else {
                        format!("Arka plan işlemleri ({count})")
                    },
                    pid: 0,
                    memory: 0,
                    cpu: 0.0,
                    io: 0.0,
                    group: None,
                    count: 0,
                    child: false,
                    app: row.app,
                    header: true,
                });
            }
            let expanded = row
                .group
                .as_ref()
                .is_some_and(|k| self.expanded.contains(k))
                && row.count > 1;
            let key = row.group.clone();
            out.push(row);
            if expanded {
                for e in entries
                    .iter()
                    .filter(|e| Some(e.name.to_lowercase()) == key)
                {
                    out.push(Row {
                        name: e.name.clone(),
                        pid: e.pid,
                        memory: e.memory,
                        cpu: e.cpu,
                        io: e.io,
                        group: None,
                        count: 1,
                        child: true,
                        app: tasks.iter().any(|t| t.pid == e.pid),
                        header: false,
                    });
                }
            }
        }
        out
    }
    pub fn columns(w: i32) -> [i32; 7] {
        let name = (w * 35 / 100).max(170);
        let unit = ((w - name - 24) / 6).max(52);
        [
            12,
            name,
            name + unit,
            name + unit * 2,
            name + unit * 3,
            name + unit * 4,
            name + unit * 5,
        ]
    }
    pub fn capacity(h: i32) -> usize {
        ((h - TOP - 43) / ROW).max(1) as usize
    }
    pub fn paint(
        &self,
        c: &mut Surface,
        cache: &mut icons::Cache,
        w: i32,
        h: i32,
        entries: &[processes::Entry],
        tasks: &[tasks::Task],
        query: &str,
        metrics: &metrics::Metrics,
    ) {
        c.fill(r(0, 0, w, h), 0xf7f8fb);
        c.text(r(16, 5, w - 70, 32), "Görev Yöneticisi", 19, 600, INK);
        c.glyph(r(w - 40, 6, 30, 30), "\u{e8bb}", 14, INK);
        for (i, label) in TABS.iter().enumerate() {
            let x = 12 + i as i32 * 120;
            c.round(
                r(x, 42, 116, 31),
                15,
                if self.tab == i { 0xcfe3ff } else { 0xe3e9f2 },
            );
            c.center(
                r(x, 42, 116, 31),
                label,
                13,
                if self.tab == i { 600 } else { 400 },
                INK,
            );
        }
        if self.tab == 1 {
            let gw = (w - 48) / 2;
            for (i, (label, val, col)) in [
                ("CPU", metrics.cpu, BLUE),
                ("Bellek", metrics.ram, 0x4085cf),
            ]
            .iter()
            .enumerate()
            {
                let x = 16 + i as i32 * (gw + 16);
                c.text(r(x, 95, gw, 30), &format!("{label}  {val}%"), 18, 600, INK);
                metrics::graph(
                    c,
                    r(x, 136, gw, 250),
                    metrics
                        .history
                        .iter()
                        .map(|v| if i == 0 { v.0 } else { v.1 }),
                    *col,
                );
            }
            return;
        }
        if self.tab >= 3 {
            c.text(
                r(18, 90, w - 36, 30),
                if self.tab == 3 {
                    "Başlangıç uygulamaları"
                } else {
                    "Windows hizmetleri"
                },
                16,
                600,
                INK,
            );
            let list = &self.extras;
            for (i, (name, detail)) in list
                .iter()
                .skip(self.scroll)
                .take(Self::capacity(h))
                .enumerate()
            {
                let y = TOP + i as i32 * ROW;
                c.fill(
                    r(16, y, w - 32, ROW - 1),
                    if i % 2 == 0 { 0xe7f0ff } else { WHITE },
                );
                c.text(r(25, y, w / 2 - 30, ROW), name, 13, 400, INK);
                c.text(r(w / 2, y, w / 2 - 30, ROW), detail, 12, 400, SUB);
            }
            return;
        }
        let cols = Self::columns(w);
        c.text(
            r(16, 78, w - 150, 23),
            if query.is_empty() {
                "İşlemlerde ara…"
            } else {
                query
            },
            13,
            400,
            SUB,
        );
        let labels = ["Ad", "CPU", "Bellek", "G/Ç", "PID", "GPU", "Ağ"];
        for (i, label) in labels.iter().enumerate() {
            let x = cols[i];
            let end = if i < 6 { cols[i + 1] } else { w - 12 };
            let title = if i == 1 {
                format!("CPU  %{}", metrics.cpu)
            } else if i == 2 {
                format!("Bellek  %{}", metrics.ram)
            } else {
                label.to_string()
            };
            c.text(r(x + 5, 99, end - x - 8, 20), &title, 12, 600, SUB);
            c.fill(r(x, 99, 1, h - 140), 0xd9dfe9);
        }
        let rows = self.rows(entries, tasks, query);
        for (i, row) in rows
            .iter()
            .enumerate()
            .skip(self.scroll)
            .take(Self::capacity(h))
        {
            let y = TOP + (i - self.scroll) as i32 * ROW;
            if row.header {
                c.text(r(18, y, w - 36, ROW), &row.name, 14, 600, BLUE);
                continue;
            }
            let selected = i == self.selected;
            c.fill(
                r(12, y, w - 24, ROW - 1),
                if selected {
                    0xc3dcfa
                } else if i % 2 == 0 {
                    WHITE
                } else {
                    0xf0f3f8
                },
            );
            let _prefix = if row.child {
                "    "
            } else if row.count > 1 {
                if row
                    .group
                    .as_ref()
                    .is_some_and(|k| self.expanded.contains(k))
                {
                    "⌄  "
                } else {
                    "›  "
                }
            } else {
                "   "
            };
            let _name = if row.count > 1 {
                format!("{_prefix}{} ({})", row.name, row.count)
            } else {
                format!("{_prefix}{}", row.name)
            };
            if let Some(t) = tasks.iter().find(|t| t.pid == row.pid) {
                cache.draw(c, r(35, y + 3, 22, 21), 16, &t.icon, &t.title);
            } else {
                c.glyph(r(35, y + 3, 22, 21), "\u{e7b8}", 14, SUB);
            }
            if row.count > 1 {
                c.glyph(
                    r(15, y, 18, ROW),
                    if row
                        .group
                        .as_ref()
                        .is_some_and(|k| self.expanded.contains(k))
                    {
                        "\u{e70d}"
                    } else {
                        "\u{e76c}"
                    },
                    11,
                    SUB,
                );
            }
            let display = if row.count > 1 {
                format!("{} ({})", row.name, row.count)
            } else {
                row.name.clone()
            };
            c.text(r(62, y, cols[1] - 68, ROW), &display, 13, 500, INK);
            for (col, val, intensity) in [
                (
                    1,
                    if row.cpu < 0.1 {
                        "%0".into()
                    } else {
                        format!("%{:.1}", row.cpu)
                    },
                    (row.cpu * 3.0).min(100.0),
                ),
                (
                    2,
                    format!("{} MB", row.memory / 1_048_576),
                    (row.memory as f64 / 1_048_576.0 / 8.0).min(100.0),
                ),
                (3, format!("{:.1} MB/sn", row.io), (row.io * 5.0).min(100.0)),
            ] {
                let x = cols[col];
                let width = cols[col + 1] - x;
                let a = if intensity < 0.1 {
                    8
                } else {
                    20 + intensity as u32 * 65 / 100
                };
                let color = blend(0xf3f8ff, 0x3284e8, a);
                c.fill(
                    r(x + 1, y, width - 1, ROW - 1),
                    if selected {
                        blend(color, 0x8bbcf8, 35)
                    } else {
                        color
                    },
                );
                c.text(r(x + 4, y, width - 9, ROW), &val, 12, 400, INK);
            }
            c.text(
                r(cols[4] + 4, y, cols[5] - cols[4] - 8, ROW),
                &if row.count > 1 {
                    "—".into()
                } else {
                    row.pid.to_string()
                },
                12,
                400,
                SUB,
            );
            c.text(
                r(cols[5] + 4, y, cols[6] - cols[5] - 8, ROW),
                "—",
                12,
                400,
                SUB,
            );
            c.text(r(cols[6] + 4, y, w - cols[6] - 16, ROW), "—", 12, 400, SUB);
        }
        if rows.len() > Self::capacity(h) {
            let track = h - 43 - TOP;
            let thumb = (track * Self::capacity(h) as i32 / rows.len() as i32).max(20);
            let max = rows.len().saturating_sub(Self::capacity(h)).max(1);
            let pos = (track - thumb) * self.scroll.min(max) as i32 / max as i32;
            c.fill(r(w - 10, TOP, 7, track), 0xe2e7ef);
            c.fill(r(w - 10, TOP + pos, 7, thumb), 0x9ba9bc);
        }
        c.round(r(w - 158, h - 36, 144, 28), 14, BLUE);
        c.center(
            r(w - 158, h - 36, 144, 28),
            "Görevi sonlandır",
            13,
            600,
            WHITE,
        );
    }
}
fn rows_count(entries: &[processes::Entry], tasks: &[tasks::Task], q: &str, app: bool) -> usize {
    entries
        .iter()
        .filter(|e| {
            (e.name.to_lowercase().contains(q) || e.pid.to_string().contains(q))
                && tasks.iter().any(|t| t.pid == e.pid) == app
        })
        .count()
}
fn blend(a: u32, b: u32, n: u32) -> u32 {
    let mut c = 0;
    for shift in [0, 8, 16] {
        c |= ((((a >> shift) & 255) * (100 - n) + ((b >> shift) & 255) * n) / 100) << shift;
    }
    c
}
fn startup() -> Vec<(String, String)> {
    use winreg::{enums::*, RegKey};
    let mut out = vec![];
    for root in [
        RegKey::predef(HKEY_CURRENT_USER),
        RegKey::predef(HKEY_LOCAL_MACHINE),
    ] {
        if let Ok(key) = root.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run") {
            for name in key.enum_values().flatten().map(|(name, _)| name) {
                let value = key.get_value::<String, _>(&name).unwrap_or_default();
                out.push((name, value));
            }
        }
    }
    out.sort();
    out
}
fn services() -> Vec<(String, String)> {
    use winreg::{enums::*, RegKey};
    let mut out = vec![];
    if let Ok(root) =
        RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SYSTEM\CurrentControlSet\Services")
    {
        for name in root.enum_keys().flatten() {
            if let Ok(k) = root.open_subkey(&name) {
                let display = k
                    .get_value::<String, _>("DisplayName")
                    .unwrap_or_else(|_| name.clone());
                let start = k.get_value::<u32, _>("Start").unwrap_or(3);
                out.push((
                    if display.starts_with('@') {
                        name.clone()
                    } else {
                        display
                    },
                    format!("{name} · başlangıç {start}"),
                ));
            }
        }
    }
    out.sort();
    out
}
