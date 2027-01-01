//! M17 i18n foundation: key-based locale resources with runtime language
//! switching, interpolation, plural selection, order-insensitive dynamic
//! message patterns, pseudo-localization and locale-aware formatting.
//!
//! Built-in resources (`locales/zh-CN.json`, `locales/en-US.json`) are embedded
//! at compile time and validated by unit tests for key parity and placeholder
//! parity. Missing keys fall back to zh-CN and log a warning once per key.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

pub const ZH_CN_JSON: &str = include_str!("../locales/zh-CN.json");
pub const EN_US_JSON: &str = include_str!("../locales/en-US.json");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    #[default]
    ZhCn = 0,
    EnUs = 1,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::ZhCn, Language::EnUs];

    pub fn id(self) -> &'static str {
        match self {
            Language::ZhCn => "zh-CN",
            Language::EnUs => "en-US",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Language::ZhCn => "简体中文",
            Language::EnUs => "English",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Language::ZhCn => "简体中文（默认）",
            Language::EnUs => "English (built-in)",
        }
    }

    pub fn from_id(id: &str) -> Self {
        let normalized = id.trim().to_ascii_lowercase().replace('_', "-");
        if normalized.starts_with("en") {
            Language::EnUs
        } else {
            Language::ZhCn
        }
    }

    fn from_u8(value: u8) -> Self {
        match value {
            1 => Language::EnUs,
            _ => Language::ZhCn,
        }
    }
}

/// One dynamic source template (e.g. `集合「{}」`) together with the literal
/// segments from zh-CN and the translated template from en-US.
#[derive(Clone, Debug)]
struct Pattern {
    segments: Vec<String>,
    tokens: Vec<String>,
    translation: String,
    literal_len: usize,
}

struct LocaleMaps {
    zh: BTreeMap<String, String>,
    en: BTreeMap<String, String>,
    reverse_zh: HashMap<String, String>,
    patterns: Vec<Pattern>,
}

fn parse_locale(text: &str) -> BTreeMap<String, String> {
    serde_json::from_str::<BTreeMap<String, String>>(text).unwrap_or_default()
}

/// Split a template into literal segments and placeholders. Both `{}` and
/// `{name}` are supported; malformed braces (or template engines such as
/// `{{variable}}`) are rejected so they are never treated as UI templates.
fn parse_template(template: &str) -> Option<(Vec<String>, Vec<String>)> {
    let mut segments = Vec::new();
    let mut tokens = Vec::new();
    let mut rest = template;
    let mut literal = String::new();
    while let Some(start) = rest.find('{') {
        // `{{...}}` is an application variable, not an i18n placeholder.
        if rest[start + 1..].starts_with('{') {
            return None;
        }
        let after = &rest[start + 1..];
        let end = after.find('}')?;
        let token = &after[..end];
        if !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return None;
        }
        literal.push_str(&rest[..start]);
        segments.push(std::mem::take(&mut literal));
        tokens.push(token.to_string());
        rest = &after[end + 1..];
    }
    if tokens.is_empty() {
        return None;
    }
    literal.push_str(rest);
    segments.push(literal);
    Some((segments, tokens))
}

fn build_patterns(
    zh: &BTreeMap<String, String>,
    en: &BTreeMap<String, String>,
) -> Vec<Pattern> {
    let mut patterns = Vec::new();
    for (key, source) in zh {
        let Some((segments, tokens)) = parse_template(source) else {
            continue;
        };
        let Some(translation) = en.get(key) else {
            continue;
        };
        let literal_len: usize = segments.iter().map(String::len).sum();
        patterns.push(Pattern {
            segments,
            tokens,
            translation: translation.clone(),
            literal_len,
        });
    }
    // More specific templates win over generic ones.
    patterns.sort_by(|a, b| b.literal_len.cmp(&a.literal_len));
    patterns
}

fn maps() -> &'static LocaleMaps {
    static MAPS: OnceLock<LocaleMaps> = OnceLock::new();
    MAPS.get_or_init(|| {
        let zh = parse_locale(ZH_CN_JSON);
        let en = parse_locale(EN_US_JSON);
        let mut reverse_zh = HashMap::new();
        for (key, value) in &zh {
            reverse_zh.entry(value.clone()).or_insert_with(|| key.clone());
        }
        let patterns = build_patterns(&zh, &en);
        LocaleMaps {
            zh,
            en,
            reverse_zh,
            patterns,
        }
    })
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::ZhCn as u8);

pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

pub fn current_language() -> Language {
    Language::from_u8(CURRENT.load(Ordering::Relaxed))
}

fn pseudo_requested() -> bool {
    static PSEUDO: OnceLock<bool> = OnceLock::new();
    *PSEUDO.get_or_init(|| {
        std::env::var("APILOGUE_PSEUDO_LOCALE")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"))
            .unwrap_or(false)
    })
}

/// I18N-10: detect a supported system language. Explicit environment
/// overrides (`APILOGUE_LANG`, `LC_ALL`, `LC_MESSAGES`, `LANG`) are checked
/// first for tests / portable use; Windows uses the user default locale and
/// other platforms fall back to zh-CN. Unsupported values fall back to zh-CN.
pub fn detect_system_language() -> Language {
    for var in ["APILOGUE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let lower = value.trim().to_ascii_lowercase();
            if lower.is_empty() {
                continue;
            }
            return if lower.starts_with("en") {
                Language::EnUs
            } else {
                Language::ZhCn
            };
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            let name = String::from_utf16_lossy(&buf[..(len - 1) as usize]);
            return if name.to_ascii_lowercase().starts_with("en") {
                Language::EnUs
            } else {
                Language::ZhCn
            };
        }
    }
    Language::ZhCn
}

fn warn_missing(language: Language, key: &str) {
    static WARNED: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    let warned = WARNED.get_or_init(|| Mutex::new(std::collections::HashSet::new()));
    let marker = format!("{}:{key}", language.id());
    if let Ok(mut set) = warned.lock() {
        if set.insert(marker) {
            eprintln!(
                "apilogue: i18n missing key `{key}` for {}, falling back to zh-CN",
                language.id()
            );
        }
    }
}

fn resolve_key(
    zh: &BTreeMap<String, String>,
    en: &BTreeMap<String, String>,
    language: Language,
    key: &str,
) -> String {
    match language {
        Language::ZhCn => zh.get(key).cloned().unwrap_or_else(|| {
            warn_missing(language, key);
            key.to_string()
        }),
        Language::EnUs => match en.get(key) {
            Some(value) => value.clone(),
            None => {
                warn_missing(language, key);
                zh.get(key).cloned().unwrap_or_else(|| key.to_string())
            }
        },
    }
}

/// Look up a semantic key in the current language (falls back to zh-CN on
/// missing translations and returns the key itself if neither locale has it).
pub fn t(key: &str) -> String {
    let maps = maps();
    resolve_key(&maps.zh, &maps.en, current_language(), key)
}

pub fn translate_for(language: Language, key: &str) -> String {
    let maps = maps();
    resolve_key(&maps.zh, &maps.en, language, key)
}

/// Replace `{name}` placeholders in a template string.
pub fn interpolate(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// I18N-06: lookup + interpolation.
pub fn t_with(key: &str, args: &[(&str, &str)]) -> String {
    interpolate(&t(key), args)
}

/// I18N-06: singular/plural selection (`count == 1` uses `one_key`).
pub fn t_plural(one_key: &str, other_key: &str, count: u64) -> String {
    t(if count == 1 { one_key } else { other_key })
}

/// I18N-06: count message from paired `<base>.one` / `<base>.other` keys with
/// `{count}` interpolation. English uses the plural form, Chinese reuses the
/// same template.
pub fn t_count_for(language: Language, base: &str, count: u64) -> String {
    let suffix = if count == 1 { "one" } else { "other" };
    let key = format!("{base}.{suffix}");
    let template = {
        let maps = maps();
        let template = resolve_key(&maps.zh, &maps.en, language, &key);
        if template == key {
            // Try the bare base key for resources that have no plural pair.
            resolve_key(&maps.zh, &maps.en, language, base)
        } else {
            template
        }
    };
    interpolate(&template, &[("count", &count.to_string())])
}

pub fn t_count(base: &str, count: u64) -> String {
    t_count_for(current_language(), base, count)
}

fn match_template(pattern: &Pattern, input: &str) -> Option<Vec<String>> {
    let mut rest = input.strip_prefix(pattern.segments[0].as_str())?;
    let mut captures = Vec::with_capacity(pattern.tokens.len());
    for (index, token) in pattern.tokens.iter().enumerate() {
        let next_segment = &pattern.segments[index + 1];
        if index + 1 == pattern.tokens.len() {
            if next_segment.is_empty() {
                captures.push((token.clone(), rest.to_string()));
            } else {
                let captured = rest.strip_suffix(next_segment.as_str())?;
                captures.push((token.clone(), captured.to_string()));
            }
            rest = "";
        } else if next_segment.is_empty() {
            captures.push((token.clone(), rest.to_string()));
            rest = "";
        } else {
            let position = rest.find(next_segment.as_str())?;
            captures.push((token.clone(), rest[..position].to_string()));
            rest = &rest[position + next_segment.len()..];
        }
    }
    rest.is_empty().then_some(captures.into_iter().map(|(_, value)| value).collect())
}

fn render_pattern(pattern: &Pattern, captures: &[String]) -> String {
    let Some((_, tokens)) = parse_template(&pattern.translation) else {
        return pattern.translation.clone();
    };
    let mut out = String::new();
    let mut rest = pattern.translation.as_str();
    let mut index = 0;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let token = &after[..end];
        let value = if token.is_empty() {
            captures.get(index)
        } else if let Some(position) = pattern.tokens.iter().position(|t| t == token) {
            captures.get(position)
        } else {
            captures.get(index)
        };
        if let Some(value) = value {
            out.push_str(value);
        } else {
            out.push_str(&rest[start..start + end + 2]);
        }
        index += 1;
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    let _ = tokens;
    out
}

fn translate_source(language: Language, source: &str) -> Option<String> {
    let maps = maps();
    if let Some(key) = maps.reverse_zh.get(source) {
        return Some(resolve_key(&maps.zh, &maps.en, language, key));
    }
    for pattern in &maps.patterns {
        if let Some(captures) = match_template(pattern, source) {
            return Some(render_pattern(pattern, &captures));
        }
    }
    None
}

/// I18N-13: pseudo-localization for QA and screenshots. Accented ASCII letters
/// plus enclosing markers make truncation and hardcoded strings easy to spot;
/// non-Latin text (e.g. untranslated CJK) is deliberately left visible.
pub fn pseudo_localize(source: &str) -> String {
    let mut out = String::with_capacity(source.len() + 4);
    out.push('⟦');
    for ch in source.chars() {
        let mapped = match ch {
            'a' => 'á',
            'e' => 'é',
            'i' => 'í',
            'o' => 'ö',
            'u' => 'ü',
            'A' => 'Á',
            'E' => 'É',
            'I' => 'Í',
            'O' => 'Ö',
            'U' => 'Ü',
            other => other,
        };
        out.push(mapped);
    }
    out.push('⟧');
    out
}

/// Translate a zh-CN source string through the reverse resource index and
/// dynamic templates. Unknown strings (including user content) pass through
/// unchanged.
pub fn render_for(language: Language, source: &str, pseudo: bool) -> String {
    if source.is_empty() {
        return String::new();
    }
    let base_language = if pseudo { Language::EnUs } else { language };
    if base_language == Language::ZhCn {
        return source.to_string();
    }
    let translated = translate_source(base_language, source).unwrap_or_else(|| source.to_string());
    if pseudo {
        pseudo_localize(&translated)
    } else {
        translated
    }
}

pub fn tr_for(language: Language, source: &str) -> String {
    render_for(language, source, false)
}

pub fn tr(source: &str) -> String {
    render_for(current_language(), source, pseudo_requested())
}

/* --------------------------- I18N-11 formatting --------------------------- */

fn group_thousands(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (bytes.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Locale-aware integer formatting with thousands separators.
pub fn format_number_for(language: Language, value: u64) -> String {
    let _ = language;
    group_thousands(&value.to_string())
}

pub fn format_number(value: u64) -> String {
    format_number_for(current_language(), value)
}

/// Locale-aware fixed-decimal formatting with thousands separators.
pub fn format_decimal_for(language: Language, value: f64, decimals: usize) -> String {
    let _ = language;
    if !value.is_finite() {
        return value.to_string();
    }
    let raw = format!("{value:.decimals$}");
    let (integer, fraction) = raw.split_once('.').unwrap_or((&raw, ""));
    let negative = integer.starts_with('-');
    let digits = integer.trim_start_matches('-');
    let grouped = group_thousands(digits);
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped);
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

pub fn format_decimal(value: f64, decimals: usize) -> String {
    format_decimal_for(current_language(), value, decimals)
}

/// Locale-aware byte size formatting (binary units).
pub fn format_bytes_for(language: Language, bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return match language {
            Language::ZhCn => format!("{bytes} 字节"),
            Language::EnUs => format!("{bytes} B"),
        };
    }
    format!("{} {}", format_decimal_for(language, value, if value >= 100.0 { 0 } else { 1 }), UNITS[unit])
}

pub fn format_bytes(bytes: u64) -> String {
    format_bytes_for(current_language(), bytes)
}

/// Locale-aware request duration (ms / s).
pub fn format_duration_for(language: Language, ms: u64) -> String {
    if ms < 1000 {
        match language {
            Language::ZhCn => format!("{ms} 毫秒"),
            Language::EnUs => format!("{ms} ms"),
        }
    } else {
        let seconds = ms as f64 / 1000.0;
        match language {
            Language::ZhCn => format!("{} 秒", format_decimal_for(language, seconds, 2).trim_end_matches('0').trim_end_matches('.')),
            Language::EnUs => format!("{} s", format_decimal_for(language, seconds, 2).trim_end_matches('0').trim_end_matches('.')),
        }
    }
}

pub fn format_duration(ms: u64) -> String {
    format_duration_for(current_language(), ms)
}

/// Locale-aware relative time from an age in milliseconds.
pub fn format_relative_for(language: Language, elapsed_ms: i64) -> String {
    let elapsed = elapsed_ms.unsigned_abs();
    let seconds = elapsed / 1000;
    if seconds < 60 {
        return match language {
            Language::ZhCn => "刚刚".into(),
            Language::EnUs => "just now".into(),
        };
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return match language {
            Language::ZhCn => format!("{minutes} 分钟前"),
            Language::EnUs => {
                if minutes == 1 {
                    "1 minute ago".into()
                } else {
                    format!("{minutes} minutes ago")
                }
            }
        };
    }
    let hours = minutes / 60;
    if hours < 24 {
        return match language {
            Language::ZhCn => format!("{hours} 小时前"),
            Language::EnUs => {
                if hours == 1 {
                    "1 hour ago".into()
                } else {
                    format!("{hours} hours ago")
                }
            }
        };
    }
    let days = hours / 24;
    match language {
        Language::ZhCn => format!("{days} 天前"),
        Language::EnUs => {
            if days == 1 {
                "1 day ago".into()
            } else {
                format!("{days} days ago")
            }
        }
    }
}

pub fn format_relative(elapsed_ms: i64) -> String {
    format_relative_for(current_language(), elapsed_ms)
}

/// Locale-aware UTC date/time string. Chinese uses `YYYY年M月D日 HH:MM UTC`,
/// English uses `Mon D, YYYY HH:MM UTC`.
pub fn format_datetime_utc_for(language: Language, epoch_ms: u64) -> String {
    let seconds = (epoch_ms / 1000) as i64;
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(seconds) else {
        return format!("{epoch_ms} ms");
    };
    let year = dt.year();
    let month = dt.month() as u8;
    let day = dt.day();
    let hour = dt.hour();
    let minute = dt.minute();
    match language {
        Language::ZhCn => format!("{year}年{month}月{day}日 {hour:02}:{minute:02} UTC"),
        Language::EnUs => {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                "Dec",
            ];
            let month_name = MONTHS
                .get(month.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("Jan");
            format!("{month_name} {day}, {year} {hour:02}:{minute:02} UTC")
        }
    }
}

pub fn format_datetime_utc(epoch_ms: u64) -> String {
    format_datetime_utc_for(current_language(), epoch_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = text;
        loop {
            let Some(start) = rest.find('{') else { break };
            // `{{variable}}` belongs to the request template engine, not i18n.
            if rest[start + 1..].starts_with('{') {
                if let Some(end) = rest[start + 2..].find("}}") {
                    rest = &rest[start + 2 + end + 2..];
                    continue;
                }
                break;
            }
            rest = &rest[start + 1..];
            if let Some(end) = rest.find('}') {
                out.push(rest[..end].to_string());
                rest = &rest[end + 1..];
            } else {
                break;
            }
        }
        out.sort();
        out
    }

    #[test]
    fn language_ids_and_detection_are_stable() {
        assert_eq!(Language::ZhCn.id(), "zh-CN");
        assert_eq!(Language::EnUs.id(), "en-US");
        assert_eq!(Language::from_id(" zh_CN "), Language::ZhCn);
        assert_eq!(Language::from_id("en-US"), Language::EnUs);
        assert_eq!(Language::from_id("en"), Language::EnUs);
        assert_eq!(Language::from_id("fr-FR"), Language::ZhCn);
        assert_eq!(Language::ALL.len(), 2);
        assert_eq!(
            Language::from_id(detect_system_language().id()),
            detect_system_language()
        );
    }

    #[test]
    fn locale_resources_parse_have_parity_and_translate() {
        let maps = maps();
        assert!(!maps.zh.is_empty());
        assert!(!maps.en.is_empty());
        for (key, value) in &maps.zh {
            assert!(!value.trim().is_empty(), "empty zh value for {key}");
            let Some(en) = maps.en.get(key) else {
                panic!("missing en-US key {key}");
            };
            assert!(!en.trim().is_empty(), "empty en value for {key}");
            assert_eq!(
                placeholders(value),
                placeholders(en),
                "placeholder mismatch for {key}: `{value}` vs `{en}`"
            );
        }
        for key in maps.en.keys() {
            assert!(maps.zh.contains_key(key), "extra en-US key {key}");
        }
        assert_eq!(translate_for(Language::ZhCn, "sidebar.collections"), "集合");
        assert_eq!(
            translate_for(Language::EnUs, "sidebar.collections"),
            "Collections"
        );
        assert_eq!(tr_for(Language::EnUs, "集合"), "Collections");
        assert_eq!(tr_for(Language::ZhCn, "集合"), "集合");
        assert_eq!(
            tr_for(Language::EnUs, "用户自定义名称"),
            "用户自定义名称"
        );
        assert_eq!(translate_for(Language::EnUs, "missing.key"), "missing.key");

        // Missing en translation falls back to zh-CN.
        let mut zh = BTreeMap::new();
        zh.insert("sample.key".to_string(), "中文回退".to_string());
        let en = BTreeMap::new();
        assert_eq!(
            resolve_key(&zh, &en, Language::EnUs, "sample.key"),
            "中文回退"
        );
        // Interpolation / plural helper.
        assert_eq!(
            interpolate(
                "Found {count} items in {name}",
                &[("count", "3"), ("name", "Users")]
            ),
            "Found 3 items in Users"
        );
        assert_eq!(
            interpolate("发现 {count} 个请求", &[("count", "2")]),
            "发现 2 个请求"
        );
        assert!(!t_plural("sidebar.collections", "sidebar.collections", 1).is_empty());
    }

    #[test]
    fn dynamic_patterns_pseudo_and_formats_work() {
        // Templates are matched against formatted runtime strings without
        // requiring each dynamic message to be enumerated.
        assert_eq!(
            tr_for(Language::EnUs, "当前通道：稳定版 — 仅接收经过验证的正式版本，推荐日常使用"),
            "Current channel: 稳定版 — 仅接收经过验证的正式版本，推荐日常使用"
        );
        // description itself comes from channel metadata and must be translated separately
        assert_eq!(
            tr_for(Language::EnUs, "集合「用户集合」"),
            "Collection \"用户集合\""
        );
        assert_eq!(
            tr_for(Language::EnUs, "已执行 3 / 5"),
            "3 / 5 executed"
        );
        assert_eq!(
            tr_for(Language::EnUs, "集合「用户集合」"),
            tr_for(Language::EnUs, "集合「另一个名称」").replace("另一个名称", "用户集合")
        );

        // Pseudo localization keeps untranslated CJK visible and transforms
        // translated Latin text with accents + enclosing markers.
        assert_eq!(pseudo_localize("Send"), "⟦Sénd⟧");
        assert_eq!(
            render_for(Language::EnUs, "发送", true),
            pseudo_localize(&tr_for(Language::EnUs, "发送"))
        );
        assert!(render_for(Language::EnUs, "发送", true).starts_with('⟦'));
        assert_eq!(
            render_for(Language::EnUs, "未收录的自定义名称", true),
            "⟦未收录的自定义名称⟧"
        );

        // I18N-06: plural forms (`1 request` / `2 requests`) and Chinese reuse.
        assert_eq!(
            t_count_for(Language::EnUs, "requests.count", 1),
            "1 request"
        );
        assert_eq!(
            t_count_for(Language::EnUs, "requests.count", 2),
            "2 requests"
        );
        assert_eq!(
            t_count_for(Language::ZhCn, "requests.count", 1),
            "1 个请求"
        );
        assert_eq!(
            t_count_for(Language::ZhCn, "requests.count", 3),
            "3 个请求"
        );

        // I18N-11: locale-aware number / size / duration / relative time.
        assert_eq!(format_number_for(Language::EnUs, 1234567), "1,234,567");
        assert_eq!(format_decimal_for(Language::EnUs, 1234.5, 2), "1,234.50");
        assert_eq!(format_bytes_for(Language::EnUs, 1536), "1.5 KB");
        assert_eq!(format_bytes_for(Language::ZhCn, 512), "512 字节");
        assert_eq!(format_duration_for(Language::EnUs, 128), "128 ms");
        assert_eq!(format_duration_for(Language::ZhCn, 128), "128 毫秒");
        assert_eq!(format_duration_for(Language::EnUs, 1250), "1.25 s");
        assert_eq!(
            format_relative_for(Language::EnUs, 180_000),
            "3 minutes ago"
        );
        assert_eq!(format_relative_for(Language::ZhCn, 180_000), "3 分钟前");
        assert_eq!(format_relative_for(Language::EnUs, 1_000), "just now");
        assert_eq!(
            format_datetime_utc_for(Language::EnUs, 0),
            "Jan 1, 1970 00:00 UTC"
        );
        assert_eq!(
            format_datetime_utc_for(Language::ZhCn, 0),
            "1970年1月1日 00:00 UTC"
        );
    }
}
