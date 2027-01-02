//! Local persistence for Apilogue: a single JSON state file written atomically.
//!
//! Data directory selection (DATA-10):
//! 1. `APILOGUE_DATA_DIR` env var (used by tests / scripts / dev screenshots)
//! 2. Portable mode: `<exe_dir>/apilogue.portable` marker → `<exe_dir>/data`
//! 3. Custom directory saved in `<base>/data-location.json`
//! 4. Platform default: `%APPDATA%/Apilogue` on Windows, `~/Library/Application Support/...`
//!    fallbacks otherwise (`.apilogue` in the current directory as last resort)

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod bundle;
mod bundle_crypto;
mod bundle_zip;
mod diagnostics;
mod git_store;
mod master_password;
mod migrate;
mod secrets;

pub use master_password::{
    create_security_settings, master_password_validation_error, verify_security_password,
    MASTER_PASSWORD_DEFAULT_ITERATIONS, MASTER_PASSWORD_MAX_CHARS, MASTER_PASSWORD_MIN_CHARS,
};

pub use diagnostics::{
    crash_log_path, crash_marker_path, take_crash_notice, write_crash_report, CRASH_LOG_FILE,
    CRASH_MARKER_FILE,
};
pub use bundle::{
    apply_bundle, apply_bundle_with_selection, bundle_from_state, bundle_public_key_fingerprint,
    bundle_to_json, bundle_to_json_with_signature, generate_bundle_signing_key,
    parse_bundle_json, BundleApplySummary, BundleData, BundleExportOptions, BundleImportMode,
    BundleSelection, BundleSettings, BundleSignature, BUNDLE_FORMAT, BUNDLE_SIGNATURE_ALGORITHM,
    BUNDLE_VERSION,
};
pub use bundle_crypto::{
    decrypt_bundle_json, encrypt_bundle_json, is_encrypted_bundle_json,
    BUNDLE_ENCRYPTION_FORMAT, BUNDLE_ENCRYPTION_ITERATIONS, BUNDLE_ENCRYPTION_KDF,
    BUNDLE_ENCRYPTION_VERSION,
};
pub use bundle_zip::{
    bundle_to_zip, bundle_to_zip_with_signature, is_zip_bundle, parse_bundle_zip,
    BUNDLE_ZIP_FORMAT, BUNDLE_ZIP_VERSION,
};
pub use git_store::{
    write_git_friendly_store, GitStoreSummary, GIT_STORE_DIR, GIT_STORE_FORMAT,
    GIT_STORE_VERSION,
};
pub use migrate::{
    migration_notice_path, take_migration_notice, MigrationNotice, MIGRATION_BACKUP_DIR,
    MIGRATION_LOG_FILE, MIGRATION_NOTICE_FILE,
};

pub const STATE_FILE: &str = "state.json";
pub const DRAFT_FILE: &str = "draft.json";
/// Workspace layout state kept separately so toggling collapsed nodes never
/// saves or discards unsaved request edits (COL-11).
pub const LAYOUT_FILE: &str = "layout.json";
pub const STATE_SCHEMA_VERSION: u32 = 2;
pub const MAX_HISTORY: usize = 50;
/// Maximum number of soft-deleted items kept in the recycle bin (COL-12).
pub const MAX_TRASH: usize = 50;
/// Maximum number of saved request / response snapshots (RES-16).
pub const MAX_SNAPSHOTS: usize = 20;
/// Maximum local version snapshots kept per collection (COL-13).
pub const MAX_COLLECTION_VERSIONS_PER_COLLECTION: usize = 20;
/// Maximum number of persistent cookies kept in the Cookie Jar (REQ-15).
pub const MAX_COOKIES: usize = 300;
/// Maximum saved response examples per request (MOCK-01 / MOCK-09).
pub const MAX_RESPONSE_EXAMPLES: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub method: String,
    /// Raw URL as entered by the user (may contain `{{variables}}`).
    pub url: String,
    pub status: Option<u16>,
    pub elapsed_ms: Option<u64>,
    pub ok: bool,
    /// Pre-formatted display time, e.g. `12-26 16:40`.
    pub time: String,
    /// Unix epoch milliseconds when the entry was recorded (0 for legacy
    /// entries that predate DATA-12 retention by age).
    #[serde(default)]
    pub timestamp_ms: u64,
    /// Snapshot of the request as sent (headers / body / auth / scripts /
    /// settings) so history can restore the full request or save it as a new
    /// request. Old history entries stay readable via `serde(default)`.
    #[serde(default)]
    pub request: Option<RequestData>,
}

/// One variable row inside an environment (or the global scope).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct VariableData {
    pub key: String,
    /// Current local runtime value (used for `{{variable}}` resolution).
    pub value: String,
    /// ENV-10: persisted initial value. `None` = legacy / same as `value`.
    /// Exports and persisted mirrors use this value; runtime uses `value`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_value: Option<String>,
    pub description: String,
    pub secret: bool,
    pub enabled: bool,
}

impl VariableData {
    /// ENV-10: persisted initial value (falls back to current `value`).
    pub fn initial(&self) -> &str {
        self.initial_value.as_deref().unwrap_or(&self.value)
    }

    /// ENV-10: whether the local current value differs from the initial value.
    pub fn has_local_override(&self) -> bool {
        self.initial_value
            .as_deref()
            .map(|initial| initial != self.value)
            .unwrap_or(false)
    }
}

/// A named environment ("开发环境" / "预发布环境" / "生产环境" ...).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct EnvironmentData {
    pub id: String,
    pub name: String,
    pub variables: Vec<VariableData>,
}

/// One row of a form-data / x-www-form-urlencoded request body.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FormFieldData {
    pub key: String,
    /// Text value, or a file path when `is_file` is true.
    pub value: String,
    pub is_file: bool,
    pub enabled: bool,
}

impl FormFieldData {
    pub fn new(key: impl Into<String>, value: impl Into<String>, is_file: bool, enabled: bool) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            is_file,
            enabled,
        }
    }
}

/// One URL path variable (`:id`, `:post_id`, ...) value attached to a request
/// (REQ-04). `name` excludes the leading colon.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PathVarData {
    pub name: String,
    pub value: String,
}

impl PathVarData {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// One cookie stored in the local Cookie Jar (REQ-15). Session cookies
/// (`expires_at: None`) are kept in memory only and are never written to
/// `state.json`; persistent cookies (`expires_at: Some`) survive restarts.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CookieData {
    pub name: String,
    pub value: String,
    /// Lowercase domain without a leading dot.
    pub domain: String,
    /// True when the cookie was set without a `Domain` attribute and must only
    /// match this exact host.
    pub host_only: bool,
    pub path: String,
    /// Unix seconds; `None` = session cookie (cleared when the app exits).
    pub expires_at: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    pub created_at: i64,
}

impl Default for CookieData {
    fn default() -> Self {
        Self {
            name: String::new(),
            value: String::new(),
            domain: String::new(),
            host_only: true,
            path: "/".to_string(),
            expires_at: None,
            secure: false,
            http_only: false,
            same_site: None,
            created_at: 0,
        }
    }
}

impl CookieData {
    pub fn is_session(&self) -> bool {
        self.expires_at.is_none()
    }
}

/// A saved response example for a request (MOCK-01 / MOCK-09): multiple
/// examples per request, switchable / renameable / removable in the response
/// examples modal.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ResponseExampleData {
    pub id: String,
    pub name: String,
    pub status: u16,
    pub status_text: String,
    /// Response headers (name, value) in wire order.
    pub headers: Vec<(String, String)>,
    /// Decoded response body captured at save time (clipped for storage).
    pub body_text: String,
    /// True when `body_text` was clipped to `EXAMPLE_BODY_LIMIT` characters.
    pub body_clipped: bool,
    pub elapsed_ms: u64,
    /// Display timestamp when the example was saved.
    pub saved_at: String,
}

/// A saved request inside a collection (id + name + editable request config).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RequestData {
    pub id: String,
    pub name: String,
    /// Owning folder inside the collection (`None` = collection root).
    pub folder_id: Option<String>,
    /// Markdown documentation for this request (REQ-17).
    pub description: String,
    pub method: String,
    pub url: String,
    /// Values for URL path variables (`:id` etc.), matched by `name`.
    pub path_vars: Vec<PathVarData>,
    pub headers_text: String,
    pub body_text: String,
    /// `""` (auto: raw when body_text non-empty) | `none` | `raw` | `form_data` |
    /// `urlencoded` | `binary` | `graphql`.
    pub body_mode: String,
    /// GraphQL query document (PRO-07, used when `body_mode == "graphql"`).
    pub graphql_query: String,
    /// GraphQL variables JSON object (PRO-07).
    pub graphql_variables: String,
    pub form_fields: Vec<FormFieldData>,
    pub binary_path: String,
    /// Pre-request script (JavaScript; preserved and editable, runner not wired yet).
    pub pre_request_script: String,
    /// Post-response / Tests script (JavaScript; preserved and editable).
    pub test_script: String,
    pub auth: AuthData,
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    /// Maximum redirect hops (1–50, default 10; REQ-16).
    pub max_redirects: u32,
    /// Validate TLS certificates (default true; REQ-16).
    pub verify_tls: bool,
    /// Optional per-request HTTP proxy URL (empty = default/system; REQ-16).
    pub proxy: String,
    /// `"auto"` (default) / `"http1"` / `"http2"` (REQ-16).
    pub http_version: String,
    /// Pinned to the top of its folder / collection (COL-03 收藏置顶).
    pub favorite: bool,
    /// Saved response examples, newest first (MOCK-01 / MOCK-09, max 20).
    pub examples: Vec<ResponseExampleData>,
}

impl Default for RequestData {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            folder_id: None,
            description: String::new(),
            method: "GET".into(),
            url: String::new(),
            path_vars: Vec::new(),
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
            favorite: false,
            examples: Vec::new(),
        }
    }
}

/// A folder inside a collection (may nest via `parent_id`, COL-02).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FolderData {
    pub id: String,
    pub name: String,
    /// Markdown documentation for folder docs (MOCK-04 / MOCK-05).
    pub description: String,
    /// Parent folder id inside the same collection (`None` = collection root).
    pub parent_id: Option<String>,
    /// Folder-level Pre-request Script (runs after collection, before request).
    pub pre_request_script: String,
    /// Folder-level Tests Script (runs after collection tests, before request tests).
    pub test_script: String,
    /// Pinned to the top of its parent (COL-03 收藏置顶).
    pub favorite: bool,
    /// REQ-14: folder-level authorization. Requests (and child folders) whose
    /// auth kind is `inherit` resolve the nearest configured folder, then the
    /// collection. `none` / `inherit` / empty mean "inherit from parent".
    pub auth: AuthData,
}

/// Top-level collection shown in the sidebar tree: folders (nested) plus a flat
/// list of requests linked to folders through `RequestData::folder_id`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CollectionData {
    pub id: String,
    pub name: String,
    /// Markdown description shown in the collection config modal (COL-06).
    pub description: String,
    /// Collection-level authorization used by requests whose auth kind is
    /// `inherit` (COL-06).
    pub auth: AuthData,
    /// Collection-level variables (`pm.collectionVariables` and `{{name}}`
    /// resolution, priority between globals and environments, COL-06).
    pub variables: Vec<VariableData>,
    /// Collection-level Pre-request Script (runs before folder/request scripts).
    pub pre_request_script: String,
    /// Collection-level Tests / Post-response Script (runs before folder/request tests).
    pub test_script: String,
    /// Nested folders in display order.
    pub folders: Vec<FolderData>,
    pub requests: Vec<RequestData>,
    /// Pinned to the top of the sidebar collection tree (COL-03 收藏置顶).
    pub favorite: bool,
}

/// COL-13: one saved local snapshot of a collection for version history and
/// diffing. Auth credentials and secret variables are encrypted at rest by
/// `secrets::protect_state`, just like live collections.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CollectionVersionData {
    pub id: String,
    pub collection_id: String,
    /// `初始快照` / `自动快照` / `手动快照` / `恢复自 …`.
    pub label: String,
    /// Human-readable UTC timestamp shown in the history list.
    pub created_at: String,
    /// Unix milliseconds when the snapshot was taken.
    pub created_at_ms: u64,
    pub collection: CollectionData,
}

/// WebDAV server configuration (local, never uploaded to the remote itself).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WebDavData {
    pub base_url: String,
    /// Directory under the WebDAV root, e.g. `Apilogue`.
    pub remote_dir: String,
    pub username: String,
    pub password: String,
    /// DAV-04 sync scope flags. Collections, environments and globals are on
    /// by default; workspace settings and history are opt-in.
    pub sync_collections: bool,
    pub sync_environments: bool,
    pub sync_globals: bool,
    pub sync_settings: bool,
    pub sync_history: bool,
    /// DAV-09 bidirectional conflict policy: `newer` (default) | `local` |
    /// `remote` | `both`.
    pub conflict_policy: String,
    /// DAV-16: explicitly allow plain `http://` (rejected by default; may leak
    /// Basic auth credentials in cleartext).
    pub allow_insecure_http: bool,
    /// DAV-16: optional path to a PEM root CA certificate used to verify
    /// self-signed / private WebDAV servers.
    pub ca_cert_path: String,
    /// DAV-06: whether the first-sync merge wizard has been completed (or the
    /// remote was initialized from an empty state). Default false.
    pub initial_sync_confirmed: bool,
    /// DAV-10: automatic background bidirectional sync (default false).
    pub auto_sync_enabled: bool,
    /// DAV-10: periodic automatic sync interval in minutes (1–1440, default 15).
    pub auto_sync_interval_minutes: u32,
    /// DAV-10: run an automatic sync shortly after application startup.
    pub auto_sync_on_startup: bool,
    /// DAV-10: temporarily pause automatic sync (local only).
    pub auto_sync_paused: bool,
    /// DAV-17: opt-in end-to-end encryption for remote sync data (AES-256-GCM
    /// with PBKDF2-HMAC-SHA256 derived from the shared sync passphrase).
    pub e2e_enabled: bool,
    /// DAV-17: shared sync passphrase (encrypted at rest by `secrets`).
    pub e2e_password: String,
}

impl Default for WebDavData {
    fn default() -> Self {
        Self {
            base_url: String::new(),
            remote_dir: "Apilogue".into(),
            username: String::new(),
            password: String::new(),
            sync_collections: true,
            sync_environments: true,
            sync_globals: true,
            sync_settings: false,
            sync_history: false,
            conflict_policy: "newer".into(),
            allow_insecure_http: false,
            ca_cert_path: String::new(),
            initial_sync_confirmed: false,
            auto_sync_enabled: false,
            auto_sync_interval_minutes: 15,
            auto_sync_on_startup: true,
            auto_sync_paused: false,
            e2e_enabled: false,
            e2e_password: String::new(),
        }
    }
}

/// Global proxy and TLS verification settings (SEC-02 / SEC-03).
/// Machine-local: persisted in `state.json` only (not synced via WebDAV /
/// bundles, because proxy hosts and certificates differ per device).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct NetworkSettingsData {
    /// `system` (default: system proxy / env vars) or `custom`.
    pub proxy_mode: String,
    pub proxy_host: String,
    /// Port as text so partial / invalid input can be validated with a message.
    pub proxy_port: String,
    pub proxy_username: String,
    /// Encrypted at rest by `secrets::protect_state`.
    pub proxy_password: String,
    /// Comma-separated bypass list appended to `NO_PROXY`.
    pub proxy_bypass: String,
    /// Validate TLS certificates globally (default true); request-level toggles
    /// can still turn verification off for a single request.
    pub verify_tls: bool,
    /// SEC-04: optional PEM bundle with custom root CA certificate(s).
    pub ca_cert_path: String,
    /// SEC-04: optional client certificate (PKCS#12 or combined PEM file).
    pub client_cert_path: String,
    /// SEC-04: password for the PKCS#12 client certificate (encrypted at rest).
    pub client_cert_password: String,
    /// SEC-10: optional PAC script source (URL or local file path, empty =
    /// system PAC / environment / system proxy).
    pub pac_url: String,
    /// SEC-09: explicit opt-in allowing non-http(s) schemes (`file://`,
    /// `data://`, ...) to pass `prepare` (default false = blocked; the HTTP
    /// transport still only supports http / https).
    pub allow_dangerous_protocols: bool,
}

impl Default for NetworkSettingsData {
    fn default() -> Self {
        Self {
            proxy_mode: "system".into(),
            proxy_host: String::new(),
            proxy_port: String::new(),
            proxy_username: String::new(),
            proxy_password: String::new(),
            proxy_bypass: String::new(),
            verify_tls: true,
            ca_cert_path: String::new(),
            client_cert_path: String::new(),
            client_cert_password: String::new(),
            pac_url: String::new(),
            allow_dangerous_protocols: false,
        }
    }
}

impl NetworkSettingsData {
    pub fn uses_custom_proxy(&self) -> bool {
        self.proxy_mode.eq_ignore_ascii_case("custom")
    }
}

/// M16 online update preferences (UPD-01 / UPD-02 / UPD-03 / UPD-11).
/// UPD-15: maximum number of persisted update log entries (newest first).
pub const UPDATE_LOG_MAX: usize = 50;

/// UPD-15: one update check / download / verify / install / rollback log entry.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateLogEntry {
    pub timestamp_ms: u64,
    /// `check` / `download` / `install` / `skip` / `rollback`.
    pub kind: String,
    /// `info` / `warn` / `error`.
    pub level: String,
    /// Related SemVer (empty when not version-specific).
    pub version: String,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateSettingsData {
    /// Startup / periodic automatic check (default on).
    pub auto_check: bool,
    /// Check interval in minutes (clamped to 30–10080, default 360 = 6h).
    pub interval_minutes: u32,
    /// Custom manifest URL; empty uses the channel's default GitHub Releases URL.
    pub manifest_url: String,
    /// Optional mirror base URL replacing the download origin.
    pub mirror_url: String,
    /// Skipped SemVer (no prompts for this version; newer releases still notify).
    pub skipped_version: String,
    /// Unix ms timestamp of the last automatic check attempt.
    pub last_check_ms: u64,
    /// UPD-11: behavior when a new version is found (`notify` |
    /// `download` = auto-download then prompt install | `download_on_exit` =
    /// auto-download and install when the app exits).
    pub auto_policy: String,
    /// UPD-15: recent check / download / verify / install / rollback events
    /// (newest first, truncated to [`UPDATE_LOG_MAX`], local only).
    #[serde(default)]
    pub log: Vec<UpdateLogEntry>,
}

impl Default for UpdateSettingsData {
    fn default() -> Self {
        Self {
            auto_check: true,
            interval_minutes: 360,
            manifest_url: String::new(),
            mirror_url: String::new(),
            skipped_version: String::new(),
            last_check_ms: 0,
            auto_policy: "notify".into(),
            log: Vec::new(),
        }
    }
}

impl UpdateSettingsData {
    pub fn normalized(mut self) -> Self {
        if self.log.len() > UPDATE_LOG_MAX {
            self.log.truncate(UPDATE_LOG_MAX);
        }
        Self {
            auto_check: self.auto_check,
            interval_minutes: self.interval_minutes.clamp(30, 10_080),
            manifest_url: self.manifest_url.trim().to_string(),
            mirror_url: self.mirror_url.trim().to_string(),
            skipped_version: self.skipped_version.trim().trim_start_matches(['v', 'V']).to_string(),
            last_check_ms: self.last_check_ms,
            auto_policy: match self.auto_policy.trim().to_ascii_lowercase().as_str() {
                "download" => "download".to_string(),
                "download_on_exit" | "download_onexit" | "exit" => {
                    "download_on_exit".to_string()
                }
                _ => "notify".to_string(),
            },
            log: self.log,
        }
    }
}

/// PRO-04: one saved WebSocket request / connection preset.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct WebSocketSavedRequestData {
    pub id: String,
    pub name: String,
    pub url: String,
    pub headers_text: String,
    pub subprotocol: String,
}

/// PRO-04 / PRO-09 WebSocket debugger settings (local only).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WebSocketSettingsData {
    pub url: String,
    pub headers_text: String,
    pub subprotocol: String,
    pub ping_interval_ms: u64,
    pub max_message_bytes: usize,
    pub auto_reconnect: bool,
    /// Offer `permessage-deflate` compression when connecting (RFC 7692).
    pub permessage_deflate: bool,
    pub saved: Vec<WebSocketSavedRequestData>,
}

impl Default for WebSocketSettingsData {
    fn default() -> Self {
        Self {
            url: String::new(),
            headers_text: String::new(),
            subprotocol: String::new(),
            ping_interval_ms: 30_000,
            max_message_bytes: 1024 * 1024,
            auto_reconnect: false,
            permessage_deflate: true,
            saved: Vec::new(),
        }
    }
}

impl WebSocketSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            url: self.url.trim().to_string(),
            headers_text: self.headers_text.trim_end().to_string(),
            subprotocol: self.subprotocol.trim().to_string(),
            ping_interval_ms: self.ping_interval_ms.min(600_000),
            max_message_bytes: self
                .max_message_bytes
                .clamp(1024, 64 * 1024 * 1024),
            auto_reconnect: self.auto_reconnect,
            permessage_deflate: self.permessage_deflate,
            saved: self.saved.into_iter().take(50).collect(),
        }
    }
}

/// PRO-05: one saved SSE (Server-Sent Events) request preset.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SseSavedRequestData {
    pub id: String,
    pub name: String,
    pub url: String,
    pub headers_text: String,
}

/// PRO-12: one persisted SSE event (newest first in [`SseSettingsData::events`]).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct SseEventData {
    pub time: String,
    pub event: String,
    pub data: String,
    pub id: Option<String>,
    pub retry_ms: Option<u64>,
    pub bytes: usize,
}

/// PRO-12: maximum persisted SSE events kept in `state.json`.
pub const SSE_HISTORY_MAX: usize = 500;

/// MOCK-06: one local collection documentation review comment.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct DocCommentData {
    pub id: String,
    pub collection_id: String,
    /// `collection` | `folder` | `request`
    pub target_kind: String,
    /// Empty for collection-level comments; folder / request id otherwise.
    pub target_id: String,
    pub author: String,
    pub content: String,
    pub created_at_ms: u64,
    pub resolved: bool,
}

/// PRO-06 / PRO-10 gRPC debugger settings (local only).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GrpcSettingsData {
    /// `host:port` or `http(s)://host:port` (gRPC target).
    pub target: String,
    /// Main `.proto` file path.
    pub proto_path: String,
    /// Extra proto import directories (one per line).
    pub import_paths: String,
    /// Metadata lines `name: value` (`-bin` accepts base64 or raw text).
    pub metadata_text: String,
    /// Request message JSON for unary / server streaming / initial message.
    pub request_json: String,
    pub use_tls: bool,
    pub verify_tls: bool,
    pub deadline_ms: u64,
    /// Outgoing gRPC request compression: `identity` / `gzip` / `deflate` / `zstd` / `snappy`.
    pub compression: String,
    /// gRPC payload encoding: `proto` (`application/grpc+proto`) / `json` (`application/grpc+json`).
    pub payload_encoding: String,
    /// Optional custom gRPC content subtype overriding the default
    /// `application/grpc+<subtype>` derived from `payload_encoding`.
    pub content_subtype: String,
    /// Last selected method full path (`/package.Service/Method`).
    pub selected_method: String,
}

/// Normalize a user-supplied gRPC content subtype (for example
/// `Application/gRPC+Connect+JSON` → `connect+json`). Empty or invalid tokens
/// return an empty string so the caller falls back to the payload encoding.
pub fn normalize_grpc_content_subtype(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return String::new();
    }
    let value = if let Some(rest) = trimmed.strip_prefix("application/grpc+") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("grpc+") {
        rest
    } else if trimmed == "application/grpc" || trimmed == "grpc" {
        return String::new();
    } else {
        trimmed.as_str()
    };
    if value.is_empty() || value.len() > 64 {
        return String::new();
    }
    if !value.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'!' | b'#'
                    | b'$'
                    | b'&'
                    | b'\''
                    | b'*'
                    | b'+'
                    | b'-'
                    | b'.'
                    | b'^'
                    | b'_'
                    | b'`'
                    | b'|'
                    | b'~'
            )
    }) {
        return String::new();
    }
    value.to_string()
}

impl Default for GrpcSettingsData {
    fn default() -> Self {
        Self {
            target: String::new(),
            proto_path: String::new(),
            import_paths: String::new(),
            metadata_text: String::new(),
            request_json: "{\n}\n".into(),
            use_tls: true,
            verify_tls: true,
            deadline_ms: 30_000,
            compression: "identity".into(),
            payload_encoding: "proto".into(),
            content_subtype: String::new(),
            selected_method: String::new(),
        }
    }
}

impl GrpcSettingsData {
    pub fn normalized(self) -> Self {
        let compression = match self.compression.trim().to_ascii_lowercase().as_str() {
            "gzip" | "x-gzip" => "gzip",
            "deflate" | "zlib" => "deflate",
            "zstd" => "zstd",
            "snappy" | "x-snappy" => "snappy",
            _ => "identity",
        };
        let payload_encoding = match self.payload_encoding.trim().to_ascii_lowercase().as_str() {
            "json" | "grpc+json" | "application/grpc+json" => "json",
            _ => "proto",
        };
        Self {
            target: self.target.trim().to_string(),
            proto_path: self.proto_path.trim().to_string(),
            import_paths: self.import_paths.trim().to_string(),
            metadata_text: self.metadata_text.trim_end().to_string(),
            request_json: self.request_json.trim_end().to_string(),
            use_tls: self.use_tls,
            verify_tls: self.verify_tls,
            deadline_ms: self.deadline_ms.clamp(100, 3_600_000),
            compression: compression.to_string(),
            payload_encoding: payload_encoding.to_string(),
            content_subtype: normalize_grpc_content_subtype(&self.content_subtype),
            selected_method: self.selected_method.trim().to_string(),
        }
    }
}

/// PRO-08 MQTT debugger settings (local only; password encrypted at rest).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MqttSettingsData {
    pub url: String,
    pub client_id: String,
    pub username: String,
    pub password: String,
    pub keep_alive_secs: u16,
    pub verify_tls: bool,
    pub subscribe_topic: String,
    pub subscribe_qos: u8,
    pub publish_topic: String,
    pub publish_payload: String,
    pub publish_qos: u8,
    pub publish_retain: bool,
}

impl Default for MqttSettingsData {
    fn default() -> Self {
        Self {
            url: String::new(),
            client_id: String::new(),
            username: String::new(),
            password: String::new(),
            keep_alive_secs: 60,
            verify_tls: true,
            subscribe_topic: String::new(),
            subscribe_qos: 0,
            publish_topic: String::new(),
            publish_payload: String::new(),
            publish_qos: 0,
            publish_retain: false,
        }
    }
}

impl MqttSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            url: self.url.trim().to_string(),
            client_id: self.client_id.trim().to_string(),
            username: self.username.trim().to_string(),
            password: self.password,
            keep_alive_secs: self.keep_alive_secs.clamp(5, 3600),
            verify_tls: self.verify_tls,
            subscribe_topic: self.subscribe_topic.trim().to_string(),
            subscribe_qos: self.subscribe_qos.min(2),
            publish_topic: self.publish_topic.trim().to_string(),
            publish_payload: self.publish_payload,
            publish_qos: self.publish_qos.min(2),
            publish_retain: self.publish_retain,
        }
    }
}

/// PRO-08 Socket.IO debugger settings (local only).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SocketIoSettingsData {
    pub url: String,
    pub namespace: String,
    pub auth_json: String,
    pub headers_text: String,
    pub event_name: String,
    pub event_args: String,
}

impl Default for SocketIoSettingsData {
    fn default() -> Self {
        Self {
            url: String::new(),
            namespace: "/".into(),
            auth_json: String::new(),
            headers_text: String::new(),
            event_name: String::new(),
            event_args: "[]".into(),
        }
    }
}

impl SocketIoSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            url: self.url.trim().to_string(),
            namespace: self.namespace.trim().to_string(),
            auth_json: self.auth_json.trim().to_string(),
            headers_text: self.headers_text.trim_end().to_string(),
            event_name: self.event_name.trim().to_string(),
            event_args: self.event_args.trim().to_string(),
        }
    }
}

/// SCR-20 one persisted script debugger breakpoint.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ScriptDebugBreakpointData {
    pub line: u32,
    pub condition: String,
}

/// SCR-20 local script debugger breakpoints keyed by request id per phase
/// (local only, never synced to WebDAV / bundles).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ScriptDebugSettingsData {
    pub pre_breakpoints: BTreeMap<String, Vec<ScriptDebugBreakpointData>>,
    pub test_breakpoints: BTreeMap<String, Vec<ScriptDebugBreakpointData>>,
    /// Recent breakpoint condition expressions (newest first, max 20).
    pub condition_history: Vec<String>,
}

impl ScriptDebugSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            pre_breakpoints: normalize_script_breakpoints(self.pre_breakpoints),
            test_breakpoints: normalize_script_breakpoints(self.test_breakpoints),
            condition_history: normalize_script_condition_history(self.condition_history),
        }
    }
}

fn normalize_script_condition_history(history: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in history {
        let trimmed = item.trim();
        if trimmed.is_empty() || out.iter().any(|existing| existing == trimmed) {
            continue;
        }
        out.push(trimmed.to_string());
        if out.len() >= 20 {
            break;
        }
    }
    out
}

fn normalize_script_breakpoints(
    maps: BTreeMap<String, Vec<ScriptDebugBreakpointData>>,
) -> BTreeMap<String, Vec<ScriptDebugBreakpointData>> {
    let mut out = BTreeMap::new();
    for (key, entries) in maps {
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let mut lines: BTreeMap<u32, String> = BTreeMap::new();
        for entry in entries {
            if entry.line == 0 {
                continue;
            }
            lines.insert(entry.line, entry.condition.trim().to_string());
        }
        if lines.is_empty() {
            continue;
        }
        out.insert(
            key.to_string(),
            lines
                .into_iter()
                .map(|(line, condition)| ScriptDebugBreakpointData { line, condition })
                .collect(),
        );
    }
    out
}

/// PRO-08 messaging debugger settings (MQTT / Socket.IO, local only).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MessagingSettingsData {
    pub protocol: String,
    pub mqtt: MqttSettingsData,
    pub socketio: SocketIoSettingsData,
}

impl Default for MessagingSettingsData {
    fn default() -> Self {
        Self {
            protocol: "mqtt".into(),
            mqtt: MqttSettingsData::default(),
            socketio: SocketIoSettingsData::default(),
        }
    }
}

impl MessagingSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            protocol: match self.protocol.as_str() {
                "socketio" => "socketio".into(),
                _ => "mqtt".into(),
            },
            mqtt: self.mqtt.normalized(),
            socketio: self.socketio.normalized(),
        }
    }
}

/// PRO-05 / PRO-12 SSE debugger settings (local only).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SseSettingsData {
    pub url: String,
    pub headers_text: String,
    pub auto_reconnect: bool,
    /// PRO-12: automatically scroll the event list to the newest event.
    pub auto_scroll: bool,
    /// Event list filter text (type / id / data).
    pub filter: String,
    /// Paused state for appending incoming events.
    pub paused: bool,
    /// 0 = use server `retry:` field or default 3000 ms.
    pub retry_ms: u64,
    pub max_event_bytes: usize,
    pub saved: Vec<SseSavedRequestData>,
    /// PRO-12 persisted event history (newest first, max [`SSE_HISTORY_MAX`]).
    pub events: Vec<SseEventData>,
}

impl Default for SseSettingsData {
    fn default() -> Self {
        Self {
            url: String::new(),
            headers_text: String::new(),
            auto_reconnect: true,
            auto_scroll: true,
            filter: String::new(),
            paused: false,
            retry_ms: 0,
            max_event_bytes: 1024 * 1024,
            saved: Vec::new(),
            events: Vec::new(),
        }
    }
}

impl SseSettingsData {
    pub fn normalized(self) -> Self {
        Self {
            url: self.url.trim().to_string(),
            headers_text: self.headers_text.trim_end().to_string(),
            auto_reconnect: self.auto_reconnect,
            auto_scroll: self.auto_scroll,
            filter: self.filter.trim().to_string(),
            paused: self.paused,
            retry_ms: self.retry_ms.min(600_000),
            max_event_bytes: self.max_event_bytes.clamp(1024, 16 * 1024 * 1024),
            saved: self.saved.into_iter().take(50).collect(),
            events: self.events.into_iter().take(SSE_HISTORY_MAX).collect(),
        }
    }
}

/// One local Mock Server routing rule (MOCK-02 / MOCK-03).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MockRuleData {
    pub id: String,
    pub name: String,
    pub collection_id: String,
    pub request_id: String,
    /// Example name to serve; empty = newest example of the request.
    pub example_name: String,
    /// Method override; empty = the request method.
    pub method: String,
    /// Path pattern override (e.g. `/v1/users/:id`); empty = derived from URL.
    pub path: String,
    /// Status override; 0 = the example's status code.
    pub status: u16,
    /// Per-rule delay; 0 = use the global default delay.
    pub delay_ms: u32,
    pub enabled: bool,
}

impl Default for MockRuleData {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            collection_id: String::new(),
            request_id: String::new(),
            example_name: String::new(),
            method: String::new(),
            path: String::new(),
            status: 0,
            delay_ms: 0,
            enabled: true,
        }
    }
}

/// Local Mock Server configuration + routing rules (MOCK-02 / MOCK-03 / MOCK-07
/// / MOCK-08). Stored locally in `state.json`, never synced.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MockSettingsData {
    pub port: u16,
    pub auto_port: bool,
    pub cors_enabled: bool,
    pub default_delay_ms: u32,
    /// Environment id used for template variables; empty = active environment.
    pub environment_id: String,
    pub https_enabled: bool,
    /// PKCS#12 identity path for optional HTTPS.
    pub identity_path: String,
    /// PKCS#12 password (encrypted at rest by `secrets::protect_state`).
    pub identity_password: String,
    pub rules: Vec<MockRuleData>,
}

impl Default for MockSettingsData {
    fn default() -> Self {
        Self {
            port: 18080,
            auto_port: true,
            cors_enabled: true,
            default_delay_ms: 0,
            environment_id: String::new(),
            https_enabled: false,
            identity_path: String::new(),
            identity_password: String::new(),
            rules: Vec::new(),
        }
    }
}

impl MockSettingsData {
    /// Clamp numeric fields to valid ranges.
    pub fn normalized(&self) -> Self {
        let mut next = self.clone();
        next.port = next.port.clamp(1, 65_535);
        next.default_delay_ms = next.default_delay_ms.min(60_000);
        next.rules.truncate(200);
        for rule in &mut next.rules {
            rule.delay_ms = rule.delay_ms.min(60_000);
            if rule.status != 0 {
                rule.status = rule.status.clamp(100, 599);
            }
        }
        next
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AuthData {
    /// `none` | `bearer` | `basic` | `api_key`.
    pub kind: String,
    pub token: String,
    pub username: String,
    pub password: String,
    pub api_key_name: String,
    pub api_key_value: String,
    /// `header` | `query`.
    pub api_key_in: String,
    /// SEC-06 OAuth 2.0 token endpoint URL.
    pub oauth_token_url: String,
    /// OAuth 2.0 client id.
    pub oauth_client_id: String,
    /// OAuth 2.0 client secret (encrypted at rest).
    pub oauth_client_secret: String,
    /// OAuth 2.0 scope (space separated).
    pub oauth_scope: String,
    /// Cached access token (encrypted at rest; empty = not fetched).
    pub oauth_access_token: String,
    /// Cached refresh token (encrypted at rest).
    pub oauth_refresh_token: String,
    /// Unix milliseconds when the cached access token expires (0 = no expiry).
    pub oauth_expires_at_ms: u64,
    /// REQ-29 OAuth 2.0 authorization endpoint (authorization-code flow).
    pub oauth_authorization_url: String,
    /// REQ-29 OAuth 2.0 device authorization endpoint (device-code flow).
    pub oauth_device_authorization_url: String,
    /// REQ-29 loopback redirect port (0 = default 53682; auto-increments when busy).
    pub oauth_redirect_port: u32,
    /// REQ-13 AWS Signature Version 4 access key id.
    pub aws_access_key_id: String,
    /// REQ-13 AWS Secret Access Key (encrypted at rest).
    pub aws_secret_access_key: String,
    /// REQ-13 AWS temporary session token (encrypted at rest; optional).
    pub aws_session_token: String,
    /// REQ-13 AWS region (default `us-east-1`).
    pub aws_region: String,
    /// REQ-13 AWS service signing name (e.g. `s3`, `execute-api`, `ec2`).
    pub aws_service: String,
    /// REQ-13 OAuth 1.0a consumer key.
    pub oauth1_consumer_key: String,
    /// REQ-13 OAuth 1.0a consumer secret (encrypted at rest).
    pub oauth1_consumer_secret: String,
    /// REQ-13 OAuth 1.0a access token (encrypted at rest).
    pub oauth1_token: String,
    /// REQ-13 OAuth 1.0a token secret (encrypted at rest).
    pub oauth1_token_secret: String,
    /// REQ-13 OAuth 1.0a optional realm header parameter.
    pub oauth1_realm: String,
    /// REQ-13 JWT Bearer header prefix (default `Bearer`).
    pub jwt_prefix: String,
    /// REQ-13 Hawk Auth ID.
    pub hawk_id: String,
    /// REQ-13 Hawk Auth Key (encrypted at rest).
    pub hawk_key: String,
    /// REQ-13 Hawk algorithm (`sha256` default or `sha1`).
    pub hawk_algorithm: String,
    /// REQ-13 Hawk optional `ext` attribute.
    pub hawk_ext: String,
}

impl Default for AuthData {
    fn default() -> Self {
        Self {
            kind: "none".into(),
            token: "{{token}}".into(),
            username: String::new(),
            password: String::new(),
            api_key_name: "X-API-Key".into(),
            api_key_value: "{{token}}".into(),
            api_key_in: "header".into(),
            oauth_token_url: String::new(),
            oauth_client_id: String::new(),
            oauth_client_secret: String::new(),
            oauth_scope: String::new(),
            oauth_access_token: String::new(),
            oauth_refresh_token: String::new(),
            oauth_expires_at_ms: 0,
            oauth_authorization_url: String::new(),
            oauth_device_authorization_url: String::new(),
            oauth_redirect_port: 0,
            aws_access_key_id: String::new(),
            aws_secret_access_key: String::new(),
            aws_session_token: String::new(),
            aws_region: "us-east-1".into(),
            aws_service: "execute-api".into(),
            oauth1_consumer_key: String::new(),
            oauth1_consumer_secret: String::new(),
            oauth1_token: String::new(),
            oauth1_token_secret: String::new(),
            oauth1_realm: String::new(),
            jwt_prefix: "Bearer".into(),
            hawk_id: String::new(),
            hawk_key: String::new(),
            hawk_algorithm: "sha256".into(),
            hawk_ext: String::new(),
        }
    }
}

/// Last-used collection runner configuration (RUN-14).
/// Request / response split direction (UX-02).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResponseLayout {
    /// Request above response (default).
    #[default]
    Vertical,
    /// Request left, response right.
    Horizontal,
}

/// Local response viewer preferences (RES-17): soft wrap, code font size,
/// Pretty JSON indentation width and the workspace split layout (UX-02).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ResponseViewData {
    /// Soft-wrap long response lines in Pretty / Raw / Hex views.
    pub wrap_lines: bool,
    /// Code font size in pixels (10–18).
    pub font_size: u32,
    /// Pretty JSON indentation width in spaces (2 or 4).
    pub indent_width: u32,
    /// Line height as a percentage of the code font size (120–260, default 190).
    pub line_height_percent: u32,
    /// Response code font override (`"default"` follows the global mono font,
    /// otherwise a `fonts::MonoFont` id such as `consolas` / `jetbrains_mono`).
    pub font_family: String,
    /// Automatically pick the response Body view mode from the Content-Type
    /// (HTML / image → Preview, binary → Hex, JSON / XML → Pretty, text → Raw).
    pub auto_view_mode: bool,
    /// Request / response split direction.
    pub layout: ResponseLayout,
    /// Request pane height in vertical layout (pixels, 220–640).
    pub vertical_split: u32,
    /// Request pane width in horizontal layout (pixels, 360–820).
    pub horizontal_split: u32,
}

impl Default for ResponseViewData {
    fn default() -> Self {
        Self {
            wrap_lines: false,
            font_size: 12,
            indent_width: 2,
            line_height_percent: 190,
            font_family: "default".to_string(),
            auto_view_mode: false,
            layout: ResponseLayout::Vertical,
            vertical_split: 384,
            horizontal_split: 560,
        }
    }
}

/// Maximum retained recent runner runs (RUN-14).
pub const RUNNER_RECENT_RUNS_MAX: usize = 20;

/// Maximum scheduled runner monitors (RUN-10).
pub const RUNNER_MONITORS_MAX: usize = 10;

/// RUN-10: one scheduled collection monitor (runs periodically while the app
/// is open and records its latest result).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RunnerMonitorData {
    pub id: String,
    pub name: String,
    /// Workspace that owns this monitor (empty = legacy / any workspace).
    pub workspace_id: String,
    pub collection_id: String,
    /// Iterations per scheduled run (1–50).
    pub iterations: usize,
    /// Interval in minutes (1–1440).
    pub interval_minutes: u32,
    pub enabled: bool,
    /// Unix milliseconds of the last triggered run (0 = due immediately).
    pub last_run_ms: u64,
    /// `""` / `"success"` / `"failed"` / `"stopped"` / `"error"`.
    pub last_status: String,
    pub last_summary: String,
}

/// RUN-14: one completed / stopped collection run shown in the runner's
/// recent-run history (persisted locally in `state.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RunnerRunRecord {
    /// Unix milliseconds when the run finished or was stopped.
    pub finished_at_ms: u64,
    /// `"finished"` or `"stopped"`.
    pub status: String,
    pub collection_id: String,
    pub collection_name: String,
    pub environment: String,
    pub iterations: usize,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub assertions_total: usize,
    pub assertions_passed: usize,
    pub duration_ms: u64,
    /// True when this record came from RUN-07 "重跑失败项".
    pub retry_failed: bool,
    /// Snapshot of the runner configuration for one-click reuse.
    pub data_path: String,
    pub delay_ms: u64,
    pub delay_random_max_ms: u64,
    pub max_failures: u32,
    pub max_duration_ms: u64,
    pub retries: u32,
    pub concurrency: u32,
    pub webhook_url: String,
    pub continue_on_error: bool,
    pub save_responses: bool,
    pub reset_variables_each_iteration: bool,
    pub keep_session_variables: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RunnerConfigData {
    pub collection_id: String,
    pub iterations: usize,
    pub data_path: String,
    /// Delay between consecutive requests in milliseconds (0–60000).
    pub delay_ms: u64,
    /// Random delay upper bound in milliseconds (RUN-12; 0 = fixed `delay_ms`,
    /// otherwise each gap is chosen uniformly from `delay_ms..=delay_random_max_ms`).
    pub delay_random_max_ms: u64,
    /// Stop the run after this many failed (non-skipped) requests (RUN-12;
    /// 0 = unlimited).
    pub max_failures: u32,
    /// Stop the run when elapsed wall-clock time reaches this limit in ms
    /// (RUN-12; 0 = unlimited).
    pub max_duration_ms: u64,
    /// Retry count for failed requests (0–10, RUN-08).
    pub retries: u32,
    /// Number of iterations executed concurrently (1–20, RUN-11; 1 =
    /// sequential legacy scheduler).
    pub concurrency: u32,
    /// AUTO-05: optional http(s) Webhook URL notified when a run completes.
    pub webhook_url: String,
    /// Continue running after a failed request (RUN-04, default true).
    pub continue_on_error: bool,
    /// Save response headers / body in runner results and reports (RUN-04).
    pub save_responses: bool,
    /// Restore variables to their pre-run values at every new iteration (RUN-04).
    pub reset_variables_each_iteration: bool,
    /// Keep variables modified by scripts after the run ends (RUN-04, default true).
    pub keep_session_variables: bool,
    /// RUN-14: recent run history (newest first, capped to
    /// [`RUNNER_RECENT_RUNS_MAX`]).
    pub recent_runs: Vec<RunnerRunRecord>,
    /// RUN-10: scheduled collection monitors (capped to
    /// [`RUNNER_MONITORS_MAX`]).
    pub monitors: Vec<RunnerMonitorData>,
}

impl Default for RunnerConfigData {
    fn default() -> Self {
        Self {
            collection_id: String::new(),
            iterations: 1,
            data_path: String::new(),
            delay_ms: 0,
            delay_random_max_ms: 0,
            max_failures: 0,
            max_duration_ms: 0,
            retries: 0,
            concurrency: 1,
            webhook_url: String::new(),
            continue_on_error: true,
            save_responses: false,
            reset_variables_each_iteration: false,
            keep_session_variables: true,
            recent_runs: Vec::new(),
            monitors: Vec::new(),
        }
    }
}

/// Kind of item kept in the recycle bin (COL-12).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrashKind {
    #[default]
    Request,
    Folder,
    Collection,
}

impl TrashKind {
    /// Short Chinese label shown in the recycle bin UI.
    pub fn label(self) -> &'static str {
        match self {
            TrashKind::Request => "请求",
            TrashKind::Folder => "文件夹",
            TrashKind::Collection => "集合",
        }
    }
}

/// A soft-deleted request / folder / collection kept for restore (COL-12).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TrashEntry {
    pub id: String,
    pub kind: TrashKind,
    /// Display name of the deleted item.
    pub name: String,
    /// Original location path (`集合 / 文件夹`) for request / folder entries.
    pub origin: String,
    /// Timestamp string shown in the recycle bin.
    pub deleted_at: String,
    /// DAV-11: Unix milliseconds when the item was deleted (tombstone time).
    pub deleted_at_ms: u64,
    /// Id of the source collection (request / folder restores).
    pub collection_id: String,
    /// Full deleted collection snapshot (`kind == Collection`).
    pub collection: Option<CollectionData>,
    /// Deleted folder subtree snapshots, root first (`kind == Folder`).
    pub folders: Vec<FolderData>,
    /// Deleted request snapshots (`kind == Request` or `kind == Folder`).
    pub requests: Vec<RequestData>,
}

/// Captured response data for a saved snapshot (RES-16).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SnapshotResponseData {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub headers: Vec<(String, String)>,
    /// Decoded response body captured at snapshot time (bounded in length).
    pub body_text: String,
    /// True when the stored `body_text` was clipped to keep the snapshot compact.
    pub body_clipped: bool,
    /// Full decompressed body size in bytes at snapshot time.
    pub body_bytes_len: usize,
    /// Encoded payload size on the wire at snapshot time.
    pub wire_bytes_len: usize,
    pub encodings: Vec<String>,
    pub charset: String,
    pub decode_error: bool,
    pub elapsed_ms: u64,
}

/// A saved request / response snapshot kept for later reference (RES-16).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ResponseSnapshotData {
    pub id: String,
    /// Request name captured from the editor.
    pub name: String,
    /// Timestamp string when the snapshot was taken.
    pub saved_at: String,
    /// Unix epoch milliseconds when the snapshot was taken (0 for legacy data).
    #[serde(default)]
    pub saved_at_ms: u64,
    /// Full request configuration snapshot (Auth encrypted at rest).
    pub request: RequestData,
    pub response: SnapshotResponseData,
}

/// Maximum retained WebDAV sync audit entries (DAV-20, local only).
pub const SYNC_AUDIT_MAX: usize = 50;

/// File-level WebDAV operation recorded in the sync audit log (DAV-20).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SyncAuditFileOp {
    /// HTTP method / action (`PROPFIND`, `OPTIONS`, `MKCOL`, `GET`, `PUT`, `COPY`, `LOCAL`).
    pub action: String,
    /// Remote file / directory path or local artifact name (relative to remote dir).
    pub path: String,
    /// Transfer size in bytes (0 when unknown / metadata only).
    pub bytes: u64,
    /// Short Chinese note (HTTP status, sha256 prefix, applied modules, ...).
    pub note: String,
}

impl SyncAuditFileOp {
    pub fn new(
        action: impl Into<String>,
        path: impl Into<String>,
        bytes: u64,
        note: impl Into<String>,
    ) -> Self {
        Self {
            action: action.into(),
            path: path.into(),
            bytes,
            note: note.into(),
        }
    }
}

/// One WebDAV sync audit entry (DAV-20): timestamp, device, operation result
/// and file-level operations. Stored only in local `state.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SyncAuditEntry {
    pub timestamp_ms: u64,
    pub device: String,
    /// `test` / `upload` / `download` / `sync` / `wizard`.
    pub operation: String,
    /// `ok` / `error` / `conflict` / `wizard`.
    pub status: String,
    pub duration_ms: u64,
    /// Server URL with credentials / sensitive query values redacted.
    pub remote_url: String,
    pub remote_dir: String,
    /// Sync scope label at operation time.
    pub scope: String,
    pub summary: String,
    pub files: Vec<SyncAuditFileOp>,
}

/// THM-12: one user-imported custom theme stored locally in `state.json`.
/// Tokens / syntax maps keep the original hex strings so the theme can be
/// re-exported verbatim; validation lives in `apilogue-app`'s theme module.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CustomThemeData {
    pub id: String,
    pub name_zh: String,
    pub name_en: String,
    /// `"dark"` or `"light"`.
    pub mode: String,
    pub tokens: std::collections::BTreeMap<String, String>,
    pub syntax: std::collections::BTreeMap<String, String>,
}

/// SEC-01 optional master password settings (local only, never synced).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SecuritySettingsData {
    pub master_password_enabled: bool,
    pub master_password_salt: String,
    pub master_password_hash: String,
    pub master_password_iterations: u32,
}

impl Default for SecuritySettingsData {
    fn default() -> Self {
        Self {
            master_password_enabled: false,
            master_password_salt: String::new(),
            master_password_hash: String::new(),
            master_password_iterations: 100_000,
        }
    }
}

/// COL-01: one local workspace holding its own user data. App-level settings
/// (theme, network, WebDAV, runner config, cookies, etc.) remain global.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WorkspaceData {
    pub id: String,
    pub name: String,
    pub collections: Vec<CollectionData>,
    pub environments: Vec<EnvironmentData>,
    pub globals: Vec<VariableData>,
    pub history: Vec<HistoryEntry>,
    pub active_environment: String,
    pub open_tabs: Vec<String>,
    pub active_request: Option<String>,
    pub collection_versions: Vec<CollectionVersionData>,
    pub trash: Vec<TrashEntry>,
    pub snapshots: Vec<ResponseSnapshotData>,
}

/// Everything persisted between launches. All fields use `#[serde(default)]`
/// so older files stay readable when new fields are added (DATA-02).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppStateData {
    pub schema_version: u32,
    /// Theme id, e.g. `midnight` / `daylight` or an imported custom theme id.
    pub theme: String,
    /// THM-07: follow the operating system light / dark appearance.
    pub follow_system_theme: bool,
    /// THM-12: user-imported custom themes (local only, never synced).
    pub custom_themes: Vec<CustomThemeData>,
    pub method: String,
    pub url: String,
    pub headers_text: String,
    pub body_text: String,
    /// Request body kind (`none` / `raw` / `form_data` / `urlencoded` / `binary` / `graphql`);
    /// empty means legacy auto-detection from `body_text`.
    pub body_mode: String,
    /// GraphQL query document mirror of the active request editor (PRO-07).
    pub graphql_query: String,
    /// GraphQL variables JSON mirror of the active request editor (PRO-07).
    pub graphql_variables: String,
    pub form_fields: Vec<FormFieldData>,
    pub binary_path: String,
    pub pre_request_script: String,
    pub test_script: String,
    pub history: Vec<HistoryEntry>,
    /// Id of the currently active environment (used for `{{variable}}` resolution).
    pub active_environment: String,
    pub environments: Vec<EnvironmentData>,
    /// Global variables (lowest user-defined scope).
    pub globals: Vec<VariableData>,
    /// Authorization configuration of the workspace request.
    pub auth: AuthData,
    /// Request timeout in milliseconds (default 30 000).
    pub timeout_ms: u64,
    /// Whether 3xx redirects are followed (default true).
    pub follow_redirects: bool,
    /// Maximum redirect hops (1–50, default 10; REQ-16).
    pub max_redirects: u32,
    /// Validate TLS certificates (default true; REQ-16).
    pub verify_tls: bool,
    /// Optional per-request HTTP proxy URL (empty = default/system; REQ-16).
    pub proxy: String,
    /// `"auto"` (default) / `"http1"` / `"http2"` (REQ-16).
    pub http_version: String,
    /// WebDAV server configuration.
    pub webdav: WebDavData,
    /// DAV-20 structured WebDAV sync audit entries (local only, newest first).
    pub sync_audit: Vec<SyncAuditEntry>,
    /// Global proxy / TLS verification preferences (SEC-02 / SEC-03).
    pub network: NetworkSettingsData,
    /// Collections + saved requests (sidebar tree).
    pub collections: Vec<CollectionData>,
    /// Ids of the open request tabs (in tab order).
    pub open_tabs: Vec<String>,
    /// Id of the request currently loaded in the editor.
    pub active_request: Option<String>,
    /// Last-used collection runner configuration (RUN-14).
    pub runner: RunnerConfigData,
    /// Local response viewer preferences (RES-17).
    pub response_view: ResponseViewData,
    /// Soft-deleted items waiting for restore (recycle bin, COL-12).
    pub trash: Vec<TrashEntry>,
    /// Saved request / response snapshots (RES-16, newest first).
    pub snapshots: Vec<ResponseSnapshotData>,
    /// COL-13 local collection version history (newest first, local only).
    pub collection_versions: Vec<CollectionVersionData>,
    /// MOCK-06 local documentation review comments (local only).
    pub doc_comments: Vec<DocCommentData>,
    /// Persistent cookies in the local Cookie Jar (REQ-15, newest last).
    /// Session cookies stay in memory and are filtered out by `save_state`.
    pub cookies: Vec<CookieData>,
    /// Whether the automatic Cookie Jar captures / sends cookies (REQ-15).
    pub cookie_jar_enabled: bool,
    /// Per-script execution timeout in milliseconds (SCR-16, default 5000).
    pub script_timeout_ms: u64,
    /// Per-script QuickJS memory limit in MiB (0 = unlimited; SCR-16, default 64).
    pub script_memory_limit_mb: u32,
    /// Global switch allowing Pre-request / Tests scripts to run (SCR-16).
    pub scripts_enabled: bool,
    /// Stop the collection runner on a script error instead of continuing (SCR-16).
    pub runner_stop_on_script_error: bool,
    /// Update channel preference (`stable` / `beta` / `nightly`, UX-16).
    pub update_channel: String,
    /// M16 online update settings (default auto-check on, 6h interval).
    pub update: UpdateSettingsData,
    /// PRO-04 / PRO-09 WebSocket debugger settings and saved requests.
    pub websocket: WebSocketSettingsData,
    /// PRO-05 / PRO-12 SSE debugger settings and saved requests.
    pub sse: SseSettingsData,
    /// PRO-06 / PRO-10 gRPC debugger settings.
    pub grpc: GrpcSettingsData,
    /// PRO-08 MQTT / Socket.IO debugger settings (local only).
    pub messaging: MessagingSettingsData,
    /// SCR-20 script debugger breakpoints (local only).
    pub script_debug: ScriptDebugSettingsData,
    /// DATA-12 storage cleanup policy (limits / retention days / log caps).
    pub cleanup: CleanupPolicyData,
    /// DATA-05 automatic local backup snapshots (`.apilogue` files).
    pub auto_backup: AutoBackupData,
    /// AUTO-04: mirror collections / environments / globals into the
    /// Git-friendly `<data_dir>/git/` directory on every save (local only).
    pub git_friendly_store: bool,
    /// SEC-08: omit request bodies from history snapshots when the request
    /// carries sensitive headers (default true; local only).
    pub history_redact_sensitive: bool,
    /// REQ-28: repeated-send behavior while a request is loading
    /// (`cancel_previous` default | `parallel`; local only).
    pub duplicate_send_policy: String,
    /// UX-06: customized shortcut bindings keyed by action id (canonical
    /// `primary+[shift+][alt+]<key>` strings; empty = defaults; local only).
    pub shortcut_bindings: std::collections::BTreeMap<String, String>,
    /// MOCK-02/03/07/08 local Mock Server settings and routing rules.
    pub mock: MockSettingsData,
    /// UX-22: whether the first-run onboarding guide has been completed or
    /// skipped (local only; false on a fresh state so the guide shows once).
    pub onboarding_completed: bool,
    /// UX-10: interface scale percentage (90 / 100 / 110 / 125, default 100).
    pub ui_scale: u32,
    /// UX-10: code font size in pixels (10–18, default 13); applies to the
    /// request / script / description editors, response viewer and consoles.
    pub code_font_size: u32,
    /// UX-17: selected monospace font id (consolas / cascadia_code /
    /// jetbrains_mono / courier_new; default consolas).
    pub mono_font: String,
    /// COL-01: local workspaces. Empty in legacy states; the app then creates
    /// the default local workspace from the top-level fields.
    pub workspaces: Vec<WorkspaceData>,
    /// COL-01: id of the active workspace in `workspaces` (empty = first).
    pub active_workspace_id: String,
    /// UPD-17: stable local installation id used for staged-rollout bucketing
    /// (generated on first launch, local only, never synced / exported).
    pub install_id: String,
    /// UX-15: minimize to system tray when enabled (local only).
    pub tray_enabled: bool,
    /// SEC-01: optional master password protection (local only).
    pub security: SecuritySettingsData,
    /// M17: UI language (`zh-CN` default / `en-US`) and follow-system flag.
    pub language: String,
    pub follow_system_language: bool,
}

impl Default for AppStateData {
    fn default() -> Self {
        Self {
            schema_version: STATE_SCHEMA_VERSION,
            theme: "midnight".into(),
            follow_system_theme: false,
            custom_themes: Vec::new(),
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
            history: Vec::new(),
            active_environment: String::new(),
            environments: Vec::new(),
            globals: Vec::new(),
            auth: AuthData::default(),
            timeout_ms: 30_000,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: String::new(),
            http_version: "auto".into(),
            webdav: WebDavData::default(),
            sync_audit: Vec::new(),
            network: NetworkSettingsData::default(),
            collections: Vec::new(),
            open_tabs: Vec::new(),
            active_request: None,
            runner: RunnerConfigData::default(),
            response_view: ResponseViewData::default(),
            trash: Vec::new(),
            snapshots: Vec::new(),
            collection_versions: Vec::new(),
            doc_comments: Vec::new(),
            cookies: Vec::new(),
            cookie_jar_enabled: true,
            script_timeout_ms: 5_000,
            script_memory_limit_mb: 64,
            scripts_enabled: true,
            runner_stop_on_script_error: false,
            update_channel: "stable".into(),
            update: UpdateSettingsData::default(),
            websocket: WebSocketSettingsData::default(),
            sse: SseSettingsData::default(),
            grpc: GrpcSettingsData::default(),
            messaging: MessagingSettingsData::default(),
            script_debug: ScriptDebugSettingsData::default(),
            cleanup: CleanupPolicyData::default(),
            auto_backup: AutoBackupData::default(),
            git_friendly_store: false,
            history_redact_sensitive: true,
            duplicate_send_policy: "cancel_previous".into(),
            shortcut_bindings: std::collections::BTreeMap::new(),
            mock: MockSettingsData::default(),
            onboarding_completed: false,
            ui_scale: 100,
            code_font_size: 13,
            mono_font: "consolas".into(),
            workspaces: Vec::new(),
            active_workspace_id: String::new(),
            install_id: String::new(),
            tray_enabled: false,
            security: SecuritySettingsData::default(),
            language: "zh-CN".into(),
            follow_system_language: false,
        }
    }
}

/// Snapshot the top-level (active workspace) fields into the matching entry in
/// `workspaces` before saving. Legacy states with an empty `workspaces` list
/// are left untouched for backwards compatibility.
fn sync_active_workspace_in_data(data: &mut AppStateData) {
    if data.workspaces.is_empty() {
        return;
    }
    if data.active_workspace_id.is_empty()
        || !data
            .workspaces
            .iter()
            .any(|workspace| workspace.id == data.active_workspace_id)
    {
        data.active_workspace_id = data.workspaces[0].id.clone();
    }
    let active_id = data.active_workspace_id.clone();
    let name = data
        .workspaces
        .iter()
        .find(|workspace| workspace.id == active_id)
        .map(|workspace| workspace.name.clone())
        .unwrap_or_else(|| "个人工作区".into());
    let snapshot = WorkspaceData {
        id: active_id.clone(),
        name,
        collections: data.collections.clone(),
        environments: data.environments.clone(),
        globals: data.globals.clone(),
        history: data.history.clone(),
        active_environment: data.active_environment.clone(),
        open_tabs: data.open_tabs.clone(),
        active_request: data.active_request.clone(),
        collection_versions: data.collection_versions.clone(),
        trash: data.trash.clone(),
        snapshots: data.snapshots.clone(),
    };
    if let Some(slot) = data
        .workspaces
        .iter_mut()
        .find(|workspace| workspace.id == active_id)
    {
        *slot = snapshot;
    }
}

/// Hydrate top-level (active workspace) data from `workspaces` after loading.
/// States without workspaces stay untouched (legacy compatibility).
fn hydrate_state_from_active_workspace(state: &mut AppStateData) {
    if state.workspaces.is_empty() {
        return;
    }
    if state.active_workspace_id.is_empty()
        || !state
            .workspaces
            .iter()
            .any(|workspace| workspace.id == state.active_workspace_id)
    {
        state.active_workspace_id = state.workspaces[0].id.clone();
    }
    let Some(workspace) = state
        .workspaces
        .iter()
        .find(|workspace| workspace.id == state.active_workspace_id)
        .cloned()
    else {
        return;
    };
    state.collections = workspace.collections;
    state.environments = workspace.environments;
    state.globals = workspace.globals;
    state.history = workspace.history;
    state.active_environment = workspace.active_environment;
    state.open_tabs = workspace.open_tabs;
    state.active_request = workspace.active_request;
    state.collection_versions = workspace.collection_versions;
    state.trash = workspace.trash;
    state.snapshots = workspace.snapshots;
}

/// Automatic local backup settings (DATA-05): periodically write `.apilogue`
/// bundle snapshots into `<data_dir>/backups/` on save and prune old files.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AutoBackupData {
    /// Off by default (user opts in from Settings → 数据与备份).
    pub enabled: bool,
    /// Minimum minutes between automatic backups (1–1440, default 30).
    pub interval_minutes: u32,
    /// Maximum number of backup files to keep (1–100, default 10).
    pub max_files: u32,
    /// Include request history in the backup bundle (default true).
    pub include_history: bool,
    /// Include plaintext credentials (default false = credentials scrubbed).
    pub include_credentials: bool,
    /// Unix milliseconds of the last successful automatic/manual backup.
    pub last_backup_ms: u64,
}

impl Default for AutoBackupData {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_minutes: 30,
            max_files: 10,
            include_history: true,
            include_credentials: false,
            last_backup_ms: 0,
        }
    }
}

impl AutoBackupData {
    pub fn normalized(&self) -> Self {
        Self {
            enabled: self.enabled,
            interval_minutes: self.interval_minutes.clamp(1, 1440),
            max_files: self.max_files.clamp(1, 100),
            include_history: self.include_history,
            include_credentials: self.include_credentials,
            last_backup_ms: self.last_backup_ms,
        }
    }
}

/// Storage capacity / retention policy (DATA-12). Limits default to the
/// historical constants; retention days `0` means no age-based cleanup.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CleanupPolicyData {
    pub history_max: u32,
    pub snapshot_max: u32,
    pub trash_max: u32,
    pub history_retention_days: u32,
    pub snapshot_retention_days: u32,
    pub runner_log_max: u32,
    pub sync_log_max: u32,
}

impl Default for CleanupPolicyData {
    fn default() -> Self {
        Self {
            history_max: MAX_HISTORY as u32,
            snapshot_max: MAX_SNAPSHOTS as u32,
            trash_max: MAX_TRASH as u32,
            history_retention_days: 0,
            snapshot_retention_days: 0,
            runner_log_max: 200,
            sync_log_max: 50,
        }
    }
}

impl CleanupPolicyData {
    pub fn normalized(&self) -> Self {
        Self {
            history_max: self.history_max.clamp(1, 500),
            snapshot_max: self.snapshot_max.clamp(1, 100),
            trash_max: self.trash_max.clamp(1, 100),
            history_retention_days: self.history_retention_days.min(3650),
            snapshot_retention_days: self.snapshot_retention_days.min(3650),
            runner_log_max: self.runner_log_max.clamp(20, 2000),
            sync_log_max: self.sync_log_max.clamp(10, 500),
        }
    }
}

/// Counts of persisted records removed by [`enforce_retention`] (DATA-12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RetentionCleanup {
    pub history_removed: usize,
    pub snapshots_removed: usize,
    pub trash_removed: usize,
}

impl RetentionCleanup {
    pub fn total(&self) -> usize {
        self.history_removed + self.snapshots_removed + self.trash_removed
    }
}

pub(crate) fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Apply the state's cleanup policy in place (DATA-12): drop records older
/// than the configured retention days (legacy entries with timestamp 0 are
/// kept) and truncate newest-first lists to their max item counts.
pub fn enforce_retention(state: &mut AppStateData, now_ms: u64) -> RetentionCleanup {
    let policy = state.cleanup.normalized();
    let before_history = state.history.len();
    if policy.history_retention_days > 0 {
        let cutoff = now_ms.saturating_sub(policy.history_retention_days as u64 * 86_400_000);
        state
            .history
            .retain(|entry| entry.timestamp_ms == 0 || entry.timestamp_ms >= cutoff);
    }
    state.history.truncate(policy.history_max as usize);

    let before_snapshots = state.snapshots.len();
    if policy.snapshot_retention_days > 0 {
        let cutoff = now_ms.saturating_sub(policy.snapshot_retention_days as u64 * 86_400_000);
        state
            .snapshots
            .retain(|snapshot| snapshot.saved_at_ms == 0 || snapshot.saved_at_ms >= cutoff);
    }
    state.snapshots.truncate(policy.snapshot_max as usize);

    let before_trash = state.trash.len();
    state.trash.truncate(policy.trash_max as usize);

    RetentionCleanup {
        history_removed: before_history.saturating_sub(state.history.len()),
        snapshots_removed: before_snapshots.saturating_sub(state.snapshots.len()),
        trash_removed: before_trash.saturating_sub(state.trash.len()),
    }
}

/// Stable pretty JSON for version-control friendly output (AUTO-06): 2-space
/// indentation, deterministic struct/map key order, `\n` line endings and a
/// single trailing newline.
pub fn stable_pretty_json<T: Serialize>(value: &T) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(value)
        .map_err(|err| format!("序列化 JSON 失败：{err}"))?;
    text.push('\n');
    Ok(text)
}

/// Marker file placed next to the executable to enable portable mode (DATA-10).
pub const PORTABLE_MARKER_FILE: &str = "apilogue.portable";
/// Data sub-directory created next to the executable in portable mode.
pub const PORTABLE_DATA_DIR: &str = "data";
/// Pointer file in the default config directory that remembers a custom data
/// directory chosen from Settings → 数据与备份 (DATA-10).
pub const DATA_LOCATION_FILE: &str = "data-location.json";

/// How the effective data directory was chosen (DATA-10).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DataDirMode {
    /// Platform default (`%APPDATA%/Apilogue`, `~/.apilogue`, `.apilogue`).
    #[default]
    Default,
    /// Overridden by the `APILOGUE_DATA_DIR` environment variable.
    EnvOverride,
    /// Portable mode (`apilogue.portable` next to the executable).
    Portable,
    /// Custom directory saved in `data-location.json`.
    Custom,
}

impl DataDirMode {
    pub const ALL: [DataDirMode; 4] = [
        DataDirMode::Default,
        DataDirMode::EnvOverride,
        DataDirMode::Portable,
        DataDirMode::Custom,
    ];

    pub fn id(self) -> &'static str {
        match self {
            DataDirMode::Default => "default",
            DataDirMode::EnvOverride => "env",
            DataDirMode::Portable => "portable",
            DataDirMode::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DataDirMode::Default => "默认目录",
            DataDirMode::EnvOverride => "环境变量覆盖",
            DataDirMode::Portable => "便携模式",
            DataDirMode::Custom => "自定义目录",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            DataDirMode::Default => "使用系统默认配置目录（Windows 为 %APPDATA%\\Apilogue）。",
            DataDirMode::EnvOverride => {
                "由环境变量 APILOGUE_DATA_DIR 指定，优先级最高；启动时生效。"
            }
            DataDirMode::Portable => {
                "检测到可执行文件同目录的 apilogue.portable，数据保存在安装目录 data/ 下，可随程序整体拷贝。"
            }
            DataDirMode::Custom => "使用设置页中选择的自定义数据目录（记录在默认目录的 data-location.json）。",
        }
    }

    pub fn from_id(id: &str) -> DataDirMode {
        Self::ALL
            .into_iter()
            .find(|mode| mode.id() == id.trim())
            .unwrap_or(DataDirMode::Default)
    }
}

/// Pointer file content remembering a custom data directory (DATA-10).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DataLocationData {
    pub data_dir: String,
}

/// Platform default config directory, ignoring env overrides, portable mode
/// and a saved custom location.
pub fn platform_data_dir() -> PathBuf {
    if cfg!(windows) {
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("Apilogue");
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home).join(".apilogue");
        }
    }
    PathBuf::from(".apilogue")
}

/// Directory containing the running executable (portable mode anchor).
pub fn current_exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// Path of the portable-mode marker file inside `exe_dir`.
pub fn portable_marker_path(exe_dir: &Path) -> PathBuf {
    exe_dir.join(PORTABLE_MARKER_FILE)
}

/// Portable-mode data directory inside `exe_dir`.
pub fn portable_data_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join(PORTABLE_DATA_DIR)
}

/// Where the custom data directory pointer is stored.
pub fn data_location_path(base_dir: &Path) -> PathBuf {
    base_dir.join(DATA_LOCATION_FILE)
}

/// Read the custom data directory pointer from `base_dir`.
pub fn load_data_location(base_dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(data_location_path(base_dir)).ok()?;
    let data = serde_json::from_str::<DataLocationData>(&text).ok()?;
    let trimmed = data.data_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        Some(path)
    } else {
        Some(base_dir.join(path))
    }
}

/// Persist a custom data directory pointer (atomic, stable JSON).
pub fn save_data_location(base_dir: &Path, data_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(base_dir)?;
    let data = DataLocationData {
        data_dir: data_dir.display().to_string(),
    };
    let json = stable_pretty_json(&data)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
    atomic_write(&data_location_path(base_dir), json.as_bytes())
}

/// Remove a saved custom data directory pointer (no-op when missing).
pub fn clear_data_location(base_dir: &Path) -> io::Result<()> {
    match fs::remove_file(data_location_path(base_dir)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Pure data-directory resolution (DATA-10). Precedence:
/// env override → portable marker → saved custom pointer → platform default.
pub fn resolve_data_dir(
    env_override: Option<&str>,
    exe_dir: Option<&Path>,
    base_dir: &Path,
) -> (PathBuf, DataDirMode) {
    if let Some(dir) = env_override {
        let dir = dir.trim();
        if !dir.is_empty() {
            return (PathBuf::from(dir), DataDirMode::EnvOverride);
        }
    }
    if let Some(exe_dir) = exe_dir {
        if portable_marker_path(exe_dir).is_file() {
            return (portable_data_dir(exe_dir), DataDirMode::Portable);
        }
    }
    if let Some(custom) = load_data_location(base_dir) {
        if custom != base_dir {
            return (custom, DataDirMode::Custom);
        }
    }
    (base_dir.to_path_buf(), DataDirMode::Default)
}

/// Resolve the directory that stores Apilogue's local state for this process.
pub fn default_data_dir() -> PathBuf {
    default_data_dir_with_mode().0
}

/// Resolve the data directory together with the mode that selected it.
pub fn default_data_dir_with_mode() -> (PathBuf, DataDirMode) {
    let env_override = std::env::var("APILOGUE_DATA_DIR").ok();
    let exe_dir = current_exe_dir();
    resolve_data_dir(env_override.as_deref(), exe_dir.as_deref(), &platform_data_dir())
}

/// Recompute the mode that currently selects `dir`, used after runtime switches
/// in the settings page.
pub fn data_dir_mode_for(
    dir: &Path,
    env_override: Option<&str>,
    exe_dir: Option<&Path>,
    base_dir: &Path,
) -> DataDirMode {
    let (resolved, mode) = resolve_data_dir(env_override, exe_dir, base_dir);
    if resolved == dir {
        return mode;
    }
    if let Some(exe_dir) = exe_dir {
        if portable_marker_path(exe_dir).is_file() && portable_data_dir(exe_dir) == dir {
            return DataDirMode::Portable;
        }
    }
    if let Some(custom) = load_data_location(base_dir) {
        if custom == dir {
            return DataDirMode::Custom;
        }
    }
    if base_dir == dir {
        return DataDirMode::Default;
    }
    DataDirMode::Custom
}

/// Exclusive single-instance write-lock file kept in the data directory (DATA-11).
pub const INSTANCE_LOCK_FILE: &str = "instance.lock";
/// Holder metadata next to the lock file (kept separate because Windows
/// byte-range locks block reads from other handles while held).
pub const INSTANCE_OWNER_FILE: &str = "instance.json";

/// Metadata written into `instance.lock` so a second instance can report the
/// process currently holding the write lock (DATA-11).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct InstanceLockInfo {
    pub pid: u32,
    pub acquired_at_ms: u64,
}

/// Failure reason when acquiring the single-instance write lock (DATA-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockError {
    /// Another process (or handle) holds the exclusive lock.
    Locked { info: Option<InstanceLockInfo> },
    /// The lock file could not be created / opened / written.
    Io(String),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LockError::Locked { info } => match info {
                Some(info) if info.pid > 0 => write!(f, "数据目录已被进程 {} 占用", info.pid),
                _ => write!(f, "数据目录已被其他实例占用"),
            },
            LockError::Io(err) => write!(f, "{err}"),
        }
    }
}

/// RAII handle holding the exclusive instance write lock for a data directory.
/// The lock is released automatically when dropped or when the process exits.
#[derive(Debug)]
pub struct InstanceLock {
    file: File,
    path: PathBuf,
    owner_path: PathBuf,
    info: InstanceLockInfo,
}

impl InstanceLock {
    /// Try to acquire the exclusive write lock for `data_dir` without blocking.
    pub fn acquire(data_dir: &Path) -> Result<InstanceLock, LockError> {
        fs::create_dir_all(data_dir).map_err(|err| LockError::Io(err.to_string()))?;
        let path = data_dir.join(INSTANCE_LOCK_FILE);
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|err| LockError::Io(err.to_string()))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                let info = read_instance_lock_info(data_dir);
                return Err(LockError::Locked { info });
            }
            Err(fs::TryLockError::Error(err)) => return Err(LockError::Io(err.to_string())),
        }
        let info = InstanceLockInfo {
            pid: std::process::id(),
            acquired_at_ms: current_unix_ms(),
        };
        let owner_path = data_dir.join(INSTANCE_OWNER_FILE);
        let json = stable_pretty_json(&info).map_err(LockError::Io)?;
        atomic_write(&owner_path, json.as_bytes()).map_err(|err| LockError::Io(err.to_string()))?;
        Ok(InstanceLock {
            file,
            path,
            owner_path,
            info,
        })
    }

    pub fn info(&self) -> &InstanceLockInfo {
        &self.info
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // Remove holder metadata before unlocking so a new owner cannot have
        // its metadata deleted by this instance.
        let _ = fs::remove_file(&self.owner_path);
        let _ = self.file.unlock();
    }
}

/// Read the holder metadata from `<data_dir>/instance.json` (best effort).
pub fn read_instance_lock_info(data_dir: &Path) -> Option<InstanceLockInfo> {
    let mut file = File::open(data_dir.join(INSTANCE_OWNER_FILE)).ok()?;
    let mut text = String::new();
    file.read_to_string(&mut text).ok()?;
    if text.trim().is_empty() {
        return None;
    }
    serde_json::from_str::<InstanceLockInfo>(&text).ok()
}

/// Copy a data directory recursively into `to` (DATA-10 migration) and return
/// the number of files copied. Skips the pointer file itself, and guards
/// against copying a directory into its own subtree.
pub fn copy_data_dir(from: &Path, to: &Path) -> io::Result<usize> {
    if !from.exists() {
        fs::create_dir_all(to)?;
        return Ok(0);
    }
    fs::create_dir_all(to)?;
    // Canonicalize after creating `to` so a non-existent destination still
    // resolves to its real path (prevents copying into own subtree).
    let from_canon = fs::canonicalize(from).unwrap_or_else(|_| from.to_path_buf());
    let to_canon = fs::canonicalize(to).unwrap_or_else(|_| to.to_path_buf());
    if from_canon == to_canon {
        return Ok(0);
    }
    let mut copied = 0usize;
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((src_dir, dst_dir)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&src_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == DATA_LOCATION_FILE
                || name == INSTANCE_LOCK_FILE
                || name == INSTANCE_OWNER_FILE
            {
                continue;
            }
            let src = entry.path();
            let dst = dst_dir.join(&name);
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                let src_canon = fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
                if src_canon == to_canon || src_canon.starts_with(&to_canon) {
                    continue;
                }
                fs::create_dir_all(&dst)?;
                stack.push((src, dst));
            } else if file_type.is_file() {
                if let Some(parent) = dst.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(&src, &dst)?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

pub fn state_path(dir: &Path) -> PathBuf {
    dir.join(STATE_FILE)
}

/// DATA-09: last known-good copy of `state.json`, rotated before every save.
pub const STATE_BACKUP_FILE: &str = "state.json.bak";
/// DATA-09: SHA-256 sidecar for `state.json` (`<hex>  state.json`).
pub const STATE_CHECKSUM_FILE: &str = "state.json.sha256";
/// DATA-09: SHA-256 sidecar for `state.json.bak`.
pub const STATE_BACKUP_CHECKSUM_FILE: &str = "state.json.bak.sha256";
/// DATA-09: one-shot notice written after a corrupted `state.json` is restored
/// from its backup.
pub const RECOVERY_NOTICE_FILE: &str = "recovery-notice.json";

/// DATA-09: details about an automatic recovery from `state.json.bak`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct StateRecoveryNotice {
    pub timestamp_ms: u64,
    pub reason: String,
    pub restored_from: String,
}

/// DATA-09: read (and consume) the one-shot state recovery notice.
pub fn take_state_recovery_notice(dir: &Path) -> Option<StateRecoveryNotice> {
    let path = dir.join(RECOVERY_NOTICE_FILE);
    let raw = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_str::<StateRecoveryNotice>(&raw).ok()
}

fn sha256_hex_bytes(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn write_state_checksum(path: &Path, data_name: &str, hex: &str) -> io::Result<()> {
    atomic_write(path, format!("{hex}  {data_name}\n").as_bytes())
}

fn commit_main_state(dir: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write(path, bytes)?;
    write_state_checksum(
        &dir.join(STATE_CHECKSUM_FILE),
        STATE_FILE,
        &sha256_hex_bytes(bytes),
    )
}

fn commit_backup_state(dir: &Path, bytes: &[u8]) -> io::Result<()> {
    let backup_path = dir.join(STATE_BACKUP_FILE);
    atomic_write(&backup_path, bytes)?;
    write_state_checksum(
        &dir.join(STATE_BACKUP_CHECKSUM_FILE),
        STATE_BACKUP_FILE,
        &sha256_hex_bytes(bytes),
    )
}

/// Read a state file and validate its SHA-256 sidecar when present. Missing
/// sidecars are accepted for backwards compatibility with older / hand-edited
/// state files (they gain a checksum on the next save).
fn try_read_state_text(data_path: &Path, checksum_path: &Path) -> Result<String, String> {
    let name = data_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| STATE_FILE.to_string());
    let bytes = fs::read(data_path).map_err(|err| {
        if err.kind() == io::ErrorKind::NotFound {
            format!("{name} 不存在")
        } else {
            format!("读取 {name} 失败：{err}")
        }
    })?;
    if checksum_path.exists() {
        let raw = fs::read_to_string(checksum_path)
            .map_err(|err| format!("读取校验和文件失败：{err}"))?;
        let expected = raw.split_whitespace().next().map(str::to_ascii_lowercase);
        let actual = sha256_hex_bytes(&bytes);
        match expected {
            Some(hex)
                if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                if hex != actual {
                    return Err(format!(
                        "SHA-256 校验和不匹配（文件中为 {}…，实际为 {}…）",
                        &hex[..12],
                        &actual[..12]
                    ));
                }
            }
            _ => return Err("校验和文件内容无效".into()),
        }
    }
    String::from_utf8(bytes).map_err(|_| format!("{name} 不是有效的 UTF-8 文本"))
}

/// DATA-09: restore the last known-good backup over a corrupted `state.json`.
fn try_recover_state(dir: &Path, main_path: &Path, reason: &str) -> Option<String> {
    let backup_path = dir.join(STATE_BACKUP_FILE);
    let backup_checksum = dir.join(STATE_BACKUP_CHECKSUM_FILE);
    let backup_text = match try_read_state_text(&backup_path, &backup_checksum) {
        Ok(text) => {
            if serde_json::from_str::<serde_json::Value>(&text).is_err() {
                eprintln!(
                    "apilogue: state backup {} is not valid JSON; cannot recover ({reason})",
                    backup_path.display()
                );
                return None;
            }
            text
        }
        Err(err) => {
            eprintln!(
                "apilogue: state file corrupted ({reason}); backup unavailable: {err}"
            );
            return None;
        }
    };
    if let Err(err) = commit_main_state(dir, main_path, backup_text.as_bytes()) {
        eprintln!("apilogue: failed to restore state backup: {err}");
    }
    let notice = StateRecoveryNotice {
        timestamp_ms: current_unix_ms(),
        reason: reason.to_string(),
        restored_from: STATE_BACKUP_FILE.to_string(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&notice) {
        if let Err(err) = atomic_write(&dir.join(RECOVERY_NOTICE_FILE), json.as_bytes()) {
            eprintln!("apilogue: failed to write recovery notice: {err}");
        }
    }
    eprintln!(
        "apilogue: state file corrupted ({reason}); recovered from {}",
        backup_path.display()
    );
    Some(backup_text)
}

fn finalize_loaded_state(mut state: AppStateData, dir: &Path) -> AppStateData {
    hydrate_state_from_active_workspace(&mut state);
    enforce_retention(&mut state, current_unix_ms());
    if state.cookies.len() > MAX_COOKIES {
        state.cookies.truncate(MAX_COOKIES);
    }
    if state.sync_audit.len() > SYNC_AUDIT_MAX {
        state.sync_audit.truncate(SYNC_AUDIT_MAX);
    }
    if state.runner.recent_runs.len() > RUNNER_RECENT_RUNS_MAX {
        state.runner.recent_runs.truncate(RUNNER_RECENT_RUNS_MAX);
    }
    if state.runner.monitors.len() > RUNNER_MONITORS_MAX {
        state.runner.monitors.truncate(RUNNER_MONITORS_MAX);
    }
    state.script_debug = state.script_debug.normalized();
    secrets::unprotect_state(&mut state, dir);
    state
}

fn parse_state_text_for_fallback(text: &str, dir: &Path, path: &Path) -> Option<AppStateData> {
    match serde_json::from_str::<AppStateData>(text) {
        Ok(state) => Some(finalize_loaded_state(state, dir)),
        Err(err) => {
            eprintln!(
                "apilogue: ignoring corrupted state file {}: {err}",
                path.display()
            );
            None
        }
    }
}

/// Read-only parse used before the single-instance lock is acquired (e.g. to
/// inspect onboarding state). Never migrates or writes any file.
pub fn load_state_readonly(dir: &Path) -> Option<AppStateData> {
    let path = state_path(dir);
    if let Ok(text) = try_read_state_text(&path, &dir.join(STATE_CHECKSUM_FILE)) {
        if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
            return parse_state_text_for_fallback(&text, dir, &path);
        }
    }
    // DATA-09: read-only startup can still read the last known-good backup
    // without writing anything to disk.
    let backup = dir.join(STATE_BACKUP_FILE);
    if let Ok(text) = try_read_state_text(&backup, &dir.join(STATE_BACKUP_CHECKSUM_FILE)) {
        if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
            return parse_state_text_for_fallback(&text, dir, &path);
        }
    }
    None
}

/// Load state; returns `None` when the file is missing, unreadable or corrupted
/// (a corrupt file must never prevent the app from starting).
///
/// DATA-02 / UPD-19: older schema versions are backed up under `backups/`,
/// migrated in memory after validation, and written atomically. Any failure
/// leaves the original file untouched and returns the legacy state parsed with
/// serde defaults while recording a one-shot notice. Future schema versions are
/// rejected without touching the file.
pub fn load_state(dir: &Path) -> Option<AppStateData> {
    let path = state_path(dir);
    let main_checksum = dir.join(STATE_CHECKSUM_FILE);
    let mut recovery_reason: Option<String> = None;
    let mut main_text: Option<String> = None;
    match try_read_state_text(&path, &main_checksum) {
        Ok(text) => match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(_) => main_text = Some(text),
            Err(err) => recovery_reason = Some(format!("state.json 解析失败：{err}")),
        },
        Err(reason) => recovery_reason = Some(reason),
    }
    let text = if let Some(text) = main_text {
        text
    } else {
        let reason = recovery_reason.unwrap_or_else(|| "state.json 不可用".to_string());
        if !path.exists() && !dir.join(STATE_BACKUP_FILE).exists() {
            return None;
        }
        match try_recover_state(dir, &path, &reason) {
            Some(text) => text,
            None => return None,
        }
    };
    let parsed_value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(err) => {
            eprintln!(
                "apilogue: ignoring corrupted state file {}: {err}",
                path.display()
            );
            return None;
        }
    };
    let from_version = parsed_value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        .map(|value| value as u32)
        .unwrap_or(1);
    let now = current_unix_ms();
    if from_version > STATE_SCHEMA_VERSION {
        let error = format!(
            "数据文件来自更新版本 v{from_version}（当前支持 v{STATE_SCHEMA_VERSION}），已拒绝加载以避免数据损坏"
        );
        eprintln!("apilogue: {error}");
        let notice = migrate::MigrationNotice {
            from_version,
            to_version: STATE_SCHEMA_VERSION,
            status: "future".into(),
            backup_path: None,
            notes: Vec::new(),
            error: Some(error),
            timestamp_ms: now,
        };
        migrate::write_migration_notice(dir, &notice);
        migrate::append_migration_log(dir, &notice);
        return None;
    }
    if from_version < STATE_SCHEMA_VERSION {
        let backup = match migrate::backup_pre_migration_state(
            dir,
            from_version,
            STATE_SCHEMA_VERSION,
            &text,
            now,
        ) {
            Ok(path) => path,
            Err(err) => {
                let message = format!("迁移前备份失败：{err}");
                eprintln!("apilogue: {message}");
                let notice = migrate::MigrationNotice {
                    from_version,
                    to_version: STATE_SCHEMA_VERSION,
                    status: "failed".into(),
                    backup_path: None,
                    notes: Vec::new(),
                    error: Some(message),
                    timestamp_ms: now,
                };
                migrate::write_migration_notice(dir, &notice);
                migrate::append_migration_log(dir, &notice);
                return parse_state_text_for_fallback(&text, dir, &path);
            }
        };
        let mut migrated = parsed_value.clone();
        let migration = migrate::migrate_state_value(&mut migrated, from_version);
        let write_result: Result<(Vec<String>, AppStateData), String> = match migration {
            Ok((to_version, notes)) => {
                match serde_json::from_value::<AppStateData>(migrated.clone()) {
                    Ok(state) => match stable_pretty_json(&migrated) {
                        Ok(bytes) => match commit_main_state(dir, &path, bytes.as_bytes()) {
                            Ok(()) => Ok((notes, state)),
                            Err(err) => Err(format!("写入迁移结果失败：{err}")),
                        },
                        Err(err) => Err(err),
                    },
                    Err(err) => Err(format!("迁移后的状态校验失败：{err}")),
                }
                .map(|(notes, state)| {
                    let _ = to_version;
                    (notes, state)
                })
            }
            Err(err) => Err(err),
        };
        match write_result {
            Ok((notes, state)) => {
                let notice = migrate::MigrationNotice {
                    from_version,
                    to_version: STATE_SCHEMA_VERSION,
                    status: "migrated".into(),
                    backup_path: Some(backup.display().to_string()),
                    notes,
                    error: None,
                    timestamp_ms: now,
                };
                migrate::write_migration_notice(dir, &notice);
                migrate::append_migration_log(dir, &notice);
                return Some(finalize_loaded_state(state, dir));
            }
            Err(err) => {
                // Original file was either untouched or remains valid; fall
                // back to parsing the original text with serde defaults.
                let notice = migrate::MigrationNotice {
                    from_version,
                    to_version: STATE_SCHEMA_VERSION,
                    status: "failed".into(),
                    backup_path: Some(backup.display().to_string()),
                    notes: Vec::new(),
                    error: Some(err),
                    timestamp_ms: now,
                };
                migrate::write_migration_notice(dir, &notice);
                migrate::append_migration_log(dir, &notice);
                return parse_state_text_for_fallback(&text, dir, &path);
            }
        }
    }
    match serde_json::from_value::<AppStateData>(parsed_value) {
        Ok(state) => Some(finalize_loaded_state(state, dir)),
        Err(err) => {
            eprintln!(
                "apilogue: ignoring corrupted state file {}: {err}",
                path.display()
            );
            None
        }
    }
}

/// Write the state atomically: temp file in the same directory, fsync, then rename.
pub fn save_state(dir: &Path, state: &AppStateData) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut data = state.clone();
    data.schema_version = STATE_SCHEMA_VERSION;
    // DATA-12: persist only records allowed by the cleanup policy.
    enforce_retention(&mut data, current_unix_ms());
    // RUN-14: keep the recent runner run history bounded.
    if data.runner.recent_runs.len() > RUNNER_RECENT_RUNS_MAX {
        data.runner.recent_runs.truncate(RUNNER_RECENT_RUNS_MAX);
    }
    if data.runner.monitors.len() > RUNNER_MONITORS_MAX {
        data.runner.monitors.truncate(RUNNER_MONITORS_MAX);
    }
    // COL-01: keep the active workspace copy aligned with the top-level fields.
    sync_active_workspace_in_data(&mut data);
    // REQ-15: session cookies live in memory only; never write them to disk.
    data.cookies.retain(|cookie| cookie.expires_at.is_some());
    if data.cookies.len() > MAX_COOKIES {
        data.cookies.truncate(MAX_COOKIES);
    }
    // SEC-01 / DAV-03: never write literal credentials in plaintext.
    secrets::protect_state(&mut data, dir).map_err(io::Error::other)?;
    let bytes = stable_pretty_json(&data).map_err(io::Error::other)?;
    let main_path = state_path(dir);
    // DATA-09: rotate a valid current state into `state.json.bak` before
    // replacing it, so checksum / parse failures can recover automatically.
    if let Ok(current) = fs::read(&main_path) {
        if try_read_state_text(&main_path, &dir.join(STATE_CHECKSUM_FILE)).is_ok()
            && serde_json::from_slice::<serde_json::Value>(&current).is_ok()
        {
            if let Err(err) = commit_backup_state(dir, &current) {
                eprintln!("apilogue: failed to rotate state backup: {err}");
            }
        }
    }
    commit_main_state(dir, &main_path, bytes.as_bytes())?;
    // First save: seed the backup with the same content so even a single
    // corrupted state file can be recovered.
    if !dir.join(STATE_BACKUP_FILE).exists() {
        commit_backup_state(dir, bytes.as_bytes()).map_err(io::Error::other)?;
    }
    Ok(())
}

/// Auto-saved draft of a dirty request editor (COL-08).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RequestDraftData {
    pub request_id: String,
    pub request: RequestData,
}

/// Load the auto-saved request draft (`draft.json`), if present and valid.
/// Auth literals are decrypted transparently; corrupt drafts are ignored.
pub fn load_draft(dir: &Path) -> Option<RequestDraftData> {
    let path = dir.join(DRAFT_FILE);
    let text = fs::read_to_string(&path).ok()?;
    match serde_json::from_str::<RequestDraftData>(&text) {
        Ok(mut draft) => {
            secrets::unprotect_request_auth(&mut draft.request.auth, dir);
            Some(draft)
        }
        Err(err) => {
            eprintln!("apilogue: ignoring corrupted draft file {}: {err}", path.display());
            None
        }
    }
}

/// Atomically write the auto-saved request draft with encrypted auth fields.
pub fn save_draft(dir: &Path, draft: &RequestDraftData) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut data = draft.clone();
    secrets::protect_request_auth(&mut data.request.auth, dir).map_err(io::Error::other)?;
    let bytes = serde_json::to_vec_pretty(&data).map_err(io::Error::other)?;
    atomic_write(&dir.join(DRAFT_FILE), &bytes)
}

/// Remove the auto-saved draft (after explicit save, discard or cancel).
pub fn clear_draft(dir: &Path) {
    let _ = fs::remove_file(dir.join(DRAFT_FILE));
}

/// Workspace layout state persisted to `layout.json` (COL-11): collapsed
/// collection / folder ids, sidebar width and the selected sidebar tab.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WorkspaceLayoutData {
    pub collapsed_collections: Vec<String>,
    pub collapsed_folders: Vec<String>,
    /// Sidebar width in pixels (260–420 when restored).
    pub sidebar_width: u32,
    /// Selected sidebar tab id (`collections` / `history`).
    pub sidebar_tab: String,
    /// UX-09 desktop window size / position / maximized state.
    pub window: Option<WindowStateData>,
}

impl Default for WorkspaceLayoutData {
    fn default() -> Self {
        Self {
            collapsed_collections: Vec::new(),
            collapsed_folders: Vec::new(),
            sidebar_width: 286,
            sidebar_tab: "collections".into(),
            window: None,
        }
    }
}

/// UX-09 window placement persisted in `layout.json`: outer window size,
/// top-left position in logical pixels and whether it was maximized when last
/// observed. Display-bounds validation happens on restore in the app.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WindowStateData {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

impl WindowStateData {
    /// Minimum restored window width (matches `window_min_size`).
    pub const MIN_WIDTH: u32 = 1360;
    /// Minimum restored window height (matches `window_min_size`).
    pub const MIN_HEIGHT: u32 = 860;
    /// Upper bound protecting against corrupted / absurd saved sizes.
    pub const MAX_SIZE: u32 = 10_000;

    /// Clamp width / height into sane bounds while preserving position / flag.
    pub fn normalized(mut self) -> Self {
        self.width = self.width.clamp(Self::MIN_WIDTH, Self::MAX_SIZE);
        self.height = self.height.clamp(Self::MIN_HEIGHT, Self::MAX_SIZE);
        self
    }
}

impl Default for WindowStateData {
    fn default() -> Self {
        Self {
            x: 24,
            y: 24,
            width: 1568,
            height: 968,
            maximized: false,
        }
    }
}

/// Load `layout.json`; missing or corrupted layout files fall back to defaults.
pub fn load_layout(dir: &Path) -> Option<WorkspaceLayoutData> {
    let path = dir.join(LAYOUT_FILE);
    let text = fs::read_to_string(&path).ok()?;
    match serde_json::from_str(&text) {
        Ok(layout) => Some(layout),
        Err(err) => {
            eprintln!(
                "apilogue: ignoring corrupted layout file {}: {err}",
                path.display()
            );
            None
        }
    }
}

/// Atomically write `layout.json` (COL-11).
pub fn save_layout(dir: &Path, layout: &WorkspaceLayoutData) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let bytes = stable_pretty_json(layout).map_err(io::Error::other)?;
    atomic_write(&dir.join(LAYOUT_FILE), bytes.as_bytes())
}

/// Atomically replace `path` with `bytes` (DATA-09).
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?
        .to_string_lossy();
    let tmp = parent.join(format!(".{file_name}.tmp"));

    let write_result = (|| -> io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-storage-test-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_state() -> AppStateData {
        AppStateData {
            theme: "daylight".into(),
            method: "GET".into(),
            url: "{{base_url}}/v1/users".into(),
            headers_text: "Accept: application/json".into(),
            body_text: "{\"name\":\"林知夏\"}".into(),
            body_mode: "raw".into(),
            form_fields: vec![FormFieldData::new("file", "C:\\tmp\\a.png", true, true)],
            binary_path: "C:\\tmp\\blob.bin".into(),
            pre_request_script: "console.log('pre');".into(),
            test_script: "pm.test('ok', () => {});".into(),
            history: vec![HistoryEntry {
                method: "POST".into(),
                url: "{{base_url}}/v1/users".into(),
                status: Some(201),
                elapsed_ms: Some(12),
                ok: true,
                time: "12-26 16:40".into(),
                timestamp_ms: 0,
                request: Some(RequestData {
                    id: "hist-req".into(),
                    name: "历史请求".into(),
                    folder_id: None,
                    description: String::new(),
                    method: "POST".into(),
                    url: "{{base_url}}/v1/users".into(),
                    path_vars: Vec::new(),
                    headers_text: "Accept: application/json".into(),
                    body_text: "{\"name\":\"林知夏\"}".into(),
                    body_mode: "raw".into(),
                    graphql_query: "query { viewer { login } }".into(),
                    graphql_variables: "{\"limit\":5}".into(),
                    form_fields: vec![FormFieldData::new("name", "林知夏", false, true)],
                    binary_path: String::new(),
                    pre_request_script: "console.log('pre');".into(),
                    test_script: "pm.test('ok', () => {});".into(),
                    auth: AuthData::default(),
                    timeout_ms: 12_345,
                    follow_redirects: false,
                    max_redirects: 5,
                    verify_tls: false,
                    proxy: "http://127.0.0.1:7890".into(),
                    http_version: "http1".into(),
                    favorite: false,
                    examples: Vec::new(),
                }),
            }],
            active_environment: "dev".into(),
            environments: vec![EnvironmentData {
                id: "dev".into(),
                name: "开发环境".into(),
                variables: vec![
                    VariableData {
                        key: "base_url".into(),
                        value: "https://api.apilogue.dev".into(),
                        description: "API 基础地址".into(),
                        secret: false,
                        enabled: true,
                        initial_value: None,
                    },
                    VariableData {
                        key: "token".into(),
                        value: "secret-token".into(),
                        description: "访问令牌".into(),
                        secret: true,
                        enabled: true,
                        initial_value: None,
                    },
                ],
            }],
            globals: vec![VariableData {
                key: "user_agent".into(),
                value: "Apilogue/0.6".into(),
                description: String::new(),
                secret: false,
                enabled: true,
                initial_value: None,
            }],
            auth: AuthData {
                kind: "bearer".into(),
                token: "{{token}}".into(),
                ..Default::default()
            },
            timeout_ms: 12_345,
            follow_redirects: false,
            webdav: WebDavData {
                base_url: "https://dav.example.com/dav/".into(),
                remote_dir: "Apilogue".into(),
                username: "alice".into(),
                password: "app-password".into(),
                sync_collections: true,
                sync_environments: true,
                sync_globals: true,
                sync_settings: true,
                sync_history: true,
                conflict_policy: "newer".into(),
                allow_insecure_http: false,
                ca_cert_path: String::new(),
                initial_sync_confirmed: false,
                auto_sync_enabled: true,
                auto_sync_interval_minutes: 45,
                auto_sync_on_startup: false,
                auto_sync_paused: true,
                e2e_enabled: false,
                e2e_password: String::new(),
            },
            collections: vec![CollectionData {
                id: "col-users".into(),
                name: "用户服务".into(),
                description: "集合说明".into(),
                auth: AuthData {
                    kind: "bearer".into(),
                    token: "{{token}}".into(),
                    ..Default::default()
                },
                variables: vec![VariableData {
                    key: "user_id".into(),
                    value: "usr_1".into(),
                    description: String::new(),
                    secret: false,
                    enabled: true,
                    initial_value: None,
                }],
                pre_request_script: "pm.environment.set('collection_pre', '1');".into(),
                test_script: "pm.test('collection test', () => {});".into(),
                folders: vec![FolderData {
                    id: "fld-users".into(),
                    name: "用户管理".into(),
                    description: "文件夹说明".into(),
                    parent_id: None,
                    pre_request_script: "console.log('folder pre');".into(),
                    test_script: "console.log('folder test');".into(),
                    favorite: false,
                    auth: Default::default(),
                }],
                favorite: false,
                requests: vec![RequestData {
                    id: "req-create-user".into(),
                    name: "创建用户".into(),
                    folder_id: Some("fld-users".into()),
                    description: String::new(),
                    method: "POST".into(),
                    url: "{{base_url}}/{{api_version}}/users".into(),
                    path_vars: Vec::new(),
                    headers_text: "Accept: application/json".into(),
                    body_text: "{\"name\":\"林知夏\"}".into(),
                    body_mode: "form_data".into(),
                    graphql_query: String::new(),
                    graphql_variables: String::new(),
                    form_fields: vec![FormFieldData::new("name", "林知夏", false, true)],
                    binary_path: "C:\\tmp\\blob.bin".into(),
                    pre_request_script: "pm.environment.set('a', 1);".into(),
                    test_script: "pm.test('status', () => pm.response.to.have.status(200));".into(),
                    auth: AuthData::default(),
                    timeout_ms: 15_000,
                    follow_redirects: false,
                    max_redirects: 10,
                    verify_tls: true,
                    proxy: String::new(),
                    http_version: "auto".into(),
                    favorite: false,
                    examples: vec![ResponseExampleData {
                        id: "ex-1".into(),
                        name: "示例 1 · 201 Created".into(),
                        status: 201,
                        status_text: "Created".into(),
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body_text: "{\"id\":\"usr_1\"}".into(),
                        body_clipped: false,
                        elapsed_ms: 42,
                        saved_at: "12-26 16:40".into(),
                    }],
                }],
            }],
            open_tabs: vec!["req-create-user".into()],
            active_request: Some("req-create-user".into()),
            runner: RunnerConfigData {
                collection_id: "col-users".into(),
                iterations: 3,
                data_path: "C:\\tmp\\data.csv".into(),
                delay_ms: 250,
                delay_random_max_ms: 600,
                max_failures: 5,
                max_duration_ms: 120_000,
                retries: 2,
                concurrency: 4,
                webhook_url: "https://hooks.example.com/apilogue-runner".into(),
                continue_on_error: false,
                save_responses: true,
                reset_variables_each_iteration: true,
                keep_session_variables: false,
                recent_runs: vec![RunnerRunRecord {
                    finished_at_ms: 1_700_000_100_000,
                    status: "finished".into(),
                    collection_id: "col-users".into(),
                    collection_name: "用户服务".into(),
                    environment: "开发环境".into(),
                    iterations: 3,
                    total: 12,
                    passed: 11,
                    failed: 1,
                    skipped: 0,
                    assertions_total: 24,
                    assertions_passed: 23,
                    duration_ms: 1450,
                    retry_failed: false,
                    data_path: "C:\\tmp\\data.csv".into(),
                    delay_ms: 250,
                    delay_random_max_ms: 600,
                    max_failures: 5,
                    max_duration_ms: 120_000,
                    retries: 2,
                    concurrency: 4,
                    webhook_url: "https://hooks.example.com/apilogue-runner".into(),
                    continue_on_error: false,
                    save_responses: true,
                    reset_variables_each_iteration: true,
                    keep_session_variables: false,
                }],
                monitors: vec![RunnerMonitorData {
                    id: "mon-users".into(),
                    name: "用户服务定时巡检".into(),
                    workspace_id: "ws-default".into(),
                    collection_id: "col-users".into(),
                    iterations: 2,
                    interval_minutes: 15,
                    enabled: true,
                    last_run_ms: 1_700_000_200_000,
                    last_status: "success".into(),
                    last_summary: "通过 8 / 失败 0 / 跳过 0 · 断言 12/12 · 320 ms".into(),
                }],
            },
            update_channel: "beta".into(),
            install_id: "install-test-device".into(),
            tray_enabled: true,
            language: "en-US".into(),
            follow_system_language: true,
            grpc: GrpcSettingsData {
                target: "127.0.0.1:50051".into(),
                proto_path: "proto/demo.proto".into(),
                import_paths: "protos\ncommon".into(),
                metadata_text: "authorization: Bearer {{token}}".into(),
                request_json: "{\"message\":\"hi\"}".into(),
                use_tls: false,
                verify_tls: true,
                deadline_ms: 12_345,
                compression: "gzip".into(),
                payload_encoding: "json".into(),
                content_subtype: "connect+json".into(),
                selected_method: "/demo.Echo/Say".into(),
            },
            doc_comments: vec![DocCommentData {
                id: "doccmt-1".into(),
                collection_id: "col-users".into(),
                target_kind: "request".into(),
                target_id: "req-create".into(),
                author: "reviewer".into(),
                content: "请补充错误码说明".into(),
                created_at_ms: 1_700_000_300_000,
                resolved: false,
            }],
            messaging: MessagingSettingsData {
                protocol: "socketio".into(),
                mqtt: MqttSettingsData {
                    url: "mqtt://127.0.0.1:1883".into(),
                    client_id: "tester".into(),
                    username: "alice".into(),
                    password: "broker-secret".into(),
                    keep_alive_secs: 45,
                    verify_tls: false,
                    subscribe_topic: "demo/#".into(),
                    subscribe_qos: 1,
                    publish_topic: "demo/out".into(),
                    publish_payload: "{\"ok\":true}".into(),
                    publish_qos: 1,
                    publish_retain: true,
                },
                socketio: SocketIoSettingsData {
                    url: "http://127.0.0.1:3000".into(),
                    namespace: "/admin".into(),
                    auth_json: "{\"token\":\"abc\"}".into(),
                    headers_text: "X-Test: yes".into(),
                    event_name: "chat".into(),
                    event_args: "[\"hello\"]".into(),
                },
            },
            script_debug: ScriptDebugSettingsData {
                pre_breakpoints: BTreeMap::from([(
                    "req-create".to_string(),
                    vec![
                        ScriptDebugBreakpointData {
                            line: 2,
                            condition: "i === 2".into(),
                        },
                        ScriptDebugBreakpointData {
                            line: 5,
                            condition: String::new(),
                        },
                    ],
                )]),
                test_breakpoints: BTreeMap::from([(
                    "req-create".to_string(),
                    vec![ScriptDebugBreakpointData {
                        line: 3,
                        condition: "res.ok".into(),
                    }],
                )]),
                condition_history: vec!["i === 2".into(), "res.ok".into()],
            },
            ..Default::default()
        }
    }

    #[test]
    fn sync_audit_roundtrips_and_truncates_to_limit_on_load() {
        let dir = temp_dir("sync-audit");
        let mut state = sample_state();
        state.sync_audit = vec![
            SyncAuditEntry {
                timestamp_ms: 1_700_000_000_000,
                device: "TEST-HOST".into(),
                operation: "sync".into(),
                status: "ok".into(),
                duration_ms: 245,
                remote_url: "https://dav.example.com/**redacted**".into(),
                remote_dir: "apilogue".into(),
                scope: "集合 / 环境 / 全局变量".into(),
                summary: "双向同步：本地较新，已上传".into(),
                files: vec![
                    SyncAuditFileOp::new("GET", "manifest.json", 128, "200 OK"),
                    SyncAuditFileOp::new("PUT", "workspace.json", 2048, "201 Created"),
                ],
            },
            SyncAuditEntry {
                timestamp_ms: 1_700_000_100_000,
                device: "TEST-HOST".into(),
                operation: "test".into(),
                status: "error".into(),
                duration_ms: 30,
                remote_url: "https://dav.example.com/dav".into(),
                remote_dir: "apilogue".into(),
                scope: "—".into(),
                summary: "连接测试失败".into(),
                files: vec![SyncAuditFileOp::new("PROPFIND", "/dav", 0, "网络错误")],
            },
        ];
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.sync_audit, state.sync_audit);
        assert_eq!(loaded.sync_audit[0].files.len(), 2);
        assert_eq!(loaded.sync_audit[0].files[1].action, "PUT");
        assert_eq!(loaded.sync_audit[0].files[1].bytes, 2048);

        // Loading clamps oversized audit logs to SYNC_AUDIT_MAX keeping newest first.
        let mut oversized = state.clone();
        oversized.sync_audit = (0..SYNC_AUDIT_MAX + 5)
            .map(|idx| SyncAuditEntry {
                timestamp_ms: idx as u64,
                operation: "sync".into(),
                status: "ok".into(),
                summary: format!("entry-{idx}"),
                ..SyncAuditEntry::default()
            })
            .collect();
        save_state(&dir, &oversized).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.sync_audit.len(), SYNC_AUDIT_MAX);
        assert_eq!(loaded.sync_audit[0].summary, "entry-0");
        assert_eq!(
            loaded.sync_audit[SYNC_AUDIT_MAX - 1].summary,
            format!("entry-{}", SYNC_AUDIT_MAX - 1)
        );
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = temp_dir("roundtrip");
        let mut state = sample_state();
        assert!(AppStateData::default().history_redact_sensitive);
        assert!(!AppStateData::default().onboarding_completed);
        assert_eq!(AppStateData::default().ui_scale, 100);
        assert_eq!(AppStateData::default().code_font_size, 13);
        assert_eq!(AppStateData::default().mono_font, "consolas");
        assert!(AppStateData::default().update.auto_check);
        assert!(!AppStateData::default().tray_enabled);
        assert_eq!(AppStateData::default().update.interval_minutes, 360);
        assert_eq!(UpdateSettingsData { interval_minutes: 1, ..Default::default() }.normalized().interval_minutes, 30);
        assert_eq!(UpdateSettingsData { interval_minutes: 99999, ..Default::default() }.normalized().interval_minutes, 10_080);
        assert_eq!(UpdateSettingsData { skipped_version: " v0.7.0 ".into(), ..Default::default() }.normalized().skipped_version, "0.7.0");
        assert!(UpdateSettingsData::default().log.is_empty());
        let many_logs = UpdateSettingsData {
            log: (0..(UPDATE_LOG_MAX + 7))
                .map(|i| UpdateLogEntry {
                    timestamp_ms: i as u64,
                    kind: "check".into(),
                    level: "info".into(),
                    version: String::new(),
                    message: format!("log-{i}"),
                })
                .collect(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(many_logs.log.len(), UPDATE_LOG_MAX);
        assert_eq!(many_logs.log[0].message, "log-0");
        // Legacy state without the log field still loads.
        let legacy_update: UpdateSettingsData =
            serde_json::from_str(r#"{"auto_check":false,"interval_minutes":60}"#).unwrap();
        assert!(legacy_update.log.is_empty());
        let ws_default = WebSocketSettingsData::default();
        assert_eq!(ws_default.ping_interval_ms, 30_000);
        assert_eq!(ws_default.max_message_bytes, 1024 * 1024);
        assert!(!ws_default.auto_reconnect);
        assert!(ws_default.permessage_deflate);
        assert!(ws_default.saved.is_empty());
        let sse_default = SseSettingsData::default();
        assert!(sse_default.auto_reconnect);
        assert!(sse_default.auto_scroll);
        assert_eq!(sse_default.filter, "");
        assert!(!sse_default.paused);
        assert_eq!(sse_default.retry_ms, 0);
        assert_eq!(sse_default.max_event_bytes, 1024 * 1024);
        assert!(sse_default.saved.is_empty());
        assert!(sse_default.events.is_empty());
        let capped = SseSettingsData {
            events: vec![SseEventData::default(); SSE_HISTORY_MAX + 5],
            ..Default::default()
        }
        .normalized();
        assert_eq!(capped.events.len(), SSE_HISTORY_MAX);
        state.sse = SseSettingsData {
            url: "http://127.0.0.1:9002/events".into(),
            headers_text: "Authorization: Bearer demo".into(),
            auto_reconnect: false,
            auto_scroll: false,
            filter: "error".into(),
            paused: true,
            retry_ms: 2000,
            max_event_bytes: 8192,
            saved: vec![SseSavedRequestData {
                id: "sse-1".into(),
                name: "通知流".into(),
                url: "http://127.0.0.1:9002/events".into(),
                headers_text: "Authorization: Bearer demo".into(),
            }],
            events: vec![SseEventData {
                time: "12:34:56".into(),
                event: "message".into(),
                data: "hello history".into(),
                id: Some("evt-1".into()),
                retry_ms: Some(1500),
                bytes: 11,
            }],
        };
        state.websocket = WebSocketSettingsData {
            url: "ws://127.0.0.1:9001/echo".into(),
            headers_text: "X-Trace: abc".into(),
            subprotocol: "chat".into(),
            ping_interval_ms: 15_000,
            max_message_bytes: 4096,
            auto_reconnect: true,
            permessage_deflate: false,
            saved: vec![WebSocketSavedRequestData {
                id: "ws-1".into(),
                name: "回显服务".into(),
                url: "ws://127.0.0.1:9001/echo".into(),
                headers_text: "X-Trace: abc".into(),
                subprotocol: "chat".into(),
            }],
        };
        state.update = UpdateSettingsData {
            auto_check: false,
            interval_minutes: 120,
            manifest_url: "https://updates.example/latest.json".into(),
            mirror_url: "https://mirror.example/app/".into(),
            skipped_version: "0.7.0".into(),
            last_check_ms: 1_700_000_000_000,
            auto_policy: "download_on_exit".into(),
            log: vec![UpdateLogEntry {
                timestamp_ms: 1_700_000_000_123,
                kind: "check".into(),
                level: "info".into(),
                version: "0.7.0".into(),
                message: "发现新版本 v0.7.0".into(),
            }],
        };
        state.history_redact_sensitive = false;
        state
            .shortcut_bindings
            .insert("save_request".into(), "primary+shift+s".into());
        state.onboarding_completed = true;
        state.ui_scale = 125;
        state.code_font_size = 15;
        state.mono_font = "cascadia_code".into();
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).expect("state should load");
        // schema_version is always refreshed on save.
        let mut expected = state.clone();
        expected.schema_version = STATE_SCHEMA_VERSION;
        assert_eq!(loaded, expected);
        assert!(!loaded.history_redact_sensitive);
        assert_eq!(
            loaded.shortcut_bindings.get("save_request").map(String::as_str),
            Some("primary+shift+s")
        );
        assert!(loaded.onboarding_completed);
        assert_eq!(loaded.ui_scale, 125);
        assert_eq!(loaded.code_font_size, 15);
        assert_eq!(loaded.mono_font, "cascadia_code");
        assert_eq!(loaded.update, state.update);
        assert_eq!(loaded.websocket, state.websocket);
        assert_eq!(loaded.sse, state.sse);
        assert_eq!(loaded.sse.filter, "error");
        assert!(loaded.sse.paused);
        assert_eq!(loaded.history.len(), 1);
        assert_eq!(loaded.history[0].status, Some(201));
        let snapshot = loaded.history[0].request.as_ref().expect("history request snapshot");
        assert_eq!(snapshot.method, "POST");
        assert_eq!(snapshot.headers_text, "Accept: application/json");
        assert_eq!(snapshot.form_fields[0].key, "name");
        assert_eq!(snapshot.timeout_ms, 12_345);
        assert!(!snapshot.follow_redirects);
        assert_eq!(loaded.active_environment, "dev");
        assert_eq!(loaded.environments.len(), 1);
        assert_eq!(loaded.environments[0].name, "开发环境");
        assert_eq!(loaded.environments[0].variables[1].key, "token");
        assert!(loaded.environments[0].variables[1].secret);
        assert_eq!(loaded.globals[0].value, "Apilogue/0.6");
        assert_eq!(loaded.auth.kind, "bearer");
        assert_eq!(loaded.auth.token, "{{token}}");
        assert_eq!(loaded.body_mode, "raw");
        assert_eq!(loaded.form_fields.len(), 1);
        assert!(loaded.form_fields[0].is_file);
        assert_eq!(loaded.binary_path, "C:\\tmp\\blob.bin");
        assert_eq!(loaded.pre_request_script, "console.log('pre');");
        assert_eq!(loaded.test_script, "pm.test('ok', () => {});");
        assert_eq!(loaded.timeout_ms, 12_345);
        assert!(!loaded.follow_redirects);
        assert_eq!(loaded.webdav.base_url, "https://dav.example.com/dav/");
        assert_eq!(loaded.webdav.remote_dir, "Apilogue");
        assert_eq!(loaded.webdav.username, "alice");
        assert!(loaded.webdav.auto_sync_enabled);
        assert_eq!(loaded.webdav.auto_sync_interval_minutes, 45);
        assert!(!loaded.webdav.auto_sync_on_startup);
        assert!(loaded.webdav.auto_sync_paused);
        assert_eq!(loaded.collections.len(), 1);
        assert_eq!(loaded.collections[0].name, "用户服务");
        assert_eq!(loaded.collections[0].folders.len(), 1);
        assert_eq!(loaded.collections[0].folders[0].id, "fld-users");
        assert_eq!(loaded.collections[0].folders[0].name, "用户管理");
        assert_eq!(loaded.collections[0].folders[0].description, "文件夹说明");
        let example = &loaded.collections[0].requests[0].examples[0];
        assert_eq!(example.id, "ex-1");
        assert_eq!(example.status, 201);
        assert_eq!(example.status_text, "Created");
        assert_eq!(example.headers[0].0, "Content-Type");
        assert_eq!(example.body_text, "{\"id\":\"usr_1\"}");
        assert!(!example.body_clipped);
        assert_eq!(
            loaded.collections[0].folders[0].pre_request_script,
            "console.log('folder pre');"
        );
        assert_eq!(
            loaded.collections[0].folders[0].test_script,
            "console.log('folder test');"
        );
        assert_eq!(
            loaded.collections[0].requests[0].folder_id.as_deref(),
            Some("fld-users")
        );
        assert_eq!(
            loaded.collections[0].pre_request_script,
            "pm.environment.set('collection_pre', '1');"
        );
        assert_eq!(
            loaded.collections[0].test_script,
            "pm.test('collection test', () => {});"
        );
        assert_eq!(loaded.collections[0].requests[0].id, "req-create-user");
        assert_eq!(loaded.collections[0].requests[0].method, "POST");
        assert_eq!(loaded.collections[0].requests[0].timeout_ms, 15_000);
        assert!(!loaded.collections[0].requests[0].follow_redirects);
        assert_eq!(loaded.collections[0].requests[0].body_mode, "form_data");
        assert_eq!(loaded.collections[0].requests[0].form_fields[0].key, "name");
        assert_eq!(loaded.collections[0].requests[0].binary_path, "C:\\tmp\\blob.bin");
        assert_eq!(
            loaded.collections[0].requests[0].pre_request_script,
            "pm.environment.set('a', 1);"
        );
        assert!(loaded.collections[0].requests[0].test_script.contains("pm.test"));
        assert_eq!(loaded.open_tabs, vec!["req-create-user".to_string()]);
        assert_eq!(loaded.active_request.as_deref(), Some("req-create-user"));
        assert_eq!(loaded.runner.collection_id, "col-users");
        assert_eq!(loaded.runner.iterations, 3);
        assert_eq!(loaded.runner.data_path, "C:\\tmp\\data.csv");
        assert_eq!(loaded.runner.delay_ms, 250);
        assert_eq!(loaded.runner.recent_runs.len(), 1);
        assert_eq!(loaded.runner.recent_runs[0], state.runner.recent_runs[0]);
        assert_eq!(loaded.runner.monitors.len(), 1);
        assert_eq!(loaded.runner.monitors[0], state.runner.monitors[0]);
        assert_eq!(loaded.install_id, "install-test-device");
        assert!(loaded.tray_enabled);
        assert_eq!(loaded.language, "en-US");
        assert!(loaded.follow_system_language);
        assert_eq!(AppStateData::default().language, "zh-CN");
        assert!(!AppStateData::default().follow_system_language);
        assert_eq!(loaded.grpc, state.grpc);
        assert_eq!(loaded.grpc.deadline_ms, 12_345);
        assert_eq!(loaded.grpc.compression, "gzip");
        assert_eq!(loaded.grpc.payload_encoding, "json");
        assert_eq!(loaded.grpc.content_subtype, "connect+json");
        assert_eq!(loaded.grpc.selected_method, "/demo.Echo/Say");
        assert!(!loaded.grpc.use_tls);
        assert_eq!(GrpcSettingsData::default().deadline_ms, 30_000);
        assert_eq!(GrpcSettingsData::default().compression, "identity");
        assert_eq!(GrpcSettingsData::default().payload_encoding, "proto");
        assert_eq!(GrpcSettingsData::default().content_subtype, "");
        assert_eq!(
            normalize_grpc_content_subtype(" Application/gRPC+Connect+JSON "),
            "connect+json"
        );
        assert_eq!(normalize_grpc_content_subtype("grpc+custom.v1"), "custom.v1");
        assert_eq!(normalize_grpc_content_subtype("application/grpc"), "");
        assert_eq!(normalize_grpc_content_subtype("bad subtype!"), "");
        assert_eq!(
            GrpcSettingsData {
                content_subtype: " Application/gRPC+Connect+JSON ".into(),
                ..Default::default()
            }
            .normalized()
            .content_subtype,
            "connect+json"
        );
        assert_eq!(
            GrpcSettingsData {
                payload_encoding: "application/grpc+json".into(),
                ..Default::default()
            }
            .normalized()
            .payload_encoding,
            "json"
        );
        assert_eq!(
            GrpcSettingsData {
                payload_encoding: "unknown".into(),
                ..Default::default()
            }
            .normalized()
            .payload_encoding,
            "proto"
        );
        assert_eq!(
            GrpcSettingsData {
                compression: "deflate".into(),
                ..Default::default()
            }
            .normalized()
            .compression,
            "deflate"
        );
        assert_eq!(
            GrpcSettingsData {
                compression: "zstd".into(),
                ..Default::default()
            }
            .normalized()
            .compression,
            "zstd"
        );
        assert_eq!(
            GrpcSettingsData {
                compression: "snappy".into(),
                ..Default::default()
            }
            .normalized()
            .compression,
            "snappy"
        );
        assert_eq!(
            GrpcSettingsData {
                compression: "unknown".into(),
                ..Default::default()
            }
            .normalized()
            .compression,
            "identity"
        );
        assert!(GrpcSettingsData::default().use_tls);
        assert_eq!(loaded.doc_comments, state.doc_comments);
        assert_eq!(loaded.doc_comments[0].content, "请补充错误码说明");
        assert_eq!(loaded.messaging, state.messaging);
        assert_eq!(loaded.messaging.protocol, "socketio");
        assert_eq!(loaded.messaging.mqtt.url, "mqtt://127.0.0.1:1883");
        assert_eq!(loaded.messaging.mqtt.password, "broker-secret");
        assert_eq!(loaded.messaging.mqtt.keep_alive_secs, 45);
        let normalized_qos = MqttSettingsData {
            subscribe_qos: 9,
            publish_qos: 9,
            ..Default::default()
        }
        .normalized();
        assert_eq!(normalized_qos.subscribe_qos, 2);
        assert_eq!(normalized_qos.publish_qos, 2);
        assert_eq!(loaded.messaging.socketio.namespace, "/admin");
        assert_eq!(MessagingSettingsData::default().protocol, "mqtt");
        assert_eq!(loaded.script_debug, state.script_debug);
        assert_eq!(
            loaded.script_debug.pre_breakpoints["req-create"][0].condition,
            "i === 2"
        );
        assert_eq!(
            loaded.script_debug.test_breakpoints["req-create"][0].condition,
            "res.ok"
        );
        let normalized_debug = ScriptDebugSettingsData {
            pre_breakpoints: BTreeMap::from([
                (
                    "  ".to_string(),
                    vec![ScriptDebugBreakpointData {
                        line: 1,
                        condition: "x".into(),
                    }],
                ),
                (
                    " req-1 ".to_string(),
                    vec![
                        ScriptDebugBreakpointData {
                            line: 0,
                            condition: "ignored".into(),
                        },
                        ScriptDebugBreakpointData {
                            line: 4,
                            condition: " a > 1 ".into(),
                        },
                        ScriptDebugBreakpointData {
                            line: 4,
                            condition: " a > 2 ".into(),
                        },
                    ],
                ),
                (
                    "req-empty".to_string(),
                    vec![ScriptDebugBreakpointData {
                        line: 0,
                        condition: String::new(),
                    }],
                ),
            ]),
            test_breakpoints: BTreeMap::new(),
            condition_history: vec![
                "  i === 2 ".into(),
                "".into(),
                "res.ok".into(),
                "i === 2".into(),
            ],
        }
        .normalized();
        assert_eq!(normalized_debug.pre_breakpoints.len(), 1);
        let entries = &normalized_debug.pre_breakpoints["req-1"];
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].condition, "a > 2");
        assert_eq!(
            normalized_debug.condition_history,
            vec!["i === 2".to_string(), "res.ok".to_string()]
        );
        let mut many_history: Vec<String> = (0..25).map(|i| format!("hit === {i}")).collect();
        many_history.push("hit === 0".into());
        let capped_history = ScriptDebugSettingsData {
            condition_history: many_history,
            ..Default::default()
        }
        .normalized()
        .condition_history;
        assert_eq!(capped_history.len(), 20);
        assert_eq!(capped_history[0], "hit === 0");
        let raw = fs::read_to_string(dir.join("state.json")).unwrap();
        assert!(!raw.contains("broker-secret"));
        assert!(raw.contains("enc:v1:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runner_recent_runs_truncate_to_limit() {
        let dir = temp_dir("runner-recent");
        let mut state = sample_state();
        state.runner.recent_runs = (0..(RUNNER_RECENT_RUNS_MAX + 7))
            .map(|i| RunnerRunRecord {
                finished_at_ms: i as u64,
                status: if i % 2 == 0 { "finished".into() } else { "stopped".into() },
                collection_id: "col-users".into(),
                collection_name: format!("集合 {i}"),
                ..Default::default()
            })
            .collect();
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.runner.recent_runs.len(), RUNNER_RECENT_RUNS_MAX);
        assert_eq!(loaded.runner.recent_runs[0].finished_at_ms, 0);
        assert_eq!(loaded.runner.recent_runs[0].collection_name, "集合 0");
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            value["runner"]["recent_runs"].as_array().unwrap().len(),
            RUNNER_RECENT_RUNS_MAX
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn workspaces_persist_active_hydration_and_encrypt_credentials() {
        let dir = temp_dir("workspaces");
        let mut state = sample_state();
        // Workspace A carries a literal bearer token + secret variable.
        let mut collection_a = state.collections[0].clone();
        collection_a.id = "col-a".into();
        collection_a.name = "工作区 A 集合".into();
        collection_a.requests[0].id = "req-a".into();
        collection_a.requests[0].auth = AuthData {
            kind: "bearer".into(),
            token: "workspace-secret-token".into(),
            ..Default::default()
        };
        let env_a = EnvironmentData {
            id: "env-a".into(),
            name: "A 环境".into(),
            variables: vec![VariableData {
                key: "api_key".into(),
                value: "workspace-secret-env".into(),
                description: String::new(),
                secret: true,
                enabled: true,
                ..Default::default()
            }],
        };
        let ws_a = WorkspaceData {
            id: "ws-a".into(),
            name: "工作区 A".into(),
            collections: vec![collection_a],
            environments: vec![env_a],
            globals: Vec::new(),
            history: Vec::new(),
            active_environment: "env-a".into(),
            open_tabs: vec!["req-a".into()],
            active_request: Some("req-a".into()),
            collection_versions: Vec::new(),
            trash: Vec::new(),
            snapshots: Vec::new(),
        };
        // Workspace B is active and mirrors the top-level data; its workspace
        // copy is deliberately stale before saving to verify save-side sync.
        let ws_b = WorkspaceData {
            id: "ws-b".into(),
            name: "工作区 B".into(),
            collections: Vec::new(),
            ..ws_a.clone()
        };
        state.workspaces = vec![ws_a, ws_b];
        state.active_workspace_id = "ws-b".into();
        state.collections[0].id = "col-users".into();
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.active_workspace_id, "ws-b");
        assert_eq!(loaded.workspaces.len(), 2);
        assert_eq!(loaded.collections[0].id, "col-users");
        let ws_b_loaded = loaded
            .workspaces
            .iter()
            .find(|workspace| workspace.id == "ws-b")
            .unwrap();
        assert_eq!(ws_b_loaded.name, "工作区 B");
        assert_eq!(ws_b_loaded.collections[0].id, "col-users");
        // Workspace A data is preserved and decrypted transparently.
        let ws_a_loaded = loaded
            .workspaces
            .iter()
            .find(|workspace| workspace.id == "ws-a")
            .unwrap();
        assert_eq!(ws_a_loaded.collections[0].requests[0].auth.token, "workspace-secret-token");
        assert_eq!(ws_a_loaded.environments[0].variables[0].value, "workspace-secret-env");
        // Neither top-level nor workspace credentials are written in plaintext.
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(!raw.contains("workspace-secret-token"));
        assert!(!raw.contains("workspace-secret-env"));
        assert!(raw.contains("enc:v1:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runner_monitors_truncate_to_limit() {
        let dir = temp_dir("runner-monitors");
        let mut state = sample_state();
        state.runner.monitors = (0..(RUNNER_MONITORS_MAX + 5))
            .map(|i| RunnerMonitorData {
                id: format!("mon-{i}"),
                name: format!("监控 {i}"),
                collection_id: "col-users".into(),
                iterations: 1,
                interval_minutes: 5,
                enabled: true,
                ..Default::default()
            })
            .collect();
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.runner.monitors.len(), RUNNER_MONITORS_MAX);
        assert_eq!(loaded.runner.monitors[0].id, "mon-0");
        assert_eq!(loaded.runner.monitors[RUNNER_MONITORS_MAX - 1].id, "mon-9");
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            value["runner"]["monitors"].as_array().unwrap().len(),
            RUNNER_MONITORS_MAX
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn environments_default_when_missing_from_old_state() {
        let dir = temp_dir("env-default");
        fs::create_dir_all(&dir).unwrap();
        fs::write(state_path(&dir), br#"{"theme":"midnight"}"#).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert!(loaded.environments.is_empty());
        assert!(loaded.active_environment.is_empty());
        assert!(loaded.globals.is_empty());
        // Request settings fall back to safe defaults when missing from old files.
        assert_eq!(loaded.auth.kind, "none");
        assert_eq!(loaded.auth.token, "{{token}}");
        assert_eq!(loaded.auth.api_key_name, "X-API-Key");
        assert_eq!(loaded.auth.api_key_in, "header");
        assert!(loaded.body_mode.is_empty());
        assert!(loaded.form_fields.is_empty());
        assert!(loaded.binary_path.is_empty());
        assert!(loaded.pre_request_script.is_empty());
        assert!(loaded.test_script.is_empty());
        assert_eq!(loaded.timeout_ms, 30_000);
        assert!(loaded.follow_redirects);
        assert!(loaded.webdav.base_url.is_empty());
        assert_eq!(loaded.webdav.remote_dir, "Apilogue");
        assert!(loaded.collections.is_empty());
        assert!(loaded.open_tabs.is_empty());
        assert!(loaded.active_request.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_history_without_request_snapshot_still_loads() {
        let dir = temp_dir("old-history");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            state_path(&dir),
            br#"{"history":[{"method":"GET","url":"https://example.com/a","status":200,"elapsed_ms":5,"ok":true,"time":"01-02 03:04"}]}"#,
        )
        .unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.history.len(), 1);
        assert_eq!(loaded.history[0].url, "https://example.com/a");
        assert!(loaded.history[0].request.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_and_corrupted_files_do_not_panic() {
        let dir = temp_dir("corrupt");
        assert!(load_state(&dir).is_none());
        fs::create_dir_all(&dir).unwrap();
        fs::write(state_path(&dir), b"{ this is not json").unwrap();
        assert!(load_state(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_old_file_uses_defaults() {
        let dir = temp_dir("partial");
        fs::create_dir_all(&dir).unwrap();
        fs::write(state_path(&dir), br#"{"theme":"daylight","url":"https://example.com"}"#).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.theme, "daylight");
        assert!(!loaded.follow_system_theme);
        assert_eq!(loaded.url, "https://example.com");
        assert_eq!(loaded.method, "POST"); // serde(default)
        assert!(loaded.history.is_empty());
        assert_eq!(loaded.schema_version, STATE_SCHEMA_VERSION);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp_file() {
        let dir = temp_dir("atomic");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp files left behind: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped_on_save_and_load() {
        let dir = temp_dir("history-cap");
        let mut state = AppStateData::default();
        state.history = (0..MAX_HISTORY + 10)
            .map(|i| HistoryEntry {
                method: "GET".into(),
                url: format!("https://example.com/{i}"),
                status: Some(200),
                elapsed_ms: Some(1),
                ok: true,
                time: "01-01 00:00".into(),
                timestamp_ms: 0,
                request: None,
            })
            .collect();
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.history.len(), MAX_HISTORY);
        assert_eq!(loaded.history[0].url, "https://example.com/0");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_dir_resolution_prefers_env_portable_and_custom_pointer() {
        let base = temp_dir("resolve-base");
        let custom = temp_dir("解析 自定义 目录 with space");
        let exe_dir = temp_dir("resolve-exe");
        fs::create_dir_all(&base).unwrap();
        fs::create_dir_all(&exe_dir).unwrap();

        // 1. Platform default when nothing is configured.
        let (dir, mode) = resolve_data_dir(None, Some(&exe_dir), &base);
        assert_eq!(dir, base);
        assert_eq!(mode, DataDirMode::Default);
        assert_eq!(mode.id(), "default");
        assert!(mode.label().contains("默认"));

        // 2. Empty env override falls through; non-empty wins over everything.
        let (dir, mode) = resolve_data_dir(Some("   "), Some(&exe_dir), &base);
        assert_eq!((dir, mode), (base.clone(), DataDirMode::Default));
        let (dir, mode) = resolve_data_dir(Some("E:/env dir"), Some(&exe_dir), &base);
        assert_eq!(dir, PathBuf::from("E:/env dir"));
        assert_eq!(mode, DataDirMode::EnvOverride);

        // 3. Custom pointer (unicode + spaces) wins over the platform default.
        save_data_location(&base, &custom).unwrap();
        assert_eq!(load_data_location(&base).as_deref(), Some(custom.as_path()));
        assert!(fs::read_to_string(data_location_path(&base))
            .unwrap()
            .contains("data_dir"));
        let (dir, mode) = resolve_data_dir(Some(""), Some(&exe_dir), &base);
        assert_eq!(dir, custom);
        assert_eq!(mode, DataDirMode::Custom);
        assert_eq!(data_dir_mode_for(&custom, None, Some(&exe_dir), &base), DataDirMode::Custom);
        // Env override still beats the custom pointer.
        let (dir, mode) = resolve_data_dir(Some("E:/env dir"), Some(&exe_dir), &base);
        assert_eq!(dir, PathBuf::from("E:/env dir"));
        assert_eq!(mode, DataDirMode::EnvOverride);

        // 4. Portable marker next to the executable beats the custom pointer.
        let marker = portable_marker_path(&exe_dir);
        assert_eq!(marker.file_name().and_then(|n| n.to_str()), Some(PORTABLE_MARKER_FILE));
        fs::write(&marker, "").unwrap();
        let (dir, mode) = resolve_data_dir(None, Some(&exe_dir), &base);
        assert_eq!(dir, portable_data_dir(&exe_dir));
        assert_eq!(mode, DataDirMode::Portable);
        assert_eq!(
            data_dir_mode_for(&portable_data_dir(&exe_dir), None, Some(&exe_dir), &base),
            DataDirMode::Portable
        );

        // 5. Clearing the pointer and marker returns to the platform default.
        clear_data_location(&base).unwrap();
        clear_data_location(&base).unwrap();
        assert_eq!(load_data_location(&base), None);
        fs::remove_file(&marker).unwrap();
        let (dir, mode) = resolve_data_dir(None, Some(&exe_dir), &base);
        assert_eq!((dir, mode), (base.clone(), DataDirMode::Default));

        // Mode ids round-trip through from_id with fallback.
        for mode in DataDirMode::ALL {
            assert_eq!(DataDirMode::from_id(mode.id()), mode);
            assert!(!mode.label().is_empty());
            assert!(!mode.description().is_empty());
        }
        assert_eq!(DataDirMode::from_id("unknown"), DataDirMode::Default);
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&exe_dir);
        // `custom` does not exist on disk (we never created it) — nothing to clean.
    }

    #[test]
    fn copy_data_dir_migrates_nested_files_with_unicode_and_skips_pointer() {
        let root = temp_dir("copy-root");
        let from = root.join("源 目录 with spaces");
        let to = root.join("目标 目录 copy");
        fs::create_dir_all(from.join("backups")).unwrap();
        fs::create_dir_all(from.join("git").join("collections")).unwrap();
        fs::write(from.join("state.json"), "{\"theme\":\"midnight\"}").unwrap();
        fs::write(from.join("layout.json"), "{}").unwrap();
        fs::write(from.join(DATA_LOCATION_FILE), "{\"data_dir\":\"ignored\"}").unwrap();
        fs::write(from.join("backups").join("apilogue-backup-20260101-000000.apilogue"), "b1").unwrap();
        fs::write(from.join("backups").join("apilogue-backup-20260102-000000.apilogue"), "b2").unwrap();
        fs::write(from.join("git").join("collections").join("col-users.json"), "{}").unwrap();

        let copied = copy_data_dir(&from, &to).unwrap();
        assert_eq!(copied, 5);
        assert!(to.join("state.json").exists());
        assert!(to.join("layout.json").exists());
        assert!(!to.join(DATA_LOCATION_FILE).exists());
        assert_eq!(
            fs::read_to_string(to.join("backups").join("apilogue-backup-20260102-000000.apilogue")).unwrap(),
            "b2"
        );
        assert!(to.join("git").join("collections").join("col-users.json").exists());

        // Copying into the same directory is a no-op.
        assert_eq!(copy_data_dir(&to, &to).unwrap(), 0);
        // Copying into a sub-directory of itself does not recurse.
        let nested = from.join("nested-copy");
        let copied = copy_data_dir(&from, &nested).unwrap();
        assert_eq!(copied, 5);
        assert!(!nested.join("nested-copy").exists());
        // Missing source simply creates the destination.
        let missing = root.join("missing-source");
        let fresh = root.join("fresh-target");
        assert_eq!(copy_data_dir(&missing, &fresh).unwrap(), 0);
        assert!(fresh.is_dir());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn instance_lock_is_exclusive_reports_holder_and_releases_on_drop() {
        let dir = temp_dir("instance-lock");
        let lock_path = dir.join(INSTANCE_LOCK_FILE);
        assert_eq!(read_instance_lock_info(&dir), None);

        let first = InstanceLock::acquire(&dir).unwrap();
        assert_eq!(first.path(), lock_path.as_path());
        assert_eq!(first.info().pid, std::process::id());
        assert!(first.info().acquired_at_ms > 0);

        assert!(lock_path.is_file());
        let info = read_instance_lock_info(&dir).unwrap();
        assert_eq!(info.pid, std::process::id());
        assert_eq!(info, *first.info());
        let owner_path = dir.join(INSTANCE_OWNER_FILE);
        let text = fs::read_to_string(&owner_path).unwrap();
        assert!(text.contains("\"pid\""));
        assert!(text.ends_with('\n'));

        // The lock file lives inside the directory and is created on demand.
        let second = InstanceLock::acquire(&dir);
        match second {
            Err(LockError::Locked { info }) => {
                let holder = info.expect("holder info should be readable");
                assert_eq!(holder.pid, std::process::id());
            }
            other => panic!("expected Locked, got {other:?}"),
        }
        let rendered = LockError::Locked {
            info: Some(info.clone()),
        }
        .to_string();
        assert!(rendered.contains("占用"));

        // Dropping the first handle releases the lock and allows re-acquiring.
        drop(first);
        assert!(!owner_path.exists());
        assert_eq!(read_instance_lock_info(&dir), None);
        let again = InstanceLock::acquire(&dir).unwrap();
        assert_eq!(again.info().pid, std::process::id());
        assert!(owner_path.is_file());
        drop(again);

        // A non-writable path (a file where the data dir should be) is an Io error.
        let file_as_dir = temp_dir("instance-lock-file");
        fs::create_dir_all(file_as_dir.parent().unwrap()).unwrap();
        let _ = fs::remove_dir_all(&file_as_dir);
        fs::write(&file_as_dir, "not a directory").unwrap();
        let result = InstanceLock::acquire(&file_as_dir);
        assert!(matches!(result, Err(LockError::Io(_))));
        let _ = fs::remove_file(&file_as_dir);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn data_dir_env_override_is_used() {
        let dir = temp_dir("env-dir");
        let old = std::env::var("APILOGUE_DATA_DIR").ok();
        unsafe {
            std::env::set_var("APILOGUE_DATA_DIR", &dir);
        }
        assert_eq!(default_data_dir(), dir);
        match old {
            Some(v) => unsafe { std::env::set_var("APILOGUE_DATA_DIR", v) },
            None => unsafe { std::env::remove_var("APILOGUE_DATA_DIR") },
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn credentials_are_encrypted_at_rest_and_decrypted_on_load() {
        let dir = temp_dir("secrets-at-rest");
        let mut state = sample_state();
        assert_eq!(AuthData::default().jwt_prefix, "Bearer");
        state.auth = AuthData {
            kind: "oauth2".into(),
            token: "literal-bearer-token".into(),
            oauth_token_url: "https://auth.example.com/token".into(),
            oauth_client_id: "client-1".into(),
            oauth_client_secret: "oauth-client-secret-value".into(),
            oauth_scope: "read".into(),
            oauth_access_token: "oauth-access-token-secret".into(),
            oauth_refresh_token: "oauth-refresh-token-secret".into(),
            oauth_expires_at_ms: 1_800_000_000_000,
            aws_access_key_id: "AKIAEXAMPLE".into(),
            aws_secret_access_key: "aws-secret-key-value".into(),
            aws_session_token: "aws-session-token-value".into(),
            aws_region: "us-west-2".into(),
            aws_service: "s3".into(),
            oauth1_consumer_key: "oauth1-consumer-key".into(),
            oauth1_consumer_secret: "oauth1-consumer-secret".into(),
            oauth1_token: "oauth1-access-token".into(),
            oauth1_token_secret: "oauth1-token-secret".into(),
            oauth1_realm: "Example".into(),
            hawk_id: "hawk-id-1".into(),
            hawk_key: "hawk-secret-key-value".into(),
            hawk_algorithm: "sha256".into(),
            hawk_ext: "hawk-ext".into(),
            ..AuthData::default()
        };
        state.webdav.password = "webdav-plain-password".into();
        state.webdav.e2e_password = "webdav-e2e-pass-secret".into();
        state.network.proxy_password = "network-proxy-plain-password".into();
        state.environments[0].variables[1].value = "env-secret-value".into();
        state.globals.push(VariableData {
            key: "g_secret".into(),
            value: "global-secret-value".into(),
            description: String::new(),
            secret: true,
            enabled: true,
            initial_value: None,
        });
        state.globals.push(VariableData {
            key: "public".into(),
            value: "public-value".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        state.collections[0].auth = AuthData {
            kind: "basic".into(),
            username: "alice".into(),
            password: "collection-basic-pass".into(),
            ..AuthData::default()
        };
        state.collections[0].variables = vec![
            VariableData {
                key: "col_secret".into(),
                value: "collection-secret-value".into(),
                description: String::new(),
                secret: true,
                enabled: true,
                initial_value: None,
            },
            VariableData {
                key: "col_public".into(),
                value: "collection-public-value".into(),
                description: String::new(),
                secret: false,
                enabled: true,
                initial_value: None,
            },
        ];
        state.collections[0].requests[0].auth = AuthData {
            kind: "api_key".into(),
            api_key_name: "X-Key".into(),
            api_key_value: "api-key-secret-value".into(),
            ..AuthData::default()
        };
        state.history[0].request.as_mut().unwrap().auth = AuthData {
            kind: "bearer".into(),
            token: "history-token-secret".into(),
            ..AuthData::default()
        };
        let mut version_collection = state.collections[0].clone();
        version_collection.auth.password = "version-collection-secret".into();
        version_collection.variables[0].value = "version-variable-secret".into();
        version_collection.requests[0].auth.api_key_value = "version-request-secret".into();
        state.collection_versions.push(CollectionVersionData {
            id: "ver-1".into(),
            collection_id: version_collection.id.clone(),
            label: "手动快照".into(),
            created_at: "2026-01-01 00:00:00 UTC".into(),
            created_at_ms: 1_767_225_600_000,
            collection: version_collection,
        });

        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        for secret in [
            "literal-bearer-token",
            "webdav-plain-password",
            "webdav-e2e-pass-secret",
            "network-proxy-plain-password",
            "env-secret-value",
            "global-secret-value",
            "collection-basic-pass",
            "collection-secret-value",
            "api-key-secret-value",
            "history-token-secret",
            "version-collection-secret",
            "version-variable-secret",
            "version-request-secret",
            "oauth-client-secret-value",
            "oauth-access-token-secret",
            "oauth-refresh-token-secret",
            "aws-secret-key-value",
            "aws-session-token-value",
            "oauth1-consumer-secret",
            "oauth1-access-token",
            "oauth1-token-secret",
            "hawk-secret-key-value",
        ] {
            assert!(!raw.contains(secret), "plaintext secret leaked: {secret}");
        }
        assert!(raw.contains(secrets::ENC_PREFIX), "no encrypted marker in state");
        assert!(raw.contains("public-value"), "non-secret value should stay readable");
        assert!(raw.contains("collection-public-value"));
        assert!(raw.contains("\"alice\""), "username is not a secret field");

        let loaded = load_state(&dir).unwrap();
        let mut expected = state.clone();
        expected.schema_version = STATE_SCHEMA_VERSION;
        assert_eq!(loaded, expected);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn network_settings_defaults_and_roundtrip_with_encrypted_proxy_password() {
        let defaults = NetworkSettingsData::default();
        assert_eq!(defaults.proxy_mode, "system");
        assert!(defaults.verify_tls);
        assert!(!defaults.allow_dangerous_protocols);
        assert!(!defaults.uses_custom_proxy());
        assert!(defaults.proxy_host.is_empty() && defaults.proxy_password.is_empty());
        assert!(NetworkSettingsData {
            proxy_mode: "custom".into(),
            ..Default::default()
        }
        .uses_custom_proxy());

        let dir = temp_dir("network-settings");
        let mut state = sample_state();
        state.network = NetworkSettingsData {
            proxy_mode: "custom".into(),
            proxy_host: "127.0.0.1".into(),
            proxy_port: "7890".into(),
            proxy_username: "alice".into(),
            proxy_password: "network-proxy-secret-value".into(),
            proxy_bypass: "localhost, .internal".into(),
            verify_tls: false,
            ca_cert_path: "C:\\certs\\corp-ca.pem".into(),
            client_cert_path: "C:\\certs\\client.p12".into(),
            client_cert_password: "network-client-cert-secret".into(),
            pac_url: "http://127.0.0.1:18888/proxy.pac".into(),
            allow_dangerous_protocols: true,
        };
        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(!raw.contains("network-proxy-secret-value"));
        assert!(!raw.contains("network-client-cert-secret"));
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.network, state.network);
        assert_eq!(loaded.network.proxy_host, "127.0.0.1");
        assert!(!loaded.network.verify_tls);
        assert_eq!(loaded.network.ca_cert_path, "C:\\certs\\corp-ca.pem");
        assert_eq!(loaded.network.client_cert_path, "C:\\certs\\client.p12");
        assert_eq!(loaded.network.client_cert_password, "network-client-cert-secret");
        assert_eq!(loaded.network.pac_url, "http://127.0.0.1:18888/proxy.pac");
        assert!(loaded.network.allow_dangerous_protocols);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mock_settings_roundtrip_encrypts_identity_password_and_normalizes() {
        let defaults = MockSettingsData::default();
        assert_eq!(defaults.port, 18080);
        assert!(defaults.auto_port && defaults.cors_enabled);
        assert!(!defaults.https_enabled);
        assert!(defaults.rules.is_empty());
        assert_eq!(defaults.environment_id, "");

        let normalized = MockSettingsData {
            port: 0,
            default_delay_ms: 99_999,
            identity_password: "mock-identity-secret".into(),
            rules: vec![MockRuleData {
                id: "r1".into(),
                name: "Users".into(),
                collection_id: "col".into(),
                request_id: "req".into(),
                example_name: "示例 1".into(),
                method: "GET".into(),
                path: "/v1/users/:id".into(),
                status: 42,
                delay_ms: 99_999,
                enabled: true,
            }],
            ..MockSettingsData::default()
        };
        assert_eq!(normalized.normalized().port, 1);
        assert_eq!(normalized.normalized().default_delay_ms, 60_000);
        assert_eq!(normalized.normalized().rules[0].status, 100);
        assert_eq!(normalized.normalized().rules[0].delay_ms, 60_000);

        let dir = temp_dir("mock-settings");
        let mut state = sample_state();
        state.mock = MockSettingsData {
            port: 18123,
            auto_port: false,
            cors_enabled: false,
            default_delay_ms: 250,
            environment_id: "dev".into(),
            https_enabled: true,
            identity_path: "C:\\mock\\server.p12".into(),
            identity_password: "mock-identity-secret".into(),
            rules: vec![MockRuleData {
                id: "mock-rule-1".into(),
                name: "用户详情".into(),
                collection_id: "col-users".into(),
                request_id: "req-users-detail".into(),
                example_name: "示例 1 · 200 OK".into(),
                method: "GET".into(),
                path: "/v1/users/:id".into(),
                status: 201,
                delay_ms: 120,
                enabled: true,
            }],
        };
        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(!raw.contains("mock-identity-secret"));
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.mock, state.mock);
        assert_eq!(loaded.mock.port, 18123);
        assert_eq!(loaded.mock.rules.len(), 1);
        assert_eq!(loaded.mock.rules[0].path, "/v1/users/:id");
        assert_eq!(loaded.mock.identity_password, "mock-identity-secret");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stable_pretty_json_is_deterministic_and_newline_terminated() {
        let state = sample_state();
        let first = stable_pretty_json(&state).unwrap();
        let second = stable_pretty_json(&state).unwrap();
        assert_eq!(first, second);
        assert!(first.ends_with("}\n"));
        assert!(!first.ends_with("\n\n"));
        assert!(!first.contains("\r\n"));
        assert!(first.starts_with("{\n  \"schema_version\": "));
        assert!(first.contains("\n  \"theme\": \"daylight\""));

        let bundle = bundle_from_state(&state, BundleExportOptions::default());
        let bundle_json = bundle_to_json(&bundle).unwrap();
        assert_eq!(bundle_json, bundle_to_json(&bundle).unwrap());
        assert!(bundle_json.ends_with("}\n"));
    }

    #[test]
    fn git_store_writes_redacted_stable_files_and_cleans_stale_items() {
        let dir = temp_dir("git-store");
        let mut state = sample_state();
        state.collections[0].variables.push(VariableData {
            key: "collection_secret".into(),
            value: "collection-secret-value".into(),
            description: String::new(),
            secret: true,
            enabled: true,
            initial_value: None,
        });
        let request = &mut state.collections[0].requests[0];
        request.url =
            "https://alice:supersecret@api.example.com/v1/users?token=query-secret&page=1#frag"
                .into();
        request.headers_text = "Accept: application/json\nAuthorization: Bearer literal-header-token\nX-Api-Key: {{api_key}}\nCookie: session=literal-cookie".into();
        request.auth = AuthData {
            kind: "basic".into(),
            username: "bob".into(),
            password: "request-password".into(),
            ..AuthData::default()
        };
        state.environments.push(EnvironmentData {
            id: "qa".into(),
            name: "QA 环境".into(),
            variables: vec![VariableData {
                key: "qa_secret".into(),
                value: "qa-secret-value".into(),
                description: String::new(),
                secret: true,
                enabled: true,
                initial_value: None,
            }],
        });
        state.globals.push(VariableData {
            key: "g_secret".into(),
            value: "global-secret-value".into(),
            description: String::new(),
            secret: true,
            enabled: true,
            initial_value: None,
        });

        let summary = write_git_friendly_store(&dir, &state).unwrap();
        assert_eq!(summary.directory, dir.join(GIT_STORE_DIR));
        assert_eq!(summary.collections, 1);
        assert_eq!(summary.environments, 2);
        assert_eq!(summary.globals, 2);
        assert_eq!(summary.files, 3 + 1 + 2);
        assert_eq!(summary.removed_stale, 0);

        let root = dir.join(GIT_STORE_DIR);
        assert!(root.join("collections").join("col-users.json").is_file());
        assert!(root.join("environments").join("dev.json").is_file());
        assert!(root.join("environments").join("qa.json").is_file());
        assert!(root.join("globals.json").is_file());
        assert!(root.join("README.md").is_file());
        let manifest = fs::read_to_string(root.join("manifest.json")).unwrap();
        assert!(manifest.contains("\"format\": \"apilogue-git-store\""));
        assert!(manifest.contains("\"collections/col-users.json\""));
        assert!(manifest.contains("\"environments/dev.json\""));
        assert!(manifest.contains("\"environments/qa.json\""));
        assert!(!manifest.contains("exported_at"));

        let collection = fs::read_to_string(root.join("collections").join("col-users.json")).unwrap();
        assert!(collection.ends_with("}\n"));
        assert!(collection.contains("\"token\": \"{{token}}\""));
        assert!(collection.contains("https://alice:***@api.example.com/v1/users?token=***&page=1#frag"));
        assert!(collection.contains("Accept: application/json"));
        assert!(collection.contains("Authorization: ***"));
        assert!(collection.contains("X-Api-Key: {{api_key}}"));
        assert!(collection.contains("Cookie: ***"));
        let environment = fs::read_to_string(root.join("environments").join("dev.json")).unwrap();
        let globals = fs::read_to_string(root.join("globals.json")).unwrap();
        let all = format!("{collection}\n{environment}\n{globals}");
        for secret in [
            "collection-secret-value",
            "supersecret",
            "query-secret",
            "literal-header-token",
            "literal-cookie",
            "request-password",
            "secret-token",
            "qa-secret-value",
            "global-secret-value",
        ] {
            assert!(!all.contains(secret), "secret leaked into git store: {secret}");
        }
        assert!(all.contains("{{token}}"));
        assert!(all.contains("{{api_key}}"));

        // Rewriting identical data keeps every file byte-identical.
        let before_collection = fs::read(root.join("collections").join("col-users.json")).unwrap();
        let before_manifest = fs::read(root.join("manifest.json")).unwrap();
        let summary_again = write_git_friendly_store(&dir, &state).unwrap();
        assert_eq!(summary_again.removed_stale, 0);
        assert_eq!(
            before_collection,
            fs::read(root.join("collections").join("col-users.json")).unwrap()
        );
        assert_eq!(before_manifest, fs::read(root.join("manifest.json")).unwrap());

        // Removing an environment cleans up its stale file and updates manifest.
        state.environments.retain(|env| env.id != "qa");
        let summary_removed = write_git_friendly_store(&dir, &state).unwrap();
        assert_eq!(summary_removed.removed_stale, 1);
        assert!(!root.join("environments").join("qa.json").exists());
        let manifest = fs::read_to_string(root.join("manifest.json")).unwrap();
        assert!(!manifest.contains("qa.json"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retention_policy_prunes_by_age_and_max_and_keeps_legacy_timestamps() {
        let now = 1_800_000_000_000u64;
        let day = 86_400_000u64;
        let mut state = sample_state();
        state.cleanup = CleanupPolicyData {
            history_max: 2,
            snapshot_max: 1,
            trash_max: 1,
            history_retention_days: 1,
            snapshot_retention_days: 1,
            runner_log_max: 200,
            sync_log_max: 50,
        };
        let history = |url: &str, timestamp_ms: u64| HistoryEntry {
            method: "GET".into(),
            url: url.into(),
            status: Some(200),
            elapsed_ms: Some(1),
            ok: true,
            time: "now".into(),
            timestamp_ms,
            request: None,
        };
        state.history = vec![
            history("recent-3", now - 100),
            history("recent-2", now - 200),
            history("expired", now - 2 * day),
            history("legacy", 0),
        ];
        let snapshot = |id: &str, saved_at_ms: u64| ResponseSnapshotData {
            id: id.into(),
            name: id.into(),
            saved_at: "now".into(),
            saved_at_ms,
            request: RequestData::default(),
            response: SnapshotResponseData::default(),
        };
        state.snapshots = vec![
            snapshot("snap-recent", now - 100),
            snapshot("snap-expired", now - 2 * day),
            snapshot("snap-legacy", 0),
        ];
        let trash = |id: &str| TrashEntry {
            id: id.into(),
            kind: TrashKind::Request,
            name: id.into(),
            origin: "集合".into(),
            deleted_at: "now".into(),
            deleted_at_ms: 1_700_000_000_000,
            collection_id: "col-users".into(),
            collection: None,
            folders: Vec::new(),
            requests: Vec::new(),
        };
        state.trash = vec![trash("t1"), trash("t2"), trash("t3")];

        assert_eq!(
            state.cleanup.normalized(),
            state.cleanup,
            "valid policy should be unchanged by normalization"
        );
        let report = enforce_retention(&mut state, now);
        assert_eq!(report.history_removed, 2);
        assert_eq!(report.snapshots_removed, 2);
        assert_eq!(report.trash_removed, 2);
        assert_eq!(report.total(), 6);
        assert_eq!(
            state.history.iter().map(|h| h.url.as_str()).collect::<Vec<_>>(),
            vec!["recent-3", "recent-2"]
        );
        assert_eq!(
            state.snapshots.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            vec!["snap-recent"]
        );
        assert_eq!(state.trash.len(), 1);
        assert_eq!(state.trash[0].id, "t1");

        // Without age limits, legacy timestamps are kept and only max counts apply.
        state.cleanup.history_retention_days = 0;
        state.cleanup.snapshot_retention_days = 0;
        state.history.push(history("legacy-2", 0));
        let report = enforce_retention(&mut state, now);
        assert_eq!(report.history_removed, 1);
        assert_eq!(state.history.len(), 2);
        assert_eq!(state.history[1].url, "recent-2");
        assert_eq!(report.snapshots_removed, 0);
        assert_eq!(report.trash_removed, 0);

        // Normalization clamps out-of-range policy values.
        let normalized = CleanupPolicyData {
            history_max: 0,
            snapshot_max: 999,
            trash_max: 0,
            history_retention_days: 999_999,
            snapshot_retention_days: 1,
            runner_log_max: 1,
            sync_log_max: 9,
        }
        .normalized();
        assert_eq!(normalized.history_max, 1);
        assert_eq!(normalized.snapshot_max, 100);
        assert_eq!(normalized.trash_max, 1);
        assert_eq!(normalized.history_retention_days, 3650);
        assert_eq!(normalized.runner_log_max, 20);
        assert_eq!(normalized.sync_log_max, 10);
    }

    #[test]
    fn request_draft_roundtrip_encrypts_auth_and_clears() {
        let dir = temp_dir("draft");
        let draft = RequestDraftData {
            request_id: "req-draft".into(),
            request: RequestData {
                id: "req-draft".into(),
                name: "草稿请求".into(),
                url: "https://example.com/draft".into(),
                body_text: "{\"a\":1}".into(),
                auth: AuthData {
                    kind: "bearer".into(),
                    token: "draft-secret-token".into(),
                    ..AuthData::default()
                },
                ..RequestData::default()
            },
        };
        save_draft(&dir, &draft).unwrap();
        let raw = fs::read_to_string(dir.join(DRAFT_FILE)).unwrap();
        assert!(!raw.contains("draft-secret-token"), "draft auth should be encrypted");
        assert!(raw.contains("enc:v1:"));
        assert!(raw.contains("https://example.com/draft"));
        assert_eq!(load_draft(&dir), Some(draft));

        clear_draft(&dir);
        assert!(load_draft(&dir).is_none());

        fs::write(dir.join(DRAFT_FILE), "{broken").unwrap();
        assert!(load_draft(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn favorite_flags_default_false_and_roundtrip() {
        assert!(!RequestData::default().favorite);
        assert!(!FolderData::default().favorite);
        assert!(!CollectionData::default().favorite);

        let dir = temp_dir("favorite");
        let mut state = sample_state();
        state.collections[0].favorite = true;
        state.collections[0].folders[0].favorite = true;
        state.collections[0].requests[0].favorite = true;
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert!(loaded.collections[0].favorite);
        assert!(loaded.collections[0].folders[0].favorite);
        assert!(loaded.collections[0].requests[0].favorite);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn response_view_settings_default_and_roundtrip() {
        let defaults = ResponseViewData::default();
        assert!(!defaults.wrap_lines);
        assert_eq!(defaults.font_size, 12);
        assert_eq!(defaults.indent_width, 2);
        assert_eq!(defaults.line_height_percent, 190);
        assert_eq!(defaults.font_family, "default");
        assert!(!defaults.auto_view_mode);
        assert_eq!(defaults.layout, ResponseLayout::Vertical);
        assert_eq!(defaults.vertical_split, 384);
        assert_eq!(defaults.horizontal_split, 560);

        let dir = temp_dir("response-view");
        let mut state = AppStateData::default();
        state.response_view = ResponseViewData {
            wrap_lines: true,
            font_size: 14,
            indent_width: 4,
            line_height_percent: 220,
            font_family: "jetbrains_mono".to_string(),
            auto_view_mode: true,
            layout: ResponseLayout::Horizontal,
            vertical_split: 420,
            horizontal_split: 640,
        };
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.response_view, state.response_view);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_plaintext_state_loads_and_is_reencrypted_on_save() {
        let dir = temp_dir("legacy-secret");
        fs::create_dir_all(&dir).unwrap();
        let mut state = sample_state();
        state.webdav.password = "legacy-plain-password".into();
        let legacy_json = serde_json::to_string_pretty(&state).unwrap();
        fs::write(dir.join(STATE_FILE), legacy_json).unwrap();

        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.webdav.password, "legacy-plain-password");
        save_state(&dir, &loaded).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(!raw.contains("legacy-plain-password"));
        assert!(raw.contains(secrets::ENC_PREFIX));
        let again = load_state(&dir).unwrap();
        assert_eq!(again.webdav.password, "legacy-plain-password");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn template_references_and_empty_secrets_are_not_encrypted() {
        let dir = temp_dir("tpl-secret");
        let mut state = sample_state();
        state.auth = AuthData {
            kind: "bearer".into(),
            token: "Bearer {{token}}".into(),
            ..AuthData::default()
        };
        state.webdav.password = String::new();
        state.collections[0].auth = AuthData::default();
        state.collections[0].requests[0].auth = AuthData::default();
        state.history.clear();
        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(raw.contains("\"Bearer {{token}}\""));
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.auth.token, "Bearer {{token}}");
        assert_eq!(loaded.webdav.password, "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn trash_entries_roundtrip_encrypts_credentials_and_caps_length() {
        let dir = temp_dir("trash");
        let mut state = sample_state();
        let mut trashed_request = state.collections[0].requests[0].clone();
        trashed_request.auth = AuthData {
            kind: "bearer".into(),
            token: "trash-request-token".into(),
            ..AuthData::default()
        };
        let mut trashed_collection = state.collections[0].clone();
        trashed_collection.id = "col-trashed".into();
        trashed_collection.auth = AuthData {
            kind: "bearer".into(),
            token: "trash-collection-token".into(),
            ..AuthData::default()
        };
        trashed_collection.variables.push(VariableData {
            key: "trash_col_secret".into(),
            value: "trash-collection-secret".into(),
            description: String::new(),
            secret: true,
            enabled: true,
            initial_value: None,
        });
        state.trash.push(TrashEntry {
            id: "trash-req".into(),
            kind: TrashKind::Request,
            name: trashed_request.name.clone(),
            origin: "用户服务".into(),
            deleted_at: "2026-12-27 10:00".into(),
            deleted_at_ms: 1_798_000_000_000,
            collection_id: "col-users".into(),
            collection: None,
            folders: Vec::new(),
            requests: vec![trashed_request],
        });
        state.trash.push(TrashEntry {
            id: "trash-col".into(),
            kind: TrashKind::Collection,
            name: trashed_collection.name.clone(),
            origin: String::new(),
            deleted_at: "2026-12-27 10:01".into(),
            deleted_at_ms: 1_798_000_060_000,
            collection_id: trashed_collection.id.clone(),
            collection: Some(trashed_collection),
            folders: Vec::new(),
            requests: Vec::new(),
        });

        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(!raw.contains("trash-request-token"));
        assert!(!raw.contains("trash-collection-token"));
        assert!(!raw.contains("trash-collection-secret"));
        assert!(raw.contains("\"trash_col_secret\""));
        assert!(raw.contains(secrets::ENC_PREFIX));

        let loaded = load_state(&dir).unwrap();
        let mut expected = state.clone();
        expected.schema_version = STATE_SCHEMA_VERSION;
        assert_eq!(loaded, expected);
        assert_eq!(loaded.trash.len(), 2);
        assert_eq!(loaded.trash[0].kind, TrashKind::Request);
        assert_eq!(loaded.trash[0].requests[0].auth.token, "trash-request-token");
        assert_eq!(loaded.trash[1].kind, TrashKind::Collection);
        let restored_col = loaded.trash[1].collection.as_ref().unwrap();
        assert_eq!(restored_col.auth.token, "trash-collection-token");
        assert_eq!(restored_col.id, "col-trashed");
        let _ = fs::remove_dir_all(&dir);

        // Saving trims oversized recycle bins to MAX_TRASH (newest kept at the front).
        let dir2 = temp_dir("trash-cap");
        let mut crowded = AppStateData::default();
        for i in 0..(MAX_TRASH + 5) {
            crowded.trash.push(TrashEntry {
                id: format!("t{i}"),
                ..TrashEntry::default()
            });
        }
        save_state(&dir2, &crowded).unwrap();
        let loaded = load_state(&dir2).unwrap();
        assert_eq!(loaded.trash.len(), MAX_TRASH);
        assert_eq!(loaded.trash[0].id, "t0");
        assert_eq!(loaded.trash[MAX_TRASH - 1].id, format!("t{}", MAX_TRASH - 1));
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn workspace_layout_roundtrip_and_corrupt_fallback() {
        let dir = temp_dir("layout");
        assert!(load_layout(&dir).is_none());
        let defaults = WorkspaceLayoutData::default();
        assert_eq!(defaults.sidebar_width, 286);
        assert_eq!(defaults.sidebar_tab, "collections");
        assert!(defaults.collapsed_collections.is_empty());
        assert!(defaults.collapsed_folders.is_empty());
        assert!(defaults.window.is_none());
        let window = WindowStateData {
            x: 120,
            y: 90,
            width: 1600,
            height: 1000,
            maximized: true,
        };
        assert_eq!(window.clone().normalized(), window);
        assert_eq!(
            WindowStateData {
                width: 200,
                height: 99_999,
                ..WindowStateData::default()
            }
            .normalized(),
            WindowStateData {
                width: WindowStateData::MIN_WIDTH,
                height: WindowStateData::MAX_SIZE,
                ..WindowStateData::default()
            }
        );

        let layout = WorkspaceLayoutData {
            collapsed_collections: vec!["col-users".into()],
            collapsed_folders: vec!["fld-1".into(), "fld-2".into()],
            sidebar_width: 360,
            sidebar_tab: "history".into(),
            window: Some(window),
        };
        save_layout(&dir, &layout).unwrap();
        assert!(dir.join(LAYOUT_FILE).exists());
        assert_eq!(load_layout(&dir).unwrap(), layout);

        // Corrupted layout files are ignored rather than breaking startup.
        fs::write(dir.join(LAYOUT_FILE), b"{not json").unwrap();
        assert!(load_layout(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snapshots_roundtrip_encrypt_request_auth_and_cap() {
        let dir = temp_dir("snapshots");
        let mut state = sample_state();
        let mut request = state.collections[0].requests[0].clone();
        request.name = "快照请求".into();
        request.auth = AuthData {
            kind: "bearer".into(),
            token: "snapshot-token-secret".into(),
            ..AuthData::default()
        };
        state.snapshots.push(ResponseSnapshotData {
            id: "snap-1".into(),
            saved_at_ms: 0,
            name: request.name.clone(),
            saved_at: "2026-12-27 10:00".into(),
            request: request.clone(),
            response: SnapshotResponseData {
                status: 201,
                status_text: "Created".into(),
                http_version: "HTTP/1.1".into(),
                headers: vec![(
                    "content-type".into(),
                    "application/json; charset=utf-8".into(),
                )],
                body_text: "{\"ok\":true}".into(),
                body_clipped: false,
                body_bytes_len: 11,
                wire_bytes_len: 4,
                encodings: vec!["gzip".into()],
                charset: "UTF-8".into(),
                decode_error: false,
                elapsed_ms: 12,
            },
        });
        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(dir.join(STATE_FILE)).unwrap();
        assert!(!raw.contains("snapshot-token-secret"));
        assert!(raw.contains("snap-1"));
        assert!(raw.contains("gzip"));

        let loaded = load_state(&dir).unwrap();
        let mut expected = state.clone();
        expected.schema_version = STATE_SCHEMA_VERSION;
        assert_eq!(loaded, expected);
        assert_eq!(
            loaded.snapshots[0].request.auth.token,
            "snapshot-token-secret"
        );
        assert_eq!(loaded.snapshots[0].response.status, 201);

        // Snapshots are capped on save and load (newest kept at the front).
        let dir2 = temp_dir("snapshots-cap");
        let mut crowded = AppStateData::default();
        for i in 0..(MAX_SNAPSHOTS + 4) {
            crowded.snapshots.push(ResponseSnapshotData {
                id: format!("s{i}"),
                ..ResponseSnapshotData::default()
            });
        }
        save_state(&dir2, &crowded).unwrap();
        let loaded = load_state(&dir2).unwrap();
        assert_eq!(loaded.snapshots.len(), MAX_SNAPSHOTS);
        assert_eq!(loaded.snapshots[0].id, "s0");
        assert_eq!(
            loaded.snapshots[MAX_SNAPSHOTS - 1].id,
            format!("s{}", MAX_SNAPSHOTS - 1)
        );
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn cookies_persist_only_non_session_and_encrypt_values() {
        let dir = temp_dir("cookies");
        let mut state = sample_state();
        state.cookies = vec![
            CookieData {
                name: "sid".into(),
                value: "cookie-secret".into(),
                domain: "api.example.com".into(),
                host_only: true,
                path: "/".into(),
                expires_at: Some(4_000_000_000),
                secure: true,
                http_only: true,
                same_site: Some("Lax".into()),
                created_at: 10,
            },
            CookieData {
                name: "tmp".into(),
                value: "session-secret".into(),
                domain: "api.example.com".into(),
                host_only: false,
                path: "/app".into(),
                expires_at: None,
                ..CookieData::default()
            },
        ];
        save_state(&dir, &state).unwrap();
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(
            !raw.contains("cookie-secret"),
            "persistent cookie values should be encrypted at rest"
        );
        assert!(
            !raw.contains("session-secret"),
            "session cookies must not be written to state.json"
        );
        assert!(raw.contains("enc:v1:"));
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.cookies.len(), 1);
        assert_eq!(loaded.cookies[0].name, "sid");
        assert_eq!(loaded.cookies[0].value, "cookie-secret");
        assert!(loaded.cookies[0].secure);
        assert!(loaded.cookies[0].http_only);
        assert!(loaded.cookie_jar_enabled);

        // Older state files without cookie fields default to an empty, enabled jar.
        let legacy = serde_json::json!({ "theme": "midnight", "schema_version": 1 });
        let parsed: AppStateData = serde_json::from_value(legacy).unwrap();
        assert!(parsed.cookies.is_empty());
        assert!(parsed.cookie_jar_enabled);

        // The persistent jar is capped at MAX_COOKIES.
        let mut crowded = sample_state();
        for i in 0..(MAX_COOKIES + 5) {
            crowded.cookies.push(CookieData {
                name: format!("c{i}"),
                value: "v".into(),
                domain: "a.test".into(),
                expires_at: Some(4_000_000_000),
                created_at: i as i64,
                ..CookieData::default()
            });
        }
        save_state(&dir, &crowded).unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.cookies.len(), MAX_COOKIES);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn webdav_sync_scope_defaults_and_roundtrip() {
        let defaults = WebDavData::default();
        assert!(defaults.sync_collections);
        assert!(defaults.sync_environments);
        assert!(defaults.sync_globals);
        assert!(!defaults.sync_settings);
        assert!(!defaults.sync_history);
        assert_eq!(defaults.conflict_policy, "newer");
        assert!(!defaults.allow_insecure_http);
        assert!(defaults.ca_cert_path.is_empty());
        assert!(!defaults.initial_sync_confirmed);
        // DAV-10 automatic sync defaults: off, 15 minutes, startup sync on.
        assert!(!defaults.auto_sync_enabled);
        assert_eq!(defaults.auto_sync_interval_minutes, 15);
        assert!(defaults.auto_sync_on_startup);
        assert!(!defaults.auto_sync_paused);

        // Legacy state files without the new fields keep the default scope.
        let legacy: WebDavData = serde_json::from_str(
            r#"{"base_url":"https://dav.example.com/dav/","remote_dir":"Apilogue","username":"alice","password":"pw"}"#,
        )
        .unwrap();
        assert!(legacy.sync_collections && legacy.sync_environments && legacy.sync_globals);
        assert!(!legacy.sync_settings && !legacy.sync_history);
        assert_eq!(legacy.conflict_policy, "newer");
        assert!(!legacy.allow_insecure_http);
        assert!(legacy.ca_cert_path.is_empty());
        assert!(!legacy.initial_sync_confirmed);
        assert!(!legacy.auto_sync_enabled);
        assert_eq!(legacy.auto_sync_interval_minutes, 15);
        assert!(legacy.auto_sync_on_startup);
        assert!(!legacy.auto_sync_paused);

        let custom = WebDavData {
            sync_settings: true,
            sync_history: true,
            sync_globals: false,
            conflict_policy: "local".into(),
            allow_insecure_http: true,
            ca_cert_path: "C:/certs/root-ca.pem".into(),
            initial_sync_confirmed: true,
            auto_sync_enabled: true,
            auto_sync_interval_minutes: 30,
            auto_sync_on_startup: false,
            auto_sync_paused: true,
            ..WebDavData::default()
        };
        let json = serde_json::to_string(&custom).unwrap();
        let parsed: WebDavData = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, custom);
    }

    #[test]
    fn custom_themes_default_empty_and_roundtrip_locally() {
        let dir = temp_dir("custom-themes");
        let mut state = sample_state();
        assert!(state.custom_themes.is_empty());
        state.theme = "ocean".into();
        state.custom_themes.push(CustomThemeData {
            id: "ocean".into(),
            name_zh: "海风".into(),
            name_en: "Ocean Breeze".into(),
            mode: "dark".into(),
            tokens: std::collections::BTreeMap::from([("bg".into(), "#001122".into())]),
            syntax: std::collections::BTreeMap::from([("key".into(), "#AABBCC".into())]),
        });
        save_state(&dir, &state).expect("save state");
        let loaded = load_state(&dir).expect("load state");
        assert_eq!(loaded.theme, "ocean");
        assert_eq!(loaded.custom_themes, state.custom_themes);

        // Older state files without `custom_themes` keep working (serde default).
        let legacy: AppStateData = serde_json::from_str(r#"{"theme":"warm"}"#).unwrap();
        assert!(legacy.custom_themes.is_empty());
        assert_eq!(legacy.theme, "warm");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn variable_initial_and_current_values_roundtrip_and_secret_initial_is_encrypted() {
        let dir = temp_dir("variable-initial-current");
        let mut state = sample_state();
        state.environments = vec![EnvironmentData {
            id: "dev".into(),
            name: "开发".into(),
            variables: vec![
                VariableData {
                    key: "api_key".into(),
                    value: "current-secret-value".into(),
                    initial_value: Some("initial-secret-value".into()),
                    description: String::new(),
                    secret: true,
                    enabled: true,
                },
                VariableData {
                    key: "base_url".into(),
                    value: "http://localhost:3000".into(),
                    initial_value: Some("https://api.example.com".into()),
                    description: String::new(),
                    secret: false,
                    enabled: true,
                },
            ],
        }];
        save_state(&dir, &state).expect("save state");
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(!raw.contains("current-secret-value"), "raw={raw}");
        assert!(!raw.contains("initial-secret-value"), "raw={raw}");
        assert!(raw.contains("enc:v1:"), "raw={raw}");
        let loaded = load_state(&dir).expect("load state");
        let vars = &loaded.environments[0].variables;
        assert_eq!(vars[0].value, "current-secret-value");
        assert_eq!(vars[0].initial_value.as_deref(), Some("initial-secret-value"));
        assert!(vars[0].initial() == "initial-secret-value");
        assert!(vars[0].has_local_override());
        assert_eq!(vars[1].value, "http://localhost:3000");
        assert_eq!(
            vars[1].initial_value.as_deref(),
            Some("https://api.example.com")
        );
        // Legacy row without initial_value falls back to value.
        let legacy: VariableData =
            serde_json::from_str(r#"{"key":"k","value":"v"}"#).unwrap();
        assert!(legacy.initial_value.is_none());
        assert_eq!(legacy.initial(), "v");
        assert!(!legacy.has_local_override());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_auth_roundtrips_encrypts_credentials_and_defaults_to_legacy_compat() {
        let dir = temp_dir("folder-auth");
        let mut state = sample_state();
        state.collections = vec![CollectionData {
            id: "col".into(),
            name: "集合".into(),
            folders: vec![FolderData {
                id: "fld".into(),
                name: "用户".into(),
                auth: AuthData {
                    kind: "basic".into(),
                    username: "alice".into(),
                    password: "folder-secret-pass".into(),
                    ..AuthData::default()
                },
                ..FolderData::default()
            }],
            ..CollectionData::default()
        }];
        save_state(&dir, &state).expect("save state");
        let raw = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(!raw.contains("folder-secret-pass"), "raw={raw}");
        assert!(raw.contains("enc:v1:"), "raw={raw}");
        let loaded = load_state(&dir).expect("load state");
        let auth = &loaded.collections[0].folders[0].auth;
        assert_eq!(auth.kind, "basic");
        assert_eq!(auth.username, "alice");
        assert_eq!(auth.password, "folder-secret-pass");
        // Legacy folder JSON without `auth` defaults to "no override".
        let legacy: FolderData = serde_json::from_str(r#"{"id":"f","name":"旧"}"#).unwrap();
        assert_eq!(legacy.auth.kind, "none");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_checksum_backup_and_automatic_recovery() {
        let dir = temp_dir("data09-recovery");
        let mut state = sample_state();
        state.theme = "daylight".into();
        save_state(&dir, &state).unwrap();
        // First save seeds both checksum sidecars and the backup.
        for name in [
            STATE_CHECKSUM_FILE,
            STATE_BACKUP_FILE,
            STATE_BACKUP_CHECKSUM_FILE,
        ] {
            assert!(dir.join(name).exists(), "missing {name}");
        }
        let checksum = fs::read_to_string(dir.join(STATE_CHECKSUM_FILE)).unwrap();
        assert!(checksum.starts_with(&sha256_hex_bytes(
            &fs::read(state_path(&dir)).unwrap()
        )));
        assert!(load_state(&dir).is_some());
        assert!(take_state_recovery_notice(&dir).is_none());

        // Second save rotates the previous state into state.json.bak.
        state.theme = "warm".into();
        save_state(&dir, &state).unwrap();
        let main_raw = fs::read_to_string(state_path(&dir)).unwrap();
        let backup_raw = fs::read_to_string(dir.join(STATE_BACKUP_FILE)).unwrap();
        assert!(main_raw.contains("\"warm\""));
        assert!(backup_raw.contains("\"daylight\""));

        // Valid JSON with a changed field → checksum mismatch → recover backup.
        let tampered = main_raw.replace("\"warm\"", "\"oled\"");
        assert_ne!(tampered, main_raw);
        fs::write(state_path(&dir), &tampered).unwrap();
        let recovered = load_state(&dir).expect("recover from backup");
        assert_eq!(recovered.theme, "daylight");
        let notice = take_state_recovery_notice(&dir).expect("recovery notice");
        assert!(notice.reason.contains("校验和不匹配"), "{notice:?}");
        assert_eq!(notice.restored_from, STATE_BACKUP_FILE);
        assert!(take_state_recovery_notice(&dir).is_none());
        // Main file and its checksum were restored.
        let restored_raw = fs::read_to_string(state_path(&dir)).unwrap();
        assert!(restored_raw.contains("\"daylight\""));
        assert_eq!(load_state(&dir).unwrap().theme, "daylight");

        // Invalid JSON with a matching checksum → backup recovery as well.
        fs::write(state_path(&dir), b"{ not json").unwrap();
        fs::write(
            dir.join(STATE_CHECKSUM_FILE),
            format!("{}  state.json\n", sha256_hex_bytes(b"{ not json")),
        )
        .unwrap();
        assert_eq!(load_state(&dir).unwrap().theme, "daylight");
        let notice = take_state_recovery_notice(&dir).expect("parse recovery notice");
        assert!(notice.reason.contains("解析失败"), "{notice:?}");

        // Corrupt both main and backup → None (never panic).
        fs::write(state_path(&dir), b"{ broken").unwrap();
        fs::write(dir.join(STATE_BACKUP_FILE), b"{ also broken").unwrap();
        fs::write(dir.join(STATE_BACKUP_CHECKSUM_FILE), b"deadbeef").unwrap();
        assert!(load_state(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_state_without_checksum_loads_and_gains_backup_on_save() {
        let dir = temp_dir("data09-legacy");
        fs::create_dir_all(&dir).unwrap();
        let mut state = sample_state();
        state.theme = "daylight".into();
        fs::write(state_path(&dir), serde_json::to_string_pretty(&state).unwrap()).unwrap();
        assert!(!dir.join(STATE_CHECKSUM_FILE).exists());
        let loaded = load_state(&dir).expect("legacy state without checksum");
        assert_eq!(loaded.theme, "daylight");
        save_state(&dir, &loaded).unwrap();
        assert!(dir.join(STATE_CHECKSUM_FILE).exists());
        assert!(dir.join(STATE_BACKUP_FILE).exists());
        // Corrupting the saved file now recovers automatically.
        fs::write(state_path(&dir), b"corrupt").unwrap();
        assert_eq!(load_state(&dir).unwrap().theme, "daylight");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn readonly_load_uses_backup_without_restoring_or_notice() {
        let dir = temp_dir("data09-readonly");
        let mut state = sample_state();
        state.theme = "daylight".into();
        save_state(&dir, &state).unwrap();
        save_state(&dir, &state).unwrap();
        fs::write(state_path(&dir), b"{ corrupt").unwrap();
        let loaded = load_state_readonly(&dir).expect("readonly backup fallback");
        assert_eq!(loaded.theme, "daylight");
        // Readonly load did not modify main or create a recovery notice.
        assert_eq!(fs::read(state_path(&dir)).unwrap(), b"{ corrupt");
        assert!(!dir.join(RECOVERY_NOTICE_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
