//! WebDAV sync core (MVP): connection test, upload, download and time-based
//! bidirectional sync with SHA-256 integrity checks.
//!
//! Remote layout (under `<base>/<remote_dir>/`), DAV-13 split layout:
//! ```text
//! manifest.json         # schema_version 9, layout="split", overall sha256, parts{path→sha256,size}
//! manifest.backup.json  # DAV-23 redundant manifest copy (used when manifest.json is corrupt/missing)
//! settings.json         # workspace settings block incl. saved WebSocket / SSE presets and doc comments (collections/env/globals/history cleared)
//! collections/0000-<id>.json  # one file per collection (only changed files are uploaded)
//! environments/0000-<id>.json # one file per environment
//! globals.json          # global variables
//! history.json          # optional request history (only when history sync is enabled)
//! parts/<sha256>.json   # DAV-23 content-addressed backup of every changed part for recovery
//! ```
//! Legacy monolithic layout (schema ≤ 5) with `workspace.json` + `snapshots/<sha256>.json`
//! is still readable for backwards compatibility.
//! The sync scope (DAV-04) defaults to collections, environments and globals;
//! workspace settings and history are opt-in. Theme and the WebDAV connection
//! settings are never synced.

use apilogue_storage::{
    AuthData, CollectionData, DocCommentData, EnvironmentData, FormFieldData, HistoryEntry,
    SseSavedRequestData, VariableData, WebDavData, WebSocketSavedRequestData,
};
use reqwest::blocking::Client;
use reqwest::header::CONTENT_TYPE;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;

pub const MANIFEST_FILE: &str = "manifest.json";
/// DAV-23: redundant manifest copy written before `manifest.json`; used as a
/// fallback when the primary manifest is corrupted or missing on the server.
pub const MANIFEST_BACKUP_FILE: &str = "manifest.backup.json";
/// Legacy monolithic payload file (schema ≤ 5). Split uploads (DAV-13) keep
/// individual entity files + content-addressed backups instead.
pub const DATA_FILE: &str = "workspace.json";
/// DAV-23: remote subdirectory holding content-addressed snapshot copies
/// (legacy monolithic layout).
pub const SNAPSHOT_DIR: &str = "snapshots";
/// DAV-13: remote subdirectory holding content-addressed per-part backups.
pub const PARTS_DIR: &str = "parts";
/// DAV-13: manifest `layout` value for split, incremental storage.
pub const LAYOUT_SPLIT: &str = "split";
/// DAV-17: manifest `layout` value for passphrase-encrypted remote storage.
pub const LAYOUT_ENCRYPTED: &str = "encrypted";
/// DAV-17: remote directory holding content-addressed encrypted snapshot payloads.
pub const ENCRYPTED_DIR: &str = "encrypted";
pub const SNAPSHOT_SCHEMA_VERSION: u32 = 9;
/// DAV-11: maximum deletion tombstones carried in a sync snapshot.
pub const SYNC_TOMBSTONE_LIMIT: usize = 200;

/// DAV-18: remote directory holding named version snapshots (manifest copies).
pub const VERSION_SNAPSHOT_DIR: &str = "snapshots/versions";
/// DAV-18: remote index file listing named version snapshots (newest first).
pub const VERSION_SNAPSHOT_INDEX_FILE: &str = "snapshots/versions/index.json";
/// DAV-18: maximum number of named version snapshots kept in the remote index.
pub const VERSION_SNAPSHOT_MAX: usize = 20;

/// DAV-23: remote path of the content-addressed recovery copy for `sha256`.
pub fn snapshot_object_path(sha256: &str) -> String {
    format!("{SNAPSHOT_DIR}/{sha256}.json")
}

/// DAV-23: a SHA-256 value usable as a file name / integrity comparison.
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/* ----------------------------- data ----------------------------- */

/// The synced configuration payload (workspace request + collections + environments + globals).
/// DAV-11: deletion tombstone propagated through WebDAV snapshots so local
/// deletions reach other devices (and remote deletions can be soft-deleted
/// into the local recycle bin for recovery).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SyncTombstone {
    /// Collection / folder / request id that was deleted.
    pub id: String,
    /// `collection` / `folder` / `request`.
    pub kind: String,
    pub name: String,
    /// Unix milliseconds when the deletion happened.
    pub deleted_at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SyncSnapshot {
    pub url: String,
    pub method: String,
    pub headers_text: String,
    pub body_text: String,
    /// Body kind (`none` / `raw` / `form_data` / `urlencoded` / `binary` / `graphql`; empty = legacy auto).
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
    pub active_environment: String,
    pub environments: Vec<EnvironmentData>,
    pub globals: Vec<VariableData>,
    /// Collections with their saved requests (added in schema 2).
    pub collections: Vec<CollectionData>,
    /// Script runtime constraints (SCR-16).
    pub script_timeout_ms: u64,
    pub script_memory_limit_mb: u32,
    pub scripts_enabled: bool,
    pub runner_stop_on_script_error: bool,
    /// Saved WebSocket request presets (workspace settings block, schema 8).
    pub websocket_saved: Vec<WebSocketSavedRequestData>,
    /// Saved SSE request presets (workspace settings block, schema 8).
    pub sse_saved: Vec<SseSavedRequestData>,
    /// Collection documentation review comments (workspace settings block, schema 9).
    pub doc_comments: Vec<DocCommentData>,
    /// Whether the workspace settings block above is part of this snapshot
    /// (DAV-04). Snapshots written before schema 5 always carried settings, so
    /// the default is `true`.
    pub includes_settings: bool,
    /// Request history when history sync is enabled (DAV-04); `None` when the
    /// module was not part of the snapshot (also for legacy snapshots).
    pub history: Option<Vec<HistoryEntry>>,
    /// DAV-11: deletion tombstones (derived from the local recycle bin, newest
    /// first, bounded by [`SYNC_TOMBSTONE_LIMIT`]).
    pub tombstones: Vec<SyncTombstone>,
}

impl Default for SyncSnapshot {
    fn default() -> Self {
        Self {
            url: String::new(),
            method: "GET".into(),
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
            active_environment: String::new(),
            environments: Vec::new(),
            globals: Vec::new(),
            collections: Vec::new(),
            script_timeout_ms: 5_000,
            script_memory_limit_mb: 64,
            scripts_enabled: true,
            runner_stop_on_script_error: false,
            websocket_saved: Vec::new(),
            sse_saved: Vec::new(),
            doc_comments: Vec::new(),
            includes_settings: true,
            history: None,
            tombstones: Vec::new(),
        }
    }
}

/// Which modules participate in a WebDAV sync (DAV-04). Default: collections,
/// environments and globals; workspace settings and history are opt-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncScope {
    pub collections: bool,
    pub environments: bool,
    pub globals: bool,
    /// Workspace request config, script constraints and active environment.
    pub settings: bool,
    /// Request history (may contain request snapshots with credentials).
    pub history: bool,
}

impl SyncScope {
    pub const DEFAULT: SyncScope = SyncScope {
        collections: true,
        environments: true,
        globals: true,
        settings: false,
        history: false,
    };
    pub const ALL: SyncScope = SyncScope {
        collections: true,
        environments: true,
        globals: true,
        settings: true,
        history: true,
    };

    pub fn any(&self) -> bool {
        self.collections || self.environments || self.globals || self.settings || self.history
    }

    /// Human-readable list of selected modules (used in sync logs / toasts).
    pub fn label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.collections {
            parts.push("集合");
        }
        if self.environments {
            parts.push("环境");
        }
        if self.globals {
            parts.push("全局变量");
        }
        if self.settings {
            parts.push("工作区设置");
        }
        if self.history {
            parts.push("历史记录");
        }
        if parts.is_empty() {
            "无".into()
        } else {
            parts.join(" / ")
        }
    }
}

/// Modules of a downloaded snapshot that should be applied locally (DAV-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SyncApplyPlan {
    pub collections: bool,
    pub environments: bool,
    pub globals: bool,
    pub settings: bool,
    pub history: bool,
}

impl SyncApplyPlan {
    pub fn any(&self) -> bool {
        self.collections || self.environments || self.globals || self.settings || self.history
    }

    pub fn labels(&self) -> Vec<&'static str> {
        let mut parts = Vec::new();
        if self.collections {
            parts.push("集合");
        }
        if self.environments {
            parts.push("环境");
        }
        if self.globals {
            parts.push("全局变量");
        }
        if self.settings {
            parts.push("工作区设置");
        }
        if self.history {
            parts.push("历史记录");
        }
        parts
    }
}

/// Decide which modules of a remote snapshot apply under `scope`. Empty
/// collections / environments / globals and snapshots without a settings
/// block are treated as "not included" so partial syncs never wipe or reset
/// local data owned by another module selection.
pub fn sync_apply_plan(snapshot: &SyncSnapshot, scope: SyncScope) -> SyncApplyPlan {
    SyncApplyPlan {
        // DAV-11: an empty collection list with tombstones represents deleting
        // the last collection(s) and must be applied rather than skipped.
        collections: scope.collections
            && (!snapshot.collections.is_empty() || !snapshot.tombstones.is_empty()),
        environments: scope.environments && !snapshot.environments.is_empty(),
        globals: scope.globals && !snapshot.globals.is_empty(),
        settings: scope.settings && snapshot.includes_settings,
        history: scope.history && snapshot.history.is_some(),
    }
}

/// Result summary of a sync operation (DAV-05): added / updated / removed
/// items and conflict count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncChangeSummary {
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub conflicts: usize,
}

impl SyncChangeSummary {
    pub fn is_empty(&self) -> bool {
        self.added == 0 && self.updated == 0 && self.removed == 0 && self.conflicts == 0
    }

    /// Compact Chinese summary used in sync logs and the status card.
    pub fn label(&self) -> String {
        format!(
            "新增 {} · 更新 {} · 删除 {} · 冲突 {}",
            self.added, self.updated, self.removed, self.conflicts
        )
    }
}

impl fmt::Display for SyncChangeSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

fn summarize_variable_list(
    old: &[VariableData],
    new: &[VariableData],
    summary: &mut SyncChangeSummary,
) {
    for old_var in old {
        if !new.iter().any(|v| v.key == old_var.key) {
            summary.removed += 1;
        }
    }
    for new_var in new {
        match old.iter().find(|v| v.key == new_var.key) {
            None => summary.added += 1,
            Some(old_var) if old_var != new_var => summary.updated += 1,
            _ => {}
        }
    }
}

/// Summarize what changes between two snapshots for the selected modules
/// (DAV-05). Counts requests, environments, variables, globals, history
/// entries and individual workspace settings.
pub fn summarize_snapshot_diff(
    old: &SyncSnapshot,
    new: &SyncSnapshot,
    scope: SyncScope,
) -> SyncChangeSummary {
    let mut summary = SyncChangeSummary::default();
    if scope.collections {
        for old_col in &old.collections {
            if !new.collections.iter().any(|c| c.id == old_col.id) {
                summary.removed += 1;
            }
        }
        for new_col in &new.collections {
            match old.collections.iter().find(|c| c.id == new_col.id) {
                None => summary.added += 1,
                Some(old_col) => {
                    let meta_changed = old_col.name != new_col.name
                        || old_col.description != new_col.description
                        || old_col.auth != new_col.auth
                        || old_col.pre_request_script != new_col.pre_request_script
                        || old_col.test_script != new_col.test_script
                        || old_col.favorite != new_col.favorite
                        || old_col.folders != new_col.folders;
                    if meta_changed {
                        summary.updated += 1;
                    }
                    for old_req in &old_col.requests {
                        if !new_col.requests.iter().any(|r| r.id == old_req.id) {
                            summary.removed += 1;
                        }
                    }
                    for new_req in &new_col.requests {
                        match old_col.requests.iter().find(|r| r.id == new_req.id) {
                            None => summary.added += 1,
                            Some(old_req) if old_req != new_req => summary.updated += 1,
                            _ => {}
                        }
                    }
                    summarize_variable_list(&old_col.variables, &new_col.variables, &mut summary);
                }
            }
        }
    }
    if scope.environments {
        for old_env in &old.environments {
            if !new.environments.iter().any(|e| e.id == old_env.id) {
                summary.removed += 1;
            }
        }
        for new_env in &new.environments {
            match old.environments.iter().find(|e| e.id == new_env.id) {
                None => summary.added += 1,
                Some(old_env) => {
                    if old_env.name != new_env.name {
                        summary.updated += 1;
                    }
                    summarize_variable_list(&old_env.variables, &new_env.variables, &mut summary);
                }
            }
        }
    }
    if scope.globals {
        summarize_variable_list(&old.globals, &new.globals, &mut summary);
    }
    if scope.history {
        let old_hist = old.history.as_deref().unwrap_or(&[]);
        let new_hist = new.history.as_deref().unwrap_or(&[]);
        if old.history.is_none() && new.history.is_some() {
            summary.added += new_hist.len();
        } else if old.history.is_some() && new.history.is_none() {
            summary.removed += old_hist.len();
        } else if old_hist != new_hist {
            if new_hist.len() > old_hist.len() {
                summary.added += new_hist.len() - old_hist.len();
            } else if old_hist.len() > new_hist.len() {
                summary.removed += old_hist.len() - new_hist.len();
            } else {
                summary.updated += 1;
            }
        }
    }
    if scope.settings {
        let mut changed = 0usize;
        let checks = [
            old.includes_settings != new.includes_settings,
            old.url != new.url,
            old.method != new.method,
            old.headers_text != new.headers_text,
            old.body_text != new.body_text,
            old.body_mode != new.body_mode,
            old.graphql_query != new.graphql_query,
            old.graphql_variables != new.graphql_variables,
            old.form_fields != new.form_fields,
            old.binary_path != new.binary_path,
            old.pre_request_script != new.pre_request_script,
            old.test_script != new.test_script,
            old.auth != new.auth,
            old.timeout_ms != new.timeout_ms,
            old.follow_redirects != new.follow_redirects,
            old.max_redirects != new.max_redirects,
            old.verify_tls != new.verify_tls,
            old.proxy != new.proxy,
            old.http_version != new.http_version,
            old.active_environment != new.active_environment,
            old.script_timeout_ms != new.script_timeout_ms,
            old.script_memory_limit_mb != new.script_memory_limit_mb,
            old.scripts_enabled != new.scripts_enabled,
            old.runner_stop_on_script_error != new.runner_stop_on_script_error,
            old.websocket_saved != new.websocket_saved,
            old.sse_saved != new.sse_saved,
            old.doc_comments != new.doc_comments,
        ];
        changed += checks.iter().filter(|&&c| c).count();
        summary.updated += changed;
    }
    summary
}

fn copy_settings_block(dst: &mut SyncSnapshot, src: &SyncSnapshot) {
    dst.url = src.url.clone();
    dst.method = src.method.clone();
    dst.headers_text = src.headers_text.clone();
    dst.body_text = src.body_text.clone();
    dst.body_mode = src.body_mode.clone();
    dst.graphql_query = src.graphql_query.clone();
    dst.graphql_variables = src.graphql_variables.clone();
    dst.form_fields = src.form_fields.clone();
    dst.binary_path = src.binary_path.clone();
    dst.pre_request_script = src.pre_request_script.clone();
    dst.test_script = src.test_script.clone();
    dst.auth = src.auth.clone();
    dst.timeout_ms = src.timeout_ms;
    dst.follow_redirects = src.follow_redirects;
    dst.max_redirects = src.max_redirects;
    dst.verify_tls = src.verify_tls;
    dst.proxy = src.proxy.clone();
    dst.http_version = src.http_version.clone();
    dst.active_environment = src.active_environment.clone();
    dst.script_timeout_ms = src.script_timeout_ms;
    dst.script_memory_limit_mb = src.script_memory_limit_mb;
    dst.scripts_enabled = src.scripts_enabled;
    dst.runner_stop_on_script_error = src.runner_stop_on_script_error;
    dst.websocket_saved = src.websocket_saved.clone();
    dst.sse_saved = src.sse_saved.clone();
    dst.doc_comments = src.doc_comments.clone();
    dst.includes_settings = true;
}

/// DAV-11: whether `tombstone` targets an item that currently exists in
/// `collections` (e.g. locally restored from the recycle bin after a remote
/// deletion).
pub fn tombstone_target_exists(
    collections: &[CollectionData],
    tombstone: &SyncTombstone,
) -> bool {
    match tombstone.kind.as_str() {
        "collection" => collections.iter().any(|c| c.id == tombstone.id),
        "folder" => collections
            .iter()
            .any(|c| c.folders.iter().any(|f| f.id == tombstone.id)),
        "request" => collections
            .iter()
            .any(|c| c.requests.iter().any(|r| r.id == tombstone.id)),
        _ => false,
    }
}

/// DAV-11: merge local and remote tombstones for collection sync. Local
/// tombstones always win; a remote tombstone is kept unless the local snapshot
/// contains the item again (restored / recreated locally), while stale remote
/// tombstones for items already absent remain for other devices. Deduplicated
/// by `(kind, id)` keeping the newest timestamp and capped to
/// [`SYNC_TOMBSTONE_LIMIT`] newest entries.
pub fn merge_tombstones_for_upload(
    remote: &[SyncTombstone],
    local: &[SyncTombstone],
    local_collections: &[CollectionData],
) -> Vec<SyncTombstone> {
    let mut merged: Vec<SyncTombstone> = Vec::new();
    let mut push_unique = |tombstone: SyncTombstone| {
        if tombstone.id.is_empty() || tombstone.kind.is_empty() {
            return;
        }
        if let Some(existing) = merged
            .iter_mut()
            .find(|t| t.id == tombstone.id && t.kind == tombstone.kind)
        {
            if tombstone.deleted_at_ms > existing.deleted_at_ms {
                *existing = tombstone;
            }
        } else {
            merged.push(tombstone);
        }
    };
    for tombstone in local {
        push_unique(tombstone.clone());
    }
    for tombstone in remote {
        if !tombstone_target_exists(local_collections, tombstone) {
            push_unique(tombstone.clone());
        }
    }
    merged.sort_by(|a, b| {
        b.deleted_at_ms
            .cmp(&a.deleted_at_ms)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| a.id.cmp(&b.id))
    });
    merged.truncate(SYNC_TOMBSTONE_LIMIT);
    merged
}

/// Merge the local snapshot into the existing remote snapshot according to
/// `scope` (DAV-04). Selected modules are taken from `local`; unselected
/// modules keep the remote values (or stay empty when the remote does not
/// exist yet), so partial uploads never clobber data owned by other devices.
pub fn merge_snapshot_for_upload(
    remote: Option<&SyncSnapshot>,
    local: &SyncSnapshot,
    scope: SyncScope,
) -> SyncSnapshot {
    let mut out = match remote {
        Some(remote) => remote.clone(),
        None => {
            let mut empty = SyncSnapshot::default();
            empty.includes_settings = false;
            empty
        }
    };
    if scope.collections {
        out.collections = local.collections.clone();
        out.tombstones = merge_tombstones_for_upload(
            remote.map(|r| r.tombstones.as_slice()).unwrap_or(&[]),
            &local.tombstones,
            &local.collections,
        );
    }
    if scope.environments {
        out.environments = local.environments.clone();
    }
    if scope.globals {
        out.globals = local.globals.clone();
    }
    if scope.settings {
        copy_settings_block(&mut out, local);
    }
    if scope.history {
        out.history = local.history.clone();
    }
    out
}

/// DAV-13: per-part integrity metadata stored in the manifest for split layout.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PartMeta {
    pub sha256: String,
    pub size: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub schema_version: u32,
    pub app_version: String,
    /// Unix milliseconds when the current remote snapshot was uploaded.
    pub updated_at: u64,
    pub device: String,
    /// Overall SHA-256 of the canonical full snapshot payload.
    pub sha256: String,
    pub size: usize,
    /// DAV-13: `split` for incremental entity files; empty for legacy monolith.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub layout: String,
    /// DAV-13: relative remote path → part metadata (split layout only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parts: BTreeMap<String, PartMeta>,
}

/// DAV-18: one named version snapshot of the remote configuration. The entry
/// points to a stored manifest copy; split part payloads remain available
/// through content-addressed `parts/<sha256>.json` backups.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RemoteSnapshotEntry {
    pub id: String,
    pub label: String,
    pub created_at_ms: u64,
    pub manifest_sha256: String,
    pub path: String,
    pub device: String,
    pub app_version: String,
    pub part_count: usize,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct RemoteSnapshotIndex {
    schema_version: u32,
    entries: Vec<RemoteSnapshotEntry>,
}

/// DAV-18: result of rolling the remote configuration back to a named snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteRollbackReport {
    pub target: RemoteSnapshotEntry,
    pub replaced_manifest: Option<Manifest>,
    /// Snapshot automatically created for the pre-rollback remote version.
    pub backup_snapshot: Option<RemoteSnapshotEntry>,
    pub manifest: Manifest,
    /// Snapshot payload of the rolled-back state (also downloadable to local).
    pub snapshot_data: SyncSnapshot,
    /// New snapshot entry recorded for the rolled-back state.
    pub snapshot: RemoteSnapshotEntry,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub status: u16,
    /// Whether the remote directory already exists.
    pub exists: bool,
    /// `Server` response header (server type / software), if reported.
    pub server: Option<String>,
    /// WebDAV compliance classes from the `DAV` header (`1`, `2`, `3`,
    /// `access-control`, ...). Class 2 means locking support.
    pub dav_classes: Vec<String>,
    /// Methods advertised by `OPTIONS` (`Allow` header), uppercased.
    pub allow_methods: Vec<String>,
    /// Whether an `ETag` header was observed on the PROPFIND/OPTIONS response.
    pub etag: bool,
}

impl ConnectionInfo {
    /// WebDAV class 2 compliance implies LOCK / UNLOCK support.
    pub fn supports_locking(&self) -> bool {
        self.dav_classes.iter().any(|class| class == "2")
    }

    /// Whether the server's `Allow` header advertises `method` (uppercase).
    pub fn supports_method(&self, method: &str) -> bool {
        self.allow_methods
            .iter()
            .any(|m| m.eq_ignore_ascii_case(method))
    }

    /// Compact human-readable capability summary (DAV-02) for logs and the
    /// WebDAV capabilities card.
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some(server) = &self.server {
            parts.push(format!("服务器 {server}"));
        }
        parts.push(format!(
            "DAV {}",
            if self.dav_classes.is_empty() {
                "未声明".to_string()
            } else {
                self.dav_classes.join(" / ")
            }
        ));
        if !self.allow_methods.is_empty() {
            parts.push(format!("允许方法 {}", self.allow_methods.join(", ")));
        }
        parts.push(format!(
            "锁定 {}",
            if self.supports_locking() {
                "支持"
            } else {
                "未声明"
            }
        ));
        parts.push(format!(
            "ETag {}",
            if self.etag { "已观测" } else { "未声明" }
        ));
        parts.join(" · ")
    }
}

/// DAV-23: describes whether the remote payload had to be recovered from the
/// redundant copies during the last fetch. `is_intact()` is true when the
/// primary `manifest.json` and `workspace.json` both passed verification.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IntegrityReport {
    /// Manifest was read from `manifest.backup.json` because `manifest.json`
    /// was missing or corrupt.
    pub manifest_recovered: bool,
    /// Payload was read from the redundant copy because the primary payload
    /// file (or a split part) was missing, corrupt or failed its SHA-256 check.
    pub snapshot_recovered: bool,
    /// Verified SHA-256 of the snapshot that was used.
    pub sha256: String,
    /// DAV-13: split part paths that were recovered from `parts/<sha256>.json`.
    pub recovered_parts: Vec<String>,
}

impl IntegrityReport {
    pub fn is_intact(&self) -> bool {
        !self.manifest_recovered && !self.snapshot_recovered
    }

    /// Whether any redundant copy was needed to produce this bundle.
    pub fn was_recovered(&self) -> bool {
        !self.is_intact()
    }

    /// Human-readable summary (Chinese) for logs / audit entries.
    pub fn summary(&self) -> String {
        if self.is_intact() {
            return format!("完整性校验通过（SHA-256 {}…）", self.hash_short());
        }
        let mut parts: Vec<String> = Vec::new();
        if self.manifest_recovered {
            parts.push("manifest.json 损坏或缺失，已从 manifest.backup.json 恢复".to_string());
        }
        if !self.recovered_parts.is_empty() {
            let keys: Vec<&str> = self
                .recovered_parts
                .iter()
                .take(3)
                .map(|s| s.as_str())
                .collect();
            let suffix = if self.recovered_parts.len() > 3 { " 等" } else { "" };
            parts.push(format!(
                "分片文件 {}{suffix} 损坏或缺失，已从内容寻址备份 parts/<hash>.json 恢复",
                keys.join("、")
            ));
        } else if self.snapshot_recovered {
            parts.push("workspace.json 损坏或缺失，已从快照副本 snapshots/<hash>.json 恢复".to_string());
        }
        format!(
            "完整性恢复：{} · 已重新校验 SHA-256 {}…，本地数据未受影响",
            parts.join("；"),
            self.hash_short()
        )
    }

    fn hash_short(&self) -> String {
        self.sha256.chars().take(12).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteBundle {
    pub manifest: Manifest,
    pub snapshot: SyncSnapshot,
    /// DAV-23 integrity / recovery details for this fetch.
    pub integrity: IntegrityReport,
    /// DAV-14: `ETag` of `manifest.json` observed while fetching; used as
    /// `If-Match` precondition on the next manifest upload. `None` when the
    /// server did not return an ETag (or the remote was empty).
    pub manifest_etag: Option<String>,
}

/// DAV-14 / DAV-15: optimistic concurrency precondition for the manifest PUT.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManifestPrecondition<'a> {
    /// No precondition (server gave no ETag; degrade to hash-only checks).
    None,
    /// `If-Match: <etag>` — fail with 412 when another device changed the
    /// manifest since it was fetched.
    IfMatch(&'a str),
    /// `If-None-Match: *` — fail with 412 when another device created a
    /// manifest after an empty-remote fetch.
    IfNoneMatch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncOutcome {
    UpToDate(Manifest),
    Uploaded(Manifest),
    Downloaded(SyncSnapshot),
    /// Both sides changed and `ConflictPolicy::KeepBoth` is active: the local
    /// side was left untouched and the remote snapshot is returned so the app
    /// can save it as a conflict copy before the user picks a direction (DAV-09).
    ConflictKept(SyncSnapshot),
}

/// How bidirectional sync resolves divergent local and remote snapshots
/// (DAV-09). `KeepNewer` keeps the legacy time-based winner rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    KeepNewer,
    LocalPriority,
    RemotePriority,
    KeepBoth,
}

impl ConflictPolicy {
    pub const ALL: [ConflictPolicy; 4] = [
        ConflictPolicy::KeepNewer,
        ConflictPolicy::LocalPriority,
        ConflictPolicy::RemotePriority,
        ConflictPolicy::KeepBoth,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ConflictPolicy::KeepNewer => "newer",
            ConflictPolicy::LocalPriority => "local",
            ConflictPolicy::RemotePriority => "remote",
            ConflictPolicy::KeepBoth => "both",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConflictPolicy::KeepNewer => "保留较新版本",
            ConflictPolicy::LocalPriority => "本地优先",
            ConflictPolicy::RemotePriority => "远端优先",
            ConflictPolicy::KeepBoth => "保留双方副本",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ConflictPolicy::KeepNewer => {
                "按 state.json 修改时间与远端 updated_at 比较，较新一方生效；时间相同且内容不同时报冲突并提示手动选择方向。"
            }
            ConflictPolicy::LocalPriority => {
                "内容不同时始终上传本地版本覆盖远端（仅上传 / 仅下载不受影响）。"
            }
            ConflictPolicy::RemotePriority => {
                "内容不同时始终下载远端版本覆盖本地（仅上传 / 仅下载不受影响）。"
            }
            ConflictPolicy::KeepBoth => {
                "内容不同时不覆盖本地也不上传：远端快照另存为本地冲突副本文件，稍后可手动选择「仅上传」或「仅下载」。"
            }
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "local" => ConflictPolicy::LocalPriority,
            "remote" => ConflictPolicy::RemotePriority,
            "both" => ConflictPolicy::KeepBoth,
            _ => ConflictPolicy::KeepNewer,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    Config(String),
    Transport(String),
    Auth,
    Status { action: &'static str, status: u16 },
    InvalidManifest(String),
    Checksum,
    /// DAV-23: remote files failed integrity checks and recovery copies were
    /// unavailable or corrupt; local data must be kept untouched.
    Integrity(String),
    /// DAV-14: HTTP 412 Precondition Failed — another device updated the remote
    /// manifest after we fetched it; abort without overwriting their data.
    PreconditionFailed,
    /// DAV-15: HTTP 423 Locked — another client holds a WebDAV lock.
    Locked,
    /// DAV-17: end-to-end encryption / decryption error (missing password,
    /// wrong passphrase, unsupported encrypted remote layout, etc.).
    Crypto(String),
    NoRemoteData,
    Conflict,
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::Config(d) => write!(f, "WebDAV 配置错误：{d}"),
            SyncError::Transport(d) => write!(f, "网络请求失败：{d}"),
            SyncError::Auth => write!(f, "认证失败（401/403）：请检查用户名与密码 / 应用专用密码"),
            SyncError::Status { action, status } => {
                write!(f, "{action}失败：服务器返回 HTTP {status}")
            }
            SyncError::InvalidManifest(d) => write!(f, "远端数据格式无效：{d}"),
            SyncError::Checksum => write!(f, "远端数据校验失败：SHA-256 与 manifest 不一致"),
            SyncError::Integrity(d) => write!(f, "数据完整性保护：{d}"),
            SyncError::PreconditionFailed => write!(
                f,
                "远端已被其他设备更新（HTTP 412 前置条件失败）：已放弃覆盖以避免覆盖他人修改，请重新同步合并后再试；本地数据未变"
            ),
            SyncError::Locked => write!(
                f,
                "远端资源已被其他客户端锁定（HTTP 423）：请稍后重试或确认其他设备未在同步"
            ),
            SyncError::Crypto(d) => write!(f, "端到端加密错误：{d}"),
            SyncError::NoRemoteData => write!(f, "远端还没有同步数据，请先上传到远端"),
            SyncError::Conflict => write!(
                f,
                "本地与远端同时有修改且时间相同，无法自动判断；请选择仅上传或仅下载"
            ),
        }
    }
}

impl std::error::Error for SyncError {}

/* ----------------------------- helpers ----------------------------- */

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Unix milliseconds of a local file's modification time (0 when unavailable).
pub fn file_modified_millis(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown".to_string())
}

fn header_text(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)?
        .to_str()
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Parse a `DAV` header such as `1, 2` or `1 2 access-control` into unique
/// lowercase compliance classes (DAV-02).
fn parse_dav_header(value: Option<&reqwest::header::HeaderValue>) -> Vec<String> {
    let Some(raw) = value.and_then(|v| v.to_str().ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for token in raw
        .split([',', ' ', '\t'])
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let token = token.to_ascii_lowercase();
        if !out.contains(&token) {
            out.push(token);
        }
    }
    out
}

/// Parse an `Allow` header into unique uppercase HTTP method names.
fn parse_allow_header(value: Option<&reqwest::header::HeaderValue>) -> Vec<String> {
    let Some(raw) = value.and_then(|v| v.to_str().ok()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for token in raw.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        let token = token.to_ascii_uppercase();
        if !out.contains(&token) {
            out.push(token);
        }
    }
    out
}

fn map_transport(e: reqwest::Error) -> SyncError {
    if e.is_timeout() {
        SyncError::Transport(format!("请求超时：{e}"))
    } else {
        SyncError::Transport(e.to_string())
    }
}

/// Parse a `Retry-After` header expressed as delay-seconds (DAV-22). HTTP-date
/// values are not evaluated and fall back to the exponential backoff.
fn retry_after_ms(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get("retry-after")?.to_str().ok()?.trim();
    raw.parse::<u64>().ok().map(|secs| secs.saturating_mul(1000))
}

fn snapshot_bytes(snapshot: &SyncSnapshot) -> Result<Vec<u8>, SyncError> {
    serde_json::to_vec_pretty(snapshot)
        .map_err(|e| SyncError::InvalidManifest(format!("无法序列化本地数据：{e}")))
}

/* ----------------------------- client ----------------------------- */

/// Parse one or more PEM `CERTIFICATE` blocks from `pem_bytes` and convert
/// them into reqwest root certificates (DAV-16).
fn load_ca_certificates(pem_bytes: &[u8]) -> Result<Vec<reqwest::Certificate>, SyncError> {
    let text = std::str::from_utf8(pem_bytes)
        .map_err(|_| SyncError::Config("自签 CA 证书文件不是有效的 PEM 文本".into()))?;
    let mut certs = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if current.is_empty() {
            if trimmed.starts_with("-----BEGIN CERTIFICATE-----") {
                current.push_str(trimmed);
                current.push('\n');
            }
            continue;
        }
        current.push_str(trimmed);
        current.push('\n');
        if trimmed.starts_with("-----END CERTIFICATE-----") {
            let cert = reqwest::Certificate::from_pem(current.as_bytes())
                .map_err(|e| SyncError::Config(format!("自签 CA 证书解析失败：{e}")))?;
            certs.push(cert);
            current.clear();
        }
    }
    if !current.is_empty() {
        return Err(SyncError::Config(
            "自签 CA 证书不完整（缺少 END CERTIFICATE）".into(),
        ));
    }
    if certs.is_empty() {
        return Err(SyncError::Config(
            "自签 CA 证书文件未包含有效的 CERTIFICATE 块（仅支持 PEM）".into(),
        ));
    }
    Ok(certs)
}

/// SEC-10: proxy override reused from the global network settings / PAC.
/// `Default` lets reqwest use the system / environment proxy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebDavProxyConfig {
    pub direct: bool,
    pub proxy: Option<String>,
}

pub struct WebDavClient {
    client: Client,
    base: Url,
    dir_segments: Vec<String>,
    auth: Option<(String, String)>,
}

impl WebDavClient {
    pub fn new(cfg: &WebDavData) -> Result<Self, SyncError> {
        Self::new_with_proxy(cfg, WebDavProxyConfig::default())
    }

    pub fn new_with_proxy(
        cfg: &WebDavData,
        proxy_cfg: WebDavProxyConfig,
    ) -> Result<Self, SyncError> {
        let raw = cfg.base_url.trim();
        if raw.is_empty() {
            return Err(SyncError::Config("请填写 WebDAV 服务器地址".into()));
        }
        let mut base = Url::parse(raw)
            .map_err(|e| SyncError::Config(format!("服务器地址无效：{e}")))?;
        if base.scheme() != "http" && base.scheme() != "https" {
            return Err(SyncError::Config("服务器地址必须以 http:// 或 https:// 开头".into()));
        }
        if base.scheme() == "http" && !cfg.allow_insecure_http {
            return Err(SyncError::Config(
                "服务器地址必须使用 HTTPS（默认拒绝 HTTP 明文传输凭据）；如确需 HTTP，请在连接配置中显式勾选「允许非 HTTPS（不推荐）」".into(),
            ));
        }
        base.set_query(None);
        base.set_fragment(None);
        if !base.path().ends_with('/') {
            let p = format!("{}/", base.path());
            base.set_path(&p);
        }
        if cfg.remote_dir.chars().any(|c| c == '\\' || c.is_control()) {
            return Err(SyncError::Config(
                "远程目录不能包含反斜杠或控制字符".into(),
            ));
        }
        let dir_segments: Vec<String> = cfg
            .remote_dir
            .trim()
            .trim_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
        if dir_segments.iter().any(|s| s == "." || s == "..") {
            return Err(SyncError::Config("远程目录不能包含 . 或 ..".into()));
        }
        let mut builder = Client::builder()
            .redirect(reqwest::redirect::Policy::limited(5))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")));
        let ca_path = cfg.ca_cert_path.trim();
        if !ca_path.is_empty() {
            let pem = std::fs::read(ca_path).map_err(|e| {
                SyncError::Config(format!("无法读取自签 CA 证书「{ca_path}」：{e}"))
            })?;
            for cert in load_ca_certificates(&pem)? {
                builder = builder.add_root_certificate(cert);
            }
        }
        // SEC-10: WebDAV reuses the global proxy / PAC resolution.
        if proxy_cfg.direct {
            builder = builder.no_proxy();
        } else if let Some(raw) = proxy_cfg
            .proxy
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            let proxy = apilogue_http::reqwest_proxy_from_url(raw)
                .map_err(SyncError::Config)?;
            builder = builder.no_proxy().proxy(proxy);
        }
        let client = builder.build().map_err(map_transport)?;
        let auth = if cfg.username.trim().is_empty() {
            None
        } else {
            Some((cfg.username.clone(), cfg.password.clone()))
        };
        Ok(Self {
            client,
            base,
            dir_segments,
            auth,
        })
    }

    /// URL for `<base>/<remote_dir>/<rel...>`; `collection=true` appends a
    /// trailing slash (needed for PROPFIND/MKCOL).
    fn url_for(&self, rel: &[&str], collection: bool) -> Result<Url, SyncError> {
        let mut url = self.base.clone();
        {
            let mut segs = url
                .path_segments_mut()
                .map_err(|_| SyncError::Config("服务器地址不能作为 WebDAV 基础路径".into()))?;
            segs.pop_if_empty();
            for s in &self.dir_segments {
                segs.push(s);
            }
            for r in rel {
                if !r.is_empty() {
                    for part in r.split('/') {
                        if part == "." || part == ".." {
                            return Err(SyncError::Config("同步文件路径无效".into()));
                        }
                        segs.push(part);
                    }
                }
            }
            if collection {
                segs.push("");
            }
        }
        Ok(url)
    }

    fn request(&self, method: Method, url: Url) -> reqwest::blocking::RequestBuilder {
        let rb = self.client.request(method, url);
        match &self.auth {
            Some((user, pass)) => rb.basic_auth(user, Some(pass)),
            None => rb,
        }
    }

    /// Send a request, retrying HTTP 429 / 503 up to two extra times. Honors
    /// `Retry-After` seconds when present (capped at 30s), otherwise backs off
    /// exponentially (500ms, 1s). Applied to every WebDAV operation so
    /// rate-limited servers (e.g. Nutstore frequency limits) recover
    /// transparently (DAV-22).
    fn send_with_retry(
        &self,
        builder: reqwest::blocking::RequestBuilder,
    ) -> Result<reqwest::blocking::Response, SyncError> {
        const MAX_ATTEMPTS: u32 = 3;
        const MAX_WAIT_MS: u64 = 30_000;
        let mut builder = builder;
        for attempt in 1..=MAX_ATTEMPTS {
            let retry_builder = if attempt < MAX_ATTEMPTS {
                builder.try_clone()
            } else {
                None
            };
            let resp = builder.send().map_err(map_transport)?;
            let status = resp.status().as_u16();
            if (status == 429 || status == 503) && attempt < MAX_ATTEMPTS {
                if let Some(next) = retry_builder {
                    let wait_ms = retry_after_ms(resp.headers())
                        .unwrap_or_else(|| 500u64 << (attempt - 1))
                        .min(MAX_WAIT_MS);
                    drop(resp);
                    if wait_ms > 0 {
                        std::thread::sleep(Duration::from_millis(wait_ms));
                    }
                    builder = next;
                    continue;
                }
            }
            return Ok(resp);
        }
        unreachable!("retry loop always returns")
    }

    /// Probe `<remote_dir>/` with PROPFIND Depth: 0.
    /// 200/207 → directory exists (then an OPTIONS probe reads server type,
    /// DAV compliance classes, allowed methods and ETag support — DAV-02);
    /// 404 → server reachable but directory missing; 401/403 → auth failure.
    pub fn test_connection(&self) -> Result<ConnectionInfo, SyncError> {
        let url = self.url_for(&[], true)?;
        let method = Method::from_bytes(b"PROPFIND")
            .map_err(|e| SyncError::Config(format!("无法构造 PROPFIND：{e}")))?;
        let body = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/></d:prop></d:propfind>"#;
        let resp = self.send_with_retry(
            self.request(method, url.clone())
                .header("Depth", "0")
                .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                .body(body),
        )?;
        let status = resp.status().as_u16();
        let mut info = ConnectionInfo {
            status,
            exists: matches!(status, 200 | 207),
            server: header_text(resp.headers(), "server"),
            dav_classes: parse_dav_header(resp.headers().get("dav")),
            allow_methods: Vec::new(),
            etag: resp.headers().contains_key("etag"),
        };
        match status {
            200 | 207 => {
                // Many servers only advertise DAV classes / Allow on OPTIONS;
                // failures there never fail the connection test itself.
                if let Ok(options) = self.send_with_retry(self.request(Method::OPTIONS, url)) {
                    if (200..300).contains(&options.status().as_u16()) {
                        if info.server.is_none() {
                            info.server = header_text(options.headers(), "server");
                        }
                        for class in parse_dav_header(options.headers().get("dav")) {
                            if !info.dav_classes.contains(&class) {
                                info.dav_classes.push(class);
                            }
                        }
                        info.allow_methods = parse_allow_header(options.headers().get("allow"));
                        info.etag = info.etag || options.headers().contains_key("etag");
                    }
                }
                Ok(info)
            }
            404 => Ok(info),
            401 | 403 => Err(SyncError::Auth),
            other => Err(SyncError::Status {
                action: "测试连接",
                status: other,
            }),
        }
    }

    /// Create every missing directory level under the base URL (MKCOL).
    pub fn ensure_remote_dir(&self) -> Result<(), SyncError> {
        for depth in 1..=self.dir_segments.len() {
            let url = {
                let mut url = self.base.clone();
                {
                    let mut segs = url.path_segments_mut().map_err(|_| {
                        SyncError::Config("服务器地址不能作为 WebDAV 基础路径".into())
                    })?;
                    segs.pop_if_empty();
                    for s in &self.dir_segments[..depth] {
                        segs.push(s);
                    }
                    segs.push("");
                }
                url
            };
            let resp = self.send_with_retry(
                self.request(
                    Method::from_bytes(b"MKCOL")
                        .map_err(|e| SyncError::Config(e.to_string()))?,
                    url,
                ),
            )?;
            match resp.status().as_u16() {
                200 | 201 | 204 | 405 => {}
                401 | 403 => return Err(SyncError::Auth),
                other => {
                    return Err(SyncError::Status {
                        action: "创建远端目录",
                        status: other,
                    })
                }
            }
        }
        Ok(())
    }

    /// DAV-23: ensure a subdirectory under `<remote_dir>/` exists (MKCOL).
    fn ensure_subdir(&self, name: &str) -> Result<(), SyncError> {
        let url = self.url_for(&[name], true)?;
        let resp = self.send_with_retry(
            self.request(
                Method::from_bytes(b"MKCOL")
                    .map_err(|e| SyncError::Config(e.to_string()))?,
                url,
            ),
        )?;
        match resp.status().as_u16() {
            200 | 201 | 204 | 405 => Ok(()),
            401 | 403 => Err(SyncError::Auth),
            other => Err(SyncError::Status {
                action: "创建远端目录",
                status: other,
            }),
        }
    }

    fn put_with_headers(
        &self,
        name: &str,
        bytes: &[u8],
        if_match: Option<&str>,
        if_none_match_star: bool,
        lock_token: Option<&str>,
    ) -> Result<(), SyncError> {
        let url = self.url_for(&[name], false)?;
        let mut req = self
            .request(Method::PUT, url)
            .header(CONTENT_TYPE, "application/json; charset=utf-8")
            .body(bytes.to_vec());
        if let Some(etag) = if_match {
            req = req.header("If-Match", etag);
        }
        if if_none_match_star {
            req = req.header("If-None-Match", "*");
        }
        if let Some(token) = lock_token {
            req = req.header("If", format!("(<{token}>)"));
        }
        let resp = self.send_with_retry(req)?;
        match resp.status().as_u16() {
            200 | 201 | 204 => Ok(()),
            412 => Err(SyncError::PreconditionFailed),
            423 => Err(SyncError::Locked),
            401 | 403 => Err(SyncError::Auth),
            other => Err(SyncError::Status {
                action: "上传文件",
                status: other,
            }),
        }
    }

    fn put(&self, name: &str, bytes: &[u8]) -> Result<(), SyncError> {
        self.put_with_headers(name, bytes, None, false, None)
    }

    fn get_with_etag(&self, name: &str) -> Result<Option<(Vec<u8>, Option<String>)>, SyncError> {
        let url = self.url_for(&[name], false)?;
        let resp = self.send_with_retry(self.request(Method::GET, url))?;
        match resp.status().as_u16() {
            200 => {
                let etag = resp
                    .headers()
                    .get("etag")
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .map(str::to_string);
                resp.bytes()
                    .map(|b| Some((b.to_vec(), etag)))
                    .map_err(map_transport)
            }
            404 => Ok(None),
            401 | 403 => Err(SyncError::Auth),
            other => Err(SyncError::Status {
                action: "下载文件",
                status: other,
            }),
        }
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, SyncError> {
        Ok(self
            .get_with_etag(name)?
            .map(|(bytes, _etag)| bytes))
    }

    /// DAV-15: try to acquire an exclusive write lock on `manifest.json`.
    /// Returns `Ok(Some(token))` when the server supports locking, `Ok(None)`
    /// when locking is unsupported / refused (callers degrade to ETag
    /// preconditions), and `Err(SyncError::Locked)` when another client holds
    /// the lock.
    fn acquire_manifest_lock(&self) -> Result<Option<String>, SyncError> {
        let url = self.url_for(&[MANIFEST_FILE], false)?;
        let method = Method::from_bytes(b"LOCK")
            .map_err(|e| SyncError::Config(format!("无法构造 LOCK：{e}")))?;
        let body = r#"<?xml version="1.0" encoding="utf-8"?><d:lockinfo xmlns:d="DAV:"><d:lockscope><d:exclusive/></d:lockscope><d:locktype><d:write/></d:locktype><d:owner><d:href>apilogue</d:href></d:owner></d:lockinfo>"#;
        let resp = self.send_with_retry(
            self.request(method, url)
                .header(CONTENT_TYPE, "application/xml; charset=utf-8")
                .header("Timeout", "Second-60")
                .body(body),
        )?;
        match resp.status().as_u16() {
            200 | 201 => {
                let token = resp
                    .headers()
                    .get("lock-token")
                    .and_then(|v| v.to_str().ok())
                    .map(|raw| {
                        raw.trim()
                            .trim_start_matches('<')
                            .trim_end_matches('>')
                            .to_string()
                    })
                    .filter(|token| !token.is_empty());
                Ok(token)
            }
            // Locking unsupported, forbidden or rejected → degrade to ETag.
            400 | 403 | 405 | 409 | 501 => Ok(None),
            423 => Err(SyncError::Locked),
            401 => Err(SyncError::Auth),
            other => Err(SyncError::Status {
                action: "锁定远端清单",
                status: other,
            }),
        }
    }

    fn release_manifest_lock(&self, token: &str) {
        let Ok(url) = self.url_for(&[MANIFEST_FILE], false) else {
            return;
        };
        let Ok(method) = Method::from_bytes(b"UNLOCK") else {
            return;
        };
        let _ = self.send_with_retry(
            self.request(method, url).header("Lock-Token", format!("<{token}>")),
        );
    }
}

/* ----------------------------- operations ----------------------------- */

/// DAV-13: result of an upload — which part files were actually transferred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UploadReport {
    pub manifest: Manifest,
    /// Remote part paths written during this upload (changed parts only).
    pub uploaded: Vec<String>,
    /// Unchanged parts reused from the previous split manifest.
    pub reused: usize,
}

fn part_safe_id(id: &str) -> String {
    let mut out = String::new();
    for ch in id.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('.').trim_matches('_');
    if trimmed.is_empty() {
        "item".to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}

/// DAV-13: split a snapshot into independently uploadable parts. The order of
/// collections / environments is preserved through zero-padded key prefixes.
fn split_snapshot_parts(snapshot: &SyncSnapshot) -> Result<BTreeMap<String, Vec<u8>>, SyncError> {
    let mut parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut settings = snapshot.clone();
    settings.collections.clear();
    settings.environments.clear();
    settings.globals.clear();
    settings.history = None;
    let to_bytes = |value: &serde_json::Value| -> Result<Vec<u8>, SyncError> {
        serde_json::to_vec_pretty(value)
            .map_err(|e| SyncError::InvalidManifest(format!("序列化分片失败：{e}")))
    };
    let settings_value = serde_json::to_value(&settings)
        .map_err(|e| SyncError::InvalidManifest(format!("序列化 settings 分片失败：{e}")))?;
    parts.insert("settings.json".into(), to_bytes(&settings_value)?);
    parts.insert(
        "globals.json".into(),
        serde_json::to_vec_pretty(&snapshot.globals)
            .map_err(|e| SyncError::InvalidManifest(format!("序列化 globals 分片失败：{e}")))?,
    );
    if let Some(history) = &snapshot.history {
        parts.insert(
            "history.json".into(),
            serde_json::to_vec_pretty(history)
                .map_err(|e| SyncError::InvalidManifest(format!("序列化 history 分片失败：{e}")))?,
        );
    }
    for (index, collection) in snapshot.collections.iter().enumerate() {
        let key = format!(
            "collections/{index:04}-{}.json",
            part_safe_id(&collection.id)
        );
        parts.insert(
            key,
            serde_json::to_vec_pretty(collection).map_err(|e| {
                SyncError::InvalidManifest(format!("序列化集合分片失败：{e}"))
            })?,
        );
    }
    for (index, env) in snapshot.environments.iter().enumerate() {
        let key = format!("environments/{index:04}-{}.json", part_safe_id(&env.id));
        parts.insert(
            key,
            serde_json::to_vec_pretty(env)
                .map_err(|e| SyncError::InvalidManifest(format!("序列化环境分片失败：{e}")))?,
        );
    }
    Ok(parts)
}

/// Upload the local snapshot using DAV-13 split storage. When `previous` is a
/// split manifest, unchanged part files are skipped (only changed parts, their
/// content-addressed backups and the manifest are uploaded). DAV-23 recovery
/// copies (`parts/<sha256>.json` + `manifest.backup.json`) are written before
/// the primary manifest, which remains the commit point.
/// Prepare a split upload: compute parts, upload content-addressed backups of
/// changed parts (`parts/<sha256>.json`) and build the manifest. Friendly part
/// files are returned as `pending` so callers can write them only after the
/// manifest commit succeeds (a 412 / 423 must leave the previous snapshot's
/// friendly part files untouched).
fn upload_prepare(
    client: &WebDavClient,
    snapshot: &SyncSnapshot,
    previous: Option<&Manifest>,
) -> Result<(Manifest, Vec<u8>, Vec<String>, usize, Vec<(String, Vec<u8>)>), SyncError> {
    client.ensure_remote_dir()?;
    let full_bytes = snapshot_bytes(snapshot)?;
    let part_bytes = split_snapshot_parts(snapshot)?;
    let prev_split = previous.filter(|m| m.layout == LAYOUT_SPLIT);
    let prev_parts = prev_split.map(|m| &m.parts);

    let mut parts_meta: BTreeMap<String, PartMeta> = BTreeMap::new();
    let mut uploaded: Vec<String> = Vec::new();
    let mut pending: Vec<(String, Vec<u8>)> = Vec::new();
    let mut reused = 0usize;
    let mut ensured_parts_dir = false;
    for (key, bytes) in &part_bytes {
        let sha = sha256_hex(bytes);
        let meta = PartMeta {
            sha256: sha.clone(),
            size: bytes.len(),
        };
        let unchanged = prev_parts
            .and_then(|parts| parts.get(key))
            .map(|old| old.sha256 == sha)
            .unwrap_or(false);
        parts_meta.insert(key.clone(), meta);
        if unchanged {
            reused += 1;
            continue;
        }
        if !ensured_parts_dir {
            client.ensure_subdir(PARTS_DIR)?;
            ensured_parts_dir = true;
        }
        let backup_path = format!("{PARTS_DIR}/{sha}.json");
        let backup_exists = prev_parts
            .map(|parts| parts.values().any(|m| m.sha256 == sha))
            .unwrap_or(false);
        if !backup_exists {
            client.put(&backup_path, bytes)?;
        }
        uploaded.push(key.clone());
        pending.push((key.clone(), bytes.clone()));
    }

    let manifest = Manifest {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        updated_at: now_millis(),
        device: device_name(),
        sha256: sha256_hex(&full_bytes),
        size: full_bytes.len(),
        layout: LAYOUT_SPLIT.to_string(),
        parts: parts_meta,
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| SyncError::InvalidManifest(e.to_string()))?;
    Ok((manifest, manifest_bytes, uploaded, reused, pending))
}

/// Write friendly part files (`collections/…`, `environments/…`, `settings.json` …).
fn commit_friendly_parts(
    client: &WebDavClient,
    pending: &[(String, Vec<u8>)],
) -> Result<(), SyncError> {
    let mut ensured_collections_dir = false;
    let mut ensured_environments_dir = false;
    for (key, bytes) in pending {
        if key.starts_with("collections/") && !ensured_collections_dir {
            client.ensure_subdir("collections")?;
            ensured_collections_dir = true;
        }
        if key.starts_with("environments/") && !ensured_environments_dir {
            client.ensure_subdir("environments")?;
            ensured_environments_dir = true;
        }
        client.put(key, bytes)?;
    }
    Ok(())
}

/// Upload using DAV-13 split storage without conditional headers (used by
/// legacy callers and tests; primary manifest is written before its backup).
pub fn upload_tracked(
    client: &WebDavClient,
    snapshot: &SyncSnapshot,
    previous: Option<&Manifest>,
) -> Result<UploadReport, SyncError> {
    let (manifest, manifest_bytes, uploaded, reused, pending) =
        upload_prepare(client, snapshot, previous)?;
    commit_friendly_parts(client, &pending)?;
    client.put(MANIFEST_FILE, &manifest_bytes)?;
    client.put(MANIFEST_BACKUP_FILE, &manifest_bytes)?;
    Ok(UploadReport {
        manifest,
        uploaded,
        reused,
    })
}

/// DAV-14 / DAV-15: upload with optimistic concurrency and lock protection.
/// Tries to acquire an exclusive WebDAV lock on `manifest.json`; servers that
/// do not support locking are handled transparently (degrade to the ETag /
/// `If-Match` / `If-None-Match` precondition). A 412 response aborts without
/// overwriting another device's manifest or friendly part files
/// (`SyncError::PreconditionFailed`); a locked resource returns
/// `SyncError::Locked`.
pub fn upload_guarded(
    client: &WebDavClient,
    snapshot: &SyncSnapshot,
    previous: Option<&Manifest>,
    precondition: ManifestPrecondition<'_>,
) -> Result<UploadReport, SyncError> {
    let (manifest, manifest_bytes, uploaded, reused, pending) =
        upload_prepare(client, snapshot, previous)?;
    let lock_token = client.acquire_manifest_lock()?;
    let (if_match, if_none_match_star) = match precondition {
        ManifestPrecondition::IfMatch(etag) => (Some(etag), false),
        ManifestPrecondition::IfNoneMatch => (None, true),
        ManifestPrecondition::None => (None, false),
    };
    let primary = client.put_with_headers(
        MANIFEST_FILE,
        &manifest_bytes,
        if_match,
        if_none_match_star,
        lock_token.as_deref(),
    );
    if let Some(token) = &lock_token {
        client.release_manifest_lock(token);
    }
    primary?;
    // Only after the manifest commit succeeds do we replace the friendly part
    // files; a failed precondition leaves the previous snapshot fully intact.
    commit_friendly_parts(client, &pending)?;
    client.put(MANIFEST_BACKUP_FILE, &manifest_bytes)?;
    Ok(UploadReport {
        manifest,
        uploaded,
        reused,
    })
}

/// DAV-17: build an encrypted payload + manifest for `snapshot`. The manifest
/// only carries metadata (layout `"encrypted"`, plaintext SHA-256/size and the
/// content-addressed ciphertext file reference); all configuration data lives
/// inside the AES-256-GCM / PBKDF2-HMAC-SHA256 envelope.
fn build_encrypted_upload(
    snapshot: &SyncSnapshot,
    password: &str,
) -> Result<(Manifest, String, String), SyncError> {
    if password.trim().is_empty() {
        return Err(SyncError::Crypto("请填写同步口令以启用端到端加密".into()));
    }
    let plain_bytes = snapshot_bytes(snapshot)?;
    let plain_text = String::from_utf8(plain_bytes)
        .map_err(|_| SyncError::InvalidManifest("同步快照不是合法 UTF-8".into()))?;
    let plain_sha = sha256_hex(plain_text.as_bytes());
    let envelope =
        apilogue_storage::encrypt_bundle_json(&plain_text, password).map_err(SyncError::Crypto)?;
    let cipher_sha = sha256_hex(envelope.as_bytes());
    let path = format!("{ENCRYPTED_DIR}/{cipher_sha}.json");
    let mut parts = BTreeMap::new();
    parts.insert(
        path.clone(),
        PartMeta {
            sha256: cipher_sha,
            size: envelope.len(),
        },
    );
    let manifest = Manifest {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        updated_at: now_millis(),
        device: device_name(),
        sha256: plain_sha,
        size: plain_text.len(),
        layout: LAYOUT_ENCRYPTED.to_string(),
        parts,
    };
    Ok((manifest, path, envelope))
}

/// DAV-17: upload a passphrase-encrypted snapshot using the same ETag /
/// `If-Match` / `If-None-Match` / WebDAV lock protections as `upload_guarded`.
/// Ciphertext files are content-addressed by their own SHA-256 and never
/// overwrite data referenced by an older manifest.
pub fn upload_encrypted_guarded(
    client: &WebDavClient,
    snapshot: &SyncSnapshot,
    password: &str,
    precondition: ManifestPrecondition<'_>,
) -> Result<Manifest, SyncError> {
    client.ensure_remote_dir()?;
    let (manifest, path, envelope) = build_encrypted_upload(snapshot, password)?;
    client.ensure_subdir(ENCRYPTED_DIR)?;
    client.put(&path, envelope.as_bytes())?;
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| SyncError::InvalidManifest(e.to_string()))?;
    let lock_token = client.acquire_manifest_lock()?;
    let (if_match, if_none_match_star) = match precondition {
        ManifestPrecondition::IfMatch(etag) => (Some(etag), false),
        ManifestPrecondition::IfNoneMatch => (None, true),
        ManifestPrecondition::None => (None, false),
    };
    let primary = client.put_with_headers(
        MANIFEST_FILE,
        &manifest_bytes,
        if_match,
        if_none_match_star,
        lock_token.as_deref(),
    );
    if let Some(token) = &lock_token {
        client.release_manifest_lock(token);
    }
    primary?;
    client.put(MANIFEST_BACKUP_FILE, &manifest_bytes)?;
    Ok(manifest)
}

/// DAV-17: fetch and decrypt an encrypted remote snapshot. Returns readable
/// errors for missing/wrong passwords, plaintext remotes, tampered ciphertext
/// and missing ciphertext backups.
pub fn fetch_remote_encrypted(
    client: &WebDavClient,
    password: &str,
) -> Result<Option<RemoteBundle>, SyncError> {
    let Some((manifest, manifest_recovered, manifest_etag)) = read_remote_manifest(client)?
    else {
        return Ok(None);
    };
    check_manifest_schema(&manifest)?;
    if manifest.layout != LAYOUT_ENCRYPTED {
        return Err(SyncError::Crypto(
            "远端已有明文同步数据（split / monolith 布局）；请先清空远端目录或关闭端到端加密，不会自动用密文覆盖明文远端"
                .into(),
        ));
    }
    if password.trim().is_empty() {
        return Err(SyncError::Crypto(
            "远端数据已端到端加密，请填写同步口令".into(),
        ));
    }
    let prefix = format!("{ENCRYPTED_DIR}/");
    let Some((payload_key, meta)) = manifest
        .parts
        .iter()
        .find(|(key, _)| key.starts_with(&prefix))
    else {
        return Err(SyncError::Integrity(
            "加密清单缺少 encrypted/ 密文文件引用；本地数据保持不变".into(),
        ));
    };
    let bytes = client.get(payload_key)?.ok_or_else(|| {
        SyncError::Integrity(format!(
            "远端缺少密文文件 {payload_key}；本地数据保持不变"
        ))
    })?;
    if !meta.sha256.is_empty() && sha256_hex(&bytes) != meta.sha256 {
        return Err(SyncError::Integrity(format!(
            "密文文件 {payload_key} 的 SHA-256 与 manifest 不一致；本地数据保持不变"
        )));
    }
    let cipher_text = String::from_utf8(bytes)
        .map_err(|_| SyncError::Crypto("远端密文文件不是合法 UTF-8".into()))?;
    let plain = apilogue_storage::decrypt_bundle_json(&cipher_text, password)
        .map_err(SyncError::Crypto)?;
    let plain_bytes = plain.into_bytes();
    if sha256_hex(&plain_bytes) != manifest.sha256 {
        return Err(SyncError::Integrity(
            "解密后的快照与 manifest 的 SHA-256 不一致；本地数据保持不变".into(),
        ));
    }
    let snapshot: SyncSnapshot = serde_json::from_slice(&plain_bytes).map_err(|e| {
        SyncError::Integrity(format!("解密后的快照解析失败（{e}）；本地数据保持不变"))
    })?;
    Ok(Some(RemoteBundle {
        integrity: IntegrityReport {
            manifest_recovered,
            snapshot_recovered: false,
            sha256: manifest.sha256.clone(),
            recovered_parts: Vec::new(),
        },
        manifest_etag,
        manifest,
        snapshot,
    }))
}

/// DAV-17: download an encrypted remote snapshot (errors when remote empty).
pub fn download_encrypted_bundle(
    client: &WebDavClient,
    password: &str,
) -> Result<RemoteBundle, SyncError> {
    fetch_remote_encrypted(client, password)?.ok_or(SyncError::NoRemoteData)
}

/// DAV-17: bidirectional sync for an end-to-end encrypted remote. Mirrors
/// `sync_auto_with_remote` while decrypting remote content and uploading
/// ciphertext payloads.
pub fn sync_auto_encrypted_with_remote(
    client: &WebDavClient,
    local: &SyncSnapshot,
    local_modified_at: u64,
    remote: Option<RemoteBundle>,
    policy: ConflictPolicy,
    password: &str,
) -> Result<SyncOutcome, SyncError> {
    let local_bytes = snapshot_bytes(local)?;
    let local_hash = sha256_hex(&local_bytes);
    let Some(remote) = remote else {
        return upload_encrypted_guarded(
            client,
            local,
            password,
            ManifestPrecondition::IfNoneMatch,
        )
        .map(SyncOutcome::Uploaded);
    };
    if remote.manifest.sha256 == local_hash {
        return Ok(SyncOutcome::UpToDate(remote.manifest));
    }
    let precondition = match &remote.manifest_etag {
        Some(etag) => ManifestPrecondition::IfMatch(etag.as_str()),
        None => ManifestPrecondition::None,
    };
    let upload = |client: &WebDavClient| {
        upload_encrypted_guarded(client, local, password, precondition)
            .map(SyncOutcome::Uploaded)
    };
    match policy {
        ConflictPolicy::KeepNewer => {
            if remote.manifest.updated_at > local_modified_at {
                Ok(SyncOutcome::Downloaded(remote.snapshot))
            } else if local_modified_at > remote.manifest.updated_at {
                upload(client)
            } else {
                Err(SyncError::Conflict)
            }
        }
        ConflictPolicy::LocalPriority => upload(client),
        ConflictPolicy::RemotePriority => Ok(SyncOutcome::Downloaded(remote.snapshot)),
        ConflictPolicy::KeepBoth => Ok(SyncOutcome::ConflictKept(remote.snapshot)),
    }
}

/// Upload the local snapshot and a fresh manifest to the remote directory
/// (full split upload; unchanged parts require `upload_tracked` with a previous
/// manifest).
pub fn upload(client: &WebDavClient, snapshot: &SyncSnapshot) -> Result<Manifest, SyncError> {
    upload_tracked(client, snapshot, None).map(|r| r.manifest)
}

/// Upload while reusing unchanged split parts from `previous` (DAV-13).
pub fn upload_with_previous(
    client: &WebDavClient,
    snapshot: &SyncSnapshot,
    previous: Option<&Manifest>,
) -> Result<Manifest, SyncError> {
    upload_tracked(client, snapshot, previous).map(|r| r.manifest)
}

fn check_manifest_schema(manifest: &Manifest) -> Result<(), SyncError> {
    if manifest.schema_version > SNAPSHOT_SCHEMA_VERSION {
        return Err(SyncError::InvalidManifest(format!(
            "远端数据版本 {} 高于当前应用支持的 {}，请升级 Apilogue",
            manifest.schema_version, SNAPSHOT_SCHEMA_VERSION
        )));
    }
    Ok(())
}

/// Read the remote manifest, falling back to `manifest.backup.json` when the
/// primary file is missing or corrupt (DAV-23). Returns the manifest, whether
/// the backup copy had to be used, and the ETag observed on the primary
/// `manifest.json` GET (used for DAV-14 `If-Match` preconditions).
fn read_remote_manifest(
    client: &WebDavClient,
) -> Result<Option<(Manifest, bool, Option<String>)>, SyncError> {
    let primary = client.get_with_etag(MANIFEST_FILE)?;
    let mut primary_problem: Option<String> = None;
    let mut primary_etag: Option<String> = None;
    if let Some((bytes, etag)) = primary {
        primary_etag = etag;
        match serde_json::from_slice::<Manifest>(&bytes) {
            Ok(manifest) => return Ok(Some((manifest, false, primary_etag))),
            Err(err) => {
                primary_problem = Some(format!("{MANIFEST_FILE} 解析失败：{err}"));
            }
        }
    }
    let backup = client.get(MANIFEST_BACKUP_FILE)?;
    match backup {
        Some(bytes) => match serde_json::from_slice::<Manifest>(&bytes) {
            Ok(manifest) => Ok(Some((manifest, true, primary_etag))),
            Err(err) => {
                let backup_problem = format!("{MANIFEST_BACKUP_FILE} 解析失败：{err}");
                match primary_problem {
                    Some(primary) => Err(SyncError::Integrity(format!(
                        "{primary}；备份 {backup_problem}；本地数据保持不变"
                    ))),
                    None => Err(SyncError::InvalidManifest(backup_problem)),
                }
            }
        },
        None => match primary_problem {
            Some(primary) => Err(SyncError::Integrity(format!(
                "{primary}，且未找到备份 {MANIFEST_BACKUP_FILE}；本地数据保持不变"
            ))),
            None => Ok(None),
        },
    }
}

/// DAV-13: read every split part, verify per-part SHA-256 (falling back to
/// `parts/<sha256>.json`), rebuild the snapshot in original order and verify
/// the overall manifest SHA-256.
fn fetch_split_snapshot(
    client: &WebDavClient,
    manifest: &Manifest,
    manifest_recovered: bool,
    manifest_etag: Option<String>,
) -> Result<RemoteBundle, SyncError> {
    let mut recovered_parts: Vec<String> = Vec::new();
    let get_part = |key: &str, recovered: &mut Vec<String>| -> Result<Vec<u8>, SyncError> {
        let Some(meta) = manifest.parts.get(key) else {
            return Err(SyncError::Integrity(format!(
                "manifest 缺少分片 {key}；本地数据保持不变"
            )));
        };
        let expected = meta.sha256.as_str();
        if !is_sha256_hex(expected) {
            return Err(SyncError::Integrity(format!(
                "分片 {key} 的 SHA-256 格式无效；本地数据保持不变"
            )));
        }
        let problem: String = match client.get(key)? {
            Some(bytes) if sha256_hex(&bytes) == expected => return Ok(bytes),
            Some(_) => format!("{key} 的 SHA-256 与 manifest 不一致（可能已损坏）"),
            None => format!("远端缺少 {key}"),
        };
        let backup_path = format!("{PARTS_DIR}/{expected}.json");
        match client.get(&backup_path)? {
            Some(bytes) if sha256_hex(&bytes) == expected => {
                recovered.push(key.to_string());
                Ok(bytes)
            }
            Some(_) => Err(SyncError::Integrity(format!(
                "{problem}；备份 {backup_path} 校验失败，未通过 SHA-256 校验；本地数据保持不变"
            ))),
            None => Err(SyncError::Integrity(format!(
                "{problem}；未找到备份 {backup_path}；本地数据保持不变"
            ))),
        }
    };
    let parse_error = |key: &str, err: serde_json::Error| {
        SyncError::Integrity(format!(
            "分片 {key} 解析失败（{err}）；本地数据保持不变"
        ))
    };

    let settings_bytes = get_part("settings.json", &mut recovered_parts)?;
    let mut snapshot: SyncSnapshot =
        serde_json::from_slice(&settings_bytes).map_err(|e| parse_error("settings.json", e))?;
    snapshot.collections.clear();
    snapshot.environments.clear();
    snapshot.globals.clear();
    snapshot.history = None;

    for key in manifest
        .parts
        .keys()
        .filter(|key| key.starts_with("collections/"))
    {
        let bytes = get_part(key, &mut recovered_parts)?;
        let collection: CollectionData =
            serde_json::from_slice(&bytes).map_err(|e| parse_error(key, e))?;
        snapshot.collections.push(collection);
    }
    for key in manifest
        .parts
        .keys()
        .filter(|key| key.starts_with("environments/"))
    {
        let bytes = get_part(key, &mut recovered_parts)?;
        let env: EnvironmentData =
            serde_json::from_slice(&bytes).map_err(|e| parse_error(key, e))?;
        snapshot.environments.push(env);
    }
    if manifest.parts.contains_key("globals.json") {
        let bytes = get_part("globals.json", &mut recovered_parts)?;
        snapshot.globals = serde_json::from_slice(&bytes)
            .map_err(|e| parse_error("globals.json", e))?;
    }
    if manifest.parts.contains_key("history.json") {
        let bytes = get_part("history.json", &mut recovered_parts)?;
        snapshot.history =
            Some(serde_json::from_slice(&bytes).map_err(|e| parse_error("history.json", e))?);
    } else {
        snapshot.history = None;
    }

    let rebuilt_bytes = snapshot_bytes(&snapshot)?;
    if sha256_hex(&rebuilt_bytes) != manifest.sha256 {
        return Err(SyncError::Integrity(
            "按分片重建的远端快照与 manifest 的 SHA-256 不一致（分片缺失或被修改）；本地数据保持不变"
                .into(),
        ));
    }
    let any_recovered = !recovered_parts.is_empty();
    Ok(RemoteBundle {
        integrity: IntegrityReport {
            manifest_recovered,
            snapshot_recovered: any_recovered,
            sha256: manifest.sha256.clone(),
            recovered_parts,
        },
        manifest: manifest.clone(),
        snapshot,
        manifest_etag,
    })
}

/// Fetch manifest + data and verify the SHA-256 checksum.
///
/// DAV-13: split manifests are reassembled from entity parts (verified per
/// part and overall). Legacy monolithic manifests fall back to `workspace.json`
/// + `snapshots/<sha256>.json`. DAV-23: when the primary manifest or payload is
/// corrupt / missing, redundant copies are used automatically and verified
/// again before the snapshot is returned. If no valid copy can be recovered the
/// call fails with [`SyncError::Integrity`] so callers keep local data untouched.
pub fn fetch_remote(client: &WebDavClient) -> Result<Option<RemoteBundle>, SyncError> {
    let Some((manifest, manifest_recovered, manifest_etag)) = read_remote_manifest(client)?
    else {
        return Ok(None);
    };
    check_manifest_schema(&manifest)?;
    if manifest.layout == LAYOUT_ENCRYPTED {
        return Err(SyncError::Crypto(
            "远端数据已启用端到端加密；请在 WebDAV 设置中开启端到端加密并填写相同的同步口令"
                .into(),
        ));
    }
    if manifest.layout == LAYOUT_SPLIT {
        return fetch_split_snapshot(client, &manifest, manifest_recovered, manifest_etag)
            .map(Some);
    }
    let sha = manifest.sha256.clone();
    let valid_sha = is_sha256_hex(&sha);

    // 1) Primary payload: `workspace.json` (legacy monolith).
    let problem: String = if let Some(data) = client.get(DATA_FILE)? {
        if !valid_sha {
            format!("manifest 中 SHA-256 格式无效：{sha}")
        } else if sha256_hex(&data) != sha {
            format!("{DATA_FILE} 的 SHA-256 与 manifest 不一致（可能已损坏）")
        } else {
            match serde_json::from_slice::<SyncSnapshot>(&data) {
                Ok(snapshot) => {
                    return Ok(Some(RemoteBundle {
                        integrity: IntegrityReport {
                            manifest_recovered,
                            snapshot_recovered: false,
                            sha256: sha,
                            recovered_parts: Vec::new(),
                        },
                        manifest,
                        snapshot,
                        manifest_etag,
                    }))
                }
                Err(err) => format!("{DATA_FILE} 解析失败：{err}"),
            }
        }
    } else {
        format!("远端缺少 {DATA_FILE}")
    };

    // 2) DAV-23 fallback: content-addressed snapshot copy (legacy monolith).
    if !valid_sha {
        return Err(SyncError::Integrity(format!(
            "{problem}；无法定位快照副本；本地数据保持不变"
        )));
    }
    let object_path = snapshot_object_path(&sha);
    match client.get(&object_path)? {
        Some(bytes) => {
            if sha256_hex(&bytes) != sha {
                return Err(SyncError::Integrity(format!(
                    "{problem}；快照副本 {object_path} 校验失败，未通过 SHA-256 校验；本地数据保持不变"
                )));
            }
            match serde_json::from_slice::<SyncSnapshot>(&bytes) {
                Ok(snapshot) => Ok(Some(RemoteBundle {
                    integrity: IntegrityReport {
                        manifest_recovered,
                        snapshot_recovered: true,
                        sha256: sha,
                        recovered_parts: Vec::new(),
                    },
                    manifest,
                    snapshot,
                    manifest_etag,
                })),
                Err(err) => Err(SyncError::Integrity(format!(
                    "{problem}；快照副本 {object_path} 解析失败（{err}）；本地数据保持不变"
                ))),
            }
        }
        None => Err(SyncError::Integrity(format!(
            "{problem}；未找到快照副本 {object_path}；本地数据保持不变"
        ))),
    }
}

/* ----------------------------- DAV-18 version snapshots ----------------------------- */

fn read_remote_snapshot_index(client: &WebDavClient) -> Result<RemoteSnapshotIndex, SyncError> {
    match client.get(VERSION_SNAPSHOT_INDEX_FILE)? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
            SyncError::InvalidManifest(format!(
                "远端版本快照索引 {} 解析失败：{e}",
                VERSION_SNAPSHOT_INDEX_FILE
            ))
        }),
        None => Ok(RemoteSnapshotIndex::default()),
    }
}

fn remote_snapshot_id(
    index: &RemoteSnapshotIndex,
    manifest: &Manifest,
    now_ms: u64,
) -> String {
    let sha12: String = manifest.sha256.chars().take(12).collect();
    let base = format!("{now_ms}-{sha12}");
    if !index.entries.iter().any(|entry| entry.id == base) {
        return base;
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{base}-{suffix}");
        if !index.entries.iter().any(|entry| entry.id == candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

fn write_remote_snapshot(
    client: &WebDavClient,
    index: &mut RemoteSnapshotIndex,
    manifest: &Manifest,
    label: &str,
    now_ms: u64,
    max_entries: usize,
) -> Result<RemoteSnapshotEntry, SyncError> {
    check_manifest_schema(manifest)?;
    if manifest.layout != LAYOUT_SPLIT {
        return Err(SyncError::InvalidManifest(
            "仅支持为 split 分片布局的远端配置创建版本快照".into(),
        ));
    }
    client.ensure_remote_dir()?;
    client.ensure_subdir(SNAPSHOT_DIR)?;
    client.ensure_subdir(VERSION_SNAPSHOT_DIR)?;
    let id = remote_snapshot_id(index, manifest, now_ms);
    let path = format!("{VERSION_SNAPSHOT_DIR}/{id}.json");
    let label = {
        let trimmed = label.trim();
        let clipped: String = trimmed.chars().take(80).collect();
        if clipped.is_empty() {
            "快照".to_string()
        } else {
            clipped
        }
    };
    let entry = RemoteSnapshotEntry {
        id: id.clone(),
        label,
        created_at_ms: now_ms,
        manifest_sha256: manifest.sha256.clone(),
        path: path.clone(),
        device: manifest.device.clone(),
        app_version: manifest.app_version.clone(),
        part_count: manifest.parts.len(),
        size: manifest.size as u64,
    };
    let manifest_bytes = serde_json::to_vec_pretty(manifest)
        .map_err(|e| SyncError::InvalidManifest(format!("序列化版本快照失败：{e}")))?;
    client.put(&path, &manifest_bytes)?;
    index.schema_version = 1;
    index.entries.insert(0, entry.clone());
    let max_entries = if max_entries == 0 {
        VERSION_SNAPSHOT_MAX
    } else {
        max_entries
    };
    index.entries.truncate(max_entries);
    let index_bytes = serde_json::to_vec_pretty(index)
        .map_err(|e| SyncError::InvalidManifest(format!("序列化版本快照索引失败：{e}")))?;
    client.put(VERSION_SNAPSHOT_INDEX_FILE, &index_bytes)?;
    Ok(entry)
}

/// List named remote version snapshots (newest first).
pub fn list_remote_snapshots(
    client: &WebDavClient,
) -> Result<Vec<RemoteSnapshotEntry>, SyncError> {
    Ok(read_remote_snapshot_index(client)?.entries)
}

/// Create a named remote version snapshot from the current manifest.
pub fn create_remote_snapshot(
    client: &WebDavClient,
    manifest: &Manifest,
    label: &str,
    now_ms: u64,
    max_entries: usize,
) -> Result<RemoteSnapshotEntry, SyncError> {
    let mut index = read_remote_snapshot_index(client)?;
    write_remote_snapshot(client, &mut index, manifest, label, now_ms, max_entries)
}

/// Create a named remote snapshot unless an entry with the same snapshot
/// SHA-256 already exists. Returns `None` when it was already recorded.
pub fn create_remote_snapshot_if_new(
    client: &WebDavClient,
    manifest: &Manifest,
    label: &str,
    now_ms: u64,
    max_entries: usize,
) -> Result<Option<RemoteSnapshotEntry>, SyncError> {
    let mut index = read_remote_snapshot_index(client)?;
    if index
        .entries
        .iter()
        .any(|entry| entry.manifest_sha256 == manifest.sha256)
    {
        return Ok(None);
    }
    write_remote_snapshot(client, &mut index, manifest, label, now_ms, max_entries).map(Some)
}

/// Fetch and verify a named remote version snapshot (manifest + all parts).
pub fn fetch_remote_snapshot(
    client: &WebDavClient,
    snapshot_id: &str,
) -> Result<RemoteBundle, SyncError> {
    let index = read_remote_snapshot_index(client)?;
    let entry = index
        .entries
        .iter()
        .find(|entry| entry.id == snapshot_id)
        .cloned()
        .ok_or_else(|| {
            SyncError::InvalidManifest(format!("未找到远端版本快照 `{snapshot_id}`"))
        })?;
    let bytes = client.get(&entry.path)?.ok_or_else(|| {
        SyncError::Integrity(format!(
            "远端版本快照 {} 的清单 {} 缺失；本地数据保持不变",
            entry.id, entry.path
        ))
    })?;
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(|e| {
        SyncError::Integrity(format!(
            "远端版本快照 {} 的清单解析失败（{e}）；本地数据保持不变",
            entry.id
        ))
    })?;
    check_manifest_schema(&manifest)?;
    if !entry.manifest_sha256.is_empty() && manifest.sha256 != entry.manifest_sha256 {
        return Err(SyncError::Integrity(format!(
            "远端版本快照 {} 的 SHA-256 与索引不一致；本地数据保持不变",
            entry.id
        )));
    }
    if manifest.layout != LAYOUT_SPLIT {
        return Err(SyncError::InvalidManifest(
            "该远端版本快照为旧版 monolith 布局，暂不支持回滚".into(),
        ));
    }
    fetch_split_snapshot(client, &manifest, false, None)
}

/// Roll the remote configuration back to a named version snapshot. The current
/// remote version is first preserved as a "回滚前自动快照" when it differs, and
/// the rolled-back state is recorded as a new snapshot entry so the rollback
/// itself is reversible. Uses DAV-14/15 conditional upload protection.
pub fn rollback_remote_snapshot(
    client: &WebDavClient,
    snapshot_id: &str,
    now_ms: u64,
) -> Result<RemoteRollbackReport, SyncError> {
    let index = read_remote_snapshot_index(client)?;
    let target = index
        .entries
        .iter()
        .find(|entry| entry.id == snapshot_id)
        .cloned()
        .ok_or_else(|| {
            SyncError::InvalidManifest(format!("未找到远端版本快照 `{snapshot_id}`"))
        })?;
    let target_bundle = fetch_remote_snapshot(client, snapshot_id)?;
    let current = fetch_remote(client)?;
    let precondition = match current.as_ref() {
        Some(bundle) => bundle
            .manifest_etag
            .as_deref()
            .map(ManifestPrecondition::IfMatch)
            .unwrap_or(ManifestPrecondition::None),
        None => ManifestPrecondition::IfNoneMatch,
    };
    let backup_snapshot = match current.as_ref() {
        Some(bundle) if bundle.manifest.sha256 != target_bundle.manifest.sha256 => {
            create_remote_snapshot_if_new(
                client,
                &bundle.manifest,
                "回滚前自动快照",
                now_ms,
                VERSION_SNAPSHOT_MAX,
            )?
        }
        _ => None,
    };
    let report = upload_guarded(
        client,
        &target_bundle.snapshot,
        current.as_ref().map(|bundle| &bundle.manifest),
        precondition,
    )?;
    let label = format!(
        "回滚至 {}",
        if target.label.trim().is_empty() {
            target.id.as_str()
        } else {
            target.label.as_str()
        }
    );
    let snapshot = create_remote_snapshot(
        client,
        &report.manifest,
        &label,
        now_ms.saturating_add(1),
        VERSION_SNAPSHOT_MAX,
    )?;
    Ok(RemoteRollbackReport {
        target,
        replaced_manifest: current.map(|bundle| bundle.manifest),
        backup_snapshot,
        manifest: report.manifest,
        snapshot_data: target_bundle.snapshot,
        snapshot,
    })
}

/// Download the remote snapshot with its integrity report (errors when the
/// remote is empty).
pub fn download_bundle(client: &WebDavClient) -> Result<RemoteBundle, SyncError> {
    fetch_remote(client)?.ok_or(SyncError::NoRemoteData)
}

/// Download the remote snapshot (errors when the remote is empty).
pub fn download(client: &WebDavClient) -> Result<SyncSnapshot, SyncError> {
    download_bundle(client).map(|b| b.snapshot)
}

/// Bidirectional sync with the "keep newer version" rule:
/// - identical content → `UpToDate`
/// - remote empty → upload local
/// - remote newer (remote `updated_at` > local state file mtime) → download
/// - local newer → upload
/// - same timestamp but different content → `Conflict`
pub fn sync_auto(
    client: &WebDavClient,
    local: &SyncSnapshot,
    local_modified_at: u64,
) -> Result<SyncOutcome, SyncError> {
    sync_auto_with_policy(client, local, local_modified_at, ConflictPolicy::KeepNewer)
}

/// Bidirectional sync with an explicit conflict policy (DAV-09).
pub fn sync_auto_with_policy(
    client: &WebDavClient,
    local: &SyncSnapshot,
    local_modified_at: u64,
    policy: ConflictPolicy,
) -> Result<SyncOutcome, SyncError> {
    let remote = fetch_remote(client)?;
    sync_auto_with_remote(client, local, local_modified_at, remote, policy)
}

/// Same as [`sync_auto_with_policy`] but reuses an already fetched remote
/// bundle. Scoped syncs (DAV-04) need it to merge unselected modules into the
/// local snapshot before comparing hashes without downloading twice.
pub fn sync_auto_with_remote(
    client: &WebDavClient,
    local: &SyncSnapshot,
    local_modified_at: u64,
    remote: Option<RemoteBundle>,
    policy: ConflictPolicy,
) -> Result<SyncOutcome, SyncError> {
    let local_bytes = snapshot_bytes(local)?;
    let local_hash = sha256_hex(&local_bytes);
    let Some(remote) = remote else {
        return upload_guarded(client, local, None, ManifestPrecondition::IfNoneMatch)
            .map(|report| SyncOutcome::Uploaded(report.manifest));
    };
    if remote.manifest.sha256 == local_hash {
        return Ok(SyncOutcome::UpToDate(remote.manifest));
    }
    let precondition = match &remote.manifest_etag {
        Some(etag) => ManifestPrecondition::IfMatch(etag.as_str()),
        None => ManifestPrecondition::None,
    };
    let upload = |client: &WebDavClient| {
        upload_guarded(client, local, Some(&remote.manifest), precondition)
            .map(|report| SyncOutcome::Uploaded(report.manifest))
    };
    match policy {
        ConflictPolicy::KeepNewer => {
            if remote.manifest.updated_at > local_modified_at {
                Ok(SyncOutcome::Downloaded(remote.snapshot))
            } else if local_modified_at > remote.manifest.updated_at {
                upload(client)
            } else {
                Err(SyncError::Conflict)
            }
        }
        ConflictPolicy::LocalPriority => upload(client),
        ConflictPolicy::RemotePriority => Ok(SyncOutcome::Downloaded(remote.snapshot)),
        ConflictPolicy::KeepBoth => Ok(SyncOutcome::ConflictKept(remote.snapshot)),
    }
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;

    struct MockDav {
        base_url: String,
        state: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        /// Remaining `429` responses (with `Retry-After: 0`) per PUT path.
        rate_limit: Arc<Mutex<HashMap<String, usize>>>,
        /// Total PUT attempts per path (including throttled ones).
        put_attempts: Arc<Mutex<HashMap<String, usize>>>,
        /// Active WebDAV locks (path → token) for DAV-15 tests.
        locks: Arc<Mutex<HashMap<String, String>>>,
        /// Number of LOCK requests observed.
        lock_requests: Arc<Mutex<usize>>,
        stop: Arc<AtomicBool>,
    }

    impl Drop for MockDav {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    fn read_request(stream: &mut TcpStream) -> (String, String, Vec<(String, String)>, Vec<u8>) {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 1024];
        let mut header_end = 0;
        loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
        }
        let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = head.split("\r\n");
        let first = lines.next().unwrap_or("");
        let mut parts = first.split(' ');
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut headers = Vec::new();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let k = k.trim().to_string();
                let v = v.trim().to_string();
                if k.eq_ignore_ascii_case("content-length") {
                    content_length = v.parse().unwrap_or(0);
                }
                headers.push((k, v));
            }
        }
        let mut body = buf[header_end.min(buf.len())..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(content_length);
        (method, target, headers, body)
    }

    fn respond(stream: &mut TcpStream, status: &str, extra_headers: &[(&str, &str)], body: &[u8]) {
        let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
        for (k, v) in extra_headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str("\r\n");
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(body);
        let _ = stream.write_all(&bytes);
        let _ = stream.flush();
    }

    fn path_only(target: &str) -> String {
        // reqwest may send absolute-form targets; keep just the path component.
        if let Some(rest) = target.strip_prefix("http://").or_else(|| target.strip_prefix("https://")) {
            match rest.find('/') {
                Some(idx) => rest[idx..].to_string(),
                None => "/".to_string(),
            }
        } else {
            target.to_string()
        }
    }

    fn spawn_mock_dav(require_auth: bool) -> MockDav {
        spawn_mock_dav_locking(require_auth, false)
    }

    fn spawn_mock_dav_locking(require_auth: bool, support_locks: bool) -> MockDav {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let state: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::new(Mutex::new(HashMap::new()));
        let dirs: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
        let rate_limit: Arc<Mutex<HashMap<String, usize>>> = Arc::new(Mutex::new(HashMap::new()));
        let put_attempts: Arc<Mutex<HashMap<String, usize>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let locks: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
        let lock_requests: Arc<Mutex<usize>> = Arc::new(Mutex::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let state_bg = state.clone();
        let rate_limit_bg = rate_limit.clone();
        let put_attempts_bg = put_attempts.clone();
        let locks_bg = locks.clone();
        let lock_requests_bg = lock_requests.clone();
        let stop_bg = stop.clone();
        let expected_auth = format!(
            "Basic {}",
            base64_encode(b"alice:secret")
        );
        thread::spawn(move || {
            while !stop_bg.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let (method, target, headers, body) = read_request(&mut stream);
                        let path = path_only(&target);
                        if require_auth {
                            let ok = headers.iter().any(|(k, v)| {
                                k.eq_ignore_ascii_case("authorization") && v == &expected_auth
                            });
                            if !ok {
                                respond(&mut stream, "401 Unauthorized", &[], b"auth required");
                                continue;
                            }
                        }
                        match method.as_str() {
                            "PROPFIND" => {
                                let key = format!("{}/", path.trim_end_matches('/'));
                                if dirs.lock().unwrap().contains(&key) {
                                    respond(
                                        &mut stream,
                                        "207 Multi-Status",
                                        &[
                                            ("Server", "ApilogueMockDAV/1.0"),
                                            ("DAV", "1, 2"),
                                            ("ETag", "\"dir-v1\""),
                                        ],
                                        b"<multistatus/>",
                                    );
                                } else {
                                    respond(&mut stream, "404 Not Found", &[], b"");
                                }
                            }
                            "OPTIONS" => {
                                respond(
                                    &mut stream,
                                    "200 OK",
                                    &[
                                        ("Server", "ApilogueMockDAV/1.0"),
                                        ("DAV", "1, 2"),
                                        ("Allow", "OPTIONS, PROPFIND, MKCOL, PUT, GET, HEAD"),
                                    ],
                                    b"",
                                );
                            }
                            "MKCOL" => {
                                let key = format!("{}/", path.trim_end_matches('/'));
                                let inserted = dirs.lock().unwrap().insert(key);
                                if inserted {
                                    respond(&mut stream, "201 Created", &[], b"");
                                } else {
                                    respond(&mut stream, "405 Method Not Allowed", &[], b"");
                                }
                            }
                            "PUT" => {
                                {
                                    let mut attempts = put_attempts_bg.lock().unwrap();
                                    *attempts.entry(path.clone()).or_insert(0) += 1;
                                    let mut limits = rate_limit_bg.lock().unwrap();
                                    if let Some(remaining) = limits.get_mut(&path) {
                                        if *remaining > 0 {
                                            *remaining -= 1;
                                            drop(limits);
                                            drop(attempts);
                                            respond(
                                                &mut stream,
                                                "429 Too Many Requests",
                                                &[("Retry-After", "0")],
                                                b"slow down",
                                            );
                                            continue;
                                        }
                                    }
                                }
                                let header = |name: &str| {
                                    headers
                                        .iter()
                                        .find(|(k, _)| k.eq_ignore_ascii_case(name))
                                        .map(|(_, v)| v.as_str())
                                };
                                let mut rejected: Option<&'static str> = None;
                                {
                                    let state = state_bg.lock().unwrap();
                                    let existing = state.get(&path);
                                    let etag_of = |bytes: &[u8]| {
                                        format!("\"{}\"", &sha256_hex(bytes)[..16])
                                    };
                                    if let Some(if_match) = header("if-match") {
                                        let ok = match existing {
                                            Some(bytes) => {
                                                if_match == "*" || if_match == etag_of(bytes)
                                            }
                                            None => false,
                                        };
                                        if !ok {
                                            rejected = Some("412 Precondition Failed");
                                        }
                                    }
                                    if rejected.is_none() {
                                        if let Some(if_none_match) = header("if-none-match") {
                                            if if_none_match == "*" && existing.is_some() {
                                                rejected = Some("412 Precondition Failed");
                                            }
                                        }
                                    }
                                }
                                if rejected.is_none() && support_locks {
                                    let locks = locks_bg.lock().unwrap();
                                    if let Some(token) = locks.get(&path) {
                                        let if_header = header("if").unwrap_or("");
                                        if if_header.is_empty() {
                                            rejected = Some("423 Locked");
                                        } else if !if_header.contains(&format!("<{token}>")) {
                                            rejected = Some("412 Precondition Failed");
                                        }
                                    }
                                }
                                if let Some(status) = rejected {
                                    respond(&mut stream, status, &[], b"precondition failed");
                                    continue;
                                }
                                state_bg.lock().unwrap().insert(path, body);
                                respond(&mut stream, "201 Created", &[], b"");
                            }
                            "LOCK" => {
                                *lock_requests_bg.lock().unwrap() += 1;
                                if !support_locks {
                                    respond(
                                        &mut stream,
                                        "405 Method Not Allowed",
                                        &[],
                                        b"locking not supported",
                                    );
                                    continue;
                                }
                                let mut locks = locks_bg.lock().unwrap();
                                if locks.contains_key(&path) {
                                    respond(&mut stream, "423 Locked", &[], b"already locked");
                                } else {
                                    let token = "opaquelocktoken:apilogue-test".to_string();
                                    let token_header = format!("<{token}>");
                                    locks.insert(path, token);
                                    respond(
                                        &mut stream,
                                        "200 OK",
                                        &[("Lock-Token", token_header.as_str())],
                                        b"",
                                    );
                                }
                            }
                            "UNLOCK" => {
                                if !support_locks {
                                    respond(
                                        &mut stream,
                                        "405 Method Not Allowed",
                                        &[],
                                        b"locking not supported",
                                    );
                                    continue;
                                }
                                let token = headers
                                    .iter()
                                    .find(|(k, _)| k.eq_ignore_ascii_case("lock-token"))
                                    .map(|(_, v)| {
                                        v.trim()
                                            .trim_start_matches('<')
                                            .trim_end_matches('>')
                                            .to_string()
                                    });
                                let mut locks = locks_bg.lock().unwrap();
                                let matches = locks
                                    .get(&path)
                                    .map(|active| Some(active) == token.as_ref())
                                    .unwrap_or(false);
                                if matches {
                                    locks.remove(&path);
                                    respond(&mut stream, "204 No Content", &[], b"");
                                } else {
                                    respond(&mut stream, "409 Conflict", &[], b"bad token");
                                }
                            }
                            "GET" => {
                                let existing = state_bg.lock().unwrap().get(&path).cloned();
                                match existing {
                                    Some(bytes) => {
                                        let etag =
                                            format!("\"{}\"", &sha256_hex(&bytes)[..16]);
                                        respond(
                                            &mut stream,
                                            "200 OK",
                                            &[
                                                ("Content-Type", "application/json"),
                                                ("ETag", etag.as_str()),
                                            ],
                                            &bytes,
                                        );
                                    }
                                    None => respond(&mut stream, "404 Not Found", &[], b""),
                                }
                            }
                            _ => respond(&mut stream, "405 Method Not Allowed", &[], b""),
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        MockDav {
            base_url: format!("http://{addr}/dav/"),
            state,
            rate_limit,
            put_attempts,
            locks,
            lock_requests,
            stop,
        }
    }

    fn base64_encode(input: &[u8]) -> String {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in input.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            out.push(TABLE[(b[0] >> 2) as usize] as char);
            out.push(TABLE[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(b[2] & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    fn config(base_url: &str, user: &str, pass: &str) -> WebDavData {
        WebDavData {
            base_url: base_url.to_string(),
            remote_dir: "Apilogue".into(),
            username: user.into(),
            password: pass.into(),
            allow_insecure_http: true,
            ..WebDavData::default()
        }
    }

    const TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIDIzCCAgugAwIBAgIUX2HNB5f0oRVwZ7z7FhxoZ7zHhkkwDQYJKoZIhvcNAQEL
BQAwIDEeMBwGA1UEAwwVQXBpbG9ndWUgVGVzdCBSb290IENBMCAXDTI2MTIyODEz
MjAwNVoYDzIxMjYxMjA0MTMyMDA1WjAgMR4wHAYDVQQDDBVBcGlsb2d1ZSBUZXN0
IFJvb3QgQ0EwggEiMA0GCSqGSIb3DQEBAQUAA4IBDwAwggEKAoIBAQDXV5MWzuJM
hkf8BvK6bobtx9UFq7D8lTTvOZXnGoI+1KXzvDYfeNh51CuLv+emFeTkGKLEB1j5
Swu+NlTunoYiIxm46CIKYc8lAvVX6a8za9YwPKKoExBd4PdCTN14AhtwhR12IwFa
WEeFBPwYgN+bh0N5lw4MJy+Qbau/PK7VVmWDzHvuodzeDYjHFtv4fOmYFi9WykVp
b1QHNnbkBNVKiLFCZnWDDKkxVJ5v89lSc6AOUTvMl8Hqihs8YNzosIVSx+/Sm7Hu
gSzk6kqF2nkAYRKwb93GbyNemMhkXIs2SEPwUGAkMPGLADaf63gkX2/8oqnTZRrM
Vht8iAxlwr/9AgMBAAGjUzBRMB0GA1UdDgQWBBTvKdhZAG0kW840Hu5LvsAcshYY
4zAfBgNVHSMEGDAWgBTvKdhZAG0kW840Hu5LvsAcshYY4zAPBgNVHRMBAf8EBTAD
AQH/MA0GCSqGSIb3DQEBCwUAA4IBAQCRZnLDev720t+pC62+/YejsNewNVWW/S6k
mQ5bRibP0MXF/+hL0DV0qr47Y8fb7oyzNfB4ebHEnivM0vAJCFOyGDfWPMPjTljN
k9L0TLgv28SX9UH7aUnNZUJljGuHX/lfa/aH15Hh3CCHCkTrB7T4q3ty5yDOik5/
njE8YCcKb+O8yZHfwR2vjKON/PbPMDVkMMjzfLmhAgF429BO0fXDU0tlm95GAAtt
RzLkMlco0puCNPMQmSrlQwYNaQoYmOW/8uwnRg6RQak3c8BXuDE05oWmYmhkbSjf
ulk5tF4xkdIQzh8jKUzbJgbqGp26D2TBLgUIRn/EOWRNmM2Z1tOm
-----END CERTIFICATE-----
";

    fn sample_snapshot(tag: &str) -> SyncSnapshot {
        SyncSnapshot {
            url: format!("{{{{base_url}}}}/v1/{tag}"),
            method: "POST".into(),
            headers_text: "Accept: application/json".into(),
            body_text: "{\"name\":\"林知夏\"}".into(),
            body_mode: "form_data".into(),
            form_fields: vec![FormFieldData::new("name", "林知夏", false, true)],
            binary_path: String::new(),
            pre_request_script: "console.log('pre');".into(),
            test_script: "pm.test('ok', () => {});".into(),
            timeout_ms: 30_000,
            follow_redirects: true,
            active_environment: "dev".into(),
            environments: vec![EnvironmentData {
                id: "dev".into(),
                name: "开发环境".into(),
                variables: vec![VariableData {
                    key: "base_url".into(),
                    value: "https://api.apilogue.dev".into(),
                    description: String::new(),
                    secret: false,
                    enabled: true,
                    initial_value: None,
                }],
            }],
            globals: vec![VariableData {
                key: "user_agent".into(),
                value: "Apilogue/0.6".into(),
                description: String::new(),
                secret: false,
                enabled: true,
                initial_value: None,
            }],
            websocket_saved: vec![WebSocketSavedRequestData {
                id: "ws-sample".into(),
                name: "示例 WebSocket".into(),
                url: "wss://api.apilogue.dev/ws".into(),
                headers_text: "X-Trace: sample".into(),
                subprotocol: "chat".into(),
            }],
            sse_saved: vec![SseSavedRequestData {
                id: "sse-sample".into(),
                name: "示例 SSE".into(),
                url: "https://api.apilogue.dev/events".into(),
                headers_text: "Accept: text/event-stream".into(),
            }],
            doc_comments: vec![DocCommentData {
                id: "doccmt-sample".into(),
                collection_id: "col-users".into(),
                target_kind: "request".into(),
                target_id: "req-create-user".into(),
                author: "审阅者".into(),
                content: "请补充错误码说明".into(),
                created_at_ms: 1_700_000_000_000,
                resolved: false,
            }],
            collections: vec![apilogue_storage::CollectionData {
                id: "col-users".into(),
                name: "用户服务".into(),
                description: String::new(),
                auth: AuthData::default(),
                variables: vec![apilogue_storage::VariableData {
                    key: "user_id".into(),
                    value: "usr_1".into(),
                    description: String::new(),
                    secret: false,
                    enabled: true,
                    initial_value: None,
                }],
                pre_request_script: String::new(),
                test_script: String::new(),
                folders: Vec::new(),
                favorite: false,
                requests: vec![apilogue_storage::RequestData {
                    id: "req-create-user".into(),
                    name: "创建用户".into(),
                    folder_id: None,
                    description: String::new(),
                    method: "POST".into(),
                    url: format!("{{{{base_url}}}}/v1/users?tag={tag}"),
                    path_vars: Vec::new(),
                    headers_text: "Accept: application/json".into(),
                    body_text: "{\"name\":\"林知夏\"}".into(),
                    body_mode: "raw".into(),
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
                }],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn connection_test_and_auth_failure() {
        let dav = spawn_mock_dav(true);
        let good = WebDavClient::new(&config(&dav.base_url, "alice", "secret")).unwrap();
        let info = good.test_connection().unwrap();
        assert_eq!(info.status, 404);
        assert!(!info.exists, "remote dir must not exist before first upload");

        let bad = WebDavClient::new(&config(&dav.base_url, "alice", "wrong")).unwrap();
        assert_eq!(bad.test_connection().unwrap_err(), SyncError::Auth);

        let no_creds = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        assert_eq!(no_creds.test_connection().unwrap_err(), SyncError::Auth);

        // Empty / invalid configuration is rejected before any network call.
        assert!(matches!(
            WebDavClient::new(&config("", "a", "b")).err(),
            Some(SyncError::Config(_))
        ));
        assert!(matches!(
            WebDavClient::new(&config("file:///tmp/dav", "a", "b")).err(),
            Some(SyncError::Config(_))
        ));
    }

    #[test]
    fn dav_and_allow_headers_are_parsed() {
        assert_eq!(
            parse_dav_header(Some(&"1, 2, access-control".parse().unwrap())),
            vec!["1", "2", "access-control"]
        );
        assert_eq!(
            parse_dav_header(Some(&"1 2 1".parse().unwrap())),
            vec!["1", "2"]
        );
        assert!(parse_dav_header(None).is_empty());
        assert_eq!(
            parse_allow_header(Some(&"options, PROPFIND, put, propfind".parse().unwrap())),
            vec!["OPTIONS", "PROPFIND", "PUT"]
        );
        assert!(parse_allow_header(None).is_empty());
    }

    #[test]
    fn connection_test_reports_server_and_dav_capabilities() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let missing = client.test_connection().unwrap();
        assert_eq!(missing.status, 404);
        assert!(!missing.exists);
        assert!(missing.server.is_none());
        assert!(missing.dav_classes.is_empty());

        upload(&client, &sample_snapshot("caps")).unwrap();
        let info = client.test_connection().unwrap();
        assert_eq!(info.status, 207);
        assert!(info.exists);
        assert_eq!(info.server.as_deref(), Some("ApilogueMockDAV/1.0"));
        assert_eq!(info.dav_classes, vec!["1".to_string(), "2".to_string()]);
        assert!(info.supports_locking());
        assert!(info.supports_method("PROPFIND"));
        assert!(info.supports_method("MKCOL"));
        assert!(info.supports_method("PUT"));
        assert!(info.supports_method("GET"));
        assert!(!info.supports_method("LOCK"));
        assert!(info.etag);
        let summary = info.summary();
        assert!(summary.contains("服务器 ApilogueMockDAV/1.0"), "{summary}");
        assert!(summary.contains("DAV 1 / 2"), "{summary}");
        assert!(summary.contains("锁定 支持"), "{summary}");
        assert!(summary.contains("ETag 已观测"), "{summary}");
    }

    #[test]
    fn https_is_required_by_default_and_remote_dir_is_sanitized() {
        let http_cfg = WebDavData {
            base_url: "http://dav.example.com/dav/".into(),
            remote_dir: "Apilogue".into(),
            ..WebDavData::default()
        };
        assert!(!http_cfg.allow_insecure_http);
        let err = WebDavClient::new(&http_cfg)
            .err()
            .expect("plain http must be rejected by default");
        assert!(matches!(err, SyncError::Config(_)), "{err}");
        assert!(err.to_string().contains("HTTPS"), "{err}");

        let https_cfg = WebDavData {
            base_url: "https://dav.example.com/dav/".into(),
            ..WebDavData::default()
        };
        assert!(WebDavClient::new(&https_cfg).is_ok());

        let allowed_http = WebDavData {
            allow_insecure_http: true,
            ..http_cfg
        };
        assert!(WebDavClient::new(&allowed_http).is_ok());

        for bad_dir in ["a/../b", "a/./b", "a\\b", "bad\nname"] {
            let cfg = WebDavData {
                remote_dir: bad_dir.into(),
                allow_insecure_http: true,
                ..WebDavData::default()
            };
            assert!(
                WebDavClient::new(&cfg).is_err(),
                "expected remote_dir to be rejected: {bad_dir:?}"
            );
        }
        let normalized = WebDavData {
            base_url: "http://127.0.0.1:9/dav/".into(),
            remote_dir: " ///团队//Apilogue/ ".into(),
            allow_insecure_http: true,
            ..WebDavData::default()
        };
        assert!(WebDavClient::new(&normalized).is_ok());
    }

    #[test]
    fn ca_certificate_path_is_loaded_and_validated() {
        let base = WebDavData {
            base_url: "https://dav.example.com/dav/".into(),
            remote_dir: "Apilogue".into(),
            ..WebDavData::default()
        };
        assert!(WebDavClient::new(&base).is_ok());

        let dir = std::env::temp_dir().join(format!(
            "apilogue-sync-ca-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();

        let missing = WebDavData {
            ca_cert_path: dir.join("missing.pem").to_string_lossy().to_string(),
            ..base.clone()
        };
        let err = WebDavClient::new(&missing).err().unwrap();
        assert!(err.to_string().contains("无法读取自签 CA 证书"), "{err}");

        let bogus = dir.join("bogus.pem");
        std::fs::write(&bogus, b"not a certificate").unwrap();
        let cfg = WebDavData {
            ca_cert_path: bogus.to_string_lossy().to_string(),
            ..base.clone()
        };
        let err = WebDavClient::new(&cfg).err().unwrap();
        assert!(err.to_string().contains("未包含有效的 CERTIFICATE"), "{err}");

        let truncated = dir.join("truncated.pem");
        std::fs::write(&truncated, b"-----BEGIN CERTIFICATE-----\nAAAA\n").unwrap();
        let cfg = WebDavData {
            ca_cert_path: truncated.to_string_lossy().to_string(),
            ..base.clone()
        };
        let err = WebDavClient::new(&cfg).err().unwrap();
        assert!(err.to_string().contains("不完整"), "{err}");

        let valid = dir.join("root-ca.pem");
        std::fs::write(&valid, TEST_CA_PEM).unwrap();
        let valid_cfg = WebDavData {
            ca_cert_path: valid.to_string_lossy().to_string(),
            ..base
        };
        assert!(WebDavClient::new(&valid_cfg).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn retry_after_backoff_retries_rate_limited_requests() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert("retry-after", "2".parse().unwrap());
        assert_eq!(retry_after_ms(&headers), Some(2_000));
        headers.insert("retry-after", "0".parse().unwrap());
        assert_eq!(retry_after_ms(&headers), Some(0));
        headers.insert("retry-after", "Wed, 21 Oct 2015 07:28:00 GMT".parse().unwrap());
        assert_eq!(retry_after_ms(&headers), None);
        assert_eq!(retry_after_ms(&reqwest::header::HeaderMap::new()), None);

        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let snapshot = sample_snapshot("retry");
        let part_path = "/dav/Apilogue/settings.json".to_string();
        dav.rate_limit
            .lock()
            .unwrap()
            .insert(part_path.clone(), 2);
        let manifest = upload(&client, &snapshot).unwrap();
        assert_eq!(manifest.sha256.len(), 64);
        assert!(dav.state.lock().unwrap().contains_key(&part_path));
        assert_eq!(
            dav.put_attempts.lock().unwrap().get(&part_path),
            Some(&3),
            "two throttled attempts followed by one success"
        );

        // Exhausting the two retries surfaces the HTTP 429 as a readable error.
        dav.state.lock().unwrap().clear();
        dav.put_attempts.lock().unwrap().clear();
        dav.rate_limit
            .lock()
            .unwrap()
            .insert(part_path.clone(), 10);
        let err = upload(&client, &snapshot).unwrap_err();
        assert_eq!(
            err,
            SyncError::Status {
                action: "上传文件",
                status: 429
            }
        );
        assert_eq!(
            dav.put_attempts.lock().unwrap().get(&part_path),
            Some(&3)
        );
    }

    #[test]
    fn unicode_and_special_remote_dir_are_percent_encoded() {
        let cfg = WebDavData {
            base_url: "https://dav.example.com/dav/".into(),
            remote_dir: "团队/项目 A?x#y".into(),
            ..WebDavData::default()
        };
        let client = WebDavClient::new(&cfg).unwrap();
        assert_eq!(
            client.url_for(&[], true).unwrap().as_str(),
            "https://dav.example.com/dav/%E5%9B%A2%E9%98%9F/%E9%A1%B9%E7%9B%AE%20A%3Fx%23y/"
        );
        assert_eq!(
            client.url_for(&["workspace.json"], false).unwrap().as_str(),
            "https://dav.example.com/dav/%E5%9B%A2%E9%98%9F/%E9%A1%B9%E7%9B%AE%20A%3Fx%23y/workspace.json"
        );
    }

    #[test]
    fn upload_creates_dirs_writes_manifest_and_roundtrips() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let snapshot = sample_snapshot("users");

        let manifest = upload(&client, &snapshot).unwrap();
        assert_eq!(manifest.schema_version, SNAPSHOT_SCHEMA_VERSION);
        assert_eq!(manifest.layout, LAYOUT_SPLIT);
        assert!(manifest.size > 0);
        assert_eq!(manifest.sha256.len(), 64);
        assert!(manifest.updated_at > 0);
        assert!(!manifest.parts.is_empty());
        for (key, meta) in &manifest.parts {
            assert_eq!(meta.sha256.len(), 64);
            assert!(meta.size > 0, "part {key} should not be empty");
        }

        // DAV-13 split layout: manifest + individual entity files + backups.
        {
            let state = dav.state.lock().unwrap();
            assert!(
                state.contains_key("/dav/Apilogue/manifest.json"),
                "keys={:?}",
                state.keys().collect::<Vec<_>>()
            );
            assert!(state.contains_key("/dav/Apilogue/manifest.backup.json"));
            assert!(state.contains_key("/dav/Apilogue/settings.json"));
            assert!(state.contains_key("/dav/Apilogue/globals.json"));
            assert!(state.contains_key("/dav/Apilogue/collections/0000-col-users.json"));
            assert!(state.contains_key("/dav/Apilogue/environments/0000-dev.json"));
            assert!(!state.contains_key("/dav/Apilogue/workspace.json"));
            for (key, meta) in &manifest.parts {
                let bytes = &state[&format!("/dav/Apilogue/{key}")];
                assert_eq!(sha256_hex(bytes), meta.sha256);
                assert_eq!(bytes.len(), meta.size);
                let backup = format!("/dav/Apilogue/parts/{}.json", meta.sha256);
                assert!(state.contains_key(&backup));
                assert_eq!(sha256_hex(&state[&backup]), meta.sha256);
            }
        }

        let info = client.test_connection().unwrap();
        assert!(info.exists);
        assert_eq!(info.status, 207);

        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert_eq!(bundle.manifest, manifest);
        assert!(bundle.integrity.is_intact());
        assert_eq!(download(&client).unwrap(), snapshot);
    }

    #[test]
    fn download_on_empty_remote_reports_no_data() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        assert!(fetch_remote(&client).unwrap().is_none());
        assert_eq!(download(&client).unwrap_err(), SyncError::NoRemoteData);
    }

    #[test]
    fn dav23_upload_writes_redundant_manifest_and_part_backups() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let snapshot = sample_snapshot("users");
        let manifest = upload(&client, &snapshot).unwrap();
        let state = dav.state.lock().unwrap();
        assert_eq!(manifest.layout, LAYOUT_SPLIT);
        assert!(state.contains_key("/dav/Apilogue/manifest.backup.json"));
        assert_eq!(
            state["/dav/Apilogue/manifest.backup.json"],
            state["/dav/Apilogue/manifest.json"]
        );
        for (key, meta) in &manifest.parts {
            let backup_path = format!("/dav/Apilogue/parts/{}.json", meta.sha256);
            assert!(
                state.contains_key(&backup_path),
                "missing backup for {key}: keys={:?}",
                state.keys().collect::<Vec<_>>()
            );
            assert_eq!(sha256_hex(&state[&backup_path]), meta.sha256);
            assert_eq!(state[&format!("/dav/Apilogue/{key}")].len(), meta.size);
        }
        assert!(is_sha256_hex(&manifest.sha256));
        assert!(!is_sha256_hex("not-a-hash"));
        // Fresh fetch is intact: no recovery was needed.
        drop(state);
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert!(bundle.integrity.is_intact());
        assert!(!bundle.integrity.was_recovered());
        assert!(bundle.integrity.summary().contains("完整性校验通过"));
    }

    #[test]
    fn integrity_recovers_corrupt_payload_and_manifest_without_touching_local_data() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let snapshot = sample_snapshot("users");
        let manifest = upload(&client, &snapshot).unwrap();
        let part_key = "collections/0000-col-users.json".to_string();
        let part_meta = manifest.parts[&part_key].clone();
        let part_path = format!("/dav/Apilogue/{part_key}");
        let backup_path = format!("/dav/Apilogue/parts/{}.json", part_meta.sha256);

        // 1) One split part is tampered while manifest stays valid → recover from parts/<sha>.json.
        dav.state
            .lock()
            .unwrap()
            .insert(part_path.clone(), b"{\"tampered\":true}".to_vec());
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert!(!bundle.integrity.manifest_recovered);
        assert!(bundle.integrity.snapshot_recovered);
        assert!(bundle.integrity.was_recovered());
        assert_eq!(bundle.integrity.sha256, manifest.sha256);
        assert_eq!(bundle.integrity.recovered_parts, vec![part_key.clone()]);
        assert!(bundle.integrity.summary().contains(&part_key));
        assert!(bundle.integrity.summary().contains("parts/<hash>.json"));
        assert_eq!(download(&client).unwrap(), snapshot);
        // sync_auto also works from the recovered copy (content matches manifest hash).
        assert!(matches!(
            sync_auto(&client, &snapshot, manifest.updated_at + 10).unwrap(),
            SyncOutcome::UpToDate(_) | SyncOutcome::Uploaded(_)
        ));

        // 2) Missing part is also recovered from its content-addressed backup.
        dav.state.lock().unwrap().remove(&part_path);
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert!(bundle.integrity.snapshot_recovered);
        assert_eq!(bundle.integrity.recovered_parts, vec![part_key.clone()]);

        // 3) Restore the part but corrupt manifest.json
        //    → recover manifest from manifest.backup.json.
        let original_bytes = dav.state.lock().unwrap()[&backup_path].clone();
        dav.state
            .lock()
            .unwrap()
            .insert(part_path.clone(), original_bytes);
        dav.state
            .lock()
            .unwrap()
            .insert("/dav/Apilogue/manifest.json".into(), b"{not json".to_vec());
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert_eq!(bundle.manifest, manifest);
        assert!(bundle.integrity.manifest_recovered);
        assert!(!bundle.integrity.snapshot_recovered);
        assert!(bundle.integrity.recovered_parts.is_empty());

        // 4) Both part and its backup corrupt → fail without returning data.
        dav.state
            .lock()
            .unwrap()
            .insert(part_path.clone(), b"{\"tampered\":true}".to_vec());
        dav.state
            .lock()
            .unwrap()
            .insert(backup_path.clone(), b"{\"also-tampered\":true}".to_vec());
        let err = download(&client).unwrap_err();
        assert!(matches!(err, SyncError::Integrity(_)), "unexpected error: {err:?}");
        let text = err.to_string();
        assert!(text.contains("数据完整性保护"), "{text}");
        assert!(text.contains("本地数据保持不变"), "{text}");

        // 5) Backup missing and part corrupt → Integrity error as well.
        dav.state.lock().unwrap().remove(&backup_path);
        let err = fetch_remote(&client).unwrap_err();
        assert!(matches!(err, SyncError::Integrity(_)), "unexpected error: {err:?}");
        assert!(err.to_string().contains("未找到备份"));

        // 6) Primary + backup manifest both corrupt → Integrity error.
        dav.state
            .lock()
            .unwrap()
            .insert("/dav/Apilogue/manifest.backup.json".into(), b"broken".to_vec());
        let err = fetch_remote(&client).unwrap_err();
        assert!(matches!(err, SyncError::Integrity(_)), "unexpected error: {err:?}");
        assert!(err.to_string().contains("manifest.backup.json"));
    }

    #[test]
    fn legacy_monolith_manifest_still_fetches_and_recovers() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let snapshot = sample_snapshot("legacy");
        let data = snapshot_bytes(&snapshot).unwrap();
        let sha = sha256_hex(&data);
        let manifest = Manifest {
            schema_version: 5,
            app_version: "0.6.2".into(),
            updated_at: 123,
            device: "OldDevice".into(),
            sha256: sha.clone(),
            size: data.len(),
            layout: String::new(),
            parts: BTreeMap::new(),
        };
        let manifest_bytes = serde_json::to_vec_pretty(&manifest).unwrap();
        {
            let mut state = dav.state.lock().unwrap();
            state.insert("/dav/Apilogue/workspace.json".into(), data.clone());
            state.insert(
                format!("/dav/Apilogue/snapshots/{sha}.json"),
                data.clone(),
            );
            state.insert("/dav/Apilogue/manifest.json".into(), manifest_bytes);
        }
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert!(bundle.integrity.is_intact());

        // Corrupt workspace.json → legacy fallback snapshots/<sha>.json still works.
        dav.state
            .lock()
            .unwrap()
            .insert("/dav/Apilogue/workspace.json".into(), b"{\"bad\":1}".to_vec());
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, snapshot);
        assert!(bundle.integrity.snapshot_recovered);
        assert!(bundle.integrity.recovered_parts.is_empty());
        assert!(bundle.integrity.summary().contains("workspace.json"));

        // Corrupt both → Integrity error (no silent data loss).
        dav.state.lock().unwrap().insert(
            format!("/dav/Apilogue/snapshots/{sha}.json"),
            b"broken".to_vec(),
        );
        let err = fetch_remote(&client).unwrap_err();
        assert!(matches!(err, SyncError::Integrity(_)), "unexpected error: {err:?}");
    }

    #[test]
    fn dav13_incremental_upload_only_transfers_changed_parts() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let mut first = sample_snapshot("users");
        let mut second_col = first.collections[0].clone();
        second_col.id = "col-orders".into();
        second_col.name = "订单服务".into();
        first.collections.push(second_col);
        let report1 = upload_tracked(&client, &first, None).unwrap();
        assert_eq!(report1.manifest.layout, LAYOUT_SPLIT);
        assert_eq!(report1.reused, 0);
        // settings + globals + 2 collections + 1 environment
        assert_eq!(report1.uploaded.len(), 5);
        assert!(report1
            .manifest
            .parts
            .keys()
            .any(|k| k == "collections/0001-col-orders.json"));
        assert!(report1
            .manifest
            .parts
            .keys()
            .any(|k| k == "environments/0000-dev.json"));

        // Change only the first collection; everything else must be reused.
        let mut second = first.clone();
        second.collections[0].name = "用户服务 v2".into();
        let attempts_before: HashMap<String, usize> = dav.put_attempts.lock().unwrap().clone();
        let report2 = upload_tracked(&client, &second, Some(&report1.manifest)).unwrap();
        assert_eq!(
            report2.uploaded,
            vec!["collections/0000-col-users.json".to_string()]
        );
        assert_eq!(report2.reused, 4);
        assert_eq!(
            report2.manifest.parts["collections/0000-col-users.json"].sha256,
            sha256_hex(
                &serde_json::to_vec_pretty(&second.collections[0]).unwrap()
            )
        );
        // Unchanged part hashes stay identical; only the changed part path was PUT again.
        for key in [
            "settings.json",
            "globals.json",
            "collections/0001-col-orders.json",
            "environments/0000-dev.json",
        ] {
            assert_eq!(
                report1.manifest.parts[key].sha256,
                report2.manifest.parts[key].sha256,
                "part {key} should be reused"
            );
        }
        let attempts_after = dav.put_attempts.lock().unwrap().clone();
        let attempt_path = |key: &str| format!("/dav/Apilogue/{key}");
        for key in [
            "settings.json",
            "globals.json",
            "collections/0001-col-orders.json",
            "environments/0000-dev.json",
        ] {
            assert_eq!(
                attempts_after.get(&attempt_path(key)),
                attempts_before.get(&attempt_path(key)),
                "unchanged part {key} must not be re-uploaded"
            );
        }
        assert_eq!(
            attempts_after
                .get(&attempt_path("collections/0000-col-users.json"))
                .copied(),
            Some(2)
        );
        assert_eq!(
            attempts_after.get(&attempt_path("manifest.json")).copied(),
            Some(2)
        );

        // The remote reassembles to the updated snapshot.
        let bundle = fetch_remote(&client).unwrap().unwrap();
        assert_eq!(bundle.snapshot, second);
        assert!(bundle.integrity.is_intact());

        // Change only one environment: only that env part is uploaded.
        let mut third = second.clone();
        third.environments[0].name = "开发环境 v2".into();
        let report3 = upload_tracked(&client, &third, Some(&report2.manifest)).unwrap();
        assert_eq!(
            report3.uploaded,
            vec!["environments/0000-dev.json".to_string()]
        );
        assert_eq!(report3.reused, 4);
        assert_eq!(fetch_remote(&client).unwrap().unwrap().snapshot, third);

        // Adding history turns history.json into a new part; removing it drops the key.
        let mut fourth = third.clone();
        fourth.history = Some(vec![history_entry("https://api.example.com/new")]);
        let report4 = upload_tracked(&client, &fourth, Some(&report3.manifest)).unwrap();
        assert!(report4
            .uploaded
            .iter()
            .any(|k| k == "history.json"));
        assert!(report4.manifest.parts.contains_key("history.json"));
        assert_eq!(fetch_remote(&client).unwrap().unwrap().snapshot.history, fourth.history);
        let mut fifth = third.clone();
        fifth.history = None;
        let report5 = upload_tracked(&client, &fifth, Some(&report4.manifest)).unwrap();
        assert!(!report5.manifest.parts.contains_key("history.json"));
        assert_eq!(fetch_remote(&client).unwrap().unwrap().snapshot, fifth);
    }

    #[test]
    fn dav11_tombstones_propagate_deletions_and_respect_local_restore() {
        let base = sample_snapshot("users");
        let mut local_after_delete = base.clone();
        let deleted_col = local_after_delete.collections[0].clone();
        local_after_delete.collections.clear();
        let tombstone = SyncTombstone {
            id: deleted_col.id.clone(),
            kind: "collection".into(),
            name: deleted_col.name.clone(),
            deleted_at_ms: 10_000,
        };
        local_after_delete.tombstones = vec![tombstone.clone()];

        // Upload merge: local deletion wins over the old remote collection and
        // carries the tombstone into the merged remote snapshot.
        let merged = merge_snapshot_for_upload(
            Some(&base),
            &local_after_delete,
            SyncScope::DEFAULT,
        );
        assert!(merged.collections.is_empty());
        assert_eq!(merged.tombstones, vec![tombstone.clone()]);
        assert!(sync_apply_plan(&merged, SyncScope::DEFAULT).collections);

        // Remote deletion with local item still present but not tombstoned:
        // local restored/recreated item wins on upload and clears the remote
        // tombstone.
        let mut remote_with_tombstone = base.clone();
        remote_with_tombstone.tombstones = vec![tombstone.clone()];
        let restored_local = base.clone();
        let merged_restored = merge_snapshot_for_upload(
            Some(&remote_with_tombstone),
            &restored_local,
            SyncScope::DEFAULT,
        );
        assert_eq!(merged_restored.collections, base.collections);
        assert!(merged_restored.tombstones.is_empty());

        // Remote deletion with item absent locally keeps the tombstone for
        // other devices, and duplicate (kind,id) entries keep the newest time.
        let mut remote_two = remote_with_tombstone.clone();
        remote_two.tombstones.push(SyncTombstone {
            id: "req-old".into(),
            kind: "request".into(),
            name: "旧请求".into(),
            deleted_at_ms: 5_000,
        });
        let mut local_two = local_after_delete.clone();
        local_two.tombstones.push(SyncTombstone {
            id: deleted_col.id.clone(),
            kind: "collection".into(),
            name: deleted_col.name.clone(),
            deleted_at_ms: 12_000,
        });
        let merged_two = merge_snapshot_for_upload(
            Some(&remote_two),
            &local_two,
            SyncScope::DEFAULT,
        );
        assert_eq!(merged_two.tombstones.len(), 2);
        assert_eq!(merged_two.tombstones[0].deleted_at_ms, 12_000);
        assert_eq!(merged_two.tombstones[0].id, deleted_col.id);
        assert!(merged_two
            .tombstones
            .iter()
            .any(|t| t.kind == "request" && t.id == "req-old"));

        // Non-collection sync scopes leave remote tombstones untouched.
        let only_env = SyncScope {
            collections: false,
            environments: true,
            globals: false,
            settings: false,
            history: false,
        };
        let merged_env = merge_snapshot_for_upload(
            Some(&remote_with_tombstone),
            &local_after_delete,
            only_env,
        );
        assert_eq!(merged_env.tombstones, vec![tombstone]);

        // Tombstones travel through the split layout's settings.json part and
        // round-trip through upload / fetch with an empty collection list.
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        upload_tracked(&client, &merged, None).unwrap();
        let fetched = fetch_remote(&client).unwrap().unwrap();
        assert!(fetched.snapshot.collections.is_empty());
        assert_eq!(fetched.snapshot.tombstones.len(), 1);
        assert_eq!(fetched.snapshot.tombstones[0].id, "col-users");
        assert_eq!(fetched.snapshot.tombstones[0].kind, "collection");
    }

    #[test]
    fn dav17_encrypted_remote_hides_payload_and_requires_matching_passphrase() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let base = sample_snapshot("users");

        // Empty passphrase is rejected before writing anything.
        let err = upload_encrypted_guarded(
            &client,
            &base,
            "   ",
            ManifestPrecondition::IfNoneMatch,
        )
        .unwrap_err();
        assert!(err.to_string().contains("同步口令"), "{err}");
        assert!(dav.state.lock().unwrap().is_empty());

        let password = "correct horse battery staple";
        let manifest = upload_encrypted_guarded(
            &client,
            &base,
            password,
            ManifestPrecondition::IfNoneMatch,
        )
        .unwrap();
        assert_eq!(manifest.layout, LAYOUT_ENCRYPTED);
        assert_eq!(manifest.parts.len(), 1);
        assert!(manifest.parts.keys().all(|key| key.starts_with("encrypted/")));
        {
            let state = dav.state.lock().unwrap();
            let keys: Vec<&String> = state.keys().collect();
            assert!(keys
                .iter()
                .any(|key| key.contains("/encrypted/") && key.ends_with(".json")));
            assert!(keys.iter().any(|key| key.ends_with("/manifest.json")));
            assert!(keys.iter().any(|key| key.ends_with("/manifest.backup.json")));
            assert!(!keys.iter().any(|key| key.ends_with("/workspace.json")));
            assert!(!keys.iter().any(|key| key.contains("/collections/")));
            assert!(!keys.iter().any(|key| key.contains("/environments/")));
            // No plaintext snapshot fields or secrets appear anywhere remotely.
            for bytes in state.values() {
                let text = String::from_utf8_lossy(bytes);
                for marker in [
                    "用户服务",
                    "开发环境",
                    "林知夏",
                    "/v1/users",
                    "base_url",
                    "Accept: application/json",
                ] {
                    assert!(
                        !text.contains(marker),
                        "plaintext marker `{marker}` leaked to remote: {text}"
                    );
                }
            }
        }

        // Plaintext fetch API refuses encrypted remotes with a hint.
        let err = fetch_remote(&client).unwrap_err();
        assert!(err.to_string().contains("端到端加密"), "{err}");
        // Wrong passphrase fails with a readable error.
        let err = fetch_remote_encrypted(&client, "wrong password").unwrap_err();
        assert!(
            err.to_string().contains("密码错误")
                || err.to_string().contains("无法解密"),
            "{err}"
        );
        // Empty password is rejected before attempting decryption.
        let err = fetch_remote_encrypted(&client, "").unwrap_err();
        assert!(err.to_string().contains("同步口令"), "{err}");

        let bundle = fetch_remote_encrypted(&client, password)
            .unwrap()
            .expect("encrypted remote bundle");
        assert_eq!(bundle.snapshot, base);
        assert!(bundle.integrity.is_intact());
        assert_eq!(bundle.manifest, manifest);
        let downloaded = download_encrypted_bundle(&client, password).unwrap();
        assert_eq!(downloaded.snapshot, base);

        // Identical content is UpToDate without re-uploading a new ciphertext.
        let before_uploads = dav
            .state
            .lock()
            .unwrap()
            .keys()
            .filter(|key| key.contains("/encrypted/"))
            .count();
        let up_to_date = sync_auto_encrypted_with_remote(
            &client,
            &base,
            bundle.manifest.updated_at + 10,
            Some(bundle.clone()),
            ConflictPolicy::KeepNewer,
            password,
        )
        .unwrap();
        assert!(matches!(up_to_date, SyncOutcome::UpToDate(_)));
        assert_eq!(
            dav.state
                .lock()
                .unwrap()
                .keys()
                .filter(|key| key.contains("/encrypted/"))
                .count(),
            before_uploads
        );

        // Local newer content uploads a fresh encrypted payload (new random
        // salt/nonce => new content-addressed ciphertext file).
        let mut updated = base.clone();
        updated.collections[0].name = "加密后的用户服务".into();
        updated.collections[0].requests[0].name = "创建用户 v2".into();
        let outcome = sync_auto_encrypted_with_remote(
            &client,
            &updated,
            bundle.manifest.updated_at + 20,
            Some(bundle),
            ConflictPolicy::KeepNewer,
            password,
        )
        .unwrap();
        let new_manifest = match outcome {
            SyncOutcome::Uploaded(m) => m,
            other => panic!("expected upload, got {other:?}"),
        };
        assert_eq!(new_manifest.layout, LAYOUT_ENCRYPTED);
        assert_eq!(fetch_remote_encrypted(&client, password).unwrap().unwrap().snapshot, updated);
        assert_eq!(
            dav.state
                .lock()
                .unwrap()
                .keys()
                .filter(|key| key.contains("/encrypted/"))
                .count(),
            before_uploads + 1,
            "old ciphertext copy should be kept for older manifests"
        );

        // Tampering with the current manifest's ciphertext is rejected.
        let cipher_rel = new_manifest
            .parts
            .keys()
            .next()
            .expect("encrypted manifest part")
            .clone();
        let cipher_path = format!("/dav/Apilogue/{cipher_rel}");
        {
            let mut state = dav.state.lock().unwrap();
            let bytes = state.get_mut(&cipher_path).expect("current ciphertext file");
            bytes[0] ^= 0x5a;
        }
        let err = fetch_remote_encrypted(&client, password).unwrap_err();
        assert!(
            err.to_string().contains("SHA-256") || err.to_string().contains("无法解密"),
            "{err}"
        );

        // A plaintext remote cannot be read in encrypted mode (no silent
        // overwrite of existing unencrypted data).
        let dav_plain = spawn_mock_dav(false);
        let plain_client = WebDavClient::new(&config(&dav_plain.base_url, "", "")).unwrap();
        upload_tracked(&plain_client, &base, None).unwrap();
        let err = fetch_remote_encrypted(&plain_client, password).unwrap_err();
        assert!(err.to_string().contains("明文同步数据"), "{err}");
    }

    #[test]
    fn dav18_remote_snapshots_create_list_restore_and_rollback() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        assert!(list_remote_snapshots(&client).unwrap().is_empty());

        let snapshot1 = sample_snapshot("users");
        let report1 = upload_tracked(&client, &snapshot1, None).unwrap();
        let entry1 = create_remote_snapshot_if_new(
            &client,
            &report1.manifest,
            "同步前自动快照",
            1_000,
            VERSION_SNAPSHOT_MAX,
        )
        .unwrap()
        .expect("first snapshot created");
        assert_eq!(entry1.label, "同步前自动快照");
        assert_eq!(entry1.manifest_sha256, report1.manifest.sha256);
        assert_eq!(entry1.part_count, report1.manifest.parts.len());
        assert!(entry1.path.starts_with("snapshots/versions/"));
        // Re-recording the same snapshot content is deduplicated.
        assert!(create_remote_snapshot_if_new(
            &client,
            &report1.manifest,
            "重复",
            1_100,
            VERSION_SNAPSHOT_MAX,
        )
        .unwrap()
        .is_none());
        let listed = list_remote_snapshots(&client).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, entry1.id);
        assert_eq!(fetch_remote_snapshot(&client, &entry1.id).unwrap().snapshot, snapshot1);

        let mut snapshot2 = snapshot1.clone();
        snapshot2.collections[0].name = "用户服务 v2".into();
        let report2 = upload_tracked(&client, &snapshot2, Some(&report1.manifest)).unwrap();
        let entry2 = create_remote_snapshot(
            &client,
            &report2.manifest,
            "手动发布",
            2_000,
            VERSION_SNAPSHOT_MAX,
        )
        .unwrap();
        let mut snapshot3 = snapshot2.clone();
        snapshot3.collections[0].name = "用户服务 v3".into();
        let report3 = upload_tracked(&client, &snapshot3, Some(&report2.manifest)).unwrap();

        let listed = list_remote_snapshots(&client).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, entry2.id);
        assert_eq!(listed[0].label, "手动发布");
        assert_eq!(listed[1].id, entry1.id);
        assert_eq!(fetch_remote_snapshot(&client, &entry2.id).unwrap().snapshot, snapshot2);

        // Roll back the remote to snapshot1; current v3 must be preserved.
        let rollback = rollback_remote_snapshot(&client, &entry1.id, 3_000).unwrap();
        assert_eq!(rollback.target.id, entry1.id);
        assert_eq!(
            rollback.replaced_manifest.as_ref().unwrap().sha256,
            report3.manifest.sha256
        );
        let backup = rollback.backup_snapshot.as_ref().expect("pre-rollback snapshot");
        assert_eq!(backup.label, "回滚前自动快照");
        assert_eq!(backup.manifest_sha256, report3.manifest.sha256);
        assert_eq!(rollback.manifest.sha256, report1.manifest.sha256);
        assert_eq!(rollback.snapshot_data, snapshot1);
        assert!(rollback.snapshot.label.starts_with("回滚至 "));
        assert_eq!(fetch_remote(&client).unwrap().unwrap().snapshot, snapshot1);
        assert_eq!(
            fetch_remote_snapshot(&client, &backup.id).unwrap().snapshot,
            snapshot3
        );
        let listed = list_remote_snapshots(&client).unwrap();
        assert_eq!(listed.len(), 4);
        assert_eq!(listed[0].id, rollback.snapshot.id);
        assert!(listed
            .iter()
            .any(|entry| entry.label == "回滚前自动快照" && entry.manifest_sha256 == report3.manifest.sha256));

        // Old snapshot entries remain restorable after newer uploads.
        assert_eq!(
            fetch_remote_snapshot(&client, &entry2.id).unwrap().snapshot,
            snapshot2
        );

        // Index history is capped at max_entries while newest entries stay first.
        for i in 0..5u64 {
            create_remote_snapshot(
                &client,
                &report1.manifest,
                &format!("保留测试 {i}"),
                4_000 + i,
                3,
            )
            .unwrap();
        }
        let listed = list_remote_snapshots(&client).unwrap();
        assert_eq!(listed.len(), 3);
        assert_eq!(listed[0].label, "保留测试 4");
        assert_eq!(listed[2].label, "保留测试 2");

        // Missing snapshot id reports a readable error.
        let err = fetch_remote_snapshot(&client, "no-such-snapshot").unwrap_err();
        assert!(err.to_string().contains("未找到远端版本快照"));
    }

    #[test]
    fn dav14_conditional_manifest_upload_detects_concurrent_device_changes() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let base = sample_snapshot("base");
        upload(&client, &base).unwrap();
        // Device A fetches remote (captures manifest ETag).
        let a_remote = fetch_remote(&client).unwrap().unwrap();
        assert!(a_remote.manifest_etag.is_some());

        // Device B uploads a newer snapshot (changes manifest ETag).
        let mut b_snapshot = base.clone();
        b_snapshot.body_text = "{\"device\":\"B\"}".into();
        upload(&client, &b_snapshot).unwrap();

        // Device A tries to overwrite with a stale ETag → 412, B's data remains.
        let mut a_new = base.clone();
        a_new.body_text = "{\"device\":\"A\"}".into();
        let err = upload_guarded(
            &client,
            &a_new,
            Some(&a_remote.manifest),
            ManifestPrecondition::IfMatch(a_remote.manifest_etag.as_deref().unwrap()),
        )
        .unwrap_err();
        assert_eq!(err, SyncError::PreconditionFailed);
        assert!(err.to_string().contains("412"));
        assert!(err.to_string().contains("本地数据未变"));
        assert_eq!(download(&client).unwrap(), b_snapshot);

        // Device A refetches (fresh ETag) and uploads successfully.
        let fresh = fetch_remote(&client).unwrap().unwrap();
        upload_guarded(
            &client,
            &a_new,
            Some(&fresh.manifest),
            ManifestPrecondition::IfMatch(fresh.manifest_etag.as_deref().unwrap()),
        )
        .unwrap();
        assert_eq!(download(&client).unwrap(), a_new);

        // Empty-remote race: B creates the manifest before A's guarded upload.
        dav.state.lock().unwrap().clear();
        upload(&client, &b_snapshot).unwrap();
        let err = upload_guarded(&client, &a_new, None, ManifestPrecondition::IfNoneMatch)
            .unwrap_err();
        assert_eq!(err, SyncError::PreconditionFailed);
        assert_eq!(download(&client).unwrap(), b_snapshot);

        // Stale sync auto-upload (using a previously fetched bundle) also
        // aborts instead of clobbering another device's update.
        let stale = fetch_remote(&client).unwrap().unwrap();
        let mut c_snapshot = b_snapshot.clone();
        c_snapshot.body_text = "{\"device\":\"C\"}".into();
        upload(&client, &c_snapshot).unwrap();
        let mut local_newer = sample_snapshot("local-a");
        local_newer.body_text = "{\"device\":\"local\"}".into();
        let err = sync_auto_with_remote(
            &client,
            &local_newer,
            stale.manifest.updated_at + 10_000_000,
            Some(stale),
            ConflictPolicy::KeepNewer,
        )
        .unwrap_err();
        assert_eq!(err, SyncError::PreconditionFailed);
        assert_eq!(download(&client).unwrap(), c_snapshot);
    }

    #[test]
    fn dav15_lock_protocol_and_etag_fallback_protect_manifest() {
        // Server without LOCK support: LOCK returns 405 → degrade to ETag.
        let no_lock = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&no_lock.base_url, "", "")).unwrap();
        let snap = sample_snapshot("nolock");
        upload_guarded(&client, &snap, None, ManifestPrecondition::IfNoneMatch).unwrap();
        assert_eq!(download(&client).unwrap(), snap);
        assert!(*no_lock.lock_requests.lock().unwrap() >= 1);

        // Lock-capable server: lock acquired, token sent on PUT, UNLOCK released.
        let dav = spawn_mock_dav_locking(false, true);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let manifest_path = "/dav/Apilogue/manifest.json".to_string();
        upload_guarded(&client, &snap, None, ManifestPrecondition::IfNoneMatch).unwrap();
        assert!(*dav.lock_requests.lock().unwrap() >= 1);
        assert!(
            dav.locks.lock().unwrap().is_empty(),
            "lock must be released after upload"
        );
        let bundle = fetch_remote(&client).unwrap().unwrap();

        // Another client holds the lock → 423 Locked, remote unchanged.
        dav.locks
            .lock()
            .unwrap()
            .insert(manifest_path.clone(), "opaquelocktoken:other".into());
        let mut snap2 = snap.clone();
        snap2.body_text = "{\"locked\":true}".into();
        let err = upload_guarded(
            &client,
            &snap2,
            Some(&bundle.manifest),
            ManifestPrecondition::IfMatch(bundle.manifest_etag.as_deref().unwrap()),
        )
        .unwrap_err();
        assert_eq!(err, SyncError::Locked);
        assert!(err.to_string().contains("423"));
        assert_eq!(download(&client).unwrap(), snap);
        dav.locks.lock().unwrap().clear();

        // Wrong If-Match with lock support → 412.
        let err = upload_guarded(
            &client,
            &snap2,
            Some(&bundle.manifest),
            ManifestPrecondition::IfMatch("\"stale-etag\""),
        )
        .unwrap_err();
        assert_eq!(err, SyncError::PreconditionFailed);

        // Fresh fetch + guarded upload succeeds (LOCK + If-Match + UNLOCK).
        let fresh = fetch_remote(&client).unwrap().unwrap();
        upload_guarded(
            &client,
            &snap2,
            Some(&fresh.manifest),
            ManifestPrecondition::IfMatch(fresh.manifest_etag.as_deref().unwrap()),
        )
        .unwrap();
        assert_eq!(download(&client).unwrap(), snap2);
        assert!(dav.locks.lock().unwrap().is_empty());
    }

    #[test]
    fn sync_auto_handles_upload_uptodate_download_and_conflict() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let local = sample_snapshot("users");

        // Empty remote → upload.
        let outcome = sync_auto(&client, &local, 100).unwrap();
        let manifest = match outcome {
            SyncOutcome::Uploaded(m) => m,
            other => panic!("expected upload, got {other:?}"),
        };

        // Same content → up to date.
        assert!(matches!(
            sync_auto(&client, &local, manifest.updated_at).unwrap(),
            SyncOutcome::UpToDate(_)
        ));

        // Local changed and is newer → upload.
        let mut local_newer = local.clone();
        local_newer.body_text = "{\"name\":\"新内容\"}".into();
        let newer_ts = manifest.updated_at + 100;
        let outcome = sync_auto(&client, &local_newer, newer_ts).unwrap();
        let manifest2 = match outcome {
            SyncOutcome::Uploaded(m) => m,
            other => panic!("expected upload, got {other:?}"),
        };
        assert_ne!(manifest2.sha256, manifest.sha256);

        // Local stale (older timestamp), different content → download remote.
        let local_older = local.clone();
        let outcome = sync_auto(&client, &local_older, manifest2.updated_at - 50).unwrap();
        match outcome {
            SyncOutcome::Downloaded(snap) => assert_eq!(snap, local_newer),
            other => panic!("expected download, got {other:?}"),
        }

        // Same timestamp but different content → conflict.
        assert_eq!(
            sync_auto(&client, &local, manifest2.updated_at).unwrap_err(),
            SyncError::Conflict
        );
    }

    #[test]
    fn manifest_from_newer_schema_is_rejected() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        upload(&client, &sample_snapshot("users")).unwrap();
        let mut manifest: Manifest = serde_json::from_slice(
            &dav.state.lock().unwrap()["/dav/Apilogue/manifest.json"],
        )
        .unwrap();
        manifest.schema_version = SNAPSHOT_SCHEMA_VERSION + 1;
        dav.state.lock().unwrap().insert(
            "/dav/Apilogue/manifest.json".into(),
            serde_json::to_vec(&manifest).unwrap(),
        );
        assert!(matches!(
            fetch_remote(&client).unwrap_err(),
            SyncError::InvalidManifest(_)
        ));
    }

    #[test]
    fn snapshot_without_collections_still_deserializes() {
        // Schema 1 payloads (before collections were synced) must remain readable.
        let legacy = r#"{"url":"https://api.example.com","method":"GET","environments":[],"globals":[]}"#;
        let snapshot: SyncSnapshot = serde_json::from_str(legacy).unwrap();
        assert_eq!(snapshot.url, "https://api.example.com");
        assert!(snapshot.collections.is_empty());
        assert!(snapshot.body_mode.is_empty());
        assert!(snapshot.form_fields.is_empty());
        assert!(snapshot.binary_path.is_empty());
        assert!(snapshot.pre_request_script.is_empty());
        assert!(snapshot.test_script.is_empty());
        assert_eq!(snapshot.timeout_ms, 30_000);
        // Legacy snapshots always carried workspace settings and no history.
        assert!(snapshot.includes_settings);
        assert_eq!(snapshot.history, None);
    }

    fn history_entry(url: &str) -> HistoryEntry {
        HistoryEntry {
            method: "GET".into(),
            url: url.into(),
            status: Some(200),
            elapsed_ms: Some(12),
            ok: true,
            time: "12-28 10:00".into(),
            timestamp_ms: 0,
            request: None,
        }
    }

    #[test]
    fn scope_merge_keeps_unselected_modules_from_remote() {
        let mut local = sample_snapshot("local");
        local.url = "{{base_url}}/v1/local".into();
        local.timeout_ms = 12_345;
        local.active_environment = "local-env".into();
        local.history = Some(vec![history_entry("https://local.example.com")]);
        local.websocket_saved = vec![WebSocketSavedRequestData {
            id: "local-ws".into(),
            name: "本地 WebSocket".into(),
            url: "wss://local.example.com/ws".into(),
            headers_text: "X-Trace: local".into(),
            subprotocol: "chat".into(),
        }];
        local.sse_saved = vec![SseSavedRequestData {
            id: "local-sse".into(),
            name: "本地 SSE".into(),
            url: "https://local.example.com/events".into(),
            headers_text: "Accept: text/event-stream".into(),
        }];
        let mut remote = sample_snapshot("remote");
        remote.url = "{{base_url}}/v1/remote".into();
        remote.timeout_ms = 45_000;
        remote.active_environment = "remote-env".into();
        remote.history = Some(vec![history_entry("https://remote.example.com")]);
        remote.websocket_saved = vec![WebSocketSavedRequestData {
            id: "remote-ws".into(),
            name: "远端 WebSocket".into(),
            url: "wss://remote.example.com/ws".into(),
            headers_text: String::new(),
            subprotocol: String::new(),
        }];
        remote.sse_saved = vec![SseSavedRequestData {
            id: "remote-sse".into(),
            name: "远端 SSE".into(),
            url: "https://remote.example.com/events".into(),
            headers_text: String::new(),
        }];
        local.doc_comments = vec![DocCommentData {
            id: "local-doc".into(),
            collection_id: "col-users".into(),
            target_kind: "collection".into(),
            target_id: String::new(),
            author: "本地审阅者".into(),
            content: "本地评论".into(),
            created_at_ms: 1,
            resolved: false,
        }];
        remote.doc_comments = vec![DocCommentData {
            id: "remote-doc".into(),
            collection_id: "col-users".into(),
            target_kind: "collection".into(),
            target_id: String::new(),
            author: "远端审阅者".into(),
            content: "远端评论".into(),
            created_at_ms: 2,
            resolved: true,
        }];

        let only_collections = SyncScope {
            collections: true,
            environments: false,
            globals: false,
            settings: false,
            history: false,
        };
        let merged = merge_snapshot_for_upload(Some(&remote), &local, only_collections);
        assert_eq!(merged.collections, local.collections);
        assert_eq!(merged.environments, remote.environments);
        assert_eq!(merged.globals, remote.globals);
        assert_eq!(merged.url, remote.url);
        assert_eq!(merged.timeout_ms, remote.timeout_ms);
        assert_eq!(merged.history, remote.history);
        assert_eq!(merged.websocket_saved, remote.websocket_saved);
        assert_eq!(merged.sse_saved, remote.sse_saved);
        assert_eq!(merged.doc_comments, remote.doc_comments);
        assert!(merged.includes_settings);

        let only_environments = SyncScope {
            collections: false,
            environments: true,
            globals: false,
            settings: false,
            history: false,
        };
        let merged = merge_snapshot_for_upload(Some(&remote), &local, only_environments);
        assert_eq!(merged.collections, remote.collections);
        assert_eq!(merged.environments, local.environments);
        assert_eq!(merged.globals, remote.globals);
        assert_eq!(merged.url, remote.url);

        let settings_and_history = SyncScope {
            collections: false,
            environments: false,
            globals: false,
            settings: true,
            history: true,
        };
        let merged = merge_snapshot_for_upload(Some(&remote), &local, settings_and_history);
        assert_eq!(merged.collections, remote.collections);
        assert_eq!(merged.environments, remote.environments);
        assert_eq!(merged.globals, remote.globals);
        assert_eq!(merged.url, local.url);
        assert_eq!(merged.timeout_ms, 12_345);
        assert_eq!(merged.active_environment, "local-env");
        assert_eq!(merged.history, local.history);
        assert_eq!(merged.websocket_saved, local.websocket_saved);
        assert_eq!(merged.sse_saved, local.sse_saved);
        assert_eq!(merged.doc_comments, local.doc_comments);
        assert!(merged.includes_settings);

        // First upload (no remote) with only collections selected leaves the
        // other modules empty and marks settings as not included.
        let fresh = merge_snapshot_for_upload(None, &local, only_collections);
        assert_eq!(fresh.collections, local.collections);
        assert!(fresh.environments.is_empty());
        assert!(fresh.globals.is_empty());
        assert!(!fresh.includes_settings);
        assert_eq!(fresh.history, None);

        // First upload with only settings + history selected.
        let fresh = merge_snapshot_for_upload(None, &local, settings_and_history);
        assert!(fresh.collections.is_empty());
        assert_eq!(fresh.url, local.url);
        assert!(fresh.includes_settings);
        assert_eq!(fresh.websocket_saved, local.websocket_saved);
        assert_eq!(fresh.sse_saved, local.sse_saved);
        assert_eq!(fresh.doc_comments, local.doc_comments);
        assert_eq!(fresh.history, local.history);

        // Full scope replaces every module from local.
        let all = merge_snapshot_for_upload(Some(&remote), &local, SyncScope::ALL);
        assert_eq!(all, local);
    }

    #[test]
    fn summarize_snapshot_diff_counts_added_updated_removed_and_respects_scope() {
        let mut old = sample_snapshot("old");
        let base_req = old.collections[0].requests[0].clone();
        let mut r2 = base_req.clone();
        r2.id = "req-2".into();
        r2.name = "请求二".into();
        let mut r3 = base_req.clone();
        r3.id = "req-3".into();
        r3.name = "请求三".into();
        old.collections[0].requests.push(r2);
        old.collections[0].requests.push(r3);
        old.collections[0].variables.push(VariableData {
            key: "old_var".into(),
            value: "1".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        old.environments.push(EnvironmentData {
            id: "staging".into(),
            name: "预发布".into(),
            variables: vec![],
        });
        old.environments.push(EnvironmentData {
            id: "prod".into(),
            name: "生产".into(),
            variables: vec![],
        });
        old.globals.push(VariableData {
            key: "old_global".into(),
            value: "1".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        old.history = Some(vec![]);

        let mut new = old.clone();
        // Collection: rename (+1 updated), r1 updated (+1), r2 removed (+1),
        // r4 added (+1), variable updated/added/removed (+1 each).
        new.collections[0].name = "用户服务（新）".into();
        new.collections[0].requests[0].body_text = "{\"name\":\"新\"}".into();
        new.collections[0].requests.retain(|r| r.id != "req-2");
        let mut r4 = base_req.clone();
        r4.id = "req-4".into();
        r4.name = "请求四".into();
        new.collections[0].requests.push(r4);
        new.collections[0].variables.retain(|v| v.key != "user_id");
        if let Some(v) = new.collections[0]
            .variables
            .iter_mut()
            .find(|v| v.key == "old_var")
        {
            v.value = "9".into();
        }
        new.collections[0].variables.push(VariableData {
            key: "new_var".into(),
            value: "2".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        // Environments: prod removed (+1), test added (+1), dev variable
        // updated (+1) and extra added (+1).
        new.environments.retain(|e| e.id != "prod");
        new.environments.push(EnvironmentData {
            id: "test".into(),
            name: "测试".into(),
            variables: vec![],
        });
        let dev = new
            .environments
            .iter_mut()
            .find(|e| e.id == "dev")
            .unwrap();
        dev.variables[0].value = "https://new.example.com".into();
        dev.variables.push(VariableData {
            key: "extra".into(),
            value: "x".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        // Globals: old_global removed (+1), user_agent updated (+1), new added (+1).
        new.globals.retain(|v| v.key != "old_global");
        if let Some(v) = new.globals.iter_mut().find(|v| v.key == "user_agent") {
            v.value = "Apilogue/0.7".into();
        }
        new.globals.push(VariableData {
            key: "new_global".into(),
            value: "y".into(),
            description: String::new(),
            secret: false,
            enabled: true,
            initial_value: None,
        });
        // History: two entries added.
        new.history = Some(vec![
            history_entry("https://a.test"),
            history_entry("https://b.test"),
        ]);
        // Settings: url + timeout + saved WebSocket / SSE presets changed.
        new.url = "{{base_url}}/v1/changed".into();
        new.timeout_ms = 60_000;
        new.websocket_saved.push(WebSocketSavedRequestData {
            id: "ws-new".into(),
            name: "新 WebSocket".into(),
            url: "wss://new.example.com/ws".into(),
            headers_text: String::new(),
            subprotocol: String::new(),
        });
        new.sse_saved.push(SseSavedRequestData {
            id: "sse-new".into(),
            name: "新 SSE".into(),
            url: "https://new.example.com/events".into(),
            headers_text: String::new(),
        });
        new.doc_comments.push(DocCommentData {
            id: "doccmt-new".into(),
            collection_id: "col-users".into(),
            target_kind: "collection".into(),
            target_id: String::new(),
            author: "审阅者".into(),
            content: "新评论".into(),
            created_at_ms: 3,
            resolved: false,
        });

        let full = summarize_snapshot_diff(&old, &new, SyncScope::ALL);
        assert_eq!(full.added, 7, "{full:?}");
        assert_eq!(full.updated, 10, "{full:?}");
        assert_eq!(full.removed, 4, "{full:?}");
        assert_eq!(full.conflicts, 0);
        assert_eq!(full.label(), "新增 7 · 更新 10 · 删除 4 · 冲突 0");
        assert!(!full.is_empty());

        // Settings and history are excluded by the default scope.
        let default_scope = summarize_snapshot_diff(&old, &new, SyncScope::DEFAULT);
        assert_eq!((default_scope.added, default_scope.updated, default_scope.removed), (5, 5, 4));

        let collections_only = SyncScope {
            collections: true,
            environments: false,
            globals: false,
            settings: false,
            history: false,
        };
        let only = summarize_snapshot_diff(&old, &new, collections_only);
        assert_eq!((only.added, only.updated, only.removed), (2, 3, 2));

        assert!(summarize_snapshot_diff(&old, &old, SyncScope::ALL).is_empty());
        let conflict = SyncChangeSummary {
            conflicts: 1,
            ..Default::default()
        };
        assert_eq!(conflict.label(), "新增 0 · 更新 0 · 删除 0 · 冲突 1");
        assert!(!conflict.is_empty());
    }

    #[test]
    fn scope_plan_reports_applicable_modules_and_labels() {
        let mut snapshot = sample_snapshot("plan");
        snapshot.history = Some(vec![history_entry("https://example.com")]);
        assert!(snapshot.includes_settings);
        let plan = sync_apply_plan(&snapshot, SyncScope::DEFAULT);
        assert!(plan.collections && plan.environments && plan.globals);
        assert!(!plan.settings && !plan.history);
        assert!(plan.any());
        assert_eq!(plan.labels(), vec!["集合", "环境", "全局变量"]);

        let plan = sync_apply_plan(&snapshot, SyncScope::ALL);
        assert!(plan.settings && plan.history);
        assert_eq!(
            plan.labels(),
            vec!["集合", "环境", "全局变量", "工作区设置", "历史记录"]
        );

        // Missing modules in the snapshot are skipped instead of applying empty data.
        snapshot.environments.clear();
        snapshot.globals.clear();
        snapshot.collections.clear();
        snapshot.includes_settings = false;
        snapshot.history = None;
        let plan = sync_apply_plan(&snapshot, SyncScope::ALL);
        assert!(!plan.any());
        assert!(plan.labels().is_empty());

        assert_eq!(SyncScope::DEFAULT.label(), "集合 / 环境 / 全局变量");
        assert_eq!(SyncScope::ALL.label(), "集合 / 环境 / 全局变量 / 工作区设置 / 历史记录");
        let none = SyncScope {
            collections: false,
            environments: false,
            globals: false,
            settings: false,
            history: false,
        };
        assert!(!none.any());
        assert_eq!(none.label(), "无");
    }

    #[test]
    fn scoped_sync_upload_merges_remote_and_skips_unchanged_selected_modules() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let mut remote = sample_snapshot("remote");
        remote.history = Some(vec![history_entry("https://remote.example.com")]);
        let first = upload(&client, &remote).unwrap();

        let mut local = sample_snapshot("local");
        local.history = Some(vec![history_entry("https://local.example.com")]);
        local.websocket_saved = vec![WebSocketSavedRequestData {
            id: "local-ws".into(),
            name: "本地 WebSocket".into(),
            url: "wss://local.example.com/ws".into(),
            headers_text: "X-Trace: local".into(),
            subprotocol: "chat".into(),
        }];
        local.sse_saved = vec![SseSavedRequestData {
            id: "local-sse".into(),
            name: "本地 SSE".into(),
            url: "https://local.example.com/events".into(),
            headers_text: "Accept: text/event-stream".into(),
        }];
        let only_collections = SyncScope {
            collections: true,
            environments: false,
            globals: false,
            settings: false,
            history: false,
        };

        // Local collections differ, local is newer → merged upload keeps the
        // remote settings / environments / history.
        let remote_bundle = fetch_remote(&client).unwrap().unwrap();
        let merged =
            merge_snapshot_for_upload(Some(&remote_bundle.snapshot), &local, only_collections);
        let outcome = sync_auto_with_remote(
            &client,
            &merged,
            first.updated_at + 100,
            Some(remote_bundle),
            ConflictPolicy::KeepNewer,
        )
        .unwrap();
        match outcome {
            SyncOutcome::Uploaded(m) => {
                let after = download(&client).unwrap();
                assert_eq!(after.collections, local.collections);
                assert_eq!(after.environments, remote.environments);
                assert_eq!(after.url, remote.url);
                assert_eq!(after.history, remote.history);
                assert_eq!(after.websocket_saved, remote.websocket_saved);
                assert_eq!(after.sse_saved, remote.sse_saved);
                assert_eq!(after.doc_comments, remote.doc_comments);
                assert_ne!(m.sha256, first.sha256);
            }
            other => panic!("expected upload, got {other:?}"),
        }

        // Selected collections now match the remote → up to date even though
        // local settings / history differ from the remote ones.
        let remote_bundle = fetch_remote(&client).unwrap().unwrap();
        let merged =
            merge_snapshot_for_upload(Some(&remote_bundle.snapshot), &local, only_collections);
        assert!(matches!(
            sync_auto_with_remote(
                &client,
                &merged,
                1,
                Some(remote_bundle),
                ConflictPolicy::KeepNewer,
            )
            .unwrap(),
            SyncOutcome::UpToDate(_)
        ));
    }

    #[test]
    fn conflict_policies_resolve_divergent_snapshots() {
        let dav = spawn_mock_dav(false);
        let client = WebDavClient::new(&config(&dav.base_url, "", "")).unwrap();
        let remote = sample_snapshot("remote");
        let local = sample_snapshot("local");

        // KeepNewer: newer local uploads, newer remote downloads, same time conflicts.
        let manifest = upload(&client, &remote).unwrap();
        let outcome = sync_auto_with_policy(
            &client,
            &local,
            manifest.updated_at + 100,
            ConflictPolicy::KeepNewer,
        )
        .unwrap();
        assert!(matches!(outcome, SyncOutcome::Uploaded(_)));
        assert_eq!(download(&client).unwrap(), local);

        let manifest = upload(&client, &remote).unwrap();
        let outcome = sync_auto_with_policy(
            &client,
            &local,
            manifest.updated_at - 100,
            ConflictPolicy::KeepNewer,
        )
        .unwrap();
        assert_eq!(outcome, SyncOutcome::Downloaded(remote.clone()));
        assert_eq!(
            sync_auto_with_policy(
                &client,
                &local,
                manifest.updated_at,
                ConflictPolicy::KeepNewer,
            )
            .unwrap_err(),
            SyncError::Conflict
        );

        // LocalPriority always uploads the local snapshot even when it is older.
        let manifest = upload(&client, &remote).unwrap();
        let outcome = sync_auto_with_policy(
            &client,
            &local,
            manifest.updated_at - 100,
            ConflictPolicy::LocalPriority,
        )
        .unwrap();
        assert!(matches!(outcome, SyncOutcome::Uploaded(_)));
        assert_eq!(download(&client).unwrap(), local);

        // RemotePriority always downloads the remote snapshot even when local is newer.
        let manifest = upload(&client, &remote).unwrap();
        let outcome = sync_auto_with_policy(
            &client,
            &local,
            manifest.updated_at + 100,
            ConflictPolicy::RemotePriority,
        )
        .unwrap();
        assert_eq!(outcome, SyncOutcome::Downloaded(remote.clone()));
        assert_eq!(download(&client).unwrap(), remote);

        // KeepBoth leaves both sides untouched and returns the remote snapshot
        // for the app to save as a conflict copy.
        let manifest = upload(&client, &remote).unwrap();
        let outcome = sync_auto_with_policy(
            &client,
            &local,
            manifest.updated_at + 100,
            ConflictPolicy::KeepBoth,
        )
        .unwrap();
        assert_eq!(outcome, SyncOutcome::ConflictKept(remote.clone()));
        assert_eq!(download(&client).unwrap(), remote);

        // Identical content and an empty remote behave the same for every policy.
        assert!(matches!(
            sync_auto_with_policy(&client, &remote, 0, ConflictPolicy::LocalPriority).unwrap(),
            SyncOutcome::UpToDate(_)
        ));
        dav.state.lock().unwrap().clear();
        let outcome =
            sync_auto_with_policy(&client, &local, 100, ConflictPolicy::RemotePriority).unwrap();
        assert!(matches!(outcome, SyncOutcome::Uploaded(_)));
    }

    #[test]
    fn conflict_policy_ids_labels_and_fallback() {
        for policy in ConflictPolicy::ALL {
            assert_eq!(ConflictPolicy::from_id(policy.id()), policy);
            assert!(!policy.label().is_empty());
            assert!(!policy.description().is_empty());
        }
        assert_eq!(ConflictPolicy::from_id("unknown"), ConflictPolicy::KeepNewer);
        assert_eq!(ConflictPolicy::from_id(" BOTH "), ConflictPolicy::KeepBoth);
        assert_eq!(
            ConflictPolicy::ALL.map(|p| p.id()),
            ["newer", "local", "remote", "both"]
        );
    }

    #[test]
    fn file_modified_millis_reads_real_file_time() {
        let path = std::env::temp_dir().join(format!(
            "apilogue-sync-mtime-{}.txt",
            std::process::id()
        ));
        let _ = std::fs::write(&path, b"x");
        assert!(file_modified_millis(&path) > 0);
        let _ = std::fs::remove_file(&path);
        assert_eq!(file_modified_millis(&path), 0);
    }

    #[test]
    fn webdav_client_sends_requests_through_configured_proxy() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || -> String {
            let mut first_line = String::new();
            for index in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                    .ok();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                if index == 0 {
                    first_line = request.lines().next().unwrap_or("").to_string();
                    // PROPFIND → 207 Multi-Status (no OPTIONS second call is
                    // required to succeed for the connection test).
                    let _ = stream.write_all(
                        b"HTTP/1.1 207 Multi-Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                } else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nAllow: OPTIONS, PROPFIND\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
                let _ = stream.flush();
            }
            first_line
        });
        let cfg = WebDavData {
            base_url: "http://dav.example.invalid".into(),
            allow_insecure_http: true,
            ..WebDavData::default()
        };
        let client = WebDavClient::new_with_proxy(
            &cfg,
            WebDavProxyConfig {
                direct: false,
                proxy: Some(format!("http://{proxy_addr}")),
            },
        )
        .unwrap();
        let info = client.test_connection().unwrap();
        assert_eq!(info.status, 207);
        assert!(info.exists);
        let first_line = handle.join().unwrap();
        assert!(
            first_line.starts_with("PROPFIND http://dav.example.invalid/"),
            "proxy request line={first_line}"
        );

        // Invalid proxy URLs surface as configuration errors.
        let err = WebDavClient::new_with_proxy(
            &cfg,
            WebDavProxyConfig {
                direct: false,
                proxy: Some("http://[bad".into()),
            },
        )
        .err()
        .expect("invalid proxy must fail");
        assert!(matches!(err, SyncError::Config(_)), "{err:?}");
    }
}
