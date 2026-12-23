use super::*;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    LiquidGlass,
    MatMinimal,
}
#[derive(Clone)]
pub struct Theme {
    pub profile: Profile,
    pub quick_flip_ms: u64,
    pub surface: u32,
    pub text: u32,
    pub accent: u32,
    pub border: u32,
    pub opacity: u32,
    pub radius: i32,
    pub shadow: i32,
    pub blur: i32,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            profile: Profile::LiquidGlass,
            quick_flip_ms: 120,
            surface: 0x272b34,
            text: 0xf4f5f7,
            accent: 0x6198e5,
            border: 0x79818e,
            opacity: 76,
            radius: 14,
            shadow: 12,
            blur: 3,
        }
    }
}
impl Theme {
    pub fn load() -> Self {
        let mut t = Self::default();
        let paths = [
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.join("theme.toml"))),
            Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("theme.toml")),
        ];
        let Some(data) = paths
            .into_iter()
            .flatten()
            .find_map(|p| std::fs::read_to_string(p).ok())
        else {
            return t;
        };
        let mut section = String::new();
        let mut values = std::collections::HashMap::new();
        for line in data.lines() {
            let line = line
                .trim_start_matches('\u{feff}')
                .split('#')
                .next()
                .unwrap_or("")
                .trim();
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
            } else if let Some((k, v)) = line.split_once('=') {
                values.insert(
                    (section.clone(), k.trim().to_string()),
                    v.trim().trim_matches('"').to_string(),
                );
            }
        }
        let get = |section: &str, key: &str| {
            values
                .get(&(section.to_string(), key.to_string()))
                .map(String::as_str)
        };
        if get("switcher", "profile") == Some("mat_minimal") {
            t.profile = Profile::MatMinimal;
        }
        if let Some(v) = get("switcher", "quick_flip_ms").and_then(|s| s.parse::<u64>().ok()) {
            t.quick_flip_ms = v.clamp(50, 500);
        }
        if t.profile == Profile::MatMinimal {
            t.surface = 0x181a1e;
            t.opacity = 100;
            t.blur = 0;
            t.border = 0x777b83;
            t.shadow = 0;
        }
        let sec = if t.profile == Profile::LiquidGlass {
            "liquid_glass"
        } else {
            "mat_minimal"
        };
        for (key, dst) in [
            ("surface", &mut t.surface),
            ("text", &mut t.text),
            ("accent", &mut t.accent),
            ("border", &mut t.border),
        ] {
            if let Some(n) =
                get(sec, key).and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok())
            {
                *dst = n & 0xffffff;
            }
        }
        if let Some(v) = get(sec, "opacity").and_then(|v| v.parse::<u32>().ok()) {
            t.opacity = v.clamp(50, 100);
        }
        if t.profile == Profile::MatMinimal {
            t.opacity = 100;
            t.blur = 0;
        }
        if let Some(v) = get(sec, "radius").and_then(|v| v.parse::<i32>().ok()) {
            t.radius = v.clamp(4, 24);
        }
        if let Some(v) = get(sec, "shadow").and_then(|v| v.parse::<i32>().ok()) {
            t.shadow = v.clamp(0, 24);
        }
        if t.profile == Profile::LiquidGlass {
            if let Some(v) = get(sec, "blur").and_then(|v| v.parse::<i32>().ok()) {
                t.blur = v.clamp(1, 8);
            }
        }
        t
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_safe() {
        let t = Theme::default();
        assert!((50..=500).contains(&t.quick_flip_ms));
    }
}
