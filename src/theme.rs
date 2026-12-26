use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::Color32;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub bg_main: Color32,
    pub bg_surface: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_card_selected: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub text_error: Color32,
    pub badge_gif: Color32,
    pub on_badge_gif: Color32,
    pub badge_video: Color32,
    pub on_badge_video: Color32,
    pub thumb_bg: Color32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            bg_main: Color32::from_rgb(0x1E, 0x1F, 0x22),
            bg_surface: Color32::from_rgb(0x2B, 0x2D, 0x31),
            bg_card: Color32::from_rgb(0x2B, 0x2D, 0x31),
            bg_card_hover: Color32::from_rgb(0x38, 0x3A, 0x40),
            bg_card_selected: Color32::from_rgb(0x40, 0x44, 0x5A),
            border: Color32::from_rgb(0x3B, 0x3D, 0x45),
            accent: Color32::from_rgb(0x58, 0x65, 0xF2),
            on_accent: Color32::WHITE,
            text_primary: Color32::from_rgb(0xF2, 0xF3, 0xF5),
            text_muted: Color32::from_rgb(0x94, 0x9B, 0xA4),
            text_error: Color32::from_rgb(0xF2, 0x74, 0x74),
            badge_gif: Color32::from_rgb(0x23, 0xA5, 0x5A),
            on_badge_gif: Color32::WHITE,
            badge_video: Color32::from_rgb(0x58, 0x65, 0xF2),
            on_badge_video: Color32::WHITE,
            thumb_bg: Color32::from_rgb(0x20, 0x22, 0x26),
        }
    }
}

impl Theme {
    /// Loads the theme from an explicit path if provided, otherwise checks:
    /// 1. `$XDG_CONFIG_HOME/react-picker/theme.json` (Noctalia user template output)
    /// 2. `$XDG_CONFIG_HOME/noctalia/colors.json` (Noctalia palette JSON directly)
    /// Falls back to the built-in dark palette if no file is found or readable.
    pub fn load(explicit_path: Option<&Path>) -> Self {
        if let Some(path) = explicit_path {
            if let Ok(contents) = fs::read_to_string(path) {
                if let Some(theme) = Self::from_noctalia_json(&contents) {
                    return theme;
                }
            }
            return Self::default();
        }

        for candidate in default_theme_candidates() {
            if let Ok(contents) = fs::read_to_string(&candidate) {
                if let Some(theme) = Self::from_noctalia_json(&contents) {
                    return theme;
                }
            }
        }

        Self::default()
    }

    /// Parses Noctalia color JSON in any of these layouts:
    /// - Flat JSON (e.g. from a Noctalia user template): `"primary": "#..."`
    /// - Format 1 (`m`-prefixed camelCase): `"mPrimary": "#..."`
    /// - Format 2 (`dark` / `light` sections with snake_case keys)
    pub fn from_noctalia_json(input: &str) -> Option<Self> {
        let map = extract_hex_colors(input);
        if map.is_empty() {
            return None;
        }

        let pick = |keys: &[&str]| -> Option<Color32> {
            for key in keys {
                if let Some(&color) = map.get(*key) {
                    return Some(color);
                }
            }
            None
        };

        let def = Self::default();
        let bg_main = pick(&["surface", "mSurface"]).unwrap_or(def.bg_main);
        let bg_surface = pick(&["surface_variant", "mSurfaceVariant"])
            .unwrap_or_else(|| blend(bg_main, Color32::WHITE, 0.08));
        let accent = pick(&["primary", "mPrimary"]).unwrap_or(def.accent);
        let on_accent = pick(&["on_primary", "mOnPrimary"]).unwrap_or_else(|| contrast_text(accent));
        let text_primary = pick(&["on_surface", "mOnSurface"]).unwrap_or(def.text_primary);
        let text_muted = pick(&["on_surface_variant", "mOnSurfaceVariant"])
            .unwrap_or_else(|| blend(text_primary, bg_main, 0.35));
        let border =
            pick(&["outline", "mOutline"]).unwrap_or_else(|| blend(bg_surface, text_muted, 0.25));
        let bg_card_hover =
            pick(&["hover", "mHover"]).unwrap_or_else(|| blend(bg_surface, text_primary, 0.12));
        let bg_card_selected = blend(bg_surface, accent, 0.28);
        let text_error = pick(&["error", "mError"]).unwrap_or(def.text_error);
        let badge_gif = pick(&["secondary", "mSecondary", "tertiary", "mTertiary"])
            .unwrap_or(def.badge_gif);
        let on_badge_gif = pick(&["on_secondary", "mOnSecondary"])
            .unwrap_or_else(|| contrast_text(badge_gif));
        let badge_video = pick(&["tertiary", "mTertiary", "primary", "mPrimary"]).unwrap_or(accent);
        let on_badge_video = pick(&["on_tertiary", "mOnTertiary"])
            .unwrap_or_else(|| contrast_text(badge_video));
        let thumb_bg = pick(&["shadow", "mShadow"]).unwrap_or_else(|| blend(bg_main, Color32::BLACK, 0.22));

        Some(Self {
            bg_main,
            bg_surface,
            bg_card: bg_surface,
            bg_card_hover,
            bg_card_selected,
            border,
            accent,
            on_accent,
            text_primary,
            text_muted,
            text_error,
            badge_gif,
            on_badge_gif,
            badge_video,
            on_badge_video,
            thumb_bg,
        })
    }
}

fn default_theme_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        out.push(cfg.join("react-picker").join("theme.json"));
        out.push(cfg.join("noctalia").join("colors.json"));
    }
    if let Some(cache) = dirs::cache_dir() {
        out.push(cache.join("noctalia").join("colors.json"));
        out.push(cache.join("matugen").join("colors.json"));
    }
    out
}

/// Lightweight dependency-free extractor for Noctalia and Matugen JSON palettes.
/// Supports:
/// - Flat `"primary": "#..."` (user template / Noctalia Format 1 `mPrimary`)
/// - Noctalia Format 2 `"dark": { "primary": "#..." }`
/// - Matugen `"colors": { "primary": { "default": "#..." } }`
fn extract_hex_colors(input: &str) -> HashMap<String, Color32> {
    let mut map = HashMap::new();
    let source = slice_object_body(input, "dark")
        .or_else(|| slice_object_body(input, "colors"))
        .unwrap_or(input);

    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some((key, next_i)) = read_json_string(source, i) else {
            i += 1;
            continue;
        };
        i = next_i;

        // Skip whitespace
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }

        if let Some((val, val_end)) = read_json_string(source, i) {
            if let Some(color) = parse_hex_color(&val) {
                map.entry(key).or_insert(color);
            }
            i = val_end;
        } else if i < bytes.len() && bytes[i] == b'{' {
            // Matugen nested entry: `"primary": { "default": "#...", "dark": "#..." }`
            if let Some((nested, end)) = read_object_slice(source, i) {
                let nested_map = extract_flat_hex_map(nested);
                let chosen = nested_map
                    .get("default")
                    .or_else(|| nested_map.get("dark"))
                    .or_else(|| nested_map.get("hex"))
                    .copied();
                if let Some(color) = chosen {
                    map.entry(key).or_insert(color);
                }
                i = end;
            }
        }
    }

    map
}

fn extract_flat_hex_map(source: &str) -> HashMap<String, Color32> {
    let mut map = HashMap::new();
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some((key, next_i)) = read_json_string(source, i) else {
            i += 1;
            continue;
        };
        i = next_i;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b':' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if let Some((val, val_end)) = read_json_string(source, i) {
            if let Some(color) = parse_hex_color(&val) {
                map.entry(key).or_insert(color);
            }
            i = val_end;
        }
    }
    map
}

fn slice_object_body<'a>(input: &'a str, obj_key: &str) -> Option<&'a str> {
    let needle = format!("\"{obj_key}\"");
    let mut offset = 0;
    while let Some(rel) = input[offset..].find(&needle) {
        let key_pos = offset + rel;
        let after_key = &input[key_pos + needle.len()..];
        let trimmed = after_key.trim_start();
        if let Some(after_colon) = trimmed.strip_prefix(':') {
            let after_ws = after_colon.trim_start();
            if after_ws.starts_with('{') {
                let open_idx = input.len() - after_ws.len();
                return read_object_slice(input, open_idx).map(|(body, _)| body);
            }
        }
        offset = key_pos + needle.len();
    }
    None
}

fn read_object_slice(input: &str, open_brace_idx: usize) -> Option<(&str, usize)> {
    let bytes = input.as_bytes();
    if open_brace_idx >= bytes.len() || bytes[open_brace_idx] != b'{' {
        return None;
    }
    let start = open_brace_idx + 1;
    let mut depth = 1usize;
    let mut i = start;
    let mut in_str = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((&input[start..i], i + 1));
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }

    None
}

fn read_json_string(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if start >= bytes.len() || bytes[start] != b'"' {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            out.push(bytes[i + 1] as char);
            i += 2;
            continue;
        }
        if b == b'"' {
            return Some((out, i + 1));
        }
        out.push(b as char);
        i += 1;
    }
    None
}

fn parse_hex_color(raw: &str) -> Option<Color32> {
    let hex = raw.trim().strip_prefix('#')?;
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => None,
    }
}

fn blend(base: Color32, tint: Color32, amount: f32) -> Color32 {
    let t = amount.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { (a as f32 * (1.0 - t) + b as f32 * t).round() as u8 };
    Color32::from_rgb(
        mix(base.r(), tint.r()),
        mix(base.g(), tint.g()),
        mix(base.b(), tint.b()),
    )
}

fn contrast_text(bg: Color32) -> Color32 {
    let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if lum > 150.0 {
        Color32::from_rgb(0x18, 0x18, 0x1B)
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_noctalia_format_2_dark_variant() {
        let json = r##"{
            "version": 2,
            "base": "Test",
            "dark": {
                "primary": "#a9b665",
                "on_primary": "#282828",
                "surface": "#32302f",
                "on_surface": "#d4be98",
                "surface_variant": "#3a3735",
                "on_surface_variant": "#bdae93",
                "outline": "#7c6f64",
                "hover": "#504945",
                "error": "#ea6962"
            },
            "light": {
                "primary": "#6f8342",
                "surface": "#fbf1c7"
            }
        }"##;

        let theme = Theme::from_noctalia_json(json).expect("should parse format 2");
        assert_eq!(theme.accent, Color32::from_rgb(0xa9, 0xb6, 0x65));
        assert_eq!(theme.on_accent, Color32::from_rgb(0x28, 0x28, 0x28));
        assert_eq!(theme.bg_main, Color32::from_rgb(0x32, 0x30, 0x2f));
        assert_eq!(theme.text_primary, Color32::from_rgb(0xd4, 0xbe, 0x98));
        assert_eq!(theme.bg_card_hover, Color32::from_rgb(0x50, 0x49, 0x45));
    }

    #[test]
    fn parses_noctalia_format_1_m_prefixed_keys() {
        let json = r##"{
            "mPrimary": "#89b4fa",
            "mOnPrimary": "#1e1e2e",
            "mSurface": "#1e1e2e",
            "mOnSurface": "#cdd6f4",
            "mSurfaceVariant": "#313244",
            "mOnSurfaceVariant": "#a6adc8",
            "mOutline": "#45475a",
            "mHover": "#45475a",
            "mError": "#f38ba8"
        }"##;

        let theme = Theme::from_noctalia_json(json).expect("should parse format 1");
        assert_eq!(theme.accent, Color32::from_rgb(0x89, 0xb4, 0xfa));
        assert_eq!(theme.bg_main, Color32::from_rgb(0x1e, 0x1e, 0x2e));
        assert_eq!(theme.bg_surface, Color32::from_rgb(0x31, 0x32, 0x44));
        assert_eq!(theme.text_error, Color32::from_rgb(0xf3, 0x8b, 0xa8));
    }

    #[test]
    fn parses_matugen_nested_colors_json() {
        let json = r##"{
            "colors": {
                "primary": { "default": "#cba6f7", "dark": "#cba6f7", "light": "#8839ef" },
                "surface": { "default": "#11111b", "dark": "#11111b", "light": "#eff1f5" },
                "on_surface": { "default": "#cdd6f4", "dark": "#cdd6f4" }
            }
        }"##;

        let theme = Theme::from_noctalia_json(json).expect("should parse matugen format");
        assert_eq!(theme.accent, Color32::from_rgb(0xcb, 0xa6, 0xf7));
        assert_eq!(theme.bg_main, Color32::from_rgb(0x11, 0x11, 0x1b));
        assert_eq!(theme.text_primary, Color32::from_rgb(0xcd, 0xd6, 0xf4));
    }
}
