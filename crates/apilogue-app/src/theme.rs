//! Theme system (M18): themes are data, not code.
//!
//! Every `crates/apilogue-app/themes/*.json` file is embedded at build time by
//! `build.rs` and registered into a tiny in-memory registry. Adding a new theme
//! therefore only requires adding a JSON resource — no business/UI code changes.
//!
//! Token values mirror `docs/design/mockups/styles.css` and DESIGN.md §3.5.
#![allow(dead_code)]

use gpui_kit::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/themes_index.rs"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
    HighContrast,
    Warm,
    Oled,
}

impl ThemeMode {
    /// All built-in themes (THM-02 / THM-11); each maps to a `themes/*.json`.
    pub const ALL: [ThemeMode; 5] = [
        ThemeMode::Dark,
        ThemeMode::Light,
        ThemeMode::HighContrast,
        ThemeMode::Warm,
        ThemeMode::Oled,
    ];

    /// Built-in theme ids (see `themes/*.json`).
    pub fn id(self) -> &'static str {
        match self {
            ThemeMode::Dark => "midnight",
            ThemeMode::Light => "daylight",
            ThemeMode::HighContrast => "high_contrast",
            ThemeMode::Warm => "warm",
            ThemeMode::Oled => "oled",
        }
    }

    pub fn from_id(id: &str) -> ThemeMode {
        match id.trim().to_ascii_lowercase().as_str() {
            "daylight" | "light" => ThemeMode::Light,
            "high_contrast" | "high-contrast" | "contrast" => ThemeMode::HighContrast,
            "warm" | "warm_paper" => ThemeMode::Warm,
            "oled" | "oled_black" => ThemeMode::Oled,
            _ => ThemeMode::Dark,
        }
    }

    pub fn name(self) -> &'static str {
        theme_by_id(self.id()).name_zh.as_str()
    }

    pub fn mode_label(self) -> &'static str {
        match self {
            ThemeMode::Dark => "深色 · 默认",
            ThemeMode::Light => "亮色",
            ThemeMode::HighContrast => "高对比度 · 深色",
            ThemeMode::Warm => "暖色护眼 · 深色",
            ThemeMode::Oled => "OLED 纯黑",
        }
    }

    pub fn is_dark(self) -> bool {
        theme_by_id(self.id()).mode == "dark"
    }
}

#[derive(Clone, Copy)]
pub struct Tokens {
    pub is_dark: bool,
    pub bg: Rgba,
    pub bg_2: Rgba,
    pub sidebar: Rgba,
    pub panel: Rgba,
    pub panel_2: Rgba,
    pub panel_3: Rgba,
    pub chrome: Rgba,
    pub line: Rgba,
    pub line_2: Rgba,
    pub line_3: Rgba,
    pub text: Rgba,
    pub text_2: Rgba,
    pub text_muted: Rgba,
    pub text_faint: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub accent_soft: Rgba,
    pub accent_line: Rgba,
    pub on_accent: Rgba,
    pub sel: Rgba,
    pub input: Rgba,
    pub code_bg: Rgba,
    pub code_gutter: Rgba,
    pub code_fg: Rgba,

    pub m_get: Rgba,
    pub m_get_bg: Rgba,
    pub m_post: Rgba,
    pub m_post_bg: Rgba,
    pub m_put: Rgba,
    pub m_put_bg: Rgba,
    pub m_del: Rgba,
    pub m_del_bg: Rgba,
    pub m_patch: Rgba,
    pub m_patch_bg: Rgba,
    pub m_ws: Rgba,
    pub m_ws_bg: Rgba,

    pub ok: Rgba,
    pub ok_text: Rgba,
    pub ok_soft: Rgba,
    pub warn: Rgba,
    pub warn_text: Rgba,
    pub warn_soft: Rgba,
    pub danger: Rgba,
    pub danger_text: Rgba,
    pub danger_soft: Rgba,

    pub syn_key: Rgba,
    pub syn_str: Rgba,
    pub syn_num: Rgba,
    pub syn_bool: Rgba,
    pub syn_punc: Rgba,
}

/// Build an `0xRRGGBBAA` color from an RGB hex and an alpha in `0.0..=1.0`.
pub fn alpha(rgb: u32, a: f32) -> Rgba {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba(((rgb & 0x00ff_ffff) << 8) | a)
}

#[derive(Deserialize)]
struct RawTheme {
    id: String,
    name: HashMap<String, String>,
    mode: String,
    tokens: HashMap<String, String>,
    syntax: HashMap<String, String>,
}

#[allow(dead_code)]
#[derive(Clone)]
pub struct ThemeDef {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub mode: String,
    pub tokens: Tokens,
}

fn parse_color(hex: &str) -> Rgba {
    let h = hex.trim().trim_start_matches('#');
    let v = u32::from_str_radix(h, 16).unwrap_or_else(|_| panic!("invalid theme color `{hex}`"));
    if h.len() == 8 { rgba(v) } else { rgb(v) }
}

fn tok(map: &HashMap<String, String>, id: &str, key: &str) -> Rgba {
    match map.get(key) {
        Some(v) => parse_color(v),
        None => panic!("theme `{id}` is missing token `{key}`"),
    }
}

fn syn(map: &HashMap<String, String>, id: &str, key: &str) -> Rgba {
    match map.get(key) {
        Some(v) => parse_color(v),
        None => panic!("theme `{id}` is missing syntax color `{key}`"),
    }
}

fn parse_theme(json: &str) -> ThemeDef {
    let raw: RawTheme = serde_json::from_str(json).expect("theme JSON must be valid");
    let id = raw.id.as_str();
    let t = &raw.tokens;
    let s = &raw.syntax;
    let tokens = Tokens {
        is_dark: raw.mode == "dark",
        bg: tok(t, id, "bg"),
        bg_2: tok(t, id, "bg_2"),
        sidebar: tok(t, id, "sidebar"),
        panel: tok(t, id, "panel"),
        panel_2: tok(t, id, "panel_2"),
        panel_3: tok(t, id, "panel_3"),
        chrome: tok(t, id, "chrome"),
        line: tok(t, id, "line"),
        line_2: tok(t, id, "line_2"),
        line_3: tok(t, id, "line_3"),
        text: tok(t, id, "text"),
        text_2: tok(t, id, "text_2"),
        text_muted: tok(t, id, "text_muted"),
        text_faint: tok(t, id, "text_faint"),
        accent: tok(t, id, "accent"),
        accent_text: tok(t, id, "accent_text"),
        accent_soft: tok(t, id, "accent_soft"),
        accent_line: tok(t, id, "accent_line"),
        on_accent: tok(t, id, "on_accent"),
        sel: tok(t, id, "sel"),
        input: tok(t, id, "input"),
        code_bg: tok(t, id, "code_bg"),
        code_gutter: tok(t, id, "code_gutter"),
        code_fg: tok(t, id, "code_fg"),
        m_get: tok(t, id, "m_get"),
        m_get_bg: tok(t, id, "m_get_bg"),
        m_post: tok(t, id, "m_post"),
        m_post_bg: tok(t, id, "m_post_bg"),
        m_put: tok(t, id, "m_put"),
        m_put_bg: tok(t, id, "m_put_bg"),
        m_del: tok(t, id, "m_del"),
        m_del_bg: tok(t, id, "m_del_bg"),
        m_patch: tok(t, id, "m_patch"),
        m_patch_bg: tok(t, id, "m_patch_bg"),
        m_ws: tok(t, id, "m_ws"),
        m_ws_bg: tok(t, id, "m_ws_bg"),
        ok: tok(t, id, "ok"),
        ok_text: tok(t, id, "ok_text"),
        ok_soft: tok(t, id, "ok_soft"),
        warn: tok(t, id, "warn"),
        warn_text: tok(t, id, "warn_text"),
        warn_soft: tok(t, id, "warn_soft"),
        danger: tok(t, id, "danger"),
        danger_text: tok(t, id, "danger_text"),
        danger_soft: tok(t, id, "danger_soft"),
        syn_key: syn(s, id, "key"),
        syn_str: syn(s, id, "string"),
        syn_num: syn(s, id, "number"),
        syn_bool: syn(s, id, "boolean"),
        syn_punc: syn(s, id, "punct"),
    };
    let name_zh = raw.name.get("zh-CN").cloned().unwrap_or_else(|| raw.id.clone());
    let name_en = raw.name.get("en-US").cloned().unwrap_or_else(|| raw.id.clone());
    ThemeDef {
        id: raw.id,
        name_zh,
        name_en,
        mode: raw.mode,
        tokens,
    }
}

/// All embedded themes (built from `themes/*.json` at startup).
pub fn registry() -> &'static [ThemeDef] {
    static REGISTRY: OnceLock<Vec<ThemeDef>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let themes: Vec<ThemeDef> = THEME_FILES.iter().map(|json| parse_theme(json)).collect();
        assert!(!themes.is_empty(), "at least one theme JSON is required");
        themes
    })
}

pub fn theme_by_id(id: &str) -> &'static ThemeDef {
    registry()
        .iter()
        .find(|t| t.id == id)
        .unwrap_or(&registry()[0])
}

pub fn tokens(mode: ThemeMode) -> Tokens {
    theme_by_id(mode.id()).tokens
}

pub fn dark() -> Tokens {
    tokens(ThemeMode::Dark)
}

pub fn light() -> Tokens {
    tokens(ThemeMode::Light)
}

#[cfg(test)]
mod tests {
    use super::{registry, theme_by_id, ThemeMode};
    use gpui_kit::Rgba;

    #[test]
    fn builtin_theme_registry_covers_all_modes_and_contrast_baseline() {
        assert!(registry().len() >= ThemeMode::ALL.len());
        for mode in ThemeMode::ALL {
            assert_eq!(ThemeMode::from_id(mode.id()), mode);
            let def = theme_by_id(mode.id());
            assert!(!def.name_zh.is_empty() && !def.name_en.is_empty());
            assert_eq!(def.mode == "dark", mode.is_dark());
            // THM-10: primary text is clearly separated from the base background.
            let bg = def.tokens.bg;
            let text = def.tokens.text;
            let lum = |c: Rgba| -> f32 {
                let f = |v: u8| {
                    let s = v as f32 / 255.0;
                    if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
                };
                0.2126 * f((c.r * 255.0).round() as u8)
                    + 0.7152 * f((c.g * 255.0) as u8)
                    + 0.0722 * f((c.b * 255.0) as u8)
            };
            let (l1, l2) = (lum(text).max(lum(bg)), lum(text).min(lum(bg)));
            let ratio = (l1 + 0.05) / (l2 + 0.05);
            assert!(ratio >= 4.5, "{} contrast ratio {ratio}", mode.id());
        }
        assert_eq!(ThemeMode::from_id("unknown"), ThemeMode::Dark);
        assert_eq!(ThemeMode::from_id("high-contrast"), ThemeMode::HighContrast);
    }
}
