//! M17 i18n foundation: key-based locale resources with runtime language
//! switching, interpolation, plural selection, order-insensitive dynamic
//! message patterns, pseudo-localization and locale-aware formatting.
//!
//! Built-in resources (`locales/zh-CN.json`, `locales/en-US.json`) are embedded
//! at compile time and validated by unit tests for key parity and placeholder
//! parity. Missing keys fall back to zh-CN and log a warning once per key.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

pub const ZH_CN_JSON: &str = include_str!("../locales/zh-CN.json");
pub const EN_US_JSON: &str = include_str!("../locales/en-US.json");
/// I18N-15: schema version accepted for external locale pack files.
pub const LOCALE_PACK_FORMAT_VERSION: u32 = 1;
/// I18N-15: directory under the application data directory scanned at startup.
pub const EXTERNAL_LOCALE_DIR: &str = "locales";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Language(u8);

#[allow(non_upper_case_globals)]
impl Language {
    pub const ZhCn: Language = Language(0);
    pub const EnUs: Language = Language(1);
    pub const ALL: [Language; 2] = [Language::ZhCn, Language::EnUs];

    fn from_index(index: usize) -> Self {
        Language(index.min(u8::MAX as usize) as u8)
    }

    fn index(self) -> usize {
        self.0 as usize
    }

    pub fn id(self) -> &'static str {
        let registry = registry_read();
        registry
            .languages
            .get(self.index())
            .map(|entry| entry.id)
            .unwrap_or("zh-CN")
    }

    pub fn label(self) -> &'static str {
        let registry = registry_read();
        registry
            .languages
            .get(self.index())
            .map(|entry| entry.label)
            .unwrap_or("简体中文")
    }

    pub fn description(self) -> &'static str {
        let registry = registry_read();
        registry
            .languages
            .get(self.index())
            .map(|entry| entry.description)
            .unwrap_or("简体中文（默认）")
    }

    pub fn from_id(id: &str) -> Self {
        let normalized = normalize_locale_id(id);
        if normalized.is_empty() {
            return Language::ZhCn;
        }
        {
            let registry = registry_read();
            if let Some(index) = registry
                .languages
                .iter()
                .position(|entry| normalize_locale_id(entry.id) == normalized)
            {
                return Language::from_index(index);
            }
        }
        if normalized.starts_with("en") {
            Language::EnUs
        } else {
            Language::ZhCn
        }
    }
}

/// One dynamic source template (e.g. `集合「{}」`) together with the literal
/// segments and placeholder tokens from zh-CN. Translations are looked up per
/// language at render time so external packs and overrides work uniformly.
#[derive(Clone, Debug)]
struct Pattern {
    key: String,
    segments: Vec<String>,
    tokens: Vec<String>,
    literal_len: usize,
}

struct LocaleEntry {
    id: &'static str,
    label: &'static str,
    description: &'static str,
    messages: BTreeMap<String, String>,
    is_builtin: bool,
}

struct Registry {
    languages: Vec<LocaleEntry>,
    zh_base: BTreeMap<String, String>,
    reverse_zh: HashMap<String, String>,
    patterns: Vec<Pattern>,
    zh_override_active: bool,
}

fn parse_locale(text: &str) -> BTreeMap<String, String> {
    serde_json::from_str::<BTreeMap<String, String>>(text).unwrap_or_default()
}

fn normalize_locale_id(id: &str) -> String {
    id.trim().to_ascii_lowercase().replace('_', "-")
}

fn is_valid_locale_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 35 {
        return false;
    }
    let mut parts = id.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    if first.len() < 2
        || first.len() > 3
        || !first.chars().all(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    parts.all(|part| {
        !part.is_empty()
            && part.len() <= 8
            && part.chars().all(|c| c.is_ascii_alphanumeric())
    })
}

fn leak_str(value: String) -> &'static str {
    Box::leak(value.into_boxed_str())
}

fn build_registry() -> Registry {
    let zh_base = parse_locale(ZH_CN_JSON);
    let en = parse_locale(EN_US_JSON);
    let mut reverse_zh = HashMap::new();
    for (key, value) in &zh_base {
        reverse_zh.entry(value.clone()).or_insert_with(|| key.clone());
    }
    let patterns = build_patterns(&zh_base);
    let languages = vec![
        LocaleEntry {
            id: "zh-CN",
            label: "简体中文",
            description: "简体中文（默认）",
            messages: zh_base.clone(),
            is_builtin: true,
        },
        LocaleEntry {
            id: "en-US",
            label: "English",
            description: "English (built-in)",
            messages: en,
            is_builtin: true,
        },
    ];
    Registry {
        languages,
        zh_base,
        reverse_zh,
        patterns,
        zh_override_active: false,
    }
}

static REGISTRY: OnceLock<RwLock<Registry>> = OnceLock::new();

fn registry_lock() -> &'static RwLock<Registry> {
    REGISTRY.get_or_init(|| RwLock::new(build_registry()))
}

fn registry_read() -> RwLockReadGuard<'static, Registry> {
    registry_lock().read().unwrap_or_else(|err| err.into_inner())
}

fn registry_write() -> RwLockWriteGuard<'static, Registry> {
    registry_lock().write().unwrap_or_else(|err| err.into_inner())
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

fn build_patterns(zh: &BTreeMap<String, String>) -> Vec<Pattern> {
    let mut patterns = Vec::new();
    for (key, source) in zh {
        let Some((segments, tokens)) = parse_template(source) else {
            continue;
        };
        let literal_len: usize = segments.iter().map(String::len).sum();
        patterns.push(Pattern {
            key: key.clone(),
            segments,
            tokens,
            literal_len,
        });
    }
    // More specific templates win over generic ones.
    patterns.sort_by(|a, b| b.literal_len.cmp(&a.literal_len));
    patterns
}

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set_language(language: Language) {
    CURRENT.store(language.index(), Ordering::Relaxed);
}

pub fn current_language() -> Language {
    Language::from_index(CURRENT.load(Ordering::Relaxed))
}

/// Languages currently registered: built-in zh-CN / en-US plus any external
/// packs loaded from the data directory.
pub fn available_languages() -> Vec<Language> {
    let registry = registry_read();
    (0..registry.languages.len())
        .map(Language::from_index)
        .collect()
}

fn pseudo_requested() -> bool {
    static PSEUDO: OnceLock<bool> = OnceLock::new();
    *PSEUDO.get_or_init(|| {
        std::env::var("APILOGUE_PSEUDO_LOCALE")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"))
            .unwrap_or(false)
    })
}

fn system_locale_id() -> Option<String> {
    for var in ["APILOGUE_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(var) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            return Some(String::from_utf16_lossy(&buf[..(len - 1) as usize]));
        }
    }
    None
}

/// I18N-10: detect a supported system language. Explicit environment
/// overrides (`APILOGUE_LANG`, `LC_ALL`, `LC_MESSAGES`, `LANG`) are checked
/// first for tests / portable use; Windows uses the user default locale and
/// other platforms fall back to zh-CN. Loaded external language packs are
/// matched by locale id before built-in `en*` / zh-CN fallback.
pub fn detect_system_language() -> Language {
    let Some(id) = system_locale_id() else {
        return Language::ZhCn;
    };
    let normalized = normalize_locale_id(&id);
    {
        let registry = registry_read();
        if let Some(index) = registry
            .languages
            .iter()
            .position(|entry| normalize_locale_id(entry.id) == normalized)
        {
            return Language::from_index(index);
        }
    }
    if normalized.starts_with("en") {
        Language::EnUs
    } else {
        Language::ZhCn
    }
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

fn resolve_key(registry: &Registry, language: Language, key: &str) -> String {
    if let Some(entry) = registry.languages.get(language.index()) {
        if let Some(value) = entry.messages.get(key) {
            return value.clone();
        }
    }
    let zh_value = registry
        .languages
        .first()
        .and_then(|entry| entry.messages.get(key));
    if language != Language::ZhCn {
        warn_missing(language, key);
        if let Some(value) = zh_value {
            return value.clone();
        }
    } else {
        warn_missing(language, key);
    }
    key.to_string()
}

/// Look up a semantic key in the current language (falls back to zh-CN on
/// missing translations and returns the key itself if neither locale has it).
pub fn t(key: &str) -> String {
    let registry = registry_read();
    resolve_key(&registry, current_language(), key)
}

pub fn translate_for(language: Language, key: &str) -> String {
    let registry = registry_read();
    resolve_key(&registry, language, key)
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
        let registry = registry_read();
        let template = resolve_key(&registry, language, &key);
        if template == key {
            // Try the bare base key for resources that have no plural pair.
            resolve_key(&registry, language, base)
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

fn render_pattern(pattern: &Pattern, translation: &str, captures: &[String]) -> String {
    let mut out = String::new();
    let mut rest = translation;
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
    out
}

fn translate_source(registry: &Registry, language: Language, source: &str) -> Option<String> {
    if let Some(key) = registry.reverse_zh.get(source) {
        return Some(resolve_key(registry, language, key));
    }
    let entry = registry.languages.get(language.index())?;
    for pattern in &registry.patterns {
        if let Some(captures) = match_template(pattern, source) {
            let Some(translation) = entry.messages.get(&pattern.key) else {
                continue;
            };
            return Some(render_pattern(pattern, translation, &captures));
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
    let registry = registry_read();
    if base_language == Language::ZhCn && !registry.zh_override_active {
        return source.to_string();
    }
    let translated =
        translate_source(&registry, base_language, source).unwrap_or_else(|| source.to_string());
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

/* --------------------- I18N-15 external locale packs --------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalePackInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    pub message_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalLocaleReport {
    /// Packs that passed validation and were applied to the registry.
    pub loaded: Vec<LocalePackInfo>,
    /// Human-readable validation / IO errors (per file).
    pub errors: Vec<String>,
}

struct ValidatedPack {
    info: LocalePackInfo,
    messages: BTreeMap<String, String>,
}

fn normalize_placeholders(text: &str) -> Vec<String> {
    let mut tokens = parse_template(text)
        .map(|(_, tokens)| tokens)
        .unwrap_or_default();
    tokens.sort();
    tokens
}

/// Validate one external locale pack file. The format is versioned:
/// `{ "formatVersion": 1, "id": "ja-JP", "label": "日本語",
///    "description": "…", "messages": { key: translation } }`.
fn validate_locale_pack(
    text: &str,
    file_stem: &str,
    zh_base: &BTreeMap<String, String>,
) -> Result<ValidatedPack, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("JSON 解析失败：{err}"))?;
    let object = value
        .as_object()
        .ok_or_else(|| "根节点必须是 JSON 对象".to_string())?;
    let version = object
        .get("formatVersion")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| "缺少整数 formatVersion".to_string())?;
    if version != LOCALE_PACK_FORMAT_VERSION as u64 {
        return Err(format!(
            "不支持的 formatVersion {version}（仅支持 {LOCALE_PACK_FORMAT_VERSION}）"
        ));
    }
    let raw_id = object
        .get("id")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "缺少字符串 id".to_string())?
        .trim();
    let canonical_id = raw_id.replace('_', "-");
    if !is_valid_locale_id(&normalize_locale_id(&canonical_id)) {
        return Err(format!(
            "语言 id `{raw_id}` 格式无效（示例：ja-JP、zh-TW）"
        ));
    }
    if normalize_locale_id(&canonical_id) != normalize_locale_id(file_stem) {
        return Err(format!(
            "文件名 `{file_stem}.json` 与语言 id `{raw_id}` 不一致"
        ));
    }
    let label = object
        .get("label")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "缺少非空字符串 label".to_string())?
        .to_string();
    let description = object
        .get("description")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{label}（外部语言包）"));
    let messages_value = object
        .get("messages")
        .and_then(|value| value.as_object())
        .ok_or_else(|| "缺少对象字段 messages".to_string())?;
    if messages_value.is_empty() {
        return Err("messages 不能为空".to_string());
    }
    let mut messages = BTreeMap::new();
    for (key, value) in messages_value {
        if key.trim().is_empty() {
            return Err("messages 包含空 key".to_string());
        }
        let Some(translation) = value.as_str() else {
            return Err(format!("文案 `{key}` 的值必须是字符串"));
        };
        if translation.trim().is_empty() {
            return Err(format!("文案 `{key}` 的值不能为空"));
        }
        let Some(zh_text) = zh_base.get(key) else {
            return Err(format!("未知文案 key `{key}`"));
        };
        let expected = normalize_placeholders(zh_text);
        let actual = normalize_placeholders(translation);
        if expected != actual {
            return Err(format!(
                "文案 `{key}` 的占位符与 zh-CN 不一致（期望 {expected:?}，实际 {actual:?}）"
            ));
        }
        messages.insert(key.clone(), translation.to_string());
    }
    Ok(ValidatedPack {
        info: LocalePackInfo {
            id: canonical_id,
            label,
            description,
            message_count: messages.len(),
        },
        messages,
    })
}

fn apply_external_packs_to_registry(
    registry: &mut Registry,
    packs: Vec<ValidatedPack>,
) -> Vec<LocalePackInfo> {
    let mut loaded = Vec::new();
    for pack in packs {
        let ValidatedPack { info, messages } = pack;
        let existing = registry
            .languages
            .iter()
            .position(|entry| entry.id.eq_ignore_ascii_case(&info.id));
        if let Some(index) = existing {
            let is_builtin = registry.languages[index].is_builtin;
            if is_builtin {
                registry.languages[index].messages.extend(messages);
                if index == 0 {
                    registry.zh_override_active = true;
                }
            } else {
                let entry = &mut registry.languages[index];
                entry.id = leak_str(info.id.clone());
                entry.label = leak_str(info.label.clone());
                entry.description = leak_str(info.description.clone());
                entry.messages = messages;
            }
        } else {
            registry.languages.push(LocaleEntry {
                id: leak_str(info.id.clone()),
                label: leak_str(info.label.clone()),
                description: leak_str(info.description.clone()),
                messages,
                is_builtin: false,
            });
        }
        loaded.push(info);
    }
    loaded
}

/// I18N-15: scan `<data_dir>/locales/*.json`, validate each pack and apply the
/// valid ones. Built-in `zh-CN` / `en-US` packs override bundled messages;
/// new ids are appended and become selectable languages. Invalid files are
/// skipped and reported in `ExternalLocaleReport.errors`.
pub fn load_external_locales(data_dir: &Path) -> ExternalLocaleReport {
    let dir = data_dir.join(EXTERNAL_LOCALE_DIR);
    let mut report = ExternalLocaleReport::default();
    if !dir.is_dir() {
        return report;
    }
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(err) => {
            report
                .errors
                .push(format!("无法读取语言包目录 {}：{err}", dir.display()));
            return report;
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("json"))
                    .unwrap_or(false)
        })
        .collect();
    paths.sort();
    let zh_base = registry_read().zh_base.clone();
    let mut valid = Vec::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("")
            .to_string();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                report
                    .errors
                    .push(format!("{}：读取失败：{err}", path.display()));
                continue;
            }
        };
        match validate_locale_pack(&text, &stem, &zh_base) {
            Ok(pack) => valid.push(pack),
            Err(err) => report.errors.push(format!("{}：{err}", path.display())),
        }
    }
    if !valid.is_empty() {
        let mut registry = registry_write();
        report.loaded = apply_external_packs_to_registry(&mut registry, valid);
    }
    report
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
            _ => format!("{bytes} B"),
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
            _ => format!("{ms} ms"),
        }
    } else {
        let seconds = ms as f64 / 1000.0;
        match language {
            Language::ZhCn => format!("{} 秒", format_decimal_for(language, seconds, 2).trim_end_matches('0').trim_end_matches('.')),
            _ => format!("{} s", format_decimal_for(language, seconds, 2).trim_end_matches('0').trim_end_matches('.')),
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
            _ => "just now".into(),
        };
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return match language {
            Language::ZhCn => format!("{minutes} 分钟前"),
            _ => {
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
            _ => {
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
        _ => {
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
        _ => {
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
        let registry = registry_read();
        let zh = &registry.zh_base;
        let en = &registry.languages[1].messages;
        assert!(!zh.is_empty());
        assert!(!en.is_empty());
        for (key, value) in zh {
            assert!(!value.trim().is_empty(), "empty zh value for {key}");
            let Some(en) = en.get(key) else {
                panic!("missing en-US key {key}");
            };
            assert!(!en.trim().is_empty(), "empty en value for {key}");
            assert_eq!(
                placeholders(value),
                placeholders(en),
                "placeholder mismatch for {key}: `{value}` vs `{en}`"
            );
        }
        for key in en.keys() {
            assert!(zh.contains_key(key), "extra en-US key {key}");
        }
        drop(registry);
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
        let local_registry = Registry {
            languages: vec![
                LocaleEntry {
                    id: "zh-CN",
                    label: "简体中文",
                    description: "",
                    messages: zh,
                    is_builtin: true,
                },
                LocaleEntry {
                    id: "en-US",
                    label: "English",
                    description: "",
                    messages: en,
                    is_builtin: true,
                },
            ],
            zh_base: BTreeMap::new(),
            reverse_zh: HashMap::new(),
            patterns: Vec::new(),
            zh_override_active: false,
        };
        assert_eq!(
            resolve_key(&local_registry, Language::EnUs, "sample.key"),
            "中文回退"
        );

        // I18N-15: external locale packs load from <data_dir>/locales, support
        // new language ids (with dynamic patterns / fallback) and reject
        // wrong format versions, mismatched ids, placeholder errors and
        // unknown keys.
        let base = std::env::temp_dir().join(format!(
            "apilogue-i18n-pack-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let locales_dir = base.join(EXTERNAL_LOCALE_DIR);
        std::fs::create_dir_all(&locales_dir).expect("create locales dir");
        std::fs::write(
            locales_dir.join("qaa-Test.json"),
            r#"{
                "formatVersion": 1,
                "id": "qaa-Test",
                "label": "Qaa Test",
                "description": "Qaa test pack",
                "messages": {
                    "sidebar.collections": "Qaa Collections",
                    "ui.collection": "Qaa <{}>"
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            locales_dir.join("qab-Old.json"),
            r#"{"formatVersion":2,"id":"qab-Old","label":"Old","messages":{"sidebar.collections":"Old"}}"#,
        )
        .unwrap();
        std::fs::write(
            locales_dir.join("qac-Case.json"),
            r#"{"formatVersion":1,"id":"qac-Other","label":"Case","messages":{"sidebar.collections":"Case"}}"#,
        )
        .unwrap();
        std::fs::write(
            locales_dir.join("qad-Place.json"),
            r#"{"formatVersion":1,"id":"qad-Place","label":"Place","messages":{"requests.count.one":"Qaa {wrong}"}}"#,
        )
        .unwrap();
        std::fs::write(
            locales_dir.join("qae-Unknown.json"),
            r#"{"formatVersion":1,"id":"qae-Unknown","label":"Unknown","messages":{"no.such.key":"Unknown"}}"#,
        )
        .unwrap();
        std::fs::write(locales_dir.join("qaf-BadJson.json"), "{not json").unwrap();
        let report = load_external_locales(&base);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(report.loaded.len(), 1, "{:?}", report.errors);
        assert_eq!(report.loaded[0].id, "qaa-Test");
        assert_eq!(report.loaded[0].message_count, 2);
        assert_eq!(report.errors.len(), 5, "{:?}", report.errors);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("不支持的 formatVersion 2")));
        assert!(report.errors.iter().any(|error| error.contains("不一致")));
        assert!(report.errors.iter().any(|error| error.contains("占位符")));
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("未知文案 key")));
        assert!(report.errors.iter().any(|error| error.contains("JSON 解析失败")));

        let external = Language::from_id(" qaa_test ");
        assert_ne!(external, Language::ZhCn);
        assert_ne!(external, Language::EnUs);
        assert_eq!(external.id(), "qaa-Test");
        assert_eq!(external.label(), "Qaa Test");
        assert_eq!(external.description(), "Qaa test pack");
        assert!(available_languages().contains(&external));
        assert_eq!(
            translate_for(external, "sidebar.collections"),
            "Qaa Collections"
        );
        assert_eq!(tr_for(external, "集合"), "Qaa Collections");
        assert_eq!(tr_for(external, "集合「用户集合」"), "Qaa <用户集合>");
        assert_eq!(
            translate_for(external, "requests.count.one"),
            translate_for(Language::ZhCn, "requests.count.one")
        );
        assert_eq!(tr_for(external, "用户自定义名称"), "用户自定义名称");

        // External packs may also override built-in messages.
        let mut override_registry = build_registry();
        let pack = validate_locale_pack(
            r#"{"formatVersion":1,"id":"en-US","label":"English","messages":{"sidebar.collections":"Overridden"}}"#,
            "en-US",
            &override_registry.zh_base,
        )
        .unwrap();
        apply_external_packs_to_registry(&mut override_registry, vec![pack]);
        assert_eq!(
            resolve_key(&override_registry, Language::EnUs, "sidebar.collections"),
            "Overridden"
        );
        let zh_pack = validate_locale_pack(
            r#"{"formatVersion":1,"id":"zh-CN","label":"简体中文","messages":{"sidebar.collections":"合集"}}"#,
            "zh-CN",
            &override_registry.zh_base,
        )
        .unwrap();
        apply_external_packs_to_registry(&mut override_registry, vec![zh_pack]);
        assert!(override_registry.zh_override_active);
        assert_eq!(
            resolve_key(&override_registry, Language::ZhCn, "sidebar.collections"),
            "合集"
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
