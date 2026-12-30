//! Theme system (M18): themes are data, not code.
//!
//! Every `crates/apilogue-app/themes/*.json` file is embedded at build time by
//! `build.rs` and registered into a tiny in-memory registry. Adding a new theme
//! therefore only requires adding a JSON resource — no business/UI code changes.
//!
//! THM-12 adds user-level custom theme files (`.apilogue-theme.json`) with a
//! schema version + SHA-256 checksum, validated on import and stored locally in
//! `state.json` (`custom_themes`).
//!
//! Token values mirror `docs/design/mockups/styles.css` and DESIGN.md §3.5.
#![allow(dead_code)]

use apilogue_storage::CustomThemeData;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/themes_index.rs"));

/// THM-12: theme file format marker (`.apilogue-theme.json`).
pub const THEME_FILE_FORMAT: &str = "apilogue-theme";
/// THM-12: current theme file schema version.
pub const THEME_SCHEMA_VERSION: u32 = 1;
/// Maximum accepted theme file size (bytes) to keep imports bounded.
pub const THEME_FILE_MAX_BYTES: usize = 256 * 1024;

/// Token keys every theme file must define (45 semantic tokens).
pub const THEME_TOKEN_KEYS: [&str; 45] = [
    "bg",
    "bg_2",
    "sidebar",
    "panel",
    "panel_2",
    "panel_3",
    "chrome",
    "line",
    "line_2",
    "line_3",
    "text",
    "text_2",
    "text_muted",
    "text_faint",
    "accent",
    "accent_text",
    "accent_soft",
    "accent_line",
    "on_accent",
    "sel",
    "input",
    "code_bg",
    "code_gutter",
    "code_fg",
    "m_get",
    "m_get_bg",
    "m_post",
    "m_post_bg",
    "m_put",
    "m_put_bg",
    "m_del",
    "m_del_bg",
    "m_patch",
    "m_patch_bg",
    "m_ws",
    "m_ws_bg",
    "ok",
    "ok_text",
    "ok_soft",
    "warn",
    "warn_text",
    "warn_soft",
    "danger",
    "danger_text",
    "danger_soft",
];

/// Syntax highlight keys every theme file must define.
pub const THEME_SYNTAX_KEYS: [&str; 5] = ["key", "string", "number", "boolean", "punct"];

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

#[derive(Clone, Copy, PartialEq, Debug)]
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
    name: BTreeMap<String, String>,
    mode: String,
    tokens: BTreeMap<String, String>,
    syntax: BTreeMap<String, String>,
}

#[allow(dead_code)]
#[derive(Clone, PartialEq, Debug)]
pub struct ThemeDef {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    pub mode: String,
    pub tokens: Tokens,
    /// Raw hex token colors (kept for lossless THM-12 export).
    pub tokens_raw: BTreeMap<String, String>,
    /// Raw hex syntax colors (kept for lossless THM-12 export).
    pub syntax_raw: BTreeMap<String, String>,
}

fn try_parse_color(hex: &str) -> Option<Rgba> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 && h.len() != 8 {
        return None;
    }
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some(if h.len() == 8 { rgba(v) } else { rgb(v) })
}

fn parse_color(hex: &str) -> Rgba {
    try_parse_color(hex).unwrap_or_else(|| panic!("invalid theme color `{hex}`"))
}

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ThemeFile {
    /// Must equal [`THEME_FILE_FORMAT`].
    pub format: String,
    /// Must equal [`THEME_SCHEMA_VERSION`].
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub name_en: String,
    /// `"dark"` or `"light"`.
    pub mode: String,
    #[serde(default)]
    pub tokens: BTreeMap<String, String>,
    #[serde(default)]
    pub syntax: BTreeMap<String, String>,
    /// SHA-256 (lowercase hex) of the canonical payload without `checksum`.
    #[serde(default)]
    pub checksum: String,
}

/// THM-12: deterministic SHA-256 checksum over the theme payload (with
/// `checksum` cleared). Maps are `BTreeMap`s so the serialized form is stable.
pub fn theme_file_checksum(file: &ThemeFile) -> String {
    let mut payload = file.clone();
    payload.checksum.clear();
    let text = serde_json::to_string(&payload).unwrap_or_default();
    let digest = Sha256::digest(text.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn build_tokens(
    id: &str,
    mode: &str,
    t: &BTreeMap<String, String>,
    s: &BTreeMap<String, String>,
) -> Result<Tokens, String> {
    let get = |map: &BTreeMap<String, String>, key: &str, kind: &str| -> Result<Rgba, String> {
        let raw = map
            .get(key)
            .ok_or_else(|| format!("主题 `{id}` 缺少{kind} `{key}`"))?;
        try_parse_color(raw).ok_or_else(|| {
            format!("主题 `{id}` 的{kind} `{key}` 颜色无效：`{raw}`（需为 #RRGGBB 或 #RRGGBBAA）")
        })
    };
    Ok(Tokens {
        is_dark: mode == "dark",
        bg: get(t, "bg", " Token")?,
        bg_2: get(t, "bg_2", " Token")?,
        sidebar: get(t, "sidebar", " Token")?,
        panel: get(t, "panel", " Token")?,
        panel_2: get(t, "panel_2", " Token")?,
        panel_3: get(t, "panel_3", " Token")?,
        chrome: get(t, "chrome", " Token")?,
        line: get(t, "line", " Token")?,
        line_2: get(t, "line_2", " Token")?,
        line_3: get(t, "line_3", " Token")?,
        text: get(t, "text", " Token")?,
        text_2: get(t, "text_2", " Token")?,
        text_muted: get(t, "text_muted", " Token")?,
        text_faint: get(t, "text_faint", " Token")?,
        accent: get(t, "accent", " Token")?,
        accent_text: get(t, "accent_text", " Token")?,
        accent_soft: get(t, "accent_soft", " Token")?,
        accent_line: get(t, "accent_line", " Token")?,
        on_accent: get(t, "on_accent", " Token")?,
        sel: get(t, "sel", " Token")?,
        input: get(t, "input", " Token")?,
        code_bg: get(t, "code_bg", " Token")?,
        code_gutter: get(t, "code_gutter", " Token")?,
        code_fg: get(t, "code_fg", " Token")?,
        m_get: get(t, "m_get", " Token")?,
        m_get_bg: get(t, "m_get_bg", " Token")?,
        m_post: get(t, "m_post", " Token")?,
        m_post_bg: get(t, "m_post_bg", " Token")?,
        m_put: get(t, "m_put", " Token")?,
        m_put_bg: get(t, "m_put_bg", " Token")?,
        m_del: get(t, "m_del", " Token")?,
        m_del_bg: get(t, "m_del_bg", " Token")?,
        m_patch: get(t, "m_patch", " Token")?,
        m_patch_bg: get(t, "m_patch_bg", " Token")?,
        m_ws: get(t, "m_ws", " Token")?,
        m_ws_bg: get(t, "m_ws_bg", " Token")?,
        ok: get(t, "ok", " Token")?,
        ok_text: get(t, "ok_text", " Token")?,
        ok_soft: get(t, "ok_soft", " Token")?,
        warn: get(t, "warn", " Token")?,
        warn_text: get(t, "warn_text", " Token")?,
        warn_soft: get(t, "warn_soft", " Token")?,
        danger: get(t, "danger", " Token")?,
        danger_text: get(t, "danger_text", " Token")?,
        danger_soft: get(t, "danger_soft", " Token")?,
        syn_key: get(s, "key", "语法颜色")?,
        syn_str: get(s, "string", "语法颜色")?,
        syn_num: get(s, "number", "语法颜色")?,
        syn_bool: get(s, "boolean", "语法颜色")?,
        syn_punc: get(s, "punct", "语法颜色")?,
    })
}

fn parse_theme(json: &str) -> ThemeDef {
    let raw: RawTheme = serde_json::from_str(json).expect("theme JSON must be valid");
    let tokens = build_tokens(&raw.id, &raw.mode, &raw.tokens, &raw.syntax)
        .unwrap_or_else(|err| panic!("{err}"));
    let name_zh = raw
        .name
        .get("zh-CN")
        .cloned()
        .unwrap_or_else(|| raw.id.clone());
    let name_en = raw
        .name
        .get("en-US")
        .cloned()
        .unwrap_or_else(|| raw.id.clone());
    ThemeDef {
        id: raw.id,
        name_zh,
        name_en,
        mode: raw.mode,
        tokens,
        tokens_raw: raw.tokens,
        syntax_raw: raw.syntax,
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

/// Look up an embedded built-in theme by exact id (no fallback).
pub fn builtin_theme_by_id(id: &str) -> Option<&'static ThemeDef> {
    registry().iter().find(|t| t.id == id)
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

/* ------------------------- THM-12 custom theme files ------------------------- */

fn is_reserved_theme_id(id: &str) -> bool {
    let lower = id.trim().to_ascii_lowercase();
    ThemeMode::ALL.iter().any(|m| m.id() == lower)
        || matches!(
            lower.as_str(),
            "light" | "high-contrast" | "contrast" | "warm_paper" | "oled_black" | "system"
        )
}

fn validate_theme_id(id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Err("主题 id 不能为空".into());
    }
    if id.len() > 48 {
        return Err("主题 id 不能超过 48 个字符".into());
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(format!(
            "主题 id `{id}` 只能包含小写字母、数字、下划线和连字符"
        ));
    }
    if is_reserved_theme_id(id) {
        return Err(format!("自定义主题 id `{id}` 与内置主题 / 保留 id 冲突"));
    }
    Ok(())
}

fn validate_theme_colors(file: &ThemeFile) -> Result<(), String> {
    for key in THEME_TOKEN_KEYS {
        let Some(raw) = file.tokens.get(key) else {
            return Err(format!("主题文件缺少 Token `{key}`"));
        };
        if try_parse_color(raw).is_none() {
            return Err(format!(
                "Token `{key}` 颜色无效：`{raw}`（需为 #RRGGBB 或 #RRGGBBAA）"
            ));
        }
    }
    for key in THEME_SYNTAX_KEYS {
        let Some(raw) = file.syntax.get(key) else {
            return Err(format!("主题文件缺少语法颜色 `{key}`"));
        };
        if try_parse_color(raw).is_none() {
            return Err(format!(
                "语法颜色 `{key}` 无效：`{raw}`（需为 #RRGGBB 或 #RRGGBBAA）"
            ));
        }
    }
    Ok(())
}

/// Validate a theme payload (all fields except checksum) and normalize it.
pub fn normalize_theme_payload(mut file: ThemeFile) -> Result<ThemeFile, String> {
    if file.format != THEME_FILE_FORMAT {
        return Err(format!(
            "主题文件 format 必须为 `{THEME_FILE_FORMAT}`（实际：`{}`）",
            file.format
        ));
    }
    match file.schema_version {
        0 => return Err("主题文件 schema_version 无效（0）".into()),
        1 => {}
        v if v > THEME_SCHEMA_VERSION => {
            return Err(format!(
                "主题文件 schema 版本 v{v} 高于当前支持版本 v{THEME_SCHEMA_VERSION}，请升级 Apilogue 后再导入"
            ));
        }
        v => return Err(format!("不支持的主题文件 schema 版本 v{v}")),
    }
    file.id = file.id.trim().to_ascii_lowercase();
    validate_theme_id(&file.id)?;
    file.mode = file.mode.trim().to_ascii_lowercase();
    if file.mode != "dark" && file.mode != "light" {
        return Err(format!(
            "主题模式 mode 必须为 `dark` 或 `light`（实际：`{}`）",
            file.mode
        ));
    }
    file.name_zh = file.name_zh.trim().to_string();
    file.name_en = file.name_en.trim().to_string();
    if file.name_zh.is_empty() {
        return Err("主题名称 name_zh 不能为空".into());
    }
    if file.name_en.is_empty() {
        file.name_en = file.name_zh.clone();
    }
    validate_theme_colors(&file)?;
    Ok(file)
}

/// Parse + validate a `.apilogue-theme.json` document including its checksum.
pub fn parse_theme_file(text: &str) -> Result<ThemeFile, String> {
    if text.len() > THEME_FILE_MAX_BYTES {
        return Err(format!(
            "主题文件过大（{} KB），上限为 {} KB",
            text.len() / 1024,
            THEME_FILE_MAX_BYTES / 1024
        ));
    }
    let file: ThemeFile = serde_json::from_str(text)
        .map_err(|err| format!("主题文件不是有效的 JSON：{err}"))?;
    if file.checksum.trim().is_empty() {
        return Err("主题文件缺少 checksum 校验和字段，无法验证完整性".into());
    }
    let normalized = normalize_theme_payload(file)?;
    let expected = theme_file_checksum(&normalized);
    let provided = normalized.checksum.trim().to_ascii_lowercase();
    if expected != provided {
        return Err(format!(
            "主题文件校验和不匹配（SHA-256 校验失败：文件中为 {}…，实际应为 {}…），文件可能已损坏或被修改",
            provided.chars().take(12).collect::<String>(),
            expected.chars().take(12).collect::<String>()
        ));
    }
    let mut out = normalized;
    out.checksum = expected;
    Ok(out)
}

/// Build a signed theme file from a built-in or custom [`ThemeDef`].
pub fn theme_file_from_def(def: &ThemeDef) -> ThemeFile {
    let mut file = ThemeFile {
        format: THEME_FILE_FORMAT.into(),
        schema_version: THEME_SCHEMA_VERSION,
        id: def.id.clone(),
        name_zh: def.name_zh.clone(),
        name_en: def.name_en.clone(),
        mode: def.mode.clone(),
        tokens: def.tokens_raw.clone(),
        syntax: def.syntax_raw.clone(),
        checksum: String::new(),
    };
    file.checksum = theme_file_checksum(&file);
    file
}

/// THM-14: editable developer template based on the default Midnight palette
/// with a custom id / name and a valid SHA-256 checksum. The exported file
/// passes `parse_theme_file` and can be modified then imported.
pub fn theme_template_file() -> ThemeFile {
    let base = builtin_theme_by_id("midnight").expect("midnight theme must exist");
    let mut file = theme_file_from_def(base);
    file.id = "my_theme".to_string();
    file.name_zh = "我的主题".to_string();
    file.name_en = "My Theme".to_string();
    file.checksum = theme_file_checksum(&file);
    file
}

/// Serialize a theme file as pretty JSON with a trailing newline.
pub fn serialize_theme_file(file: &ThemeFile) -> String {
    let mut text = serde_json::to_string_pretty(file).unwrap_or_default();
    text.push('\n');
    text
}

/// Convert a validated theme file into the persisted storage shape.
pub fn custom_theme_data_from_file(file: &ThemeFile) -> CustomThemeData {
    CustomThemeData {
        id: file.id.clone(),
        name_zh: file.name_zh.clone(),
        name_en: file.name_en.clone(),
        mode: file.mode.clone(),
        tokens: file.tokens.clone(),
        syntax: file.syntax.clone(),
    }
}

/// Rebuild a signed theme file from stored custom theme data (used for export).
pub fn theme_file_from_custom(data: &CustomThemeData) -> Result<ThemeFile, String> {
    let mut file = ThemeFile {
        format: THEME_FILE_FORMAT.into(),
        schema_version: THEME_SCHEMA_VERSION,
        id: data.id.clone(),
        name_zh: data.name_zh.clone(),
        name_en: data.name_en.clone(),
        mode: data.mode.clone(),
        tokens: data.tokens.clone(),
        syntax: data.syntax.clone(),
        checksum: String::new(),
    };
    file = normalize_theme_payload(file)?;
    file.checksum = theme_file_checksum(&file);
    Ok(file)
}

/// Resolve tokens for a stored custom theme (returns `None` if state was
/// hand-edited into an invalid shape so the caller can fall back safely).
pub fn tokens_from_custom(data: &CustomThemeData) -> Option<Tokens> {
    let mode = data.mode.trim().to_ascii_lowercase();
    if mode != "dark" && mode != "light" || data.id.trim().is_empty() {
        return None;
    }
    build_tokens(&data.id, &mode, &data.tokens, &data.syntax).ok()
}

/// Convert a built-in theme definition into the persisted custom shape
/// (useful for duplicated / exported built-ins).
pub fn custom_theme_data_from_def(def: &ThemeDef) -> CustomThemeData {
    custom_theme_data_from_file(&theme_file_from_def(def))
}

#[cfg(test)]
mod tests {
    use super::{
        builtin_theme_by_id, parse_theme_file, registry, serialize_theme_file,
        theme_by_id, theme_file_checksum, theme_file_from_def, tokens_from_custom,
        ThemeMode, THEME_FILE_FORMAT, THEME_SCHEMA_VERSION,
    };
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

    #[test]
    fn theme_file_roundtrip_and_checksum_validation() {
        for mode in ThemeMode::ALL {
            let def = builtin_theme_by_id(mode.id()).expect("built-in theme exists");
            let builtin_file = theme_file_from_def(def);
            assert_eq!(builtin_file.format, THEME_FILE_FORMAT);
            assert_eq!(builtin_file.schema_version, THEME_SCHEMA_VERSION);
            assert_eq!(builtin_file.checksum.len(), 64);
            // Built-in ids are reserved: re-importing needs a fresh custom id.
            let mut file = builtin_file;
            file.id = format!("copy_{}", def.id);
            file.checksum = theme_file_checksum(&file);
            let text = serialize_theme_file(&file);
            let parsed = parse_theme_file(&text).expect("roundtrip should validate");
            assert_eq!(parsed, file);
            let data = super::custom_theme_data_from_file(&parsed);
            assert_eq!(data.id, format!("copy_{}", def.id));
            assert_eq!(tokens_from_custom(&data), Some(def.tokens));
            let re_export = super::theme_file_from_custom(&data).expect("custom export");
            assert_eq!(re_export.checksum, file.checksum);
        }

        // New id for an imported theme works and keeps colors.
        let mut base = theme_file_from_def(builtin_theme_by_id("warm").unwrap());
        base.id = "ocean_breeze".into();
        base.name_zh = "海风".into();
        base.name_en = "Ocean Breeze".into();
        base.tokens.insert("accent".into(), "#38BDF8".into());
        base.checksum = theme_file_checksum(&base);
        let parsed = parse_theme_file(&serialize_theme_file(&base)).expect("custom theme valid");
        assert_eq!(parsed.id, "ocean_breeze");
        let data = super::custom_theme_data_from_file(&parsed);
        let tokens = tokens_from_custom(&data).expect("tokens parse");
        assert_eq!(tokens.accent, gpui_kit::rgb(0x38BDF8));
    }

    #[test]
    fn theme_file_rejects_tampering_future_schema_and_bad_payloads() {
        let mut good = theme_file_from_def(builtin_theme_by_id("warm").unwrap());
        good.id = "ocean".into();
        good.checksum = theme_file_checksum(&good);
        let text = serialize_theme_file(&good);

        // Tampered payload -> checksum mismatch.
        let tampered = text.replace("#1C1712", "#FFFFFF");
        let err = parse_theme_file(&tampered).unwrap_err();
        assert!(err.contains("校验和不匹配"), "err={err}");
        assert!(err.contains("SHA-256"), "err={err}");

        // Missing checksum.
        let mut no_checksum = good.clone();
        no_checksum.checksum.clear();
        let err = parse_theme_file(&serialize_theme_file(&no_checksum)).unwrap_err();
        assert!(err.contains("缺少 checksum"), "err={err}");

        // Future schema version.
        let mut future = good.clone();
        future.schema_version = THEME_SCHEMA_VERSION + 1;
        future.checksum = theme_file_checksum(&future);
        let err = parse_theme_file(&serialize_theme_file(&future)).unwrap_err();
        assert!(err.contains("高于当前支持版本"), "err={err}");

        // Reserved built-in id cannot be overwritten.
        let mut reserved = good.clone();
        reserved.id = "midnight".into();
        reserved.checksum = theme_file_checksum(&reserved);
        let err = parse_theme_file(&serialize_theme_file(&reserved)).unwrap_err();
        assert!(err.contains("内置主题"), "err={err}");

        // Invalid mode.
        let mut bad_mode = good.clone();
        bad_mode.id = "ocean".into();
        bad_mode.mode = "sepia".into();
        bad_mode.checksum = theme_file_checksum(&bad_mode);
        let err = parse_theme_file(&serialize_theme_file(&bad_mode)).unwrap_err();
        assert!(err.contains("mode"), "err={err}");

        // Invalid color with a valid checksum.
        let mut bad_color = good.clone();
        bad_color.id = "ocean".into();
        bad_color.tokens.insert("accent".into(), "not-a-color".into());
        bad_color.checksum = theme_file_checksum(&bad_color);
        let err = parse_theme_file(&serialize_theme_file(&bad_color)).unwrap_err();
        assert!(err.contains("颜色无效"), "err={err}");

        // Missing token key.
        let mut missing = good.clone();
        missing.id = "ocean".into();
        missing.tokens.remove("accent_soft");
        missing.checksum = theme_file_checksum(&missing);
        let err = parse_theme_file(&serialize_theme_file(&missing)).unwrap_err();
        assert!(err.contains("缺少 Token"), "err={err}");

        // Invalid JSON + oversized input + invalid id + missing name.
        assert!(parse_theme_file("{ not json").unwrap_err().contains("JSON"));
        assert!(parse_theme_file(&"x".repeat(super::THEME_FILE_MAX_BYTES + 1))
            .unwrap_err()
            .contains("过大"));
        let mut bad_id = good.clone();
        bad_id.id = "Bad ID!".into();
        bad_id.checksum = theme_file_checksum(&bad_id);
        assert!(parse_theme_file(&serialize_theme_file(&bad_id))
            .unwrap_err()
            .contains("只能包含"));
        let mut no_name = good.clone();
        no_name.id = "ocean".into();
        no_name.name_zh = "  ".into();
        no_name.checksum = theme_file_checksum(&no_name);
        assert!(parse_theme_file(&serialize_theme_file(&no_name))
            .unwrap_err()
            .contains("name_zh"));
    }

    #[test]
    fn theme_template_file_is_valid_and_editable() {
        let template = super::theme_template_file();
        assert_eq!(template.format, THEME_FILE_FORMAT);
        assert_eq!(template.schema_version, THEME_SCHEMA_VERSION);
        assert_eq!(template.id, "my_theme");
        assert_eq!(template.name_zh, "我的主题");
        assert_eq!(template.mode, "dark");
        assert_eq!(template.tokens.len(), super::THEME_TOKEN_KEYS.len());
        assert_eq!(template.syntax.len(), super::THEME_SYNTAX_KEYS.len());
        let text = serialize_theme_file(&template);
        let parsed = parse_theme_file(&text).expect("exported template must validate");
        assert_eq!(parsed, template);
        // Editing a copied template and re-signing it also validates.
        let mut edited = template.clone();
        edited.id = "my_theme_v2".into();
        edited.tokens.insert("accent".into(), "#22D3EE".into());
        edited.checksum = super::theme_file_checksum(&edited);
        let parsed = parse_theme_file(&serialize_theme_file(&edited)).unwrap();
        assert_eq!(parsed.id, "my_theme_v2");
        assert_eq!(parsed.tokens["accent"], "#22D3EE");
        assert_eq!(
            super::tokens_from_custom(&super::custom_theme_data_from_file(&parsed))
                .unwrap()
                .accent,
            gpui_kit::rgb(0x22D3EE)
        );
    }
}
