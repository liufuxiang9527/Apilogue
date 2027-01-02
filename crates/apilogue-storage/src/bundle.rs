//! `.apilogue` configuration bundle export / import (IO-10 / IO-11 / IO-18).
//!
//! A bundle is a single JSON document containing collections, environments,
//! globals, workspace settings and (optionally) history. Export redacts
//! credentials and secret values by default; import supports merge, replace
//! and save-as-copy modes and always validates the whole document before any
//! mutation is applied.

use crate::{
    AppStateData, AuthData, CollectionData, DocCommentData, EnvironmentData, FormFieldData,
    HistoryEntry, SseSavedRequestData, VariableData, WebDavData, WebSocketSavedRequestData,
};
use base64::Engine as _;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

pub const BUNDLE_FORMAT: &str = "apilogue-bundle";
/// Envelope / format version (IO-10). Kept stable for wire compatibility.
pub const BUNDLE_VERSION: u32 = 1;
/// Payload schema version (IO-12). v1 = legacy bundles without checksum;
/// v2 = current schema with `checksum` (SHA-256 of the normalized payload).
pub const BUNDLE_SCHEMA_VERSION: u32 = 2;
/// Checksum algorithm identifier written into bundle metadata.
pub const BUNDLE_CHECKSUM_ALGORITHM: &str = "sha256";
/// Optional bundle source signature algorithm (`Ed25519` over the payload
/// checksum, base64 encoded public key / signature).
pub const BUNDLE_SIGNATURE_ALGORITHM: &str = "ed25519";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BundleSignature {
    pub algorithm: String,
    pub public_key: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BundleSettings {
    pub theme: String,
    pub active_environment: String,
    pub method: String,
    pub url: String,
    pub headers_text: String,
    pub body_text: String,
    pub body_mode: String,
    /// GraphQL query document (PRO-07).
    pub graphql_query: String,
    /// GraphQL variables JSON (PRO-07).
    pub graphql_variables: String,
    pub form_fields: Vec<FormFieldData>,
    pub binary_path: String,
    pub pre_request_script: String,
    pub test_script: String,
    pub auth: AuthData,
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    pub max_redirects: u32,
    pub verify_tls: bool,
    pub proxy: String,
    pub http_version: String,
    pub webdav: WebDavData,
    pub open_tabs: Vec<String>,
    pub active_request: Option<String>,
    pub script_timeout_ms: u64,
    pub script_memory_limit_mb: u32,
    pub scripts_enabled: bool,
    pub runner_stop_on_script_error: bool,
}

impl Default for BundleSettings {
    fn default() -> Self {
        Self {
            theme: "midnight".into(),
            active_environment: String::new(),
            method: "POST".into(),
            url: String::new(),
            headers_text: String::new(),
            body_text: String::new(),
            body_mode: String::new(),
            graphql_query: String::new(),
            graphql_variables: String::new(),
            form_fields: Vec::new(),
            binary_path: String::new(),
            pre_request_script: String::new(),
            test_script: String::new(),
            auth: AuthData::default(),
            timeout_ms: 30_000,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: String::new(),
            http_version: "auto".into(),
            webdav: WebDavData::default(),
            open_tabs: Vec::new(),
            active_request: None,
            script_timeout_ms: 5_000,
            script_memory_limit_mb: 64,
            scripts_enabled: true,
            runner_stop_on_script_error: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BundleData {
    pub format: String,
    pub version: u32,
    /// IO-12 payload schema version (current = [`BUNDLE_SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// IO-12 SHA-256 hex checksum of the normalized bundle payload with an
    /// empty `checksum` field. Empty on legacy v1 bundles.
    pub checksum: String,
    pub app_version: String,
    /// Unix milliseconds when the bundle was exported.
    pub exported_at: u64,
    pub includes_history: bool,
    pub includes_credentials: bool,
    pub collections: Vec<CollectionData>,
    pub environments: Vec<EnvironmentData>,
    pub globals: Vec<VariableData>,
    pub settings: BundleSettings,
    pub history: Vec<HistoryEntry>,
    /// Saved WebSocket request presets (`state.websocket.saved`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub websocket_saved: Vec<WebSocketSavedRequestData>,
    /// Saved SSE request presets (`state.sse.saved`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sse_saved: Vec<SseSavedRequestData>,
    /// Collection documentation review comments (`state.doc_comments`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doc_comments: Vec<DocCommentData>,
    /// Optional Ed25519 source signature over the payload checksum.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<BundleSignature>,
    /// IO-12 validation / migration notes for the importer (not serialized).
    #[serde(skip)]
    pub validation_notes: Vec<String>,
}

impl Default for BundleData {
    fn default() -> Self {
        Self {
            format: BUNDLE_FORMAT.into(),
            version: BUNDLE_VERSION,
            schema_version: BUNDLE_SCHEMA_VERSION,
            checksum: String::new(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            exported_at: 0,
            includes_history: false,
            includes_credentials: false,
            collections: Vec::new(),
            environments: Vec::new(),
            globals: Vec::new(),
            settings: BundleSettings::default(),
            history: Vec::new(),
            websocket_saved: Vec::new(),
            sse_saved: Vec::new(),
            doc_comments: Vec::new(),
            signature: None,
            validation_notes: Vec::new(),
        }
    }
}

/// IO-12: SHA-256 checksum (lowercase hex) of the bundle payload with the
/// `checksum` field cleared. Format: `sha256:<64 hex>`? No — the raw 64-char
/// hex digest is stored in `checksum` (algorithm documented in
/// [`BUNDLE_CHECKSUM_ALGORITHM`]).
pub fn bundle_checksum(bundle: &BundleData) -> String {
    use sha2::{Digest, Sha256};
    let mut copy = bundle.clone();
    copy.checksum.clear();
    copy.signature = None;
    copy.validation_notes.clear();
    let bytes = serde_json::to_vec(&copy).unwrap_or_default();
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BundleExportOptions {
    pub include_history: bool,
    pub include_credentials: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BundleImportMode {
    /// Append non-conflicting collections / environments / variables and new history.
    Merge,
    /// Replace local configuration and settings with the bundle.
    Replace,
    /// Add copies of bundle collections / environments with fresh ids and names.
    Copy,
}

/// Which collections / environments inside a bundle should be imported
/// (IO-13 incremental configuration import). Empty lists mean "none selected".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BundleSelection {
    pub collections: Vec<String>,
    pub environments: Vec<String>,
}

impl BundleSelection {
    /// Select every collection and environment contained in `bundle`.
    pub fn all(bundle: &BundleData) -> Self {
        Self {
            collections: bundle.collections.iter().map(|c| c.id.clone()).collect(),
            environments: bundle.environments.iter().map(|e| e.id.clone()).collect(),
        }
    }

    pub fn selects_collection(&self, id: &str) -> bool {
        self.collections.iter().any(|selected| selected == id)
    }

    pub fn selects_environment(&self, id: &str) -> bool {
        self.environments.iter().any(|selected| selected == id)
    }

    /// Whether every collection and environment in the bundle is selected.
    pub fn selects_all(&self, bundle: &BundleData) -> bool {
        bundle
            .collections
            .iter()
            .all(|c| self.selects_collection(&c.id))
            && bundle
                .environments
                .iter()
                .all(|e| self.selects_environment(&e.id))
    }

    /// Whether at least one importable item is selected. A bundle containing
    /// only globals / settings has no dependents and is always importable.
    pub fn has_importable_selection(&self, bundle: &BundleData) -> bool {
        if bundle.collections.is_empty() && bundle.environments.is_empty() {
            return true;
        }
        bundle
            .collections
            .iter()
            .any(|c| self.selects_collection(&c.id))
            || bundle
                .environments
                .iter()
                .any(|e| self.selects_environment(&e.id))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BundleApplySummary {
    pub collections_added: usize,
    pub collections_skipped: usize,
    pub requests_added: usize,
    pub environments_added: usize,
    pub environments_skipped: usize,
    pub globals_added: usize,
    pub globals_skipped: usize,
    pub history_added: usize,
    pub settings_replaced: bool,
    /// True when Replace only applied the selected subset instead of replacing
    /// the whole local configuration (IO-13).
    pub partial_selection: bool,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Build a bundle from the current persisted state.
pub fn bundle_from_state(state: &AppStateData, options: BundleExportOptions) -> BundleData {
    let mut bundle = BundleData {
        exported_at: now_millis(),
        includes_history: options.include_history,
        includes_credentials: options.include_credentials,
        collections: state.collections.clone(),
        environments: state.environments.clone(),
        globals: state.globals.clone(),
        settings: BundleSettings {
            theme: state.theme.clone(),
            active_environment: state.active_environment.clone(),
            method: state.method.clone(),
            url: state.url.clone(),
            headers_text: state.headers_text.clone(),
            body_text: state.body_text.clone(),
            body_mode: state.body_mode.clone(),
            graphql_query: state.graphql_query.clone(),
            graphql_variables: state.graphql_variables.clone(),
            form_fields: state.form_fields.clone(),
            binary_path: state.binary_path.clone(),
            pre_request_script: state.pre_request_script.clone(),
            test_script: state.test_script.clone(),
            auth: state.auth.clone(),
            timeout_ms: state.timeout_ms,
            follow_redirects: state.follow_redirects,
            max_redirects: state.max_redirects,
            verify_tls: state.verify_tls,
            proxy: state.proxy.clone(),
            http_version: state.http_version.clone(),
            webdav: state.webdav.clone(),
            open_tabs: state.open_tabs.clone(),
            active_request: state.active_request.clone(),
            script_timeout_ms: state.script_timeout_ms,
            script_memory_limit_mb: state.script_memory_limit_mb,
            scripts_enabled: state.scripts_enabled,
            runner_stop_on_script_error: state.runner_stop_on_script_error,
        },
        history: if options.include_history {
            state.history.clone()
        } else {
            Vec::new()
        },
        websocket_saved: state.websocket.saved.clone(),
        sse_saved: state.sse.saved.clone(),
        doc_comments: state.doc_comments.clone(),
        ..BundleData::default()
    };
    bundle.version = BUNDLE_VERSION;
    bundle.format = BUNDLE_FORMAT.into();
    bundle.schema_version = BUNDLE_SCHEMA_VERSION;
    // ENV-10: persisted bundles use the initial value (not the local current override).
    for collection in &mut bundle.collections {
        for var in &mut collection.variables {
            if let Some(initial) = &var.initial_value {
                var.value = initial.clone();
            }
        }
    }
    for env in &mut bundle.environments {
        for var in &mut env.variables {
            if let Some(initial) = &var.initial_value {
                var.value = initial.clone();
            }
        }
    }
    for var in &mut bundle.globals {
        if let Some(initial) = &var.initial_value {
            var.value = initial.clone();
        }
    }
    if !options.include_credentials {
        scrub_bundle_credentials(&mut bundle);
    }
    bundle.checksum = bundle_checksum(&bundle);
    bundle
}

fn is_template_reference(value: &str) -> bool {
    value.contains("{{") && value.contains("}}")
}

fn scrub_auth(auth: &mut AuthData) {
    for field in [
        &mut auth.token,
        &mut auth.password,
        &mut auth.api_key_value,
        &mut auth.oauth_client_secret,
        &mut auth.oauth_access_token,
        &mut auth.oauth_refresh_token,
        &mut auth.aws_secret_access_key,
        &mut auth.aws_session_token,
        &mut auth.oauth1_consumer_secret,
        &mut auth.oauth1_token,
        &mut auth.oauth1_token_secret,
        &mut auth.hawk_key,
    ] {
        if !field.trim().is_empty() && !is_template_reference(field) {
            field.clear();
        }
    }
}

fn scrub_bundle_credentials(bundle: &mut BundleData) {
    scrub_auth(&mut bundle.settings.auth);
    for collection in &mut bundle.collections {
        scrub_auth(&mut collection.auth);
        for folder in &mut collection.folders {
            scrub_auth(&mut folder.auth);
        }
        for var in &mut collection.variables {
            if var.secret {
                var.value.clear();
                var.initial_value = None;
            }
        }
        for request in &mut collection.requests {
            scrub_auth(&mut request.auth);
        }
    }
    bundle.settings.webdav.password.clear();
    bundle.settings.webdav.e2e_password.clear();
    for env in &mut bundle.environments {
        for var in &mut env.variables {
            if var.secret {
                var.value.clear();
                var.initial_value = None;
            }
        }
    }
    for var in &mut bundle.globals {
        if var.secret {
            var.value.clear();
            var.initial_value = None;
        }
    }
    for saved in &mut bundle.websocket_saved {
        saved.url = crate::git_store::scrub_url_for_git(&saved.url);
        saved.headers_text =
            crate::git_store::scrub_headers_text_for_git(&saved.headers_text);
    }
    for saved in &mut bundle.sse_saved {
        saved.url = crate::git_store::scrub_url_for_git(&saved.url);
        saved.headers_text =
            crate::git_store::scrub_headers_text_for_git(&saved.headers_text);
    }
}

fn bundle_signature_message(checksum: &str) -> Vec<u8> {
    format!("apilogue-bundle-v1:{checksum}").into_bytes()
}

fn decode_bundle_public_key(public_key_base64: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(public_key_base64.trim())
        .map_err(|err| format!("公钥 Base64 无效：{err}"))
}

fn parse_bundle_signing_key(pkcs8_base64: &str) -> Result<Ed25519KeyPair, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(pkcs8_base64.trim())
        .map_err(|err| format!("私钥 Base64 无效：{err}"))?;
    Ed25519KeyPair::from_pkcs8(&bytes).map_err(|err| format!("私钥不是有效的 Ed25519 PKCS#8 密钥：{err}"))
}

/// Generate a fresh Ed25519 signing key pair for configuration bundles.
/// Returns `(private_key_pkcs8_base64, public_key_base64)`.
pub fn generate_bundle_signing_key() -> Result<(String, String), String> {
    let rng = SystemRandom::new();
    let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
        .map_err(|err| format!("生成 Ed25519 密钥失败：{err}"))?;
    let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
        .map_err(|err| format!("解析生成的 Ed25519 密钥失败：{err}"))?;
    Ok((
        base64::engine::general_purpose::STANDARD.encode(pkcs8.as_ref()),
        base64::engine::general_purpose::STANDARD.encode(pair.public_key().as_ref()),
    ))
}

/// SHA-256 hex fingerprint of a base64 Ed25519 public key.
pub fn bundle_public_key_fingerprint(public_key_base64: &str) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = decode_bundle_public_key(public_key_base64)?;
    let digest = Sha256::digest(&bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

pub(crate) fn sign_bundle_checksum(
    checksum: &str,
    signing_key_pkcs8_base64: &str,
) -> Result<BundleSignature, String> {
    let pair = parse_bundle_signing_key(signing_key_pkcs8_base64)?;
    let public_key = base64::engine::general_purpose::STANDARD
        .encode(pair.public_key().as_ref());
    let message = bundle_signature_message(checksum);
    let signature = pair.sign(&message);
    Ok(BundleSignature {
        algorithm: BUNDLE_SIGNATURE_ALGORITHM.into(),
        public_key,
        value: base64::engine::general_purpose::STANDARD.encode(signature.as_ref()),
    })
}

pub(crate) fn verify_bundle_signature(
    checksum: &str,
    signature: &BundleSignature,
) -> Result<(), String> {
    if signature.algorithm.trim().to_ascii_lowercase() != BUNDLE_SIGNATURE_ALGORITHM {
        return Err(format!(
            "不支持的签名算法 `{}`（仅支持 {BUNDLE_SIGNATURE_ALGORITHM}）",
            signature.algorithm
        ));
    }
    let public_key = decode_bundle_public_key(&signature.public_key)?;
    let value = base64::engine::general_purpose::STANDARD
        .decode(signature.value.trim())
        .map_err(|err| format!("签名 Base64 无效：{err}"))?;
    let message = bundle_signature_message(checksum);
    UnparsedPublicKey::new(&ED25519, &public_key)
        .verify(&message, &value)
        .map_err(|_| "签名与数据包内容或公钥不匹配".to_string())
}

/// Serialize a bundle as pretty JSON (`.apilogue` file content). IO-12: always
/// stamps the current schema version and a fresh SHA-256 checksum.
pub fn bundle_to_json(bundle: &BundleData) -> Result<String, String> {
    bundle_to_json_with_signature(bundle, None)
}

/// Serialize a bundle and optionally append an Ed25519 source signature using
/// `signing_key_pkcs8_base64` (PKCS#8 DER Base64). Passing `None` strips any
/// previous signature so stale signatures are never re-exported.
pub fn bundle_to_json_with_signature(
    bundle: &BundleData,
    signing_key_pkcs8_base64: Option<&str>,
) -> Result<String, String> {
    let mut normalized = bundle.clone();
    normalized.format = BUNDLE_FORMAT.into();
    normalized.version = BUNDLE_VERSION;
    normalized.schema_version = BUNDLE_SCHEMA_VERSION;
    normalized.validation_notes.clear();
    normalized.checksum = bundle_checksum(&normalized);
    normalized.signature = match signing_key_pkcs8_base64
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) => Some(sign_bundle_checksum(&normalized.checksum, key)?),
        None => None,
    };
    crate::stable_pretty_json(&normalized).map_err(|e| format!("序列化数据包失败：{e}"))
}

/// Parse and validate an `.apilogue` JSON document (IO-12):
/// - envelope `format` / `version` checks;
/// - `schema_version` future rejection and legacy v1 migration;
/// - SHA-256 `checksum` verification for schema v2+ (legacy v1 without
///   checksum is accepted with a validation note).
pub fn parse_bundle_json(text: &str) -> Result<BundleData, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| format!("数据包不是合法 JSON：{e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "不是有效的 Apilogue 数据包：顶层应为 JSON 对象".to_string())?;
    let format = obj.get("format").and_then(Value::as_str).unwrap_or("");
    if format != BUNDLE_FORMAT {
        return Err(format!(
            "不是 Apilogue 配置数据包（format 应为 \"{BUNDLE_FORMAT}\"）"
        ));
    }
    let version = obj
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(|| "数据包缺少有效的 version 字段".to_string())?;
    if version == 0 {
        return Err("数据包 version 必须从 1 开始".into());
    }
    if version > BUNDLE_VERSION as u64 {
        return Err(format!(
            "数据包版本 {version} 高于当前支持版本 {BUNDLE_VERSION}，请升级 Apilogue 后再导入"
        ));
    }
    // IO-12: inspect raw schema_version before deserialization so legacy
    // bundles (missing field) are detected instead of taking Default.
    let raw_schema = match obj.get("schema_version") {
        None | Some(Value::Null) => 1u64,
        Some(Value::Number(n)) => n
            .as_u64()
            .ok_or_else(|| "数据包 schema_version 字段无效（应为非负整数）".to_string())?,
        Some(_) => {
            return Err("数据包 schema_version 字段无效（应为非负整数）".into());
        }
    };
    if raw_schema == 0 {
        return Err("数据包 schema_version 必须从 1 开始".into());
    }
    if raw_schema > BUNDLE_SCHEMA_VERSION as u64 {
        return Err(format!(
            "数据包 schema 版本 {raw_schema} 高于当前支持版本 {BUNDLE_SCHEMA_VERSION}，请升级 Apilogue 后再导入"
        ));
    }
    let raw_checksum = match obj.get("checksum") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_ascii_lowercase(),
        Some(_) => return Err("数据包 checksum 字段无效（应为字符串）".into()),
    };
    if raw_schema >= 2 && raw_checksum.is_empty() {
        return Err("数据包缺少 checksum 校验和字段，无法验证完整性".into());
    }
    let mut bundle: BundleData = serde_json::from_value(value)
        .map_err(|e| format!("数据包字段格式无效：{e}"))?;
    bundle.validation_notes.clear();
    if raw_schema < 2 {
        bundle.validation_notes.push(format!(
            "旧版数据包 schema v{raw_schema} 已按兼容规则升级到 v{BUNDLE_SCHEMA_VERSION}"
        ));
    }
    if raw_checksum.is_empty() {
        bundle.checksum.clear();
        bundle
            .validation_notes
            .push("旧版数据包未包含 SHA-256 校验和，已通过向后兼容校验".to_string());
    } else {
        let expected = bundle_checksum(&bundle);
        if expected != raw_checksum {
            return Err(format!(
                "数据包校验和不匹配（SHA-256 校验失败：文件中为 {}…，实际应为 {}…），文件可能已损坏或被修改",
                &raw_checksum[..raw_checksum.len().min(12)],
                &expected[..expected.len().min(12)]
            ));
        }
        bundle.checksum = raw_checksum;
    }
    if let Some(signature) = &bundle.signature {
        if bundle.checksum.is_empty() {
            return Err("数据包来源签名校验失败：缺少 checksum 校验和".into());
        }
        verify_bundle_signature(&bundle.checksum, signature)
            .map_err(|err| format!("数据包来源签名校验失败：{err}"))?;
    }
    bundle.schema_version = BUNDLE_SCHEMA_VERSION;
    if bundle.collections.is_empty()
        && bundle.environments.is_empty()
        && bundle.globals.is_empty()
    {
        return Err("数据包中没有任何集合、环境或全局变量".into());
    }
    Ok(bundle)
}

fn unique_copy_name(existing: &[String], base: &str) -> String {
    if !existing.iter().any(|n| n == base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} ({n})");
        if !existing.iter().any(|x| x == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn unique_global_key(existing: &[VariableData], base: &str) -> String {
    if !existing.iter().any(|g| g.key == base) {
        return base.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base}_{n}");
        if !existing.iter().any(|g| g.key == candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Apply a validated bundle to `state` in memory (no disk IO). Callers persist
/// the state afterwards; parse/validation failures happen before this point, so
/// a rejected bundle never mutates local data.
pub fn apply_bundle(
    state: &mut AppStateData,
    bundle: &BundleData,
    mode: BundleImportMode,
    next_id: &mut dyn FnMut(&str) -> String,
) -> BundleApplySummary {
    let selection = BundleSelection::all(bundle);
    apply_bundle_with_selection(state, bundle, mode, &selection, next_id)
}

/// Apply only the selected collections / environments of a validated bundle
/// (IO-13 incremental import). Merge and Copy simply ignore unselected items.
/// Replace with a full selection keeps the classic whole-configuration replace;
/// Replace with a partial selection replaces matching local items by id (or
/// appends new ones) and leaves unselected local items, globals, history and
/// settings untouched.
pub fn apply_bundle_with_selection(
    state: &mut AppStateData,
    bundle: &BundleData,
    mode: BundleImportMode,
    selection: &BundleSelection,
    next_id: &mut dyn FnMut(&str) -> String,
) -> BundleApplySummary {
    let mut summary = BundleApplySummary::default();
    match mode {
        BundleImportMode::Merge => {
            for collection in bundle
                .collections
                .iter()
                .filter(|c| selection.selects_collection(&c.id))
            {
                if state.collections.iter().any(|c| c.id == collection.id) {
                    summary.collections_skipped += 1;
                    continue;
                }
                summary.collections_added += 1;
                summary.requests_added += collection.requests.len();
                state.collections.push(collection.clone());
            }
            for env in bundle
                .environments
                .iter()
                .filter(|e| selection.selects_environment(&e.id))
            {
                if state.environments.iter().any(|e| e.id == env.id) {
                    summary.environments_skipped += 1;
                    continue;
                }
                summary.environments_added += 1;
                state.environments.push(env.clone());
            }
            for global in &bundle.globals {
                if state.globals.iter().any(|g| g.key == global.key) {
                    summary.globals_skipped += 1;
                    continue;
                }
                summary.globals_added += 1;
                state.globals.push(global.clone());
            }
            for entry in &bundle.history {
                if state.history.iter().any(|h| h == entry) {
                    continue;
                }
                state.history.push(entry.clone());
                summary.history_added += 1;
            }
            let history_max = state.cleanup.normalized().history_max as usize;
            state.history.truncate(history_max);
            for saved in &bundle.websocket_saved {
                if !state.websocket.saved.iter().any(|existing| existing.id == saved.id) {
                    state.websocket.saved.push(saved.clone());
                }
            }
            state.websocket.saved.truncate(50);
            for saved in &bundle.sse_saved {
                if !state.sse.saved.iter().any(|existing| existing.id == saved.id) {
                    state.sse.saved.push(saved.clone());
                }
            }
            state.sse.saved.truncate(50);
            for comment in &bundle.doc_comments {
                if !state
                    .doc_comments
                    .iter()
                    .any(|existing| existing.id == comment.id)
                {
                    state.doc_comments.push(comment.clone());
                }
            }
        }
        BundleImportMode::Replace => {
            if selection.selects_all(bundle) {
                state.collections = bundle.collections.clone();
                state.environments = bundle.environments.clone();
                state.globals = bundle.globals.clone();
                let s = &bundle.settings;
                state.theme = s.theme.clone();
                state.method = s.method.clone();
                state.url = s.url.clone();
                state.headers_text = s.headers_text.clone();
                state.body_text = s.body_text.clone();
                state.body_mode = s.body_mode.clone();
                state.graphql_query = s.graphql_query.clone();
                state.graphql_variables = s.graphql_variables.clone();
                state.form_fields = s.form_fields.clone();
                state.binary_path = s.binary_path.clone();
                state.pre_request_script = s.pre_request_script.clone();
                state.test_script = s.test_script.clone();
                state.auth = s.auth.clone();
                state.timeout_ms = s.timeout_ms.max(1);
                state.follow_redirects = s.follow_redirects;
                state.max_redirects = s.max_redirects.clamp(1, 50);
                state.verify_tls = s.verify_tls;
                state.proxy = s.proxy.clone();
                state.http_version = s.http_version.clone();
                state.webdav = s.webdav.clone();
                state.open_tabs = s.open_tabs.clone();
                state.active_request = s.active_request.clone();
                state.script_timeout_ms = s.script_timeout_ms.clamp(50, 600_000);
                state.script_memory_limit_mb = s.script_memory_limit_mb.min(4096);
                state.scripts_enabled = s.scripts_enabled;
                state.runner_stop_on_script_error = s.runner_stop_on_script_error;
                state.active_environment = if state
                    .environments
                    .iter()
                    .any(|e| e.id == s.active_environment)
                {
                    s.active_environment.clone()
                } else {
                    state
                        .environments
                        .first()
                        .map(|e| e.id.clone())
                        .unwrap_or_default()
                };
                if bundle.includes_history {
                    summary.history_added = bundle.history.len();
                    state.history = bundle.history.clone();
                }
                if !bundle.websocket_saved.is_empty() {
                    state.websocket.saved = bundle.websocket_saved.clone();
                    state.websocket.saved.truncate(50);
                }
                if !bundle.sse_saved.is_empty() {
                    state.sse.saved = bundle.sse_saved.clone();
                    state.sse.saved.truncate(50);
                }
                if !bundle.doc_comments.is_empty() {
                    state.doc_comments = bundle.doc_comments.clone();
                }
                summary.collections_added = bundle.collections.len();
                summary.requests_added = bundle.collections.iter().map(|c| c.requests.len()).sum();
                summary.environments_added = bundle.environments.len();
                summary.globals_added = bundle.globals.len();
                summary.settings_replaced = true;
            } else {
                summary.partial_selection = true;
                for collection in bundle
                    .collections
                    .iter()
                    .filter(|c| selection.selects_collection(&c.id))
                {
                    summary.collections_added += 1;
                    summary.requests_added += collection.requests.len();
                    if let Some(pos) = state
                        .collections
                        .iter()
                        .position(|c| c.id == collection.id)
                    {
                        state.collections[pos] = collection.clone();
                    } else {
                        state.collections.push(collection.clone());
                    }
                }
                for env in bundle
                    .environments
                    .iter()
                    .filter(|e| selection.selects_environment(&e.id))
                {
                    summary.environments_added += 1;
                    if let Some(pos) = state.environments.iter().position(|e| e.id == env.id) {
                        state.environments[pos] = env.clone();
                    } else {
                        state.environments.push(env.clone());
                    }
                }
                if !state
                    .environments
                    .iter()
                    .any(|e| e.id == state.active_environment)
                {
                    state.active_environment = state
                        .environments
                        .first()
                        .map(|e| e.id.clone())
                        .unwrap_or_default();
                }
            }
        }
        BundleImportMode::Copy => {
            let mut copied_comment_targets: Vec<(
                String,
                String,
                Vec<(String, String)>,
                Vec<(String, String)>,
            )> = Vec::new();
            for collection in bundle
                .collections
                .iter()
                .filter(|c| selection.selects_collection(&c.id))
            {
                let original_collection_id = collection.id.clone();
                let mut copy = collection.clone();
                copy.id = next_id("col");
                let base = format!("{}（副本）", collection.name);
                let names: Vec<String> = state
                    .collections
                    .iter()
                    .map(|c| c.name.clone())
                    .collect();
                copy.name = unique_copy_name(&names, &base);
                let mut folder_map: Vec<(String, String)> = Vec::new();
                for folder in &mut copy.folders {
                    let old = folder.id.clone();
                    let fresh = next_id("fld");
                    folder.id = fresh.clone();
                    folder_map.push((old, fresh));
                }
                let mut request_map: Vec<(String, String)> = Vec::new();
                for request in &mut copy.requests {
                    let old = request.id.clone();
                    let fresh = next_id("req");
                    request.id = fresh.clone();
                    request_map.push((old, fresh));
                    if let Some(old_folder) = &request.folder_id {
                        if let Some((_, fresh)) =
                            folder_map.iter().find(|(old, _)| old == old_folder)
                        {
                            request.folder_id = Some(fresh.clone());
                        }
                    }
                }
                copied_comment_targets.push((
                    original_collection_id,
                    copy.id.clone(),
                    folder_map,
                    request_map,
                ));
                summary.collections_added += 1;
                summary.requests_added += copy.requests.len();
                state.collections.push(copy);
            }
            for env in bundle
                .environments
                .iter()
                .filter(|e| selection.selects_environment(&e.id))
            {
                let mut copy = env.clone();
                copy.id = next_id("env");
                let base = format!("{}（副本）", env.name);
                let names: Vec<String> =
                    state.environments.iter().map(|e| e.name.clone()).collect();
                copy.name = unique_copy_name(&names, &base);
                summary.environments_added += 1;
                state.environments.push(copy);
            }
            for global in &bundle.globals {
                let mut copy = global.clone();
                let base = if copy.key.trim().is_empty() {
                    "变量".to_string()
                } else {
                    copy.key.clone()
                };
                copy.key = unique_global_key(&state.globals, &base);
                summary.globals_added += 1;
                state.globals.push(copy);
            }
            for saved in &bundle.websocket_saved {
                let mut copy = saved.clone();
                copy.id = next_id("ws-saved");
                let names: Vec<String> = state
                    .websocket
                    .saved
                    .iter()
                    .map(|existing| existing.name.clone())
                    .collect();
                let base = if saved.name.trim().is_empty() {
                    "WebSocket 请求".to_string()
                } else {
                    saved.name.clone()
                };
                copy.name = unique_copy_name(&names, &base);
                state.websocket.saved.push(copy);
            }
            state.websocket.saved.truncate(50);
            for saved in &bundle.sse_saved {
                let mut copy = saved.clone();
                copy.id = next_id("sse-saved");
                let names: Vec<String> = state
                    .sse
                    .saved
                    .iter()
                    .map(|existing| existing.name.clone())
                    .collect();
                let base = if saved.name.trim().is_empty() {
                    "SSE 请求".to_string()
                } else {
                    saved.name.clone()
                };
                copy.name = unique_copy_name(&names, &base);
                state.sse.saved.push(copy);
            }
            state.sse.saved.truncate(50);
            for comment in &bundle.doc_comments {
                let Some((_, new_collection_id, folder_map, request_map)) =
                    copied_comment_targets
                        .iter()
                        .find(|(old_collection_id, ..)| old_collection_id == &comment.collection_id)
                else {
                    continue;
                };
                let mut copy = comment.clone();
                copy.id = next_id("doccmt");
                copy.collection_id = new_collection_id.clone();
                match copy.target_kind.as_str() {
                    "folder" => {
                        if let Some((_, fresh)) =
                            folder_map.iter().find(|(old, _)| old == &copy.target_id)
                        {
                            copy.target_id = fresh.clone();
                        } else {
                            copy.target_kind = "collection".into();
                            copy.target_id.clear();
                        }
                    }
                    "request" => {
                        if let Some((_, fresh)) =
                            request_map.iter().find(|(old, _)| old == &copy.target_id)
                        {
                            copy.target_id = fresh.clone();
                        } else {
                            copy.target_kind = "collection".into();
                            copy.target_id.clear();
                        }
                    }
                    "collection" => {
                        if !comment.target_id.is_empty() {
                            copy.target_id = new_collection_id.clone();
                        }
                    }
                    _ => {
                        copy.target_kind = "collection".into();
                        copy.target_id.clear();
                    }
                }
                state.doc_comments.push(copy);
            }
        }
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AuthData, HistoryEntry, MAX_HISTORY};

    fn request(id: &str, auth: AuthData) -> crate::RequestData {
        crate::RequestData {
            id: id.into(),
            name: format!("请求 {id}"),
            folder_id: Some("fld-1".into()),
            method: "POST".into(),
            url: "{{base_url}}/users".into(),
            auth,
            ..Default::default()
        }
    }

    fn sample_state() -> AppStateData {
        AppStateData {
            theme: "daylight".into(),
            method: "PUT".into(),
            url: "{{base_url}}/v1/users".into(),
            headers_text: "Accept: application/json".into(),
            body_text: "{\"a\":1}".into(),
            body_mode: "raw".into(),
            form_fields: vec![FormFieldData::new("a", "1", false, true)],
            binary_path: "C:\\tmp\\a.bin".into(),
            pre_request_script: "console.log('pre');".into(),
            test_script: "pm.test('ok', () => {});".into(),
            auth: AuthData {
                kind: "bearer".into(),
                token: "{{token}}".into(),
                ..AuthData::default()
            },
            timeout_ms: 12_000,
            follow_redirects: false,
            webdav: WebDavData {
                base_url: "https://dav.example.com/dav/".into(),
                remote_dir: "Apilogue".into(),
                username: "alice".into(),
                password: "dav-password".into(),
                e2e_enabled: true,
                e2e_password: "dav-e2e-password".into(),
                ..WebDavData::default()
            },
            environments: vec![EnvironmentData {
                id: "dev".into(),
                name: "开发环境".into(),
                variables: vec![
                    VariableData {
                        key: "base_url".into(),
                        value: "https://api.example.com".into(),
                        description: String::new(),
                        secret: false,
                        enabled: true,
                        initial_value: None,
                    },
                    VariableData {
                        key: "token".into(),
                        value: "super-secret".into(),
                        description: String::new(),
                        secret: true,
                        enabled: true,
                        initial_value: None,
                    },
                ],
            }],
            globals: vec![VariableData {
                key: "global_secret".into(),
                value: "keep-me".into(),
                description: String::new(),
                secret: true,
                enabled: true,
                initial_value: None,
            }],
            active_environment: "dev".into(),
            collections: vec![CollectionData {
                id: "col-users".into(),
                name: "用户服务".into(),
                description: "用户相关接口".into(),
                auth: AuthData {
                    kind: "bearer".into(),
                    token: "collection-token".into(),
                    ..AuthData::default()
                },
                variables: vec![
                    VariableData {
                        key: "region".into(),
                        value: "cn-east".into(),
                        description: "区域".into(),
                        secret: false,
                        enabled: true,
                        initial_value: None,
                    },
                    VariableData {
                        key: "collection_secret".into(),
                        value: "collection-secret-value".into(),
                        description: String::new(),
                        secret: true,
                        enabled: true,
                        initial_value: None,
                    },
                ],
                pre_request_script: "cpre();".into(),
                test_script: "ctest();".into(),
                folders: vec![crate::FolderData {
                    id: "fld-1".into(),
                    name: "用户管理".into(),
                    description: "文件夹说明".into(),
                    parent_id: None,
                    pre_request_script: "fpre();".into(),
                    test_script: "ftest();".into(),
                    favorite: false,
                    auth: Default::default(),
                }],
                favorite: false,
                requests: vec![request(
                    "req-1",
                    AuthData {
                        kind: "basic".into(),
                        username: "alice".into(),
                        password: "request-password".into(),
                        token: "request-template".into(),
                        api_key_value: "{{api_key}}".into(),
                        ..AuthData::default()
                    },
                )],
            }],
            open_tabs: vec!["req-1".into()],
            active_request: Some("req-1".into()),
            history: vec![HistoryEntry {
                method: "POST".into(),
                url: "https://api.example.com/users".into(),
                status: Some(201),
                elapsed_ms: Some(12),
                time: "2026-12-26T08:00:00Z".into(),
                timestamp_ms: 0,
                ok: true,
                request: None,
            }],
            doc_comments: vec![DocCommentData {
                id: "doccmt-1".into(),
                collection_id: "col-users".into(),
                target_kind: "request".into(),
                target_id: "req-1".into(),
                author: "审阅者".into(),
                content: "请补充错误码说明".into(),
                created_at_ms: 1_700_000_000_000,
                resolved: false,
            }],
            websocket: crate::WebSocketSettingsData {
                saved: vec![WebSocketSavedRequestData {
                    id: "ws-saved-1".into(),
                    name: "聊天".into(),
                    url: "wss://ws.example.com/socket?token=ws-url-secret&ok=1".into(),
                    headers_text: "Authorization: Bearer ws-header-secret\nX-Trace: keep".into(),
                    subprotocol: "chat".into(),
                }],
                ..Default::default()
            },
            sse: crate::SseSettingsData {
                saved: vec![SseSavedRequestData {
                    id: "sse-saved-1".into(),
                    name: "事件流".into(),
                    url: "https://api.example.com/events?api_key=sse-url-secret&since=1".into(),
                    headers_text: "X-Api-Key: sse-header-secret\nAccept: text/event-stream".into(),
                }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn bundle_export_redacts_credentials_and_secret_values_by_default() {
        let state = sample_state();
        let bundle = bundle_from_state(&state, BundleExportOptions::default());
        assert!(!bundle.includes_credentials);
        assert!(!bundle.includes_history);
        assert!(bundle.history.is_empty());
        assert_eq!(bundle.app_version, env!("CARGO_PKG_VERSION"));
        assert!(bundle.exported_at > 0);

        // Template references are kept; literal secrets are cleared.
        assert_eq!(bundle.settings.auth.token, "{{token}}");
        assert_eq!(bundle.settings.webdav.username, "alice");
        assert_eq!(bundle.settings.webdav.password, "");
        assert_eq!(bundle.settings.webdav.e2e_password, "");
        assert!(bundle.settings.webdav.e2e_enabled);
        let req_auth = &bundle.collections[0].requests[0].auth;
        assert_eq!(req_auth.username, "alice");
        assert_eq!(req_auth.password, "");
        assert_eq!(req_auth.token, "");
        assert_eq!(req_auth.api_key_value, "{{api_key}}");
        let col = &bundle.collections[0];
        assert_eq!(col.auth.token, "");
        assert_eq!(col.auth.kind, "bearer");
        assert_eq!(col.variables[0].value, "cn-east");
        assert_eq!(col.variables[1].value, "");
        assert!(col.variables[1].secret);
        assert_eq!(col.description, "用户相关接口");
        let env_vars = &bundle.environments[0].variables;
        assert_eq!(env_vars[0].value, "https://api.example.com");
        assert_eq!(env_vars[1].value, "");
        assert!(env_vars[1].secret);
        assert_eq!(bundle.globals[0].value, "");
        let saved_ws = &bundle.websocket_saved[0];
        assert_eq!(
            saved_ws.url,
            "wss://ws.example.com/socket?token=***&ok=1"
        );
        assert_eq!(saved_ws.headers_text, "Authorization: ***\nX-Trace: keep");
        let saved_sse = &bundle.sse_saved[0];
        assert_eq!(
            saved_sse.url,
            "https://api.example.com/events?api_key=***&since=1"
        );
        assert_eq!(
            saved_sse.headers_text,
            "X-Api-Key: ***\nAccept: text/event-stream"
        );

        let full = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: true,
                include_credentials: true,
            },
        );
        assert!(full.includes_credentials && full.includes_history);
        assert_eq!(full.history.len(), 1);
        assert_eq!(full.environments[0].variables[1].value, "super-secret");
        assert_eq!(full.settings.webdav.password, "dav-password");
        assert_eq!(full.settings.webdav.e2e_password, "dav-e2e-password");
        assert_eq!(full.collections[0].requests[0].auth.password, "request-password");
        assert_eq!(full.collections[0].auth.token, "collection-token");
        assert_eq!(full.collections[0].variables[1].value, "collection-secret-value");
        assert_eq!(
            full.websocket_saved[0].url,
            "wss://ws.example.com/socket?token=ws-url-secret&ok=1"
        );
        assert_eq!(
            full.websocket_saved[0].headers_text,
            "Authorization: Bearer ws-header-secret\nX-Trace: keep"
        );
        assert_eq!(
            full.sse_saved[0].url,
            "https://api.example.com/events?api_key=sse-url-secret&since=1"
        );
        assert_eq!(
            full.sse_saved[0].headers_text,
            "X-Api-Key: sse-header-secret\nAccept: text/event-stream"
        );
        assert_eq!(bundle.doc_comments, state.doc_comments);
        assert_eq!(full.doc_comments, state.doc_comments);
    }

    #[test]
    fn bundle_json_roundtrips_and_reports_clear_errors() {
        let state = sample_state();
        let bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: true,
                include_credentials: true,
            },
        );
        let json = bundle_to_json(&bundle).unwrap();
        let parsed = parse_bundle_json(&json).unwrap();
        assert_eq!(parsed, bundle);

        assert!(parse_bundle_json("{ not json").unwrap_err().contains("JSON"));
        assert!(parse_bundle_json("[]").unwrap_err().contains("顶层"));
        assert!(parse_bundle_json(r#"{"format":"other","version":1}"#)
            .unwrap_err()
            .contains("format"));
        assert!(parse_bundle_json(r#"{"format":"apilogue-bundle"}"#)
            .unwrap_err()
            .contains("version"));
        assert!(parse_bundle_json(r#"{"format":"apilogue-bundle","version":99}"#)
            .unwrap_err()
            .contains("高于当前支持版本"));
        assert!(parse_bundle_json(r#"{"format":"apilogue-bundle","version":1}"#)
            .unwrap_err()
            .contains("没有任何集合"));
    }

    #[test]
    fn bundle_checksum_detects_tampering_and_rejects_future_schema() {
        let state = sample_state();
        let bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: false,
                include_credentials: false,
            },
        );
        assert_eq!(bundle.schema_version, BUNDLE_SCHEMA_VERSION);
        assert_eq!(bundle.checksum.len(), 64);
        assert!(bundle.checksum.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(bundle.checksum, bundle_checksum(&bundle));

        let json = bundle_to_json(&bundle).unwrap();
        assert!(json.contains("\"schema_version\": 2"));
        assert!(json.contains("\"checksum\""));

        // Tampering any payload field while keeping the old checksum fails.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value["settings"]["url"] = Value::String("https://evil.example/".into());
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("校验和不匹配"), "unexpected error: {err}");

        // A syntactically valid but wrong checksum is rejected as well.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value["checksum"] = Value::String("0".repeat(64));
        assert!(parse_bundle_json(&value.to_string())
            .unwrap_err()
            .contains("校验和不匹配"));

        // Future schema version is rejected before checksum verification.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value["schema_version"] = serde_json::json!(99);
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("schema 版本 99") && err.contains("高于当前支持版本"));

        // v2 bundle must include a checksum to prove integrity.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value.as_object_mut().unwrap().remove("checksum");
        assert!(parse_bundle_json(&value.to_string())
            .unwrap_err()
            .contains("缺少 checksum"));

        // Non-string checksum / invalid schema types produce clear errors.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value["checksum"] = serde_json::json!(123);
        assert!(parse_bundle_json(&value.to_string())
            .unwrap_err()
            .contains("checksum 字段无效"));
        let mut value: Value = serde_json::from_str(&json).unwrap();
        value["schema_version"] = Value::String("two".into());
        assert!(parse_bundle_json(&value.to_string())
            .unwrap_err()
            .contains("schema_version 字段无效"));
    }

    #[test]
    fn bundle_signature_signs_json_and_zip_and_rejects_tampering() {
        let (signing_key, public_key) = generate_bundle_signing_key().unwrap();
        let fingerprint = bundle_public_key_fingerprint(&public_key).unwrap();
        assert_eq!(fingerprint.len(), 64);
        assert!(fingerprint.chars().all(|c| c.is_ascii_hexdigit()));
        let state = sample_state();
        let bundle = bundle_from_state(&state, BundleExportOptions::default());
        let signed_json = bundle_to_json_with_signature(&bundle, Some(&signing_key)).unwrap();
        let parsed = parse_bundle_json(&signed_json).unwrap();
        let signature = parsed.signature.as_ref().expect("signature");
        assert_eq!(signature.algorithm, BUNDLE_SIGNATURE_ALGORITHM);
        assert_eq!(signature.public_key, public_key);
        assert_eq!(
            bundle_public_key_fingerprint(&signature.public_key).unwrap(),
            fingerprint
        );
        assert!(signature.value.len() > 40);

        // Unsigned re-export strips any existing signature.
        let unsigned = bundle_to_json(&parsed).unwrap();
        assert!(!unsigned.contains("\"signature\""));
        assert!(parse_bundle_json(&unsigned).unwrap().signature.is_none());

        // Payload tampering while retaining the signature fails checksum validation.
        let mut value: Value = serde_json::from_str(&signed_json).unwrap();
        value["settings"]["url"] = Value::String("https://evil.example/".into());
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("校验和不匹配"), "{err}");

        // Tampering the signature value or public key is rejected by verification.
        let mut value: Value = serde_json::from_str(&signed_json).unwrap();
        let mut bad_value = signature.value.clone();
        let first = if bad_value.starts_with('A') { 'B' } else { 'A' };
        bad_value.replace_range(0..1, &first.to_string());
        value["signature"]["value"] = Value::String(bad_value);
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("来源签名校验失败"), "{err}");

        let (_, other_public) = generate_bundle_signing_key().unwrap();
        let mut value: Value = serde_json::from_str(&signed_json).unwrap();
        value["signature"]["public_key"] = Value::String(other_public);
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("来源签名校验失败"), "{err}");

        let mut value: Value = serde_json::from_str(&signed_json).unwrap();
        value["signature"]["algorithm"] = Value::String("rsa".into());
        let err = parse_bundle_json(&value.to_string()).unwrap_err();
        assert!(err.contains("不支持的签名算法"), "{err}");

        assert!(bundle_to_json_with_signature(&bundle, Some("not-base64"))
            .unwrap_err()
            .contains("私钥 Base64"));
        let wrong_key = base64::engine::general_purpose::STANDARD.encode([0u8; 16]);
        assert!(bundle_to_json_with_signature(&bundle, Some(&wrong_key)).is_err());

        // ZIP packages sign the same canonical payload checksum.
        let signed_zip =
            crate::bundle_to_zip_with_signature(&bundle, Some(&signing_key)).unwrap();
        let parsed_zip = crate::parse_bundle_zip(&signed_zip).unwrap();
        let zip_signature = parsed_zip.signature.as_ref().expect("zip signature");
        assert_eq!(zip_signature.algorithm, BUNDLE_SIGNATURE_ALGORITHM);
        assert_eq!(zip_signature.public_key, public_key);
        let unsigned_zip = crate::bundle_to_zip(&bundle).unwrap();
        assert!(crate::parse_bundle_zip(&unsigned_zip)
            .unwrap()
            .signature
            .is_none());
    }

    #[test]
    fn legacy_v1_bundle_without_schema_or_checksum_is_migrated_with_notes() {
        let state = sample_state();
        let bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: true,
                include_credentials: false,
            },
        );
        let json = bundle_to_json(&bundle).unwrap();
        // Simulate a pre-IO-12 bundle: no schema_version and no checksum.
        let mut value: Value = serde_json::from_str(&json).unwrap();
        let obj = value.as_object_mut().unwrap();
        obj.remove("schema_version");
        obj.remove("checksum");
        let legacy_json = serde_json::to_string_pretty(&value).unwrap();
        let parsed = parse_bundle_json(&legacy_json).unwrap();
        assert_eq!(parsed.schema_version, BUNDLE_SCHEMA_VERSION);
        assert!(parsed.checksum.is_empty());
        assert_eq!(parsed.collections.len(), bundle.collections.len());
        assert!(parsed
            .validation_notes
            .iter()
            .any(|n| n.contains("旧版数据包 schema v1")));
        assert!(parsed
            .validation_notes
            .iter()
            .any(|n| n.contains("未包含 SHA-256 校验和")));

        // Explicit schema_version 1 without checksum is also treated as legacy.
        value["schema_version"] = serde_json::json!(1);
        let explicit_v1 = parse_bundle_json(&value.to_string()).unwrap();
        assert!(explicit_v1.checksum.is_empty());
        assert!(explicit_v1
            .validation_notes
            .iter()
            .any(|n| n.contains("schema v1")));

        // Re-exporting migrates to current schema with a fresh checksum.
        let reexported = bundle_to_json(&parsed).unwrap();
        let reparsed = parse_bundle_json(&reexported).unwrap();
        assert_eq!(reparsed.schema_version, BUNDLE_SCHEMA_VERSION);
        assert_eq!(reparsed.checksum.len(), 64);
        assert_eq!(reparsed.checksum, bundle_checksum(&reparsed));
        assert!(reparsed.validation_notes.is_empty());
        assert_eq!(reparsed.collections, bundle.collections);
        assert_eq!(reparsed.environments, bundle.environments);
        assert_eq!(reparsed.globals, bundle.globals);
    }

    #[test]
    fn merge_bundle_skips_conflicts_and_appends_new_items_and_history() {
        let mut state = sample_state();
        let mut bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: true,
                include_credentials: true,
            },
        );
        bundle.collections.push(CollectionData {
            id: "col-new".into(),
            name: "新集合".into(),
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            requests: vec![request("req-a", AuthData::default()), request("req-b", AuthData::default())],
            ..Default::default()
        });
        bundle.environments.push(EnvironmentData {
            id: "prod".into(),
            name: "生产环境".into(),
            variables: Vec::new(),
        });
        bundle.globals.push(VariableData {
            key: "region".into(),
            value: "cn".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        bundle.history.push(HistoryEntry {
            method: "GET".into(),
            url: "https://api.example.com/ping".into(),
            status: Some(200),
            elapsed_ms: Some(3),
            time: "2026-12-26T08:01:00Z".into(),
            timestamp_ms: 0,
            ok: true,
            request: None,
        });

        let before_settings = state.clone();
        let mut seq = 0;
        let mut next_id = |prefix: &str| {
            seq += 1;
            format!("{prefix}-{seq}")
        };
        let summary = apply_bundle(&mut state, &bundle, BundleImportMode::Merge, &mut next_id);
        assert_eq!(summary.collections_added, 1);
        assert_eq!(summary.collections_skipped, 1);
        assert_eq!(summary.requests_added, 2);
        assert_eq!(summary.environments_added, 1);
        assert_eq!(summary.environments_skipped, 1);
        assert_eq!(summary.globals_added, 1);
        assert_eq!(summary.globals_skipped, 1);
        assert_eq!(summary.history_added, 1);
        assert!(!summary.settings_replaced);
        assert_eq!(state.collections.len(), 2);
        assert_eq!(state.environments.len(), 2);
        assert_eq!(state.globals.len(), 2);
        assert_eq!(state.history.len(), 2);
        // Merge keeps local workspace settings and active environment.
        assert_eq!(state.url, before_settings.url);
        assert_eq!(state.active_environment, "dev");
    }

    #[test]
    fn replace_bundle_restores_settings_and_respects_included_history() {
        let mut state = sample_state();
        state.history.clear();
        state.websocket.saved.clear();
        state.sse.saved.clear();
        state.doc_comments.clear();
        let bundle = bundle_from_state(
            &sample_state(),
            BundleExportOptions {
                include_history: false,
                include_credentials: true,
            },
        );
        let mut seq = 0;
        let mut next_id = |prefix: &str| {
            seq += 1;
            format!("{prefix}-{seq}")
        };
        let summary = apply_bundle(&mut state, &bundle, BundleImportMode::Replace, &mut next_id);
        assert!(summary.settings_replaced);
        assert_eq!(summary.collections_added, 1);
        assert_eq!(summary.history_added, 0);
        // History was not part of the bundle → local history preserved.
        state.history = vec![HistoryEntry {
            method: "GET".into(),
            url: "local-kept".into(),
            status: Some(200),
            elapsed_ms: Some(1),
            time: "local".into(),
            timestamp_ms: 0,
            ok: true,
            request: None,
        }];
        let bundle_with_history = bundle_from_state(
            &sample_state(),
            BundleExportOptions {
                include_history: true,
                include_credentials: true,
            },
        );
        let summary = apply_bundle(
            &mut state,
            &bundle_with_history,
            BundleImportMode::Replace,
            &mut next_id,
        );
        assert_eq!(summary.history_added, 1);
        assert_eq!(state.history.len(), 1);
        assert_eq!(state.theme, "daylight");
        assert_eq!(state.method, "PUT");
        assert_eq!(state.url, "{{base_url}}/v1/users");
        assert_eq!(state.timeout_ms, 12_000);
        assert!(!state.follow_redirects);
        assert_eq!(state.webdav.base_url, "https://dav.example.com/dav/");
        assert_eq!(state.active_environment, "dev");
        assert_eq!(state.pre_request_script, "console.log('pre');");
        assert_eq!(state.websocket.saved.len(), 1);
        assert_eq!(state.websocket.saved[0].id, "ws-saved-1");
        assert_eq!(state.sse.saved.len(), 1);
        assert_eq!(state.sse.saved[0].id, "sse-saved-1");
        assert_eq!(state.doc_comments.len(), 1);
        assert_eq!(state.doc_comments[0].id, "doccmt-1");
        assert_eq!(state.doc_comments[0].target_id, "req-1");
    }

    #[test]
    fn copy_bundle_assigns_fresh_ids_and_unique_names_and_global_keys() {
        let mut state = sample_state();
        let bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: false,
                include_credentials: true,
            },
        );
        let mut seq = 0;
        let mut next_id = |prefix: &str| {
            seq += 1;
            format!("{prefix}-copy-{seq}")
        };
        let summary = apply_bundle(&mut state, &bundle, BundleImportMode::Copy, &mut next_id);
        assert_eq!(summary.collections_added, 1);
        assert_eq!(summary.requests_added, 1);
        assert_eq!(summary.environments_added, 1);
        assert_eq!(summary.globals_added, 1);
        assert!(!summary.settings_replaced);
        assert_eq!(state.collections.len(), 2);
        let copy = &state.collections[1];
        assert_eq!(copy.name, "用户服务（副本）");
        assert_eq!(copy.id, "col-copy-1");
        assert_eq!(copy.folders.len(), 1);
        assert_eq!(copy.folders[0].id, "fld-copy-2");
        assert_eq!(copy.folders[0].name, "用户管理");
        assert_eq!(copy.folders[0].pre_request_script, "fpre();");
        assert_ne!(copy.requests[0].id, "req-1");
        assert_eq!(copy.requests[0].id, "req-copy-3");
        assert_eq!(copy.requests[0].folder_id.as_deref(), Some("fld-copy-2"));
        assert_eq!(copy.pre_request_script, "cpre();");
        assert_eq!(state.environments.len(), 2);
        assert_eq!(state.environments[1].name, "开发环境（副本）");
        assert_ne!(state.environments[1].id, "dev");
        assert_eq!(state.globals.len(), 2);
        assert_eq!(state.globals[1].key, "global_secret_2");
        assert_eq!(state.active_environment, "dev");
        assert_eq!(state.websocket.saved.len(), 2);
        assert_eq!(state.websocket.saved[1].id, "ws-saved-copy-5");
        assert_eq!(state.websocket.saved[1].name, "聊天 (2)");
        assert_eq!(state.sse.saved.len(), 2);
        assert_eq!(state.sse.saved[1].id, "sse-saved-copy-6");
        assert_eq!(state.sse.saved[1].name, "事件流 (2)");
        assert_eq!(state.doc_comments.len(), 2);
        assert_eq!(state.doc_comments[1].id, "doccmt-copy-7");
        assert_eq!(state.doc_comments[1].collection_id, "col-copy-1");
        assert_eq!(state.doc_comments[1].target_kind, "request");
        assert_eq!(state.doc_comments[1].target_id, "req-copy-3");
        assert_eq!(state.doc_comments[1].content, "请补充错误码说明");

        // A second copy gets a numbered name instead of colliding.
        let summary = apply_bundle(&mut state, &bundle, BundleImportMode::Copy, &mut next_id);
        assert_eq!(summary.collections_added, 1);
        assert_eq!(state.collections[2].name, "用户服务（副本） (2)");
        assert_eq!(state.environments[2].name, "开发环境（副本） (2)");
        assert_eq!(state.globals[2].key, "global_secret_3");
    }

    #[test]
    fn merge_history_is_capped_at_max_history() {
        let mut state = sample_state();
        state.history = (0..MAX_HISTORY)
            .map(|i| HistoryEntry {
                method: "GET".into(),
                url: format!("local-{i}"),
                status: Some(200),
                elapsed_ms: Some(1),
                time: "t".into(),
                timestamp_ms: 0,
                ok: true,
                request: None,
            })
            .collect();
        let mut bundle = BundleData::default();
        bundle.history = vec![HistoryEntry {
            method: "GET".into(),
            url: "bundle-1".into(),
            status: Some(200),
            elapsed_ms: Some(1),
            time: "t".into(),
            timestamp_ms: 0,
            ok: true,
            request: None,
        }];
        bundle.environments.push(EnvironmentData {
            id: "b".into(),
            name: "B".into(),
            variables: Vec::new(),
        });
        let mut seq = 0;
        let mut next_id = |prefix: &str| {
            seq += 1;
            format!("{prefix}-{seq}")
        };
        let summary = apply_bundle(&mut state, &bundle, BundleImportMode::Merge, &mut next_id);
        assert_eq!(summary.history_added, 1);
        assert_eq!(state.history.len(), MAX_HISTORY);
    }

    #[test]
    fn incremental_selection_imports_only_chosen_collections_and_environments() {
        let mut bundle = bundle_from_state(
            &sample_state(),
            BundleExportOptions {
                include_history: true,
                include_credentials: true,
            },
        );
        bundle.collections.push(CollectionData {
            id: "col-extra".into(),
            name: "额外服务".into(),
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            requests: vec![request("req-extra", AuthData::default())],
            ..Default::default()
        });
        bundle.environments.push(EnvironmentData {
            id: "prod".into(),
            name: "生产环境".into(),
            variables: Vec::new(),
        });
        bundle.settings.theme = "bundle-theme".into();
        bundle.settings.url = "{{base_url}}/bundle".into();
        bundle.globals.push(VariableData {
            key: "bundle_global".into(),
            value: "from-bundle".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });

        let partial = BundleSelection {
            collections: vec!["col-extra".into()],
            environments: vec!["prod".into()],
        };
        assert!(!partial.selects_all(&bundle));
        assert!(partial.has_importable_selection(&bundle));
        assert!(BundleSelection::all(&bundle).selects_all(&bundle));
        assert!(!BundleSelection::default().has_importable_selection(&bundle));

        let mut next_id = |prefix: &str| format!("{prefix}-new");
        let mut merge_state = sample_state();
        merge_state.history.clear();
        let summary = apply_bundle_with_selection(
            &mut merge_state,
            &bundle,
            BundleImportMode::Merge,
            &partial,
            &mut next_id,
        );
        assert_eq!(summary.collections_added, 1);
        assert_eq!(summary.collections_skipped, 0);
        assert_eq!(summary.requests_added, 1);
        assert_eq!(summary.environments_added, 1);
        assert_eq!(summary.environments_skipped, 0);
        assert_eq!(summary.globals_added, 1);
        assert_eq!(summary.history_added, 1);
        assert!(!summary.partial_selection);
        assert_eq!(
            merge_state
                .collections
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["col-users", "col-extra"]
        );
        assert_eq!(merge_state.environments.len(), 2);
        assert_eq!(merge_state.theme, "daylight");

        let mut copy_state = sample_state();
        let summary = apply_bundle_with_selection(
            &mut copy_state,
            &bundle,
            BundleImportMode::Copy,
            &partial,
            &mut next_id,
        );
        assert_eq!(summary.collections_added, 1);
        assert_eq!(summary.requests_added, 1);
        assert_eq!(summary.environments_added, 1);
        assert_eq!(summary.globals_added, 2);
        assert_eq!(copy_state.globals.len(), 3);
        assert_eq!(copy_state.collections.len(), 2);
        assert_eq!(copy_state.collections[1].name, "额外服务（副本）");
        assert_eq!(copy_state.environments.len(), 2);
        assert_eq!(copy_state.environments[1].name, "生产环境（副本）");
        assert_eq!(copy_state.theme, "daylight");

        // Partial Replace overlays selected ids in place (or appends new ones)
        // and leaves unselected local items, settings, globals and history alone.
        let mut replace_state = sample_state();
        replace_state.theme = "local-theme".into();
        replace_state.url = "{{base_url}}/local".into();
        replace_state.collections[0].name = "本地旧名称".into();
        replace_state.environments[0].name = "本地旧环境".into();
        replace_state.collections.push(CollectionData {
            id: "col-local".into(),
            name: "本地保留集合".into(),
            ..Default::default()
        });
        replace_state.environments.push(EnvironmentData {
            id: "local-env".into(),
            name: "本地保留环境".into(),
            variables: Vec::new(),
        });
        let before_globals = replace_state.globals.clone();
        let before_history = replace_state.history.clone();
        let replace_selection = BundleSelection {
            collections: vec!["col-users".into(), "col-extra".into()],
            environments: vec!["dev".into()],
        };
        let summary = apply_bundle_with_selection(
            &mut replace_state,
            &bundle,
            BundleImportMode::Replace,
            &replace_selection,
            &mut next_id,
        );
        assert!(summary.partial_selection);
        assert!(!summary.settings_replaced);
        assert_eq!(summary.collections_added, 2);
        assert_eq!(summary.requests_added, 2);
        assert_eq!(summary.environments_added, 1);
        assert_eq!(summary.globals_added, 0);
        assert_eq!(summary.history_added, 0);
        assert_eq!(replace_state.theme, "local-theme");
        assert_eq!(replace_state.url, "{{base_url}}/local");
        assert_eq!(replace_state.globals, before_globals);
        assert_eq!(replace_state.history, before_history);
        // Existing id replaced in place, new id appended, unselected kept.
        assert_eq!(
            replace_state
                .collections
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            vec!["col-users", "col-local", "col-extra"]
        );
        assert_eq!(replace_state.collections[0].name, "用户服务");
        assert_eq!(
            replace_state
                .environments
                .iter()
                .map(|e| e.id.as_str())
                .collect::<Vec<_>>(),
            vec!["dev", "local-env"]
        );
        assert_eq!(replace_state.environments[0].name, "开发环境");
        assert_eq!(replace_state.active_environment, "dev");

        // A bundle with only globals is importable even with no checkable items.
        let mut globals_only = BundleData::default();
        globals_only.globals.push(VariableData {
            key: "g".into(),
            value: "v".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        assert!(BundleSelection::default().has_importable_selection(&globals_only));
        assert!(BundleSelection::default().selects_all(&globals_only));
    }

    #[test]
    fn bundle_scrubs_and_keeps_folder_auth_credentials_with_export_option() {
        let mut state = sample_state();
        state.collections[0].folders[0].auth = AuthData {
            kind: "bearer".into(),
            token: "folder-literal-token".into(),
            ..AuthData::default()
        };
        let scrubbed = bundle_from_state(&state, BundleExportOptions::default());
        assert_eq!(scrubbed.collections[0].folders[0].auth.token, "");
        assert_eq!(scrubbed.collections[0].folders[0].auth.kind, "bearer");
        let full = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history: false,
                include_credentials: true,
            },
        );
        assert_eq!(
            full.collections[0].folders[0].auth.token,
            "folder-literal-token"
        );
        // Folder auth survives a bundle round-trip.
        let json = bundle_to_json(&full).expect("serialize bundle");
        let parsed = parse_bundle_json(&json).expect("parse bundle");
        assert_eq!(
            parsed.collections[0].folders[0].auth.token,
            "folder-literal-token"
        );
    }
}

