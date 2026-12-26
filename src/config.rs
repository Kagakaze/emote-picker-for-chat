use std::fs;
use std::path::{Path, PathBuf};

use crate::platform;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Single uppercase ASCII key (`"A"`..=`"Z"`, `"0"`..=`"9"`), `"Space"`, or `"F1"`..=`"F12"`.
    pub key: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            win: false,
            key: "E".to_string(),
        }
    }
}

impl Hotkey {
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(self.key.as_str());
        parts.join(" + ")
    }

    pub fn serialize(&self) -> String {
        self.display().replace(" + ", "+")
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let mut hk = Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key: String::new(),
        };

        for part in raw.split('+').map(str::trim).filter(|s| !s.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "alt" => hk.alt = true,
                "shift" => hk.shift = true,
                "win" | "super" | "meta" => hk.win = true,
                _ => {
                    hk.key = normalize_key_name(part)?;
                }
            }
        }

        if hk.key.is_empty() {
            None
        } else {
            Some(hk)
        }
    }

    pub fn to_vk(&self) -> Option<u32> {
        let k = self.key.as_str();
        if k.len() == 1 {
            let b = k.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                return Some(b as u32);
            }
        }
        match k {
            "Space" => Some(0x20),
            "F1" => Some(0x70),
            "F2" => Some(0x71),
            "F3" => Some(0x72),
            "F4" => Some(0x73),
            "F5" => Some(0x74),
            "F6" => Some(0x75),
            "F7" => Some(0x76),
            "F8" => Some(0x77),
            "F9" => Some(0x78),
            "F10" => Some(0x79),
            "F11" => Some(0x7A),
            "F12" => Some(0x7B),
            _ => None,
        }
    }
}

pub fn available_keys() -> Vec<String> {
    let mut keys = Vec::with_capacity(49);
    for c in 'A'..='Z' {
        keys.push(c.to_string());
    }
    for c in '0'..='9' {
        keys.push(c.to_string());
    }
    keys.push("Space".to_string());
    for n in 1..=12 {
        keys.push(format!("F{n}"));
    }
    keys
}

fn normalize_key_name(raw: &str) -> Option<String> {
    let upper = raw.to_ascii_uppercase();
    if upper.len() == 1 {
        let b = upper.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(upper);
        }
    }
    if upper == "SPACE" {
        return Some("Space".to_string());
    }
    if let Some(num) = upper.strip_prefix('F') {
        if let Ok(n) = num.parse::<u8>() {
            if (1..=12).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub media_dir: PathBuf,
    pub auto_paste: bool,
    pub hotkey: Hotkey,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            media_dir: platform::default_media_dir(),
            auto_paste: true,
            hotkey: Hotkey::default(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("react-picker").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        Self::from_json(&contents)
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let path = Self::config_path()
            .ok_or_else(|| "Unable to determine the configuration directory".to_string())?;
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Unable to create config directory: {e}"))?;
        }
        fs::write(path, self.to_json())
            .map_err(|e| format!("Unable to write config.json: {e}"))
    }

    pub fn to_json(&self) -> String {
        let escaped_dir = escape_json_string(&self.media_dir.to_string_lossy());
        let escaped_hk = escape_json_string(&self.hotkey.serialize());
        format!(
            "{{\n  \"media_dir\": \"{escaped_dir}\",\n  \"auto_paste\": {},\n  \"hotkey\": \"{escaped_hk}\"\n}}\n",
            if self.auto_paste { "true" } else { "false" }
        )
    }

    pub fn from_json(input: &str) -> Self {
        let mut cfg = Self::default();
        if let Some(dir) = extract_json_string(input, "media_dir") {
            let trimmed = dir.trim();
            if !trimmed.is_empty() {
                cfg.media_dir = PathBuf::from(trimmed);
            }
        }
        if let Some(auto) = extract_json_bool(input, "auto_paste") {
            cfg.auto_paste = auto;
        }
        if let Some(hk_raw) = extract_json_string(input, "hotkey") {
            if let Some(hk) = Hotkey::parse(&hk_raw) {
                cfg.hotkey = hk;
            }
        }
        cfg
    }
}

fn escape_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn extract_json_string(input: &str, target_key: &str) -> Option<String> {
    let needle = format!("\"{target_key}\"");
    let mut offset = 0;
    while let Some(rel) = input[offset..].find(&needle) {
        let pos = offset + rel;
        let rest = input[pos + needle.len()..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val = after_colon.trim_start();
            if val.starts_with('"') {
                return parse_json_string(val);
            }
        }
        offset = pos + needle.len();
    }
    None
}

fn extract_json_bool(input: &str, target_key: &str) -> Option<bool> {
    let needle = format!("\"{target_key}\"");
    let mut offset = 0;
    while let Some(rel) = input[offset..].find(&needle) {
        let pos = offset + rel;
        let rest = input[pos + needle.len()..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val = after_colon.trim_start();
            if val.starts_with("true") {
                return Some(true);
            }
            if val.starts_with("false") {
                return Some(false);
            }
        }
        offset = pos + needle.len();
    }
    None
}

fn parse_json_string(s: &str) -> Option<String> {
    let mut chars = s.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '/' => out.push('/'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_config_json_with_windows_backslashes() {
        let original = AppConfig {
            media_dir: PathBuf::from(r"D:\Media\My Reactions"),
            auto_paste: false,
            hotkey: Hotkey {
                ctrl: true,
                alt: false,
                shift: true,
                win: false,
                key: "Space".to_string(),
            },
        };

        let json = original.to_json();
        let parsed = AppConfig::from_json(&json);
        assert_eq!(parsed.media_dir, original.media_dir);
        assert_eq!(parsed.auto_paste, false);
        assert_eq!(parsed.hotkey, original.hotkey);
    }

    #[test]
    fn parses_hotkey_variants_and_virtual_keys() {
        let hk = Hotkey::parse("ctrl + shift + f8").expect("should parse hotkey");
        assert!(hk.ctrl && hk.shift && !hk.alt && !hk.win);
        assert_eq!(hk.key, "F8");
        assert_eq!(hk.to_vk(), Some(0x77));
        assert_eq!(hk.display(), "Ctrl + Shift + F8");

        assert!(Hotkey::parse("ctrl+alt").is_none());
        assert_eq!(Hotkey::parse("Alt+e").and_then(|h| h.to_vk()), Some(b'E' as u32));
    }
}
