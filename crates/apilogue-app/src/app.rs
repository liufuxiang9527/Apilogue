//! Application state + shared chrome (titlebar, status bar, overlay host).

use crate::fonts::MonoFont;
use crate::icons::{icon, Ic};
use crate::launch::LaunchRequest;
use crate::screens;
use crate::theme::{tokens, ThemeMode, Tokens};
use crate::ui::*;
use apilogue_core::{
    build_url_with_query, detect_pasted_request, export_postman_collection,
    export_postman_environment, looks_like_curl_command, looks_like_http_message,
    parse_postman_environment, parse_query, Body, FormField, KeyValue, Method, PasteSource,
    PastedBody, PastedRequest, PostmanAuth, PostmanBody, PostmanCollection, PostmanEnvValue,
    PostmanEnvironment, PostmanFormField, PostmanRequest, PostmanVariable, RequestSpec,
    SnippetBody, SnippetLanguage, SnippetRequest,
};
use apilogue_storage::{
    apply_bundle_with_selection, bundle_from_state, bundle_to_json, enforce_retention,
    parse_bundle_json, AppStateData, AuthData, AutoBackupData, BundleApplySummary, BundleData,
    BundleExportOptions, BundleImportMode, BundleSelection, CleanupPolicyData, CollectionData,
    CookieData, EnvironmentData, FolderData, FormFieldData, HistoryEntry, MockRuleData,
    MockSettingsData, NetworkSettingsData,
    PathVarData, RequestData, RequestDraftData, ResponseExampleData, ResponseLayout,
    ResponseSnapshotData, ResponseViewData, RunnerConfigData, SnapshotResponseData, TrashEntry,
    TrashKind, VariableData, WebDavData, WorkspaceLayoutData, MAX_COOKIES, MAX_HISTORY,
    MAX_RESPONSE_EXAMPLES, MAX_SNAPSHOTS, MAX_TRASH,
};
use base64::Engine as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use crate::scale::px;
use crate::scale::{normalize_code_font_size, normalize_ui_scale};
use crate::shortcuts::{primary_label, shortcut_label, MenuCommand};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::Arc;

/// User-facing application version shown in the status bar and `.apilogue` bundles.
pub const APP_VERSION: &str = "0.6.2";
/// Build metadata embedded by `build.rs` (UX-16).
pub const APP_COMMIT: &str = match option_env!("APILOGUE_GIT_COMMIT") {
    Some(v) => v,
    None => "unknown",
};
pub const APP_BRANCH: &str = match option_env!("APILOGUE_GIT_BRANCH") {
    Some(v) => v,
    None => "unknown",
};
pub const APP_BUILD_NUMBER: &str = match option_env!("APILOGUE_BUILD_NUMBER") {
    Some(v) => v,
    None => "0",
};
pub const APP_BUILT_AT_RAW: &str = match option_env!("APILOGUE_BUILT_AT") {
    Some(v) => v,
    None => "0",
};

/// UX-20: pick the file a drop should act on: prefer the first existing
/// regular file, otherwise fall back to the first dropped path so callers can
/// surface a readable error.
pub fn first_dropped_file(paths: &[PathBuf]) -> Option<&PathBuf> {
    paths
        .iter()
        .find(|path| path.is_file())
        .or_else(|| paths.first())
}

fn dropped_file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

/// Update channel preference shown on the About page (UX-16).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateChannel {
    Stable,
    Beta,
    Nightly,
}

impl UpdateChannel {
    pub const ALL: [UpdateChannel; 3] = [
        UpdateChannel::Stable,
        UpdateChannel::Beta,
        UpdateChannel::Nightly,
    ];

    pub fn id(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "stable",
            UpdateChannel::Beta => "beta",
            UpdateChannel::Nightly => "nightly",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "稳定版",
            UpdateChannel::Beta => "测试版",
            UpdateChannel::Nightly => "夜间版",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "仅接收经过验证的正式版本，推荐日常使用",
            UpdateChannel::Beta => "提前体验候选版本（RC / Beta），可能包含未稳定改动",
            UpdateChannel::Nightly => "追踪最新开发构建，变化最频繁、稳定性最低",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "beta" => UpdateChannel::Beta,
            "nightly" => UpdateChannel::Nightly,
            _ => UpdateChannel::Stable,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MainScreen {
    Workspace,
    Environment,
    Runner,
    Import,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    WebDav,
    Appearance,
    Network,
    Mock,
    Data,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Main(MainScreen),
    Settings(SettingsTab),
}

/// State of the response viewer in the workspace screen.
pub enum ResponseState {
    /// Initial design mock shown before the first real request is sent.
    Sample,
    Loading,
    Success(apilogue_http::HttpResponseData),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidebarTab {
    Collections,
    History,
}

impl SidebarTab {
    /// Stable id persisted in `layout.json` (COL-11).
    pub fn id(self) -> &'static str {
        match self {
            SidebarTab::Collections => "collections",
            SidebarTab::History => "history",
        }
    }

    /// Restore a sidebar tab from its persisted id (unknown → Collections).
    pub fn from_id(id: &str) -> Self {
        match id {
            "history" => SidebarTab::History,
            _ => SidebarTab::Collections,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RequestTab {
    Params,
    Auth,
    Headers,
    Body,
    Script,
    Description,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResponseTab {
    Body,
    Headers,
    Cookies,
    Tests,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyMode {
    Pretty,
    Raw,
    Preview,
    /// Offset / hex / ASCII dump for binary or text responses (RES-12).
    Hex,
}

pub const DEFAULT_HEADERS_TEXT: &str = "Accept: application/json\nX-Tenant-Id: {{tenant_id}}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthKind {
    None,
    Bearer,
    Basic,
    ApiKey,
    /// OAuth 2.0 client-credentials / refresh-token token cache (SEC-06).
    OAuth2,
    /// Use the owning collection's auth (COL-06).
    Inherit,
}

impl AuthKind {
    pub fn id(self) -> &'static str {
        match self {
            AuthKind::None => "none",
            AuthKind::Bearer => "bearer",
            AuthKind::Basic => "basic",
            AuthKind::ApiKey => "api_key",
            AuthKind::OAuth2 => "oauth2",
            AuthKind::Inherit => "inherit",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "bearer" => AuthKind::Bearer,
            "basic" => AuthKind::Basic,
            "api_key" => AuthKind::ApiKey,
            "oauth2" | "oauth_2" | "oauth" => AuthKind::OAuth2,
            "inherit" => AuthKind::Inherit,
            _ => AuthKind::None,
        }
    }

    pub fn badge(self) -> Option<&'static str> {
        match self {
            AuthKind::None => None,
            AuthKind::Bearer => Some("Bearer"),
            AuthKind::Basic => Some("Basic"),
            AuthKind::ApiKey => Some("API Key"),
            AuthKind::OAuth2 => Some("OAuth2"),
            AuthKind::Inherit => Some("继承"),
        }
    }
}

/// Tabs of the collection configuration modal (COL-06).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CollectionModalTab {
    Scripts,
    Variables,
    Auth,
    Description,
}

impl CollectionModalTab {
    pub fn label(self) -> &'static str {
        match self {
            CollectionModalTab::Scripts => "脚本",
            CollectionModalTab::Variables => "变量",
            CollectionModalTab::Auth => "授权",
            CollectionModalTab::Description => "描述",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncDirection {
    Both,
    Upload,
    Download,
}

/// Toggleable modules of the WebDAV sync scope (DAV-04).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncScopeItem {
    Collections,
    Environments,
    Globals,
    Settings,
    History,
}

/// First-sync merge strategy choices shown by the WebDAV wizard (DAV-06).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergeWizardChoice {
    Newer,
    LocalFirst,
    RemoteFirst,
    KeepBoth,
}

/// Result of a bidirectional WebDAV sync task.
enum SyncRunOutcome {
    Done(apilogue_sync::SyncOutcome, apilogue_sync::SyncChangeSummary),
    NeedsMergeWizard(apilogue_sync::RemoteBundle),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    Idle,
    Busy(String),
    Ok(String),
    Error(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncLogLevel {
    Ok,
    Up,
    Down,
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct SyncLogEntry {
    pub time: String,
    pub level: SyncLogLevel,
    pub message: String,
}

/// Which document format the import page is currently reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSource {
    Postman,
    OpenApi,
}

/// Parsed Postman collection waiting for import confirmation.
#[derive(Clone, Debug)]
pub struct ImportPreview {
    pub source_name: String,
    pub source_path: String,
    pub collection: apilogue_core::PostmanCollection,
}

/// Summary shown after a Postman import finished.
#[derive(Clone, Debug, Default)]
pub struct ImportDone {
    pub collection_name: String,
    pub requests: usize,
    pub env_name: Option<String>,
    pub variables: usize,
    pub scripts: usize,
    pub warnings: Vec<String>,
    pub first_request_id: Option<String>,
}

/// Stages of a background import parse (IO-16). Progress is displayed in the
/// import source card while the file is read and parsed off the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ImportJobStage {
    Reading = 0,
    Parsing = 1,
    Building = 2,
}

impl ImportJobStage {
    pub fn label(self) -> &'static str {
        match self {
            ImportJobStage::Reading => "读取文件",
            ImportJobStage::Parsing => "解析文档",
            ImportJobStage::Building => "生成预览",
        }
    }

    fn from_u8(value: u8) -> Self {
        match value {
            1 => ImportJobStage::Parsing,
            2 => ImportJobStage::Building,
            _ => ImportJobStage::Reading,
        }
    }
}

/// UI snapshot of a running background import job (IO-16, session only).
#[derive(Clone, Debug, PartialEq)]
pub struct ImportJobState {
    pub id: u64,
    pub source: ImportSource,
    pub file_name: String,
    pub path: String,
    pub total_bytes: u64,
    pub bytes_read: u64,
    pub stage: ImportJobStage,
    pub percent: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ImportJobProgress {
    stage: ImportJobStage,
    bytes_read: u64,
    total_bytes: u64,
    percent: u8,
}

/// Shared cancellation / progress state between the UI thread and the
/// background import task. Reading is chunked so a large collection can be
/// cancelled promptly; the parser result is also ignored after cancellation.
struct ImportJobControl {
    canceled: AtomicBool,
    finished: AtomicBool,
    stage: AtomicU8,
    bytes_read: AtomicU64,
    total_bytes: AtomicU64,
    percent: AtomicU8,
}

impl ImportJobControl {
    fn new() -> Self {
        Self {
            canceled: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            stage: AtomicU8::new(ImportJobStage::Reading as u8),
            bytes_read: AtomicU64::new(0),
            total_bytes: AtomicU64::new(0),
            percent: AtomicU8::new(0),
        }
    }

    fn cancel(&self) {
        self.canceled.store(true, Ordering::Relaxed);
    }

    fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::Relaxed)
    }

    fn finish(&self) {
        self.percent.store(100, Ordering::Relaxed);
        self.finished.store(true, Ordering::Relaxed);
    }

    fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    fn set_total(&self, total: u64) {
        self.total_bytes.store(total, Ordering::Relaxed);
    }

    fn set_read(&self, bytes: u64) {
        self.bytes_read.store(bytes, Ordering::Relaxed);
        let total = self.total_bytes.load(Ordering::Relaxed);
        let pct = if total == 0 {
            if bytes > 0 { 5 } else { 0 }
        } else {
            ((bytes as u128 * 20) / total as u128).min(20) as u8
        };
        self.percent.store(pct, Ordering::Relaxed);
    }

    fn set_stage(&self, stage: ImportJobStage, percent: u8) {
        self.stage.store(stage as u8, Ordering::Relaxed);
        self.percent.store(percent, Ordering::Relaxed);
    }

    fn snapshot(&self) -> ImportJobProgress {
        ImportJobProgress {
            stage: ImportJobStage::from_u8(self.stage.load(Ordering::Relaxed)),
            bytes_read: self.bytes_read.load(Ordering::Relaxed),
            total_bytes: self.total_bytes.load(Ordering::Relaxed),
            percent: self.percent.load(Ordering::Relaxed),
        }
    }
}

/// Parsed `.apilogue` bundle waiting for the user to choose an import mode
/// and, for incremental import (IO-13), which collections / environments to apply.
#[derive(Clone, Debug)]
pub struct BundlePending {
    pub file_name: String,
    pub bundle: BundleData,
    pub selection: BundleSelection,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RunnerReportFormat {
    Json,
    Html,
    Junit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunnerStatus {
    Idle,
    Running,
    Paused,
    Finished,
    Stopped,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunnerLogKind {
    Info,
    Request,
    Ok,
    Fail,
    Script,
}

#[derive(Clone, Debug)]
pub struct RunnerLog {
    pub time: String,
    pub kind: RunnerLogKind,
    pub message: String,
}

/// Maximum saved response body characters per runner result (RUN-04).
pub const RUNNER_SAVED_BODY_LIMIT: usize = 8_000;

/// Saved response snapshot for a runner result when "保存响应" is enabled
/// (RUN-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRunnerResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub body_truncated: bool,
    pub elapsed_ms: u64,
}

/// Build a saved runner response, clipping the body to
/// [`RUNNER_SAVED_BODY_LIMIT`] characters.
pub fn saved_runner_response(
    status: u16,
    status_text: &str,
    headers: &[(String, String)],
    body_text: &str,
    elapsed_ms: u64,
) -> SavedRunnerResponse {
    let body_chars = body_text.chars().count();
    let truncated = body_chars > RUNNER_SAVED_BODY_LIMIT;
    let body = if truncated {
        body_text.chars().take(RUNNER_SAVED_BODY_LIMIT).collect()
    } else {
        body_text.to_string()
    };
    SavedRunnerResponse {
        status,
        status_text: status_text.to_string(),
        headers: headers.to_vec(),
        body,
        body_truncated: truncated,
        elapsed_ms,
    }
}

fn saved_response_from_http(data: &apilogue_http::HttpResponseData) -> SavedRunnerResponse {
    saved_runner_response(
        data.status,
        &data.status_text,
        &data.headers,
        &data.body_text,
        data.elapsed_ms as u64,
    )
}

/// Baseline of mutable variables captured when a runner starts (RUN-04).
#[derive(Clone, Debug, Default)]
struct RunnerVarBaseline {
    environments: Vec<EnvironmentData>,
    globals: Vec<VariableData>,
    collections: Vec<(String, Vec<VariableData>)>,
}

/// Restore environment / global / collection variables from a runner baseline
/// (RUN-04). Returns `true` when anything changed.
fn apply_runner_var_baseline(
    environments: &mut [EnvironmentData],
    globals: &mut Vec<VariableData>,
    collections: &mut [CollectionData],
    baseline: &RunnerVarBaseline,
) -> bool {
    let mut changed = false;
    for env in environments.iter_mut() {
        if let Some(saved) = baseline.environments.iter().find(|e| e.id == env.id) {
            if env.variables != saved.variables {
                env.variables = saved.variables.clone();
                changed = true;
            }
        }
    }
    if *globals != baseline.globals {
        *globals = baseline.globals.clone();
        changed = true;
    }
    for col in collections.iter_mut() {
        if let Some((_, saved)) = baseline.collections.iter().find(|(id, _)| id == &col.id) {
            if col.variables != *saved {
                col.variables = saved.clone();
                changed = true;
            }
        }
    }
    changed
}

#[derive(Clone, Debug)]
pub struct RunResult {
    pub iteration: usize,
    /// 1-based attempt number for this request (RUN-08 retries increment it).
    pub attempt: u32,
    pub request_id: String,
    pub request_name: String,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub status_text: String,
    pub elapsed_ms: Option<u64>,
    pub ok: bool,
    /// Skipped by `pm.execution.skipRequest()` in a pre-request script
    /// (SCR-09); no HTTP request was sent.
    pub skipped: bool,
    pub error: Option<String>,
    pub tests: Vec<apilogue_script::TestResult>,
    pub logs: Vec<apilogue_script::ConsoleEntry>,
    /// Saved response when runner option「保存响应」is enabled (RUN-04).
    pub response: Option<SavedRunnerResponse>,
}

impl RunResult {
    pub fn passed(&self) -> bool {
        !self.skipped && self.ok && self.error.is_none() && self.tests.iter().all(|t| t.passed)
    }
}

/// How the collection runner should proceed after one executed request
/// (SCR-09 / RUN-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunnerAdvance {
    /// Execute the request at `index` during `iteration` (1-based).
    Next { index: usize, iteration: usize },
    /// `setNextRequest(null)` requested stopping the run.
    StopByScript,
    /// `setNextRequest(name)` referenced a request that does not exist.
    UnknownTarget(String),
    /// All iterations finished naturally.
    Finished,
}

struct RunnerJobOutput {
    result: RunResult,
    mutations: Vec<apilogue_script::VariableMutation>,
    /// `(response_url, Set-Cookie)` records captured during the request (REQ-15).
    set_cookies: Vec<(String, String)>,
    /// Cookie Jar after the pre-script, main response and tests script
    /// (SCR-19); `None` when the automatic Cookie Jar is disabled.
    cookie_jar: Option<Vec<apilogue_core::Cookie>>,
    /// Flow directive from `pm.execution.setNextRequest` / legacy
    /// `postman.setNextRequest` (SCR-09 / RUN-05); tests override pre-request.
    next_request: Option<apilogue_script::NextRequestDirective>,
}

/// Parsed runner data-file summary shown in the runner header.
#[derive(Clone, Debug, Default)]
pub struct RunnerDataInfo {
    pub file_name: String,
    pub rows: usize,
    pub columns: Vec<String>,
    pub error: Option<String>,
}

/// What is currently being renamed inline in the collection tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameTarget {
    Collection(String),
    Folder(String),
    Request(String),
    Environment(String),
}

/// Which collection / folder the script modal is editing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptTarget {
    Collection(String),
    Folder(String),
}

/// What executing a global-search result does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchAction {
    OpenRequest(String),
    OpenEnvironment(String),
    OpenGlobals,
    OpenRunner,
    OpenImport,
    OpenEnvironmentPage,
    OpenWebdav,
    ToggleTheme,
    OpenCurlImport,
    NewCollection,
    FindReplace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Request,
    Environment,
    Variable,
    Command,
}

/// Workspace-level keyboard shortcuts (UX-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceShortcut {
    Send,
    Save,
    NewRequest,
}

/// Map a root key-down event to a workspace shortcut. `key` is expected to be
/// the lowercased GPUI key name already (e.g. `"enter"`, `"s"`, `"n"`).
pub fn workspace_shortcut(
    key: &str,
    control: bool,
    shift: bool,
    alt: bool,
) -> Option<WorkspaceShortcut> {
    if !control || shift || alt {
        return None;
    }
    match key {
        "enter" | "return" => Some(WorkspaceShortcut::Send),
        "s" => Some(WorkspaceShortcut::Save),
        "n" => Some(WorkspaceShortcut::NewRequest),
        _ => None,
    }
}

/// Destructive action waiting for confirmation in the shared confirm dialog
/// (UX-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    DeleteCollection(String),
    DeleteFolder(String),
    DeleteRequest(String),
    DeleteEnvironment(String),
    DeleteSnapshot(String),
    ClearSnapshots,
    ClearHistory,
    ClearCookies,
    CleanUnusedVariables,
    PermanentlyDeleteTrash(String),
    EmptyTrash,
}

/// State of the destructive-action confirmation modal (UX-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmDialogState {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

/// Visual tone of a transient toast notification (UX-11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Success,
    Info,
    Error,
}

/// One transient toast message (UX-11, session only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastState {
    pub id: String,
    pub tone: ToastTone,
    pub message: String,
}

/// Auto-dismiss delay for a toast; errors stay visible a little longer.
pub fn toast_lifetime_ms(tone: ToastTone) -> u64 {
    match tone {
        ToastTone::Success | ToastTone::Info => 2_800,
        ToastTone::Error => 5_000,
    }
}

/// What a right-click context menu was opened for (COL-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextMenuTarget {
    Collection(String),
    Folder(String),
    Request(String),
    /// Request tab in the tab strip (id = request id).
    Tab(String),
    /// History entry index (newest first).
    History(usize),
    /// Response panel (copy / save / snapshot actions).
    Response,
}

/// Open context menu position and target.
#[derive(Clone, Debug)]
pub struct ContextMenuState {
    pub target: ContextMenuTarget,
    pub x: f32,
    pub y: f32,
}

/// Payload carried while dragging a request / folder in the collection tree (COL-04).
#[derive(Clone, Debug)]
pub struct DragItem {
    pub is_folder: bool,
    pub id: String,
    pub name: String,
}

/// Navigation / close action deferred by the unsaved-changes prompt (COL-08).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingAction {
    OpenRequest(String),
    CloseTab(String),
    RestoreHistory(usize),
    CloseOtherTabs(String),
    CloseAllTabs,
}

/// Choice made in the unsaved-changes prompt (COL-08).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

/// One entry in the global search / command palette (COL-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub title: String,
    pub subtitle: String,
    /// HTTP method for request hits (rendered as a badge).
    pub method: Option<String>,
    pub action: SearchAction,
    pub score: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthLocation {
    Header,
    Query,
}

impl AuthLocation {
    pub fn id(self) -> &'static str {
        match self {
            AuthLocation::Header => "header",
            AuthLocation::Query => "query",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id == "query" {
            AuthLocation::Query
        } else {
            AuthLocation::Header
        }
    }
}

/// Editable row of the environment variable table (entities hold the current text).
pub struct EnvVarRow {
    pub enabled: bool,
    pub secret: bool,
    pub key: Entity<InputState>,
    pub value: Entity<InputState>,
    pub desc: Entity<InputState>,
}

/// Editable row of the Path Variables table (REQ-04); names are derived from
/// `:name` placeholders in the URL path, only the value is editable.
#[derive(Clone)]
pub struct PathRow {
    pub name: String,
    pub value: Entity<InputState>,
}

/// Editable row of the Query Params table (mirrors the URL query string).
pub struct ParamRow {
    pub enabled: bool,
    pub key: Entity<InputState>,
    pub value: Entity<InputState>,
}

/// Kind of request body currently being edited (REQ-06..REQ-10).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RequestBodyKind {
    None,
    Raw,
    FormData,
    UrlEncoded,
    Binary,
}

impl RequestBodyKind {
    pub fn id(self) -> &'static str {
        match self {
            RequestBodyKind::None => "none",
            RequestBodyKind::Raw => "raw",
            RequestBodyKind::FormData => "form_data",
            RequestBodyKind::UrlEncoded => "urlencoded",
            RequestBodyKind::Binary => "binary",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "none" => Some(RequestBodyKind::None),
            "raw" => Some(RequestBodyKind::Raw),
            "form_data" => Some(RequestBodyKind::FormData),
            "urlencoded" => Some(RequestBodyKind::UrlEncoded),
            "binary" => Some(RequestBodyKind::Binary),
            _ => None,
        }
    }
}

/// Interpret a stored body mode; an empty mode (legacy state) falls back to
/// `raw` when there is body text and `none` otherwise.
fn resolve_body_kind(mode: &str, body_text: &str) -> RequestBodyKind {
    RequestBodyKind::from_id(mode).unwrap_or_else(|| {
        if body_text.is_empty() {
            RequestBodyKind::None
        } else {
            RequestBodyKind::Raw
        }
    })
}

/// Editable row of the form-data / x-www-form-urlencoded table.
pub struct FormRow {
    pub enabled: bool,
    pub is_file: bool,
    pub key: Entity<InputState>,
    pub value: Entity<InputState>,
}

fn var(
    key: &str,
    value: &str,
    description: &str,
    secret: bool,
    enabled: bool,
) -> VariableData {
    VariableData {
        key: key.to_string(),
        value: value.to_string(),
        description: description.to_string(),
        secret,
        enabled,
    }
}

/// Built-in environments, shown on screen 02 when no local state exists yet.
pub fn default_environments() -> Vec<EnvironmentData> {
    vec![
        EnvironmentData {
            id: "dev".into(),
            name: "开发环境".into(),
            variables: vec![
                var("base_url", "https://api.apilogue.dev", "API 基础地址", false, true),
                var("api_version", "v1", "接口版本前缀", false, true),
                var("token", "dev-token-demo", "测试环境访问令牌", true, true),
                var("tenant_id", "acme-labs", "租户标识", false, true),
                var("timeout_ms", "30000", "请求超时（毫秒）", false, false),
                var("admin_email", "admin@apilogue.dev", "测试账号邮箱", false, false),
                var("webhook_secret", "whsec_demo", "Webhook 验签密钥", true, false),
                var("user_agent", "Apilogue/0.6", "自定义 User-Agent", false, false),
                var("api_region", "cn-east-1", "服务区域", false, false),
            ],
        },
        EnvironmentData {
            id: "staging".into(),
            name: "预发布环境".into(),
            variables: vec![
                var("base_url", "https://staging.api.apilogue.dev", "预发布 API 地址", false, true),
                var("api_version", "v1", "接口版本前缀", false, true),
                var("token", "staging-token-demo", "预发布访问令牌", true, true),
                var("tenant_id", "acme-labs", "租户标识", false, true),
                var("debug", "true", "开启调试响应头", false, true),
            ],
        },
        EnvironmentData {
            id: "prod".into(),
            name: "生产环境".into(),
            variables: vec![
                var("base_url", "https://api.apilogue.com", "生产 API 地址", false, true),
                var("api_version", "v1", "接口版本前缀", false, true),
                var("token", "prod-token-placeholder", "生产访问令牌", true, true),
                var("tenant_id", "acme-labs", "租户标识", false, true),
                var("timeout_ms", "15000", "请求超时（毫秒）", false, true),
                var("api_region", "cn-east-1", "服务区域", false, true),
            ],
        },
    ]
}

/// Built-in global variables (lowest user-defined scope).
fn seed_request(
    id: &str,
    name: &str,
    method: &str,
    url: &str,
    headers_text: &str,
    body_text: &str,
) -> RequestData {
    RequestData {
        id: id.into(),
        name: name.into(),
        folder_id: None,
        description: String::new(),
        method: method.into(),
        url: url.into(),
        path_vars: Vec::new(),
        headers_text: headers_text.into(),
        body_text: body_text.into(),
        pre_request_script: String::new(),
        test_script: String::new(),
        body_mode: if body_text.is_empty() {
            "none".into()
        } else {
            "raw".into()
        },
        form_fields: Vec::new(),
        binary_path: String::new(),
        auth: AuthData {
            kind: "inherit".into(),
            ..AuthData::default()
        },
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

/// Built-in example collections shown on first launch.
pub fn default_collections() -> Vec<CollectionData> {
    let json_headers = "Accept: application/json\nContent-Type: application/json";
    vec![
        CollectionData {
            id: "col-users".into(),
            name: "用户服务".into(),
            description: "用户管理接口示例：列表、详情、创建与删除。".into(),
            auth: AuthData::default(),
            variables: vec![var(
                "user_id",
                "usr_8f3a2c",
                "示例用户 ID（集合变量）",
                false,
                true,
            )],
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            favorite: false,
            requests: vec![
                seed_request(
                    "req-users-list",
                    "获取用户列表",
                    "GET",
                    "{{base_url}}/{{api_version}}/users",
                    "Accept: application/json",
                    "",
                ),
                seed_request(
                    "req-users-detail",
                    "获取用户详情",
                    "GET",
                    "{{base_url}}/{{api_version}}/users/{{user_id}}",
                    "Accept: application/json",
                    "",
                ),
                seed_request(
                    "req-users-create",
                    "创建用户",
                    "POST",
                    "{{base_url}}/{{api_version}}/users",
                    DEFAULT_HEADERS_TEXT,
                    apilogue_core::DEFAULT_BODY_JSON,
                ),
                seed_request(
                    "req-users-delete",
                    "删除用户",
                    "DELETE",
                    "{{base_url}}/{{api_version}}/users/{{user_id}}",
                    "Accept: application/json",
                    "",
                ),
            ],
        },
        CollectionData {
            id: "col-orders".into(),
            name: "订单服务".into(),
            description: "订单接口示例：创建、详情与取消订单。".into(),
            auth: AuthData::default(),
            variables: vec![var(
                "order_id",
                "ord_20261226",
                "示例订单 ID（集合变量）",
                false,
                true,
            )],
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            favorite: false,
            requests: vec![
                seed_request(
                    "req-orders-create",
                    "创建订单",
                    "POST",
                    "{{base_url}}/{{api_version}}/orders",
                    DEFAULT_HEADERS_TEXT,
                    "{\n  \"items\": [\n    { \"sku\": \"A-1024\", \"qty\": 2 }\n  ],\n  \"coupon\": \"{{coupon_code}}\"\n}",
                ),
                seed_request(
                    "req-orders-detail",
                    "订单详情",
                    "GET",
                    "{{base_url}}/{{api_version}}/orders/{{order_id}}",
                    "Accept: application/json",
                    "",
                ),
                seed_request(
                    "req-orders-cancel",
                    "取消订单",
                    "DELETE",
                    "{{base_url}}/{{api_version}}/orders/{{order_id}}",
                    "Accept: application/json",
                    "",
                ),
            ],
        },
        CollectionData {
            id: "col-auth".into(),
            name: "认证接口".into(),
            description: "登录与刷新 Token 接口示例。".into(),
            auth: AuthData::default(),
            variables: vec![var(
                "refresh_token",
                "rt_demo_refresh_token",
                "示例刷新令牌（集合变量）",
                true,
                true,
            )],
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            favorite: false,
            requests: vec![
                seed_request(
                    "req-auth-login",
                    "登录",
                    "POST",
                    "{{base_url}}/{{api_version}}/auth/login",
                    json_headers,
                    "{\n  \"email\": \"{{user_email}}\",\n  \"password\": \"{{password}}\"\n}",
                ),
                seed_request(
                    "req-auth-refresh",
                    "刷新 Token",
                    "POST",
                    "{{base_url}}/{{api_version}}/auth/refresh",
                    json_headers,
                    "{\n  \"refresh_token\": \"{{refresh_token}}\"\n}",
                ),
            ],
        },
    ]
}

fn default_open_tabs(collections: &[CollectionData]) -> Vec<String> {
    let preferred = ["req-users-create", "req-users-list", "req-users-detail"];
    let mut tabs: Vec<String> = preferred
        .iter()
        .filter(|id| request_in(collections, id).is_some())
        .map(|id| id.to_string())
        .collect();
    if tabs.is_empty() {
        if let Some(id) = first_request_id(collections) {
            tabs.push(id);
        }
    }
    tabs
}

pub fn request_in<'a>(collections: &'a [CollectionData], id: &str) -> Option<&'a RequestData> {
    collections
        .iter()
        .flat_map(|c| c.requests.iter())
        .find(|r| r.id == id)
}

fn request_in_mut<'a>(
    collections: &'a mut [CollectionData],
    id: &str,
) -> Option<&'a mut RequestData> {
    collections
        .iter_mut()
        .flat_map(|c| c.requests.iter_mut())
        .find(|r| r.id == id)
}

fn first_request_id(collections: &[CollectionData]) -> Option<String> {
    collections
        .iter()
        .flat_map(|c| c.requests.iter())
        .next()
        .map(|r| r.id.clone())
}

/// Index of the tab that becomes active after closing the tab at `closed_index`
/// (0-based index within the list *after* removal). `None` when no tabs remain.
fn next_tab_index(len_after: usize, closed_index: usize) -> Option<usize> {
    if len_after == 0 {
        None
    } else {
        Some(closed_index.min(len_after - 1))
    }
}

fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{prefix}-{ms:x}-{n:x}")
}

pub fn default_globals() -> Vec<VariableData> {
    vec![
        var("user_agent", "Apilogue/0.6", "全局 User-Agent", false, true),
        var("accept_language", "zh-CN", "全局语言偏好", false, true),
        var("default_currency", "CNY", "默认货币", false, true),
    ]
}

/// Resolved display info for one `{{variable}}` placeholder in the current
/// request (ENV-07 / ENV-16): definition state, effective scope, current value
/// and whether the value itself contains a reference cycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableReferenceInfo {
    pub name: String,
    pub defined: bool,
    pub secret: bool,
    /// `"环境"` / `"集合"` / `"全局"`; empty when undefined.
    pub source: &'static str,
    pub value: String,
    pub has_cycle: bool,
}

/// Snapshot of the final concrete request produced for preview (REQ-21):
/// variables, path variables, auth and Cookie Jar already applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestPreview {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body_display: String,
    pub body_bytes_len: usize,
    pub body_is_binary: bool,
    pub body_truncated: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

/// Plain-text form of [`RequestPreview`] used by the modal's copy action.
pub fn format_request_preview_text(preview: &RequestPreview) -> String {
    if let Some(err) = &preview.error {
        return format!("请求无法准备：{err}");
    }
    let mut out = String::new();
    out.push_str(&preview.method);
    out.push(' ');
    out.push_str(&preview.url);
    out.push('\n');
    for (name, value) in &preview.headers {
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value);
        out.push('\n');
    }
    if !preview.headers.is_empty() {
        out.push('\n');
    }
    if !preview.body_display.is_empty() {
        out.push_str(&preview.body_display);
        out.push('\n');
    }
    if !preview.warnings.is_empty() {
        out.push_str("\n警告：\n");
        for w in &preview.warnings {
            out.push_str("- ");
            out.push_str(w);
            out.push('\n');
        }
    }
    out
}

/// Per-request HTTP protocol preference (REQ-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestHttpVersion {
    Auto,
    Http1,
    Http2,
}

impl RequestHttpVersion {
    pub fn id(self) -> &'static str {
        match self {
            RequestHttpVersion::Auto => "auto",
            RequestHttpVersion::Http1 => "http1",
            RequestHttpVersion::Http2 => "http2",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RequestHttpVersion::Auto => "自动",
            RequestHttpVersion::Http1 => "HTTP/1.1",
            RequestHttpVersion::Http2 => "HTTP/2",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "http1" => RequestHttpVersion::Http1,
            "http2" => RequestHttpVersion::Http2,
            _ => RequestHttpVersion::Auto,
        }
    }
}

/// Global proxy mode in Settings → 代理与网络 (SEC-02).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkProxyMode {
    System,
    Custom,
}

impl NetworkProxyMode {
    pub fn id(self) -> &'static str {
        match self {
            NetworkProxyMode::System => "system",
            NetworkProxyMode::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NetworkProxyMode::System => "系统代理",
            NetworkProxyMode::Custom => "自定义代理",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            NetworkProxyMode::System => "使用操作系统代理（未配置时按 HTTPS_PROXY / HTTP_PROXY / ALL_PROXY 环境变量与 NO_PROXY 绕过规则解析）。",
            NetworkProxyMode::Custom => "所有未单独设置代理的请求都通过下方自定义 HTTP 代理发送；请求「设置」中填写的代理会覆盖这里。",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id.eq_ignore_ascii_case("custom") {
            NetworkProxyMode::Custom
        } else {
            NetworkProxyMode::System
        }
    }
}

/// Parse the per-script timeout input (50–600000 ms; invalid falls back).
pub fn parse_script_timeout_ms(raw: &str, fallback: u64) -> (u64, Option<String>) {
    let fallback = fallback.clamp(50, 600_000);
    match raw.trim().parse::<u64>() {
        Ok(ms) if (50..=600_000).contains(&ms) => (ms, None),
        _ => (
            fallback,
            Some(format!("脚本超时时间无效（需 50–600000 ms），使用 {fallback} ms")),
        ),
    }
}

/// Parse the per-script memory limit input (0–4096 MiB; 0 = unlimited).
pub fn parse_script_memory_limit_mb(raw: &str, fallback: u32) -> (u32, Option<String>) {
    let fallback = fallback.min(4096);
    match raw.trim().parse::<u32>() {
        Ok(mb) if mb <= 4096 => (mb, None),
        _ => (
            fallback,
            Some(format!("脚本内存上限无效（需 0–4096 MB，0 为不限），使用 {fallback} MB")),
        ),
    }
}

/// Built-in Postman-style dynamic variable names offered by autocomplete (ENV-06).
pub const DYNAMIC_VARIABLE_NAMES: &[&str] = &[
    "$guid",
    "$randomUUID",
    "$timestamp",
    "$isoTimestamp",
    "$randomInt",
    "$randomAlphaNumeric",
    "$randomBoolean",
    "$randomEmail",
    "$randomFirstName",
    "$randomLastName",
    "$randomFullName",
    "$randomUserName",
    "$randomIP",
    "$randomColor",
    "$randomHexColor",
    "$randomPhoneNumber",
];

/// Result of resolving which scope wins for a variable key (ENV-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableScopeResolution {
    pub key: String,
    /// `"Environment"` / `"Collection"` / `"Global"` / `"Dynamic"` / `"未定义"`.
    pub scope: &'static str,
    pub detail: String,
    pub value: String,
    pub secret: bool,
    /// Lower-priority scopes that also define the key and are shadowed.
    pub overridden: Vec<&'static str>,
}

/// Pick the highest-priority scope among Environment > Collection > Global and
/// report lower scopes that were shadowed (ENV-11).
pub fn resolve_scope_precedence(
    environment: Option<(String, bool)>,
    collection: Option<(String, bool)>,
    global: Option<(String, bool)>,
) -> Option<(&'static str, (String, bool), Vec<&'static str>)> {
    if let Some(value) = environment {
        let mut overridden = Vec::new();
        if collection.is_some() {
            overridden.push("Collection");
        }
        if global.is_some() {
            overridden.push("Global");
        }
        return Some(("Environment", value, overridden));
    }
    if let Some(value) = collection {
        let mut overridden = Vec::new();
        if global.is_some() {
            overridden.push("Global");
        }
        return Some(("Collection", value, overridden));
    }
    global.map(|value| ("Global", value, Vec::new()))
}

/// One candidate shown by the `{{` variable autocomplete popup (ENV-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableCompletionItem {
    pub name: String,
    pub value: String,
    /// `"环境"` / `"集合"` / `"全局"` / `"动态"`.
    pub source: &'static str,
    pub secret: bool,
}

/// Editor field that currently owns the variable autocomplete popup (ENV-06).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionTarget {
    Url,
    Headers,
    Body,
    AuthToken,
    AuthUser,
    AuthPass,
    AuthKeyName,
    AuthKeyValue,
    BinaryPath,
    PathVar(usize),
    ParamKey(usize),
    ParamValue(usize),
    FormKey(usize),
    FormValue(usize),
    PreScript,
    TestScript,
}

/// Active variable autocomplete state (ENV-06, session only).
#[derive(Clone, Debug)]
pub struct VariableCompletionState {
    pub target: CompletionTarget,
    /// Byte offset of the triggering `{{`.
    pub trigger_start: usize,
    /// Byte offset of the cursor when the state was last refreshed.
    pub cursor: usize,
    pub query: String,
    pub items: Vec<VariableCompletionItem>,
    pub selected: usize,
    /// Text snapshot at trigger refresh; used to strip an Enter-inserted newline
    /// when accepting in multiline editors.
    pub value_snapshot: String,
}

pub struct ApilogueApp {
    pub view: View,
    pub theme: ThemeMode,
    pub show_update: bool,
    /// UX-22: first-run onboarding guide modal + persisted completion flag.
    pub show_onboarding: bool,
    pub onboarding_completed: bool,
    /// UX-10: interface zoom percentage (90 / 100 / 110 / 125).
    pub ui_scale: u32,
    /// UX-10: global code font size in pixels (10–18), shared by editors,
    /// response code viewer and consoles.
    pub code_font_size: u32,
    /// UX-17: selected monospace font family (Consolas / Cascadia Code / …).
    pub mono_font: MonoFont,
    /// UX-09: latest observed desktop window placement (persisted to
    /// `layout.json` with a short debounce after moves / resizes).
    pub window_placement: crate::window_state::WindowPlacement,
    window_save_gen: u64,
    /// UX-18: current monitor DPI scale factor (1.0 = 100%, 1.5 = 150%, 2.0 = 200%)
    /// and its logical visible size, refreshed on display / bounds changes.
    pub display_scale_factor: f32,
    pub display_logical_size: (f32, f32),
    /// Editable request URL (defaults to `{{base_url}}/{{api_version}}/users`).
    pub url_input: Entity<InputState>,
    /// Editable raw request headers (`Name: value` per line).
    pub headers_input: Entity<TextareaState>,
    /// Editable raw request body (JSON / text).
    pub body_input: Entity<TextareaState>,
    /// Request body kind (none / raw / form-data / urlencoded / binary).
    pub request_body_kind: RequestBodyKind,
    /// Editable form rows for form-data / urlencoded bodies.
    pub form_rows: Vec<FormRow>,
    /// File path for the binary body kind.
    pub binary_path_input: Entity<InputState>,
    /// Inline success / error feedback for raw request body formatting (REQ-27,
    /// session only; cleared when the body text changes or the request switches).
    pub body_format_feedback: Option<(bool, String)>,
    /// Markdown documentation of the current request (REQ-17).
    pub description_input: Entity<TextareaState>,
    /// Pre-request / Tests scripts of the current request.
    pub pre_script_input: Entity<TextareaState>,
    pub test_script_input: Entity<TextareaState>,
    /// Collection-level Pre-request / Tests script modal.
    pub show_collection_scripts: bool,
    pub script_target: Option<ScriptTarget>,
    /// Active tab of the collection config modal (COL-06).
    pub collection_modal_tab: CollectionModalTab,
    pub collection_pre_script_input: Entity<TextareaState>,
    pub collection_test_script_input: Entity<TextareaState>,
    /// Editable collection description (Markdown, COL-06).
    pub collection_description_input: Entity<TextareaState>,
    /// Editable collection-level auth (COL-06).
    pub collection_auth_kind: AuthKind,
    pub collection_auth_location: AuthLocation,
    pub collection_auth_token_input: Entity<InputState>,
    pub collection_auth_user_input: Entity<InputState>,
    pub collection_auth_pass_input: Entity<InputState>,
    pub collection_auth_key_name_input: Entity<InputState>,
    pub collection_auth_key_value_input: Entity<InputState>,
    /// SEC-06 OAuth 2.0 fields for collection-level auth.
    pub collection_oauth_token_url_input: Entity<InputState>,
    pub collection_oauth_client_id_input: Entity<InputState>,
    pub collection_oauth_client_secret_input: Entity<InputState>,
    pub collection_oauth_scope_input: Entity<InputState>,
    pub collection_oauth_access_token: String,
    pub collection_oauth_refresh_token: String,
    pub collection_oauth_expires_at_ms: u64,
    /// Editable collection variable rows inside the config modal (COL-06).
    pub collection_var_rows: Vec<EnvVarRow>,
    /// MOCK-04 / MOCK-05: collection documentation preview modal + feedback.
    pub show_collection_docs: bool,
    pub docs_collection_id: Option<String>,
    pub docs_feedback: Option<(bool, String)>,
    /// Import workflow state (Postman Collection or OpenAPI/Swagger source).
    pub import_source: ImportSource,
    pub import_path_input: Entity<InputState>,
    pub import_preview: Option<ImportPreview>,
    pub import_error: Option<String>,
    pub import_done: Option<ImportDone>,
    /// IO-16 background parse job / cancellation state (session only).
    pub import_job: Option<ImportJobState>,
    pub import_notice: Option<String>,
    import_job_id: u64,
    import_job_cancel: Option<Arc<ImportJobControl>>,
    /// Feedback from exporting a collection as Postman v2.1 on the import page.
    pub collection_export_feedback: Option<(bool, String)>,
    /// IO-15: whether collection / environment exports include literal secret
    /// values. Off by default (literal secrets are masked with `***`); session
    /// only so every launch starts safe.
    pub export_include_secrets: bool,
    /// `.apilogue` configuration bundle export / import state.
    pub show_bundle_export: bool,
    pub bundle_export_include_history: bool,
    pub bundle_export_include_credentials: bool,
    pub bundle_feedback: Option<(bool, String)>,
    pub pending_bundle: Option<BundlePending>,
    /// Collection runner state (session only).
    pub runner_collection_id: Option<String>,
    pub runner_iterations_input: Entity<InputState>,
    /// Delay between consecutive runner requests in milliseconds (RUN-12).
    pub runner_delay_input: Entity<InputState>,
    pub runner_delay_ms: u64,
    /// Retry count for failed runner requests (0–10, RUN-08) and the current
    /// 1-based attempt for the running request.
    pub runner_retries_input: Entity<InputState>,
    pub runner_retries: u32,
    pub runner_current_attempt: u32,
    pub runner_data_path_input: Entity<InputState>,
    pub runner_data: Option<apilogue_core::RunnerData>,
    pub runner_data_info: Option<RunnerDataInfo>,
    pub runner_status: RunnerStatus,
    pub runner_total: usize,
    pub runner_done: usize,
    pub runner_iterations: usize,
    /// Next request index to execute (0-based) and current iteration (1-based)
    /// for flow control (SCR-09 / RUN-05).
    pub runner_current_index: usize,
    pub runner_iteration: usize,
    /// Runner options (RUN-04): continue after request failures, save response
    /// headers / body, reset variables each iteration, keep script-modified
    /// variables after the run.
    pub runner_continue_on_error: bool,
    pub runner_save_responses: bool,
    pub runner_reset_variables: bool,
    pub runner_keep_session_variables: bool,
    runner_var_baseline: Option<RunnerVarBaseline>,
    runner_reset_applied_iteration: usize,
    /// Runner-local variables (`pm.variables`), isolated per iteration and
    /// never persisted to environment / global / collection variables (RUN-15).
    runner_local_vars: BTreeMap<String, String>,
    runner_local_iteration: usize,
    pub runner_run_id: u64,
    pub runner_running_request: Option<String>,
    pub runner_results: Vec<RunResult>,
    pub runner_logs: Vec<RunnerLog>,
    /// Request method, cycled by clicking the method selector.
    pub method: Method,
    pub request_tab: RequestTab,
    pub response_tab: ResponseTab,
    pub body_mode: BodyMode,
    /// Response viewer preferences (wrap / font size / JSON indent, RES-17).
    pub response_view: ResponseViewData,
    /// Whether the response view settings popover is open (session only).
    pub show_response_view: bool,
    /// Whether the request/response split divider is being dragged (UX-02).
    pub dragging_split: bool,
    /// Sidebar width in pixels (COL-11; 260–420, persisted in `layout.json`).
    pub sidebar_width: u32,
    /// Whether the sidebar resize handle is being dragged (COL-11).
    pub dragging_sidebar: bool,
    /// Cursor offset inside the 6px sidebar handle at drag start (COL-11).
    pub sidebar_drag_grab: f32,
    pub sidebar_tab: SidebarTab,
    pub response: ResponseState,
    /// Test results / console output from the latest Pre-request + Tests run.
    pub test_results: Vec<apilogue_script::TestResult>,
    pub script_logs: Vec<apilogue_script::ConsoleEntry>,
    pub script_error: Option<String>,
    /// Warnings from the last request preparation (undefined variables etc).
    pub warnings: Vec<String>,
    /// Recent requests (newest first), persisted to the local data dir.
    pub history: Vec<HistoryEntry>,
    pub history_search_input: Entity<InputState>,
    pub data_dir: PathBuf,
    /// DATA-10: how the active data directory was selected (shown in settings).
    pub data_dir_mode: apilogue_storage::DataDirMode,
    /// DATA-10: last data-directory action feedback (session only).
    pub data_dir_feedback: Option<(bool, String)>,
    /// DATA-11: exclusive single-instance write lock for the active data dir.
    pub instance_lock: Option<apilogue_storage::InstanceLock>,
    /// DATA-11: holder metadata when another instance owns the write lock.
    pub instance_lock_holder: Option<apilogue_storage::InstanceLockInfo>,
    /// DATA-11: I/O error while acquiring the write lock (read-only fallback).
    pub instance_lock_error: Option<String>,
    /// DATA-11: last write-lock action feedback (session only).
    pub lock_feedback: Option<(bool, String)>,
    /// Whether the response body was copied since the last send.
    pub copied: bool,
    /// Response search query (highlights Body lines in success state, RES-19).
    pub response_search_input: Entity<InputState>,
    /// Case-sensitive response search toggle (RES-19).
    pub response_search_case_sensitive: bool,
    /// Treat the response search query as a regular expression (RES-19).
    pub response_search_regex: bool,
    /// Currently selected response search match index, 0-based (session only).
    pub response_search_current: usize,
    /// Current 0-based page in the paged response Body viewer (RES-11).
    pub response_page: usize,
    /// Scroll handle attached to the response code view for match jumps (RES-19).
    pub response_scroll_handle: ScrollHandle,
    /// Collapsed JSON object / array JSONPaths in the Pretty response viewer
    /// (RES-02, session only).
    pub response_collapsed_folds: BTreeSet<String>,
    /// Whether the response Headers tab shows the raw header block (RES-05).
    pub response_headers_raw: bool,
    /// Manual response charset override (`None` = auto, RES-18).
    pub response_charset_override: Option<String>,
    /// Whether the manual charset selector overlay is open (RES-18, session).
    pub show_charset_menu: bool,
    /// Right-click JSON field extraction menu on the response body (RES-21).
    pub response_field_menu: Option<ResponseFieldMenu>,
    /// Short notice shown in the response strip after copying a JSON field (RES-21).
    pub response_field_notice: Option<String>,
    /// Temp file holding the latest image response body for preview (RES-04).
    pub response_preview_image: Option<PathBuf>,
    /// Global search / command palette overlay (COL-09).
    pub show_search: bool,
    pub search_input: Entity<InputState>,
    /// Selected result index in the global search palette (COL-09, session only).
    pub search_selected: usize,
    /// Scroll handle for keyboard navigation in the search results (COL-09).
    pub search_scroll_handle: ScrollHandle,
    /// Whether the cross-collection find & replace modal is open (COL-14).
    pub show_find_replace: bool,
    pub find_query_input: Entity<InputState>,
    pub find_replace_input: Entity<InputState>,
    /// Case-sensitive find & replace toggle (COL-14).
    pub find_case_sensitive: bool,
    /// Treat the find query as a regular expression (COL-14 extension).
    pub find_regex: bool,
    /// Feedback banner inside the find & replace modal (COL-14).
    pub find_feedback: Option<(bool, String)>,
    /// Right-click context menu in the collection tree (COL-05).
    pub context_menu: Option<ContextMenuState>,
    /// Path the response body was last saved to (shown in the response strip).
    pub response_saved: Option<String>,
    /// All environments (persisted model; the active one is mirrored by `env_rows`).
    pub environments: Vec<EnvironmentData>,
    pub globals: Vec<VariableData>,
    pub active_environment: String,
    /// Editable rows of the active environment (source of truth while editing).
    pub env_rows: Vec<EnvVarRow>,
    /// Whether secret values are revealed in the variable table.
    pub reveal_secrets: bool,
    /// Whether the variable table is currently editing global variables.
    pub viewing_global: bool,
    /// Feedback banner for `.env` import / export on the environment page.
    pub env_feedback: Option<(bool, String)>,
    /// Text-mode batch variable editor modal state (ENV-03, session only).
    pub show_env_batch: bool,
    pub env_batch_input: Entity<TextareaState>,
    pub env_batch_error: Option<String>,
    /// Active `{{` variable autocomplete popup (ENV-06, session only).
    pub var_completion: Option<VariableCompletionState>,
    pub var_completion_scroll: ScrollHandle,
    /// Environment page scope-resolution probe input (ENV-11, session only).
    pub scope_probe_input: Entity<InputState>,
    /// Final request preview modal (REQ-21, session only).
    pub show_request_preview: bool,
    pub request_preview: Option<RequestPreview>,
    /// Request settings extension (REQ-16): max redirects / TLS / proxy / HTTP version.
    pub max_redirects: u32,
    pub max_redirects_input: Entity<InputState>,
    pub verify_tls: bool,
    pub proxy_input: Entity<InputState>,
    pub http_version: RequestHttpVersion,
    /// Selected update channel on the About page (UX-16).
    pub update_channel: UpdateChannel,
    /// AUTO-04: keep a Git-friendly mirror under `<data_dir>/git/` on persist.
    pub git_friendly_store: bool,
    /// Last Git-friendly mirror write result (session only).
    pub git_store_feedback: Option<(bool, String)>,
    /// Script runtime constraints (SCR-16).
    pub script_timeout_ms: u64,
    pub script_timeout_input: Entity<InputState>,
    pub script_memory_limit_mb: u32,
    pub script_memory_limit_input: Entity<InputState>,
    pub scripts_enabled: bool,
    pub runner_stop_on_script_error: bool,
    /// Editable Path Variables rows (derived from `:name` in the URL path, REQ-04).
    pub path_rows: Vec<PathRow>,
    /// Editable Query Params rows (two-way synced with `url_input`).
    pub param_rows: Vec<ParamRow>,
    /// Authorization tab state.
    pub auth_kind: AuthKind,
    pub auth_location: AuthLocation,
    pub auth_token_input: Entity<InputState>,
    pub auth_user_input: Entity<InputState>,
    pub auth_pass_input: Entity<InputState>,
    pub auth_key_name_input: Entity<InputState>,
    pub auth_key_value_input: Entity<InputState>,
    /// SEC-06 OAuth 2.0 client / token configuration inputs.
    pub oauth_token_url_input: Entity<InputState>,
    pub oauth_client_id_input: Entity<InputState>,
    pub oauth_client_secret_input: Entity<InputState>,
    pub oauth_scope_input: Entity<InputState>,
    /// Cached OAuth 2.0 token state mirrored from the request auth.
    pub oauth_access_token: String,
    pub oauth_refresh_token: String,
    pub oauth_expires_at_ms: u64,
    /// OAuth 2.0 feedback (shared by request & collection auth panels).
    pub oauth_feedback: Option<(bool, String)>,
    /// Request settings tab state.
    pub timeout_input: Entity<InputState>,
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    /// WebDAV sync configuration inputs + UI state.
    pub webdav_url_input: Entity<InputState>,
    pub webdav_dir_input: Entity<InputState>,
    pub webdav_user_input: Entity<InputState>,
    pub webdav_pass_input: Entity<InputState>,
    /// DAV-16: optional path to a PEM root CA certificate for self-signed servers.
    pub webdav_ca_input: Entity<InputState>,
    /// DAV-16: explicit opt-in for plain `http://` (default false = HTTPS only).
    pub webdav_allow_insecure: bool,
    /// DAV-06: whether the first-sync merge wizard has been completed.
    pub webdav_initial_sync_confirmed: bool,
    /// SEC-02 / SEC-03 global proxy + TLS settings (Settings → 代理与网络).
    pub network_proxy_mode: NetworkProxyMode,
    pub network_proxy_host_input: Entity<InputState>,
    pub network_proxy_port_input: Entity<InputState>,
    pub network_proxy_user_input: Entity<InputState>,
    pub network_proxy_pass_input: Entity<InputState>,
    pub network_proxy_bypass_input: Entity<InputState>,
    pub network_verify_tls: bool,
    /// SEC-04 custom CA bundle + client certificate inputs.
    pub network_ca_cert_input: Entity<InputState>,
    pub network_client_cert_input: Entity<InputState>,
    pub network_client_cert_pass_input: Entity<InputState>,
    /// MOCK-02/03/07/08 local Mock Server configuration and runtime state.
    pub mock: MockSettingsData,
    pub mock_port_input: Entity<InputState>,
    pub mock_delay_input: Entity<InputState>,
    pub mock_identity_input: Entity<InputState>,
    pub mock_identity_pass_input: Entity<InputState>,
    pub mock_server: Option<apilogue_mock::MockServer>,
    pub mock_base_url: String,
    pub mock_feedback: Option<(bool, String)>,
    pub mock_selected_rule: Option<String>,
    pub mock_rule_name_input: Entity<InputState>,
    pub mock_rule_method_input: Entity<InputState>,
    pub mock_rule_path_input: Entity<InputState>,
    pub mock_rule_example_input: Entity<InputState>,
    pub mock_rule_status_input: Entity<InputState>,
    pub mock_rule_delay_input: Entity<InputState>,
    /// DATA-12 cleanup / retention policy and editable inputs.
    pub cleanup_policy: CleanupPolicyData,
    pub cleanup_history_max_input: Entity<InputState>,
    pub cleanup_snapshot_max_input: Entity<InputState>,
    pub cleanup_trash_max_input: Entity<InputState>,
    pub cleanup_history_days_input: Entity<InputState>,
    pub cleanup_snapshot_days_input: Entity<InputState>,
    pub cleanup_runner_log_input: Entity<InputState>,
    pub cleanup_sync_log_input: Entity<InputState>,
    pub cleanup_feedback: Option<(bool, String)>,
    /// DATA-05 automatic `.apilogue` backup settings (Data & Backup page).
    pub auto_backup: AutoBackupData,
    pub auto_backup_interval_input: Entity<InputState>,
    pub auto_backup_max_files_input: Entity<InputState>,
    pub auto_backup_feedback: Option<(bool, String)>,
    /// SEC-08: omit request bodies from history snapshots when the request
    /// carries sensitive headers (persisted in state.json, default true).
    pub history_redact_sensitive: bool,
    pub sync_direction: SyncDirection,
    /// DAV-04 WebDAV sync scope selection (persisted in `WebDavData`).
    pub sync_scope_collections: bool,
    pub sync_scope_environments: bool,
    pub sync_scope_globals: bool,
    pub sync_scope_settings: bool,
    pub sync_scope_history: bool,
    /// DAV-09 conflict policy for bidirectional WebDAV sync (persisted).
    pub conflict_policy: apilogue_sync::ConflictPolicy,
    /// DAV-05 summary of the latest sync operation (session only).
    pub sync_summary: Option<apilogue_sync::SyncChangeSummary>,
    /// DAV-02 latest connection test result (server type / DAV capabilities).
    pub sync_connection_info: Option<apilogue_sync::ConnectionInfo>,
    /// DAV-06 first-sync merge wizard modal state (session only).
    pub show_merge_wizard: bool,
    /// Remote bundle waiting for the user's merge-strategy choice.
    pub pending_remote_sync: Option<apilogue_sync::RemoteBundle>,
    pub sync_status: SyncStatus,
    pub sync_logs: Vec<SyncLogEntry>,
    /// Collections + saved requests shown in the sidebar tree (source of truth).
    pub collections: Vec<CollectionData>,
    /// Soft-deleted requests / folders / collections kept for restore (COL-12).
    pub trash: Vec<TrashEntry>,
    /// Saved request + response snapshots (RES-16, persisted, newest first).
    pub snapshots: Vec<ResponseSnapshotData>,
    /// Whether the snapshots modal is open (session only).
    pub show_snapshots: bool,
    /// Selected snapshot id inside the snapshots modal (session only).
    pub selected_snapshot: Option<String>,
    /// Whether the current response was just saved as a snapshot (strip hint).
    pub snapshot_saved: bool,
    /// MOCK-01 / MOCK-09: response examples modal for the active request.
    pub show_examples: bool,
    pub selected_example: Option<String>,
    pub example_name_input: Entity<InputState>,
    pub example_saved: Option<String>,
    /// Whether the response comparison modal is open (RES-20, session only).
    pub show_compare: bool,
    /// Which comparison side is picking a source (None = not picking).
    pub compare_picking: Option<CompareSide>,
    /// Left/base comparison source id (`"current"` or snapshot id).
    pub compare_left: Option<String>,
    /// Right/compare comparison source id (`"current"` or snapshot id).
    pub compare_right: Option<String>,
    /// Whether the recycle bin modal is open (session only).
    pub show_trash: bool,
    /// Feedback banner inside the recycle bin modal (success, message).
    pub trash_feedback: Option<(bool, String)>,
    /// Local Cookie Jar: session cookies (expires_at None) live in memory only,
    /// persistent cookies are written to `state.json` (REQ-15).
    pub cookies: Vec<CookieData>,
    /// Whether the automatic Cookie Jar captures Set-Cookie / sends Cookie.
    pub cookie_jar_enabled: bool,
    /// Whether the Cookie Manager modal is open (session only).
    pub show_cookies: bool,
    /// Filter text / add-edit form inputs for the Cookie Manager.
    pub cookie_filter_input: Entity<InputState>,
    pub cookie_name_input: Entity<InputState>,
    pub cookie_value_input: Entity<InputState>,
    pub cookie_domain_input: Entity<InputState>,
    pub cookie_path_input: Entity<InputState>,
    /// Index of the cookie currently being edited in the form (session only).
    pub cookie_edit_index: Option<usize>,
    /// Whether cookie values are shown instead of masked in the manager.
    pub cookie_reveal_values: bool,
    /// Feedback banner inside the Cookie Manager (success, message).
    pub cookie_feedback: Option<(bool, String)>,
    /// Quick filter text for the collection tree (COL-09, session only).
    pub tree_filter_input: Entity<InputState>,
    /// Request ids of the open tabs, in tab order.
    pub open_tabs: Vec<String>,
    /// Request id currently loaded in the editor (`None` = unsaved draft).
    pub active_request: Option<String>,
    /// Collapsed collection ids in the sidebar tree (persisted in `layout.json`, COL-11).
    pub collapsed_collections: Vec<String>,
    /// Collapsed folder ids in the sidebar tree (persisted, COL-11).
    pub collapsed_folders: Vec<String>,
    /// Whether the editor has edits not yet written to the active request / disk.
    pub dirty: bool,
    /// Last saved copy of the active request, used by "不保存" (COL-08).
    pub clean_request_snapshot: Option<RequestData>,
    /// Deferred action waiting for the unsaved-changes prompt (COL-08).
    pub pending_action: Option<PendingAction>,
    /// Unsaved-changes prompt global state.
    pub show_unsaved_prompt: bool,
    /// Active destructive-action confirmation dialog (UX-11, session only).
    pub confirm_dialog: Option<ConfirmDialogState>,
    /// Transient toast notifications, newest first (UX-11, session only).
    pub toasts: Vec<ToastState>,
    /// Whether the tab overflow menu is open (COL-07, session only).
    pub show_tab_menu: bool,
    /// Whether the top-bar environment quick switcher / variable viewer is open (ENV-09, session only).
    pub show_env_menu: bool,
    /// Whether Secret values are revealed inside the environment quick viewer (session only).
    pub env_menu_reveal: bool,
    /// Whether the quick viewer shows Global Variables instead of the active
    /// environment's variables (ENV-13, session only).
    pub env_menu_show_globals: bool,
    /// Inline rename state for the collection tree / environments.
    pub rename_target: Option<RenameTarget>,
    pub rename_input: Entity<InputState>,
    /// cURL import modal state.
    pub show_curl_import: bool,
    pub curl_input: Entity<TextareaState>,
    pub curl_error: Option<String>,
    /// Whether "复制为 cURL" was just used (toolbar hint).
    pub curl_copied: bool,
    /// Code snippet modal state (REQ-20, session only).
    pub show_snippets: bool,
    pub snippet_language: SnippetLanguage,
    pub snippet_code: String,
    /// Latest snippet inserted into the script editors (SCR-11, session only).
    pub script_snippet_notice: Option<String>,
    pub snippet_warnings: Vec<String>,
    pub snippet_copied: bool,
    _subscriptions: Vec<Subscription>,
    _env_subscriptions: Vec<Subscription>,
    _param_subscriptions: Vec<Subscription>,
    _path_subscriptions: Vec<Subscription>,
    _cookie_subscriptions: Vec<Subscription>,
    _form_subscriptions: Vec<Subscription>,
    _collection_var_subscriptions: Vec<Subscription>,
}

impl ApilogueApp {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        launch_request: Option<LaunchRequest>,
        preacquired_lock: Option<apilogue_storage::InstanceLock>,
    ) -> Self {
        // Optional developer switches for previewing a specific screen while the
        // prototype is still static (ignored when unset).
        let start = std::env::var("APILOGUE_START").unwrap_or_default();
        let view = match start.as_str() {
            "env" => View::Main(MainScreen::Environment),
            "runner" => View::Main(MainScreen::Runner),
            "import" => View::Main(MainScreen::Import),
            "webdav" => View::Settings(SettingsTab::WebDav),
            "network" => View::Settings(SettingsTab::Network),
            "mock" => View::Settings(SettingsTab::Mock),
            "data" => View::Settings(SettingsTab::Data),
            "appearance" => View::Settings(SettingsTab::Appearance),
            "about" => View::Settings(SettingsTab::About),
            _ => View::Main(MainScreen::Workspace),
        };
        let (data_dir, data_dir_mode) = apilogue_storage::default_data_dir_with_mode();
        let onboarding_completed = apilogue_storage::load_state(&data_dir)
            .map(|state| state.onboarding_completed)
            .unwrap_or(false);
        // DATA-11: acquire the exclusive write lock for this data directory;
        // when another instance owns it we start in read-only mode.
        let (instance_lock, instance_lock_holder, instance_lock_error) =
            if let Some(lock) = preacquired_lock {
                (Some(lock), None, None)
            } else {
                match apilogue_storage::InstanceLock::acquire(&data_dir) {
                    Ok(lock) => (Some(lock), None, None),
                    Err(apilogue_storage::LockError::Locked { info }) => (None, info, None),
                    Err(apilogue_storage::LockError::Io(err)) => (None, None, Some(err)),
                }
            };
        let writable_at_startup = instance_lock.is_some();
        let pending_crash_notice = apilogue_storage::take_crash_notice(&data_dir);
        let saved = apilogue_storage::load_state(&data_dir).unwrap_or_default();
        let saved_layout = apilogue_storage::load_layout(&data_dir);
        let ui_scale = normalize_ui_scale(saved.ui_scale);
        let code_font_size = normalize_code_font_size(saved.code_font_size);
        let mono_font = MonoFont::from_id(&saved.mono_font);
        let mut response_view = normalized_response_view(saved.response_view);
        // UX-10: the global code font size is the single source of truth; keep
        // the legacy response-view font field in sync for older helpers/tests.
        response_view.font_size = code_font_size;

        // Collections: seed examples on first launch (or when upgrading a state file
        // from before collections existed) and migrate the legacy workspace editor
        // content into the seeded "创建用户" request so nothing is lost.
        let legacy_collections = saved.collections.is_empty();
        let mut collections = if legacy_collections {
            default_collections()
        } else {
            saved.collections.clone()
        };
        if legacy_collections {
            if let Some(req) = request_in_mut(&mut collections, "req-users-create") {
                if let Some(m) = Method::from_name(&saved.method) {
                    req.method = m.as_str().to_string();
                }
                if !saved.url.trim().is_empty() {
                    req.url = saved.url.clone();
                }
                if !saved.headers_text.trim().is_empty() {
                    req.headers_text = saved.headers_text.clone();
                }
                if !saved.body_text.trim().is_empty() {
                    req.body_text = saved.body_text.clone();
                }
                if !saved.auth.kind.is_empty() {
                    req.auth = saved.auth.clone();
                }
                req.timeout_ms = saved.timeout_ms.max(1);
                req.follow_redirects = saved.follow_redirects;
                req.max_redirects = saved.max_redirects.clamp(1, 50);
                req.verify_tls = saved.verify_tls;
                req.proxy = saved.proxy.clone();
                req.http_version = saved.http_version.clone();
            }
        }
        let mut open_tabs: Vec<String> = if legacy_collections {
            default_open_tabs(&collections)
        } else {
            saved
                .open_tabs
                .iter()
                .filter(|id| request_in(&collections, id).is_some())
                .cloned()
                .collect()
        };
        let mut active_request = saved
            .active_request
            .clone()
            .filter(|id| request_in(&collections, id).is_some());
        if legacy_collections {
            active_request = Some("req-users-create".to_string())
                .filter(|id| request_in(&collections, id).is_some())
                .or_else(|| open_tabs.first().cloned());
        } else if let Some(id) = &active_request {
            if !open_tabs.contains(id) {
                open_tabs.push(id.clone());
            }
        } else if active_request.is_none() && !open_tabs.is_empty() {
            active_request = open_tabs.first().cloned();
        }
        // COL-08: restore an auto-saved draft (draft.json) for the active request.
        let saved_active_before_draft = active_request
            .as_deref()
            .and_then(|id| request_in(&collections, id))
            .cloned();
        let mut restored_draft = false;
        if let Some(draft) = apilogue_storage::load_draft(&data_dir) {
            if Some(draft.request_id.as_str()) == active_request.as_deref()
                && restore_draft(&mut collections, &draft)
            {
                restored_draft = true;
            } else if writable_at_startup {
                apilogue_storage::clear_draft(&data_dir);
            }
        }
        let initial_request = active_request
            .as_deref()
            .and_then(|id| request_in(&collections, id))
            .cloned();
        let saved_path_vars: Vec<PathVarData> = initial_request
            .as_ref()
            .map(|req| req.path_vars.clone())
            .unwrap_or_default();
        let clean_request_snapshot = if restored_draft {
            saved_active_before_draft
        } else {
            initial_request.clone()
        };

        // COL-11: restore workspace layout (collapsed nodes, sidebar width/tab).
        let sidebar_width = normalized_sidebar_width(
            saved_layout
                .as_ref()
                .map(|layout| layout.sidebar_width)
                .unwrap_or(286),
        );
        let collapsed_collections: Vec<String> = saved_layout
            .as_ref()
            .map(|layout| {
                layout
                    .collapsed_collections
                    .iter()
                    .filter(|id| collections.iter().any(|c| &c.id == *id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let collapsed_folders: Vec<String> = saved_layout
            .as_ref()
            .map(|layout| {
                layout
                    .collapsed_folders
                    .iter()
                    .filter(|id| {
                        collections
                            .iter()
                            .any(|c| c.folders.iter().any(|f| &f.id == *id))
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let sidebar_tab = SidebarTab::from_id(
            saved_layout
                .as_ref()
                .map(|layout| layout.sidebar_tab.as_str())
                .unwrap_or("collections"),
        );

        let theme = match std::env::var("APILOGUE_THEME") {
            Ok(v) if v == "light" => ThemeMode::Light,
            Ok(_) => ThemeMode::Dark,
            Err(_) => {
                if saved.theme == "daylight" {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                }
            }
        };
        let method = match &initial_request {
            Some(req) => Method::from_name(&req.method).unwrap_or(Method::Post),
            None => Method::from_name(&saved.method).unwrap_or(Method::Post),
        };
        let default_url = apilogue_core::default_request().url;
        let saved_url = match &initial_request {
            Some(req) => req.url.clone(),
            None => {
                if saved.url.trim().is_empty() {
                    default_url
                } else {
                    saved.url.clone()
                }
            }
        };
        let saved_headers = match &initial_request {
            Some(req) => req.headers_text.clone(),
            None => {
                if saved.headers_text.trim().is_empty() {
                    DEFAULT_HEADERS_TEXT.to_string()
                } else {
                    saved.headers_text.clone()
                }
            }
        };
        let saved_body = match &initial_request {
            Some(req) => req.body_text.clone(),
            None => {
                if saved.body_text.trim().is_empty() {
                    apilogue_core::DEFAULT_BODY_JSON.to_string()
                } else {
                    saved.body_text.clone()
                }
            }
        };
        let saved_body_kind = match &initial_request {
            Some(req) => resolve_body_kind(&req.body_mode, &req.body_text),
            None => resolve_body_kind(&saved.body_mode, &saved.body_text),
        };
        let saved_form_fields: Vec<FormFieldData> = match &initial_request {
            Some(req) => req.form_fields.clone(),
            None => saved.form_fields.clone(),
        };
        let saved_binary_path = match &initial_request {
            Some(req) => req.binary_path.clone(),
            None => saved.binary_path.clone(),
        };
        let saved_pre_script = match &initial_request {
            Some(req) => req.pre_request_script.clone(),
            None => saved.pre_request_script.clone(),
        };
        let saved_test_script = match &initial_request {
            Some(req) => req.test_script.clone(),
            None => saved.test_script.clone(),
        };
        let saved_description = match &initial_request {
            Some(req) => req.description.clone(),
            None => String::new(),
        };

        let url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_url)
                .placeholder("输入请求 URL，例如 https://api.example.com/v1/users")
        });
        let headers_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(7)
                .default_value(saved_headers)
                .placeholder("每行一个 Header，例如：Accept: application/json")
        });
        let body_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(9)
                .default_value(saved_body)
                .placeholder("请求体，例如 JSON")
        });
        let binary_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_binary_path)
                .placeholder("文件路径，例如 C:\\data\\upload.bin")
        });
        let binary_comp = binary_path_input.clone();
        let binary_sub = cx.subscribe_in(
            &binary_path_input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.mark_dirty(cx);
                    this.refresh_completion_input(
                        &binary_comp,
                        CompletionTarget::BinaryPath,
                        cx,
                    );
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );
        let pre_script_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .default_value(saved_pre_script)
                .placeholder("Pre-request Script（JavaScript，支持 {{变量}}）")
        });
        let test_script_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .default_value(saved_test_script)
                .placeholder("Tests / Post-response Script（JavaScript）")
        });
        let description_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .default_value(saved_description)
                .placeholder("请求说明（Markdown）：用途、参数说明、示例等…")
        });
        let collection_pre_script_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .placeholder("集合级 Pre-request Script（先于请求级脚本执行）")
        });
        let collection_test_script_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(8)
                .placeholder("集合级 Tests Script（先于请求级 Tests 执行）")
        });
        let collection_description_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(10)
                .placeholder("集合说明（Markdown）：接口分组说明、鉴权方式、注意事项…")
        });
        let collection_auth_token_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("集合 Bearer Token，支持 {{变量}}")
        });
        let collection_auth_user_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("用户名，支持 {{变量}}")
        });
        let collection_auth_pass_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("密码，支持 {{变量}}")
        });
        let collection_auth_key_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("例如 X-API-Key")
        });
        let collection_auth_key_value_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Key 值，支持 {{变量}}")
        });
        let collection_oauth_token_url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Token 端点 URL，例如 https://auth.example.com/oauth/token")
        });
        let collection_oauth_client_id_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Client ID"));
        let collection_oauth_client_secret_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Client Secret（可选）"));
        let collection_oauth_scope_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Scope（可选，空格分隔）"));
        let mut collection_field_subs = Vec::new();
        collection_field_subs.push(cx.subscribe_in(
            &collection_description_input,
            window,
            |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        for input in [
            &collection_auth_token_input,
            &collection_auth_user_input,
            &collection_auth_pass_input,
            &collection_auth_key_name_input,
            &collection_auth_key_value_input,
            &collection_oauth_token_url_input,
            &collection_oauth_client_id_input,
            &collection_oauth_client_secret_input,
            &collection_oauth_scope_input,
        ] {
            collection_field_subs.push(cx.subscribe_in(
                input,
                window,
                |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ));
        }
        let mut script_subs = Vec::new();
        let script_targets = [
            (pre_script_input.clone(), CompletionTarget::PreScript),
            (test_script_input.clone(), CompletionTarget::TestScript),
        ];
        for (input, target) in script_targets {
            let comp_input = input.clone();
            script_subs.push(cx.subscribe_in(
                &input,
                window,
                move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.mark_dirty(cx);
                        this.refresh_completion_textarea(&comp_input, target, cx);
                        cx.notify();
                    }
                    InputEvent::PressEnter { secondary, shift }
                        if !*secondary && !*shift && this.var_completion.is_some() =>
                    {
                        this.accept_variable_completion(window, cx);
                    }
                    _ => {}
                },
            ));
        }
        script_subs.push(cx.subscribe_in(
            &description_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.mark_dirty(cx);
                    cx.notify();
                }
                _ => {}
            },
        ));
        let import_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Postman Collection JSON 或 OpenAPI / Swagger 文件路径（.yaml / .json）")
        });
        let import_sub = cx.subscribe_in(
            &import_path_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.preview_postman_file(cx)
                }
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        let saved_runner = saved.runner.clone();
        let saved_runner_collection_id = if collections
            .iter()
            .any(|c| c.id == saved_runner.collection_id)
        {
            Some(saved_runner.collection_id.clone())
        } else {
            None
        };
        let saved_runner_iterations = saved_runner.iterations.clamp(1, 50);
        let saved_runner_delay = saved_runner.delay_ms.min(60_000);
        let saved_runner_retries = saved_runner.retries.min(10);
        let runner_iterations_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_runner_iterations.to_string())
                .placeholder("1")
        });
        let runner_iterations_sub = cx.subscribe_in(
            &runner_iterations_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let runner_delay_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_runner_delay.to_string())
                .placeholder("0")
        });
        let runner_delay_sub = cx.subscribe_in(
            &runner_delay_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let runner_retries_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_runner_retries.to_string())
                .placeholder("0")
        });
        let runner_retries_sub = cx.subscribe_in(
            &runner_retries_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let runner_data_path_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_runner.data_path.clone())
                .placeholder("可选：CSV / JSON 数据文件路径（每行一次迭代，pm.iterationData 读取）")
        });
        let runner_data_sub = cx.subscribe_in(
            &runner_data_path_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.runner_data = None;
                    this.runner_data_info = None;
                    cx.notify();
                }
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let history_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索历史（方法 / URL / 状态）")
        });
        let history_search_sub = cx.subscribe_in(
            &history_search_input,
            window,
            |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        let response_search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("搜索响应…")
        });
        let response_search_sub = cx.subscribe_in(
            &response_search_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.response_search_current = 0;
                    cx.notify();
                }
                InputEvent::PressEnter { shift, .. } => {
                    this.jump_response_search(!*shift, cx);
                }
                _ => {}
            },
        );
        let example_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("响应示例名称")
        });
        let example_name_sub = cx.subscribe_in(
            &example_name_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.rename_example(cx);
                }
                _ => {}
            },
        );
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("搜索请求、文件夹、URL、环境变量或命令…")
        });
        let search_sub = cx.subscribe_in(
            &search_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.search_selected = 0;
                    this.search_scroll_handle.scroll_to_item(0);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.submit_search_selected(window, cx)
                }
                _ => {}
            },
        );
        let find_query_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("查找内容（名称 / URL / Headers / Body / 脚本 / 变量）")
        });
        let find_query_sub = cx.subscribe_in(
            &find_query_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.find_feedback = None;
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.apply_find_replace(window, cx)
                }
                _ => {}
            },
        );
        let find_replace_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("替换为（留空则删除匹配内容）")
        });
        let find_replace_sub = cx.subscribe_in(
            &find_replace_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.find_feedback = None;
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.apply_find_replace(window, cx)
                }
                _ => {}
            },
        );

        let url_comp = url_input.clone();
        let url_sub = cx.subscribe_in(
            &url_input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    if this.var_completion.is_some() {
                        this.accept_variable_completion(window, cx);
                    } else {
                        this.send_request(window, cx);
                    }
                }
                InputEvent::Change => {
                    let pasted = url_comp.read(cx).value().to_string();
                    if this.try_convert_pasted_url(&pasted, window, cx) {
                        return;
                    }
                    this.mark_dirty(cx);
                    this.on_url_changed(window, cx);
                    this.refresh_completion_input(&url_comp, CompletionTarget::Url, cx);
                }
                _ => {}
            },
        );
        let headers_comp = headers_input.clone();
        let headers_sub = cx.subscribe_in(
            &headers_input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.mark_dirty(cx);
                    this.refresh_completion_textarea(
                        &headers_comp,
                        CompletionTarget::Headers,
                        cx,
                    );
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );
        let body_comp = body_input.clone();
        let body_sub = cx.subscribe_in(
            &body_input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.body_format_feedback = None;
                    this.mark_dirty(cx);
                    this.refresh_completion_textarea(&body_comp, CompletionTarget::Body, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );

        // Authorization + request settings inputs.
        let saved_auth = initial_request
            .as_ref()
            .map(|r| r.auth.clone())
            .unwrap_or_else(|| saved.auth.clone());
        let saved_timeout = initial_request
            .as_ref()
            .map(|r| r.timeout_ms.max(1))
            .unwrap_or(saved.timeout_ms.max(1));
        let saved_follow = initial_request
            .as_ref()
            .map(|r| r.follow_redirects)
            .unwrap_or(saved.follow_redirects);
        let saved_max_redirects = initial_request
            .as_ref()
            .map(|r| r.max_redirects.clamp(1, 50))
            .unwrap_or_else(|| saved.max_redirects.clamp(1, 50));
        let saved_verify_tls = initial_request
            .as_ref()
            .map(|r| r.verify_tls)
            .unwrap_or(saved.verify_tls);
        let saved_proxy = initial_request
            .as_ref()
            .map(|r| r.proxy.clone())
            .unwrap_or_else(|| saved.proxy.clone());
        let saved_http_version = RequestHttpVersion::from_id(
            initial_request
                .as_ref()
                .map(|r| r.http_version.as_str())
                .unwrap_or(saved.http_version.as_str()),
        );
        let auth_kind = AuthKind::from_id(&saved_auth.kind);
        let auth_location = AuthLocation::from_id(&saved_auth.api_key_in);
        let auth_token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.token.clone())
                .placeholder("Bearer Token，支持 {{变量}}")
        });
        let auth_user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.username.clone())
                .placeholder("用户名，支持 {{变量}}")
        });
        let auth_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.password.clone())
                .placeholder("密码，支持 {{变量}}")
        });
        let auth_key_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.api_key_name.clone())
                .placeholder("例如 X-API-Key")
        });
        let auth_key_value_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.api_key_value.clone())
                .placeholder("Key 值，支持 {{变量}}")
        });
        let oauth_token_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.oauth_token_url.clone())
                .placeholder("Token 端点 URL，例如 https://auth.example.com/oauth/token")
        });
        let oauth_client_id_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.oauth_client_id.clone())
                .placeholder("Client ID")
        });
        let oauth_client_secret_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.oauth_client_secret.clone())
                .placeholder("Client Secret（可选）")
        });
        let oauth_scope_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_auth.oauth_scope.clone())
                .placeholder("Scope（可选，空格分隔）")
        });
        let timeout_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_timeout.to_string())
                .placeholder("30000")
        });
        let max_redirects_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_max_redirects.to_string())
                .placeholder("1–50，默认 10")
        });
        let proxy_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_proxy.clone())
                .placeholder("HTTP 代理，例如 http://127.0.0.1:7890（留空使用系统代理）")
        });
        let script_timeout_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved.script_timeout_ms.clamp(50, 600_000).to_string())
                .placeholder("5000")
        });
        let script_memory_limit_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved.script_memory_limit_mb.min(4096).to_string())
                .placeholder("64")
        });

        // WebDAV configuration inputs.
        let saved_webdav = saved.webdav.clone();
        let saved_remote_dir = if saved_webdav.remote_dir.trim().is_empty() {
            "Apilogue".to_string()
        } else {
            saved_webdav.remote_dir.clone()
        };
        let webdav_url_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_webdav.base_url.clone())
                .placeholder("https://dav.jianguoyun.com/dav/")
        });
        let webdav_dir_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_remote_dir)
                .placeholder("Apilogue")
        });
        let webdav_user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_webdav.username.clone())
                .placeholder("用户名 / 邮箱")
        });
        let webdav_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_webdav.password.clone())
                .placeholder("密码 / 应用专用密码")
        });
        let webdav_ca_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_webdav.ca_cert_path.clone())
                .placeholder("可选：PEM 格式自签 CA 证书路径")
        });

        // SEC-02 / SEC-03 global proxy + TLS inputs.
        let saved_network = saved.network.clone();
        let network_proxy_mode = NetworkProxyMode::from_id(&saved_network.proxy_mode);
        let network_proxy_host_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.proxy_host.clone())
                .placeholder("代理主机，例如 127.0.0.1（不含 http://）")
        });
        let network_proxy_port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.proxy_port.clone())
                .placeholder("端口，例如 7890")
        });
        let network_proxy_user_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.proxy_username.clone())
                .placeholder("代理认证用户名（可选）")
        });
        let network_proxy_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.proxy_password.clone())
                .placeholder("代理认证密码（可选，保存时加密）")
        });
        let network_proxy_bypass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.proxy_bypass.clone())
                .placeholder("绕过列表：localhost, .internal, 127.0.0.1")
        });
        let network_verify_tls = saved_network.verify_tls;
        let network_ca_cert_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.ca_cert_path.clone())
                .placeholder("自定义 CA 证书（PEM，可包含多个 CERTIFICATE 块）")
        });
        let network_client_cert_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.client_cert_path.clone())
                .placeholder("客户端证书：PKCS#12（.p12/.pfx）或 PEM（证书 + PKCS#8 私钥）")
        });
        let network_client_cert_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_network.client_cert_password.clone())
                .placeholder("客户端证书密码（PKCS#12 可选，保存时加密）")
        });

        // MOCK-02/03/07/08 local Mock Server inputs.
        let saved_mock = saved.mock.normalized();
        let mock = saved_mock.clone();
        let mock_port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_mock.port.to_string())
                .placeholder("18080")
        });
        let mock_delay_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_mock.default_delay_ms.to_string())
                .placeholder("默认延迟毫秒，例如 0")
        });
        let mock_identity_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_mock.identity_path.clone())
                .placeholder("PKCS#12 服务器证书（启用 HTTPS 时必填）")
        });
        let mock_identity_pass_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_mock.identity_password.clone())
                .placeholder("PKCS#12 密码（可选，保存时加密）")
        });
        let mock_rule_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("规则名称（留空使用请求名称）")
        });
        let mock_rule_method_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("方法覆盖（留空使用请求方法）")
        });
        let mock_rule_path_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("路径覆盖，例如 /v1/users/:id（留空自动从请求 URL 推导）")
        });
        let mock_rule_example_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("示例名（留空使用最新示例；也可填完整或部分名称）")
        });
        let mock_rule_status_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("状态码覆盖（留空/0 使用示例状态码）")
        });
        let mock_rule_delay_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("延迟毫秒（0 使用全局默认延迟）")
        });
        // DATA-12 storage cleanup policy inputs.
        let saved_cleanup = saved.cleanup.normalized();
        let cleanup_policy = saved_cleanup.clone();
        let cleanup_history_max_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.history_max.to_string())
                .placeholder("50")
        });
        let cleanup_snapshot_max_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.snapshot_max.to_string())
                .placeholder("20")
        });
        let cleanup_trash_max_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.trash_max.to_string())
                .placeholder("50")
        });
        let cleanup_history_days_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.history_retention_days.to_string())
                .placeholder("0 = 不限")
        });
        let cleanup_snapshot_days_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.snapshot_retention_days.to_string())
                .placeholder("0 = 不限")
        });
        let cleanup_runner_log_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.runner_log_max.to_string())
                .placeholder("200")
        });
        let cleanup_sync_log_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_cleanup.sync_log_max.to_string())
                .placeholder("50")
        });

        let auto_backup = saved.auto_backup.normalized();
        let history_redact_sensitive = saved.history_redact_sensitive;
        let auto_backup_interval_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(auto_backup.interval_minutes.to_string())
                .placeholder("30")
        });
        let auto_backup_max_files_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(auto_backup.max_files.to_string())
                .placeholder("10")
        });

        let mut form_subs = Vec::new();
        for input in [
            &mock_rule_name_input,
            &mock_rule_method_input,
            &mock_rule_path_input,
            &mock_rule_example_input,
            &mock_rule_status_input,
            &mock_rule_delay_input,
        ] {
            form_subs.push(cx.subscribe_in(
                input,
                window,
                |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            ));
        }
        let auth_completion_inputs: Vec<(Entity<InputState>, CompletionTarget)> = vec![
            (auth_token_input.clone(), CompletionTarget::AuthToken),
            (auth_user_input.clone(), CompletionTarget::AuthUser),
            (auth_pass_input.clone(), CompletionTarget::AuthPass),
            (auth_key_name_input.clone(), CompletionTarget::AuthKeyName),
            (auth_key_value_input.clone(), CompletionTarget::AuthKeyValue),
        ];
        for (input, target) in auth_completion_inputs {
            let comp_input = input.clone();
            form_subs.push(cx.subscribe_in(
                &input,
                window,
                move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.mark_dirty(cx);
                        this.refresh_completion_input(&comp_input, target, cx);
                        cx.notify();
                    }
                    InputEvent::PressEnter { secondary, shift }
                        if !*secondary && !*shift && this.var_completion.is_some() =>
                    {
                        this.accept_variable_completion(window, cx);
                    }
                    _ => {}
                },
            ));
        }
        for input in [
            &oauth_token_url_input,
            &oauth_client_id_input,
            &oauth_client_secret_input,
            &oauth_scope_input,
        ] {
            form_subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.oauth_feedback = None;
                        this.mark_dirty(cx);
                        cx.notify();
                    }
                },
            ));
        }
        for input in [&timeout_input, &max_redirects_input, &proxy_input] {
            form_subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                    InputEvent::Change => {
                        this.mark_dirty(cx);
                        cx.notify();
                    }
                    _ => {}
                },
            ));
        }
        for input in [&script_timeout_input, &script_memory_limit_input] {
            form_subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::Blur => this.persist_script_settings(cx),
                    _ => {}
                },
            ));
        }
        for input in [
            &webdav_url_input,
            &webdav_dir_input,
            &webdav_user_input,
            &webdav_pass_input,
            &webdav_ca_input,
            &network_proxy_host_input,
            &network_proxy_port_input,
            &network_proxy_user_input,
            &network_proxy_pass_input,
            &network_proxy_bypass_input,
            &network_ca_cert_input,
            &network_client_cert_input,
            &network_client_cert_pass_input,
            &mock_port_input,
            &mock_delay_input,
            &mock_identity_input,
            &mock_identity_pass_input,
            &cleanup_history_max_input,
            &cleanup_snapshot_max_input,
            &cleanup_trash_max_input,
            &cleanup_history_days_input,
            &cleanup_snapshot_days_input,
            &cleanup_runner_log_input,
            &cleanup_sync_log_input,
            &auto_backup_interval_input,
            &auto_backup_max_files_input,
        ] {
            form_subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::Blur => this.persist(cx),
                    _ => {}
                },
            ));
        }
        let tree_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("筛选集合 / 请求 / 方法 / URL…")
        });
        let tree_filter_sub = cx.subscribe_in(
            &tree_filter_input,
            window,
            |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        let scope_probe_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("输入变量名查看最终命中…")
        });
        let scope_probe_sub = cx.subscribe_in(
            &scope_probe_input,
            window,
            |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        );
        form_subs.push(scope_probe_sub);
        let cookie_filter_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("按名称 / 域名 / 路径筛选 Cookie")
        });
        let cookie_name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("名称，如 sid")
        });
        let cookie_value_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Cookie 值"));
        let cookie_domain_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("域名，如 .example.com")
        });
        let cookie_path_input = cx.new(|cx| InputState::new(window, cx).placeholder("路径 /"));
        let mut cookie_subs = Vec::new();
        cookie_subs.push(cx.subscribe_in(
            &cookie_filter_input,
            window,
            |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        for input in [
            &cookie_name_input,
            &cookie_value_input,
            &cookie_domain_input,
            &cookie_path_input,
        ] {
            cookie_subs.push(cx.subscribe_in(
                input,
                window,
                |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                    InputEvent::Change => {
                        this.cookie_feedback = None;
                        cx.notify();
                    }
                    _ => {}
                },
            ));
        }
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("名称"));
        let rename_sub = cx.subscribe_in(
            &rename_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => this.commit_rename(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        form_subs.push(rename_sub);
        let curl_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(10)
                .placeholder("粘贴 cURL 命令、HTTP 报文或完整 URL，例如：\ncurl -X POST 'https://api.example.com/v1/users' \\\n  -H 'Content-Type: application/json' \\\n  --data-raw '{\"name\":\"林知夏\"}'\n\nPOST /v1/users HTTP/1.1\nHost: api.example.com\nContent-Type: application/json\n\n{\"name\":\"林知夏\"}")
        });
        let curl_sub = cx.subscribe_in(
            &curl_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => {
                    this.curl_error = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        form_subs.push(curl_sub);
        let env_batch_input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(14)
                .placeholder("每行一个变量：KEY=VALUE\n以 # 开头的行会被忽略")
        });
        let env_batch_sub = cx.subscribe_in(
            &env_batch_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.env_batch_error = None;
                    cx.notify();
                }
            },
        );
        form_subs.push(env_batch_sub);
        let mut subscriptions = vec![
            url_sub,
            headers_sub,
            body_sub,
            binary_sub,
            import_sub,
            runner_iterations_sub,
            runner_delay_sub,
            runner_retries_sub,
            runner_data_sub,
            history_search_sub,
            response_search_sub,
            example_name_sub,
            search_sub,
            find_query_sub,
            find_replace_sub,
            tree_filter_sub,
        ];
        subscriptions.extend(script_subs);
        subscriptions.extend(form_subs);
        subscriptions.extend(collection_field_subs);
        // UX-09: remember window size / position / maximized state.
        subscriptions.push(cx.observe_window_bounds(window, |this, window, cx| {
            this.on_window_bounds_changed(window, cx);
        }));
        // UX-18: refresh display metrics and redraw when crossing monitors or
        // when DPI scale changes.
        subscriptions.push(cx.observe_window_display(window, |this, window, cx| {
            this.update_display_metrics(window, cx);
            this.window_placement =
                crate::window_state::placement_from_window_bounds(&window.window_bounds());
            this.persist_layout();
            cx.notify();
        }));

        let mut environments = saved.environments;
        if environments.is_empty() {
            environments = default_environments();
        }
        let mut globals = saved.globals;
        if globals.is_empty() {
            globals = default_globals();
        }
        let active_environment = if environments.iter().any(|e| e.id == saved.active_environment) {
            saved.active_environment.clone()
        } else {
            environments[0].id.clone()
        };
        let window_placement =
            crate::window_state::placement_from_window_bounds(&window.window_bounds());

        let mut app = Self {
            view,
            theme,
            show_update: start == "update",
            show_onboarding: !onboarding_completed
                && start.is_empty()
                && launch_request.is_none(),
            onboarding_completed,
            ui_scale,
            code_font_size,
            mono_font,
            window_placement,
            window_save_gen: 0,
            display_scale_factor: window.scale_factor(),
            display_logical_size: (0.0, 0.0),
            url_input,
            headers_input,
            body_input,
            request_body_kind: saved_body_kind,
            form_rows: Vec::new(),
            binary_path_input,
            body_format_feedback: None,
            description_input,
            pre_script_input,
            test_script_input,
            show_collection_scripts: false,
            script_target: None,
            show_collection_docs: false,
            docs_collection_id: None,
            docs_feedback: None,
            collection_modal_tab: CollectionModalTab::Scripts,
            collection_pre_script_input,
            collection_test_script_input,
            collection_description_input,
            collection_auth_kind: AuthKind::None,
            collection_auth_location: AuthLocation::Header,
            collection_auth_token_input,
            collection_auth_user_input,
            collection_auth_pass_input,
            collection_auth_key_name_input,
            collection_auth_key_value_input,
            collection_oauth_token_url_input,
            collection_oauth_client_id_input,
            collection_oauth_client_secret_input,
            collection_oauth_scope_input,
            collection_oauth_access_token: String::new(),
            collection_oauth_refresh_token: String::new(),
            collection_oauth_expires_at_ms: 0,
            collection_var_rows: Vec::new(),
            import_source: ImportSource::Postman,
            import_path_input,
            import_preview: None,
            import_error: None,
            import_done: None,
            import_job: None,
            import_notice: None,
            import_job_id: 0,
            import_job_cancel: None,
            collection_export_feedback: None,
            export_include_secrets: false,
            show_bundle_export: false,
            bundle_export_include_history: false,
            bundle_export_include_credentials: false,
            bundle_feedback: None,
            pending_bundle: None,
            runner_collection_id: saved_runner_collection_id,
            runner_iterations_input,
            runner_delay_input,
            runner_delay_ms: saved_runner_delay,
            runner_retries_input,
            runner_retries: saved_runner_retries,
            runner_current_attempt: 1,
            runner_data_path_input,
            runner_data: None,
            runner_data_info: None,
            runner_status: RunnerStatus::Idle,
            runner_total: 0,
            runner_done: 0,
            runner_iterations: 1,
            runner_current_index: 0,
            runner_iteration: 0,
            runner_continue_on_error: saved_runner.continue_on_error,
            runner_save_responses: saved_runner.save_responses,
            runner_reset_variables: saved_runner.reset_variables_each_iteration,
            runner_keep_session_variables: saved_runner.keep_session_variables,
            runner_var_baseline: None,
            runner_reset_applied_iteration: 0,
            runner_local_vars: BTreeMap::new(),
            runner_local_iteration: 0,
            runner_run_id: 0,
            runner_running_request: None,
            runner_results: Vec::new(),
            runner_logs: Vec::new(),
            method,
            request_tab: RequestTab::Body,
            response_tab: ResponseTab::Body,
            body_mode: BodyMode::Pretty,
            response_view,
            show_response_view: false,
            dragging_split: false,
            sidebar_width,
            dragging_sidebar: false,
            sidebar_drag_grab: 0.0,
            sidebar_tab,
            response: ResponseState::Sample,
            test_results: Vec::new(),
            script_logs: Vec::new(),
            script_error: None,
            warnings: Vec::new(),
            history: saved.history,
            history_search_input,
            data_dir,
            data_dir_mode,
            data_dir_feedback: None,
            instance_lock,
            instance_lock_holder,
            instance_lock_error,
            lock_feedback: None,
            copied: false,
            response_search_input,
            response_search_case_sensitive: false,
            response_search_regex: false,
            response_search_current: 0,
            response_page: 0,
            response_collapsed_folds: BTreeSet::new(),
            response_scroll_handle: ScrollHandle::new(),
            response_headers_raw: false,
            response_charset_override: None,
            show_charset_menu: false,
            response_field_menu: None,
            response_field_notice: None,
            response_preview_image: None,
            show_search: false,
            search_input,
            search_selected: 0,
            search_scroll_handle: ScrollHandle::new(),
            show_find_replace: false,
            find_query_input,
            find_replace_input,
            find_case_sensitive: false,
            find_regex: false,
            find_feedback: None,
            context_menu: None,
            response_saved: None,
            environments,
            globals,
            active_environment,
            env_rows: Vec::new(),
            reveal_secrets: false,
            viewing_global: false,
            env_feedback: None,
            show_env_batch: false,
            env_batch_input,
            env_batch_error: None,
            var_completion: None,
            var_completion_scroll: ScrollHandle::new(),
            scope_probe_input,
            show_request_preview: false,
            request_preview: None,
            max_redirects: saved_max_redirects,
            max_redirects_input,
            verify_tls: saved_verify_tls,
            proxy_input,
            http_version: saved_http_version,
            update_channel: UpdateChannel::from_id(&saved.update_channel),
            git_friendly_store: saved.git_friendly_store,
            git_store_feedback: None,
            script_timeout_ms: saved.script_timeout_ms.clamp(50, 600_000),
            script_timeout_input,
            script_memory_limit_mb: saved.script_memory_limit_mb.min(4096),
            script_memory_limit_input,
            scripts_enabled: saved.scripts_enabled,
            runner_stop_on_script_error: saved.runner_stop_on_script_error,
            path_rows: Vec::new(),
            param_rows: Vec::new(),
            auth_kind,
            auth_location,
            auth_token_input,
            auth_user_input,
            auth_pass_input,
            auth_key_name_input,
            auth_key_value_input,
            oauth_token_url_input,
            oauth_client_id_input,
            oauth_client_secret_input,
            oauth_scope_input,
            oauth_access_token: saved_auth.oauth_access_token.clone(),
            oauth_refresh_token: saved_auth.oauth_refresh_token.clone(),
            oauth_expires_at_ms: saved_auth.oauth_expires_at_ms,
            oauth_feedback: None,
            timeout_input,
            timeout_ms: saved_timeout,
            follow_redirects: saved_follow,
            webdav_url_input,
            webdav_dir_input,
            webdav_user_input,
            webdav_pass_input,
            webdav_ca_input,
            webdav_allow_insecure: saved_webdav.allow_insecure_http,
            webdav_initial_sync_confirmed: saved_webdav.initial_sync_confirmed,
            network_proxy_mode,
            network_proxy_host_input,
            network_proxy_port_input,
            network_proxy_user_input,
            network_proxy_pass_input,
            network_proxy_bypass_input,
            network_verify_tls,
            network_ca_cert_input,
            network_client_cert_input,
            network_client_cert_pass_input,
            mock,
            mock_port_input,
            mock_delay_input,
            mock_identity_input,
            mock_identity_pass_input,
            mock_server: None,
            mock_base_url: String::new(),
            mock_feedback: None,
            mock_selected_rule: None,
            mock_rule_name_input,
            mock_rule_method_input,
            mock_rule_path_input,
            mock_rule_example_input,
            mock_rule_status_input,
            mock_rule_delay_input,
            cleanup_policy,
            cleanup_history_max_input,
            cleanup_snapshot_max_input,
            cleanup_trash_max_input,
            cleanup_history_days_input,
            cleanup_snapshot_days_input,
            cleanup_runner_log_input,
            cleanup_sync_log_input,
            cleanup_feedback: None,
            auto_backup,
            auto_backup_interval_input,
            auto_backup_max_files_input,
            auto_backup_feedback: None,
            history_redact_sensitive,
            sync_direction: SyncDirection::Both,
            sync_scope_collections: saved_webdav.sync_collections,
            sync_scope_environments: saved_webdav.sync_environments,
            sync_scope_globals: saved_webdav.sync_globals,
            sync_scope_settings: saved_webdav.sync_settings,
            sync_scope_history: saved_webdav.sync_history,
            conflict_policy: apilogue_sync::ConflictPolicy::from_id(
                &saved_webdav.conflict_policy,
            ),
            sync_summary: None,
            sync_connection_info: None,
            show_merge_wizard: false,
            pending_remote_sync: None,
            sync_status: SyncStatus::Idle,
            sync_logs: Vec::new(),
            collections,
            trash: saved.trash,
            snapshots: saved.snapshots,
            show_snapshots: false,
            selected_snapshot: None,
            snapshot_saved: false,
            show_examples: false,
            selected_example: None,
            example_name_input,
            example_saved: None,
            show_compare: false,
            compare_picking: None,
            compare_left: None,
            compare_right: None,
            show_trash: false,
            trash_feedback: None,
            cookies: {
                let now = now_unix();
                let mut cookies = saved.cookies;
                cookies.retain(|cookie| cookie.expires_at.is_none_or(|ts| ts > now));
                if cookies.len() > MAX_COOKIES {
                    cookies.truncate(MAX_COOKIES);
                }
                cookies
            },
            cookie_jar_enabled: saved.cookie_jar_enabled,
            show_cookies: false,
            cookie_filter_input,
            cookie_name_input,
            cookie_value_input,
            cookie_domain_input,
            cookie_path_input,
            cookie_edit_index: None,
            cookie_reveal_values: false,
            cookie_feedback: None,
            tree_filter_input,
            open_tabs,
            active_request,
            collapsed_collections,
            collapsed_folders,
            dirty: restored_draft,
            clean_request_snapshot,
            pending_action: None,
            show_unsaved_prompt: false,
            confirm_dialog: None,
            toasts: Vec::new(),
            show_tab_menu: false,
            show_env_menu: false,
            env_menu_reveal: false,
            env_menu_show_globals: false,
            rename_target: None,
            rename_input,
            show_curl_import: false,
            curl_input,
            curl_error: None,
            curl_copied: false,
            show_snippets: false,
            snippet_language: SnippetLanguage::RustReqwest,
            snippet_code: String::new(),
            snippet_warnings: Vec::new(),
            snippet_copied: false,
            script_snippet_notice: None,
            _subscriptions: subscriptions,
            _env_subscriptions: Vec::new(),
            _param_subscriptions: Vec::new(),
            _path_subscriptions: Vec::new(),
            _cookie_subscriptions: cookie_subs,
            _form_subscriptions: Vec::new(),
            _collection_var_subscriptions: Vec::new(),
        };
        app.rebuild_form_rows(&saved_form_fields, window, cx);
        app.rebuild_env_rows(window, cx);
        app.rebuild_param_rows_from_url(window, cx);
        app.rebuild_path_rows(&saved_path_vars, window, cx);
        app.update_display_metrics(window, cx);
        if let Some(notice) = pending_crash_notice {
            app.push_toast(ToastTone::Error, notice, cx);
        }
        if app.instance_lock.is_none() {
            let message = if let Some(holder) = &app.instance_lock_holder {
                format!("数据目录被 PID {} 占用，已进入只读模式", holder.pid)
            } else if app.instance_lock_error.is_some() {
                "无法获取数据目录写锁，已进入只读模式".to_string()
            } else {
                "无法获取数据目录写锁，已进入只读模式".to_string()
            };
            app.push_toast(ToastTone::Error, message, cx);
        }
        // UX-19: apply a launch argument (file / cURL) for the first instance.
        if let Some(request) = launch_request {
            app.apply_launch_request(request, window, cx);
        }
        // UX-19 / UX-21: poll for forwarded single-instance requests and for
        // native menu commands queued by App-level action handlers.
        let forward_path = crate::launch::forward_request_path(&app.data_dir);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
                if let Some(request) = crate::launch::take_forward_request(&forward_path) {
                    let alive = this
                        .update_in(cx, |this, window, cx| {
                            this.apply_launch_request(request, window, cx);
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
                if let Some(command) = crate::shortcuts::take_menu_command() {
                    let alive = this
                        .update_in(cx, |this, window, cx| {
                            this.apply_menu_command(command, window, cx);
                        })
                        .is_ok();
                    if !alive {
                        break;
                    }
                }
            }
        })
        .detach();
        app
    }

    /// UX-21: route native application menu commands to the same actions as
    /// the in-window toolbar / keyboard shortcuts.
    pub fn apply_menu_command(
        &mut self,
        command: MenuCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            MenuCommand::OpenSearch => self.open_search(window, cx),
            MenuCommand::OpenFindReplace => self.open_find_replace(window, cx),
            MenuCommand::SaveRequest => self.save_active_request(cx),
            MenuCommand::NewRequest => {
                self.go(View::Main(MainScreen::Workspace), cx);
                self.add_request_in_active_collection(window, cx);
            }
            MenuCommand::SendRequest => {
                self.go(View::Main(MainScreen::Workspace), cx);
                self.send_request(window, cx);
            }
            MenuCommand::ToggleTheme => {
                let next = match self.theme {
                    ThemeMode::Dark => ThemeMode::Light,
                    ThemeMode::Light => ThemeMode::Dark,
                };
                self.set_theme(next, cx);
            }
            MenuCommand::OpenImport => self.go(View::Main(MainScreen::Import), cx),
            MenuCommand::OpenRunner => self.go(View::Main(MainScreen::Runner), cx),
            MenuCommand::OpenEnvironment => self.go(View::Main(MainScreen::Environment), cx),
            MenuCommand::OpenWebdav => self.go(View::Settings(SettingsTab::WebDav), cx),
            MenuCommand::OpenData => self.go(View::Settings(SettingsTab::Data), cx),
            MenuCommand::OpenAppearance => {
                self.go(View::Settings(SettingsTab::Appearance), cx)
            }
            MenuCommand::OpenAbout => self.go(View::Settings(SettingsTab::About), cx),
            MenuCommand::Quit => cx.quit(),
        }
        cx.notify();
    }

    /// UX-19: apply a command-line or forwarded launch request.
    pub fn apply_launch_request(
        &mut self,
        request: LaunchRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_onboarding = false;
        match request {
            LaunchRequest::ImportCurl(text) => match detect_pasted_request(&text) {
                Ok(parsed) => {
                    let id = self.add_pasted_request(&parsed);
                    self.go(View::Main(MainScreen::Workspace), cx);
                    self.open_request(id, window, cx);
                    self.push_toast(
                        ToastTone::Success,
                        format!("已从命令行导入请求（{}）", parsed.source.label()),
                        cx,
                    );
                }
                Err(err) => {
                    self.push_toast(
                        ToastTone::Error,
                        format!("无法识别命令行参数中的 cURL / URL：{err}"),
                        cx,
                    );
                }
            },
            LaunchRequest::OpenBundle(path) => {
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                let content = std::fs::read_to_string(&path);
                self.go(View::Main(MainScreen::Import), cx);
                match content {
                    Err(err) => {
                        let message = format!("读取配置数据包失败：{err}");
                        self.bundle_feedback = Some((false, message.clone()));
                        self.push_toast(ToastTone::Error, message, cx);
                    }
                    Ok(text) => match parse_bundle_json(&text) {
                        Err(err) => {
                            self.bundle_feedback = Some((false, err.clone()));
                            self.push_toast(
                                ToastTone::Error,
                                format!("无法打开配置数据包：{err}"),
                                cx,
                            );
                        }
                        Ok(bundle) => {
                            let selection = BundleSelection::all(&bundle);
                            self.pending_bundle = Some(BundlePending {
                                file_name: file_name.clone(),
                                bundle,
                                selection,
                            });
                            self.bundle_feedback = None;
                            self.push_toast(
                                ToastTone::Info,
                                format!("已打开配置数据包：{file_name}"),
                                cx,
                            );
                        }
                    },
                }
            }
            LaunchRequest::OpenCollection(path) => {
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                let content = std::fs::read_to_string(&path);
                let source = match &content {
                    Ok(text)
                        if looks_like_openapi(text) && !looks_like_postman_collection(text) =>
                    {
                        ImportSource::OpenApi
                    }
                    _ => ImportSource::Postman,
                };
                self.go(View::Main(MainScreen::Import), cx);
                self.set_import_source(source, cx);
                let path_text = path.to_string_lossy().to_string();
                self.import_path_input.update(cx, |state, cx| {
                    state.set_value(path_text.clone(), window, cx);
                });
                self.preview_postman_path(&path_text, cx);
                self.push_toast(
                    ToastTone::Info,
                    format!("已打开集合文件：{file_name}"),
                    cx,
                );
            }
        }
        cx.notify();
    }

    /* ----------------------------- auth / request settings ----------------------------- */

    pub fn set_auth_kind(&mut self, kind: AuthKind, cx: &mut Context<Self>) {
        self.auth_kind = kind;
        self.mark_dirty(cx);
        cx.notify();
    }

    pub fn set_auth_location(&mut self, location: AuthLocation, cx: &mut Context<Self>) {
        self.auth_location = location;
        self.mark_dirty(cx);
        cx.notify();
    }

    /// SEC-06: manually fetch an OAuth 2.0 token for the request auth (or the
    /// inherited collection auth) using client_credentials / refresh_token.
    pub fn fetch_oauth_token(&mut self, cx: &mut Context<Self>) {
        let active_cid = self.active_collection().map(|c| c.id.clone());
        let vars = self.variable_map_for(active_cid.as_deref(), cx);
        let now_ms = now_unix_ms() as u64;
        if self.auth_kind == AuthKind::Inherit {
            let mut auth = self
                .active_collection()
                .map(|c| concrete_auth(&c.auth))
                .unwrap_or_default();
            match fetch_oauth_token_for(&mut auth, &vars, now_ms) {
                Ok(()) => {
                    if let Some(cid) = active_cid.as_deref() {
                        if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                            col.auth.oauth_access_token = auth.oauth_access_token.clone();
                            col.auth.oauth_refresh_token = auth.oauth_refresh_token.clone();
                            col.auth.oauth_expires_at_ms = auth.oauth_expires_at_ms;
                        }
                    }
                    self.oauth_feedback = Some((
                        true,
                        format!(
                            "集合授权（继承）：{}",
                            oauth_token_status_text(
                                &auth.oauth_access_token,
                                auth.oauth_expires_at_ms
                            )
                        ),
                    ));
                    self.persist(cx);
                    self.push_toast(ToastTone::Success, "已获取 OAuth2 令牌", cx);
                }
                Err(err) => {
                    self.oauth_feedback = Some((false, format!("获取 OAuth2 令牌失败：{err}")));
                    self.push_toast(ToastTone::Error, "获取 OAuth2 令牌失败", cx);
                }
            }
            cx.notify();
            return;
        }
        let mut auth = self.editor_auth_data(cx);
        match fetch_oauth_token_for(&mut auth, &vars, now_ms) {
            Ok(()) => {
                self.oauth_access_token = auth.oauth_access_token.clone();
                self.oauth_refresh_token = auth.oauth_refresh_token.clone();
                self.oauth_expires_at_ms = auth.oauth_expires_at_ms;
                self.oauth_feedback = Some((
                    true,
                    oauth_token_status_text(
                        &self.oauth_access_token,
                        self.oauth_expires_at_ms,
                    ),
                ));
                self.mark_dirty(cx);
                self.persist(cx);
                self.push_toast(ToastTone::Success, "已获取 OAuth2 令牌", cx);
            }
            Err(err) => {
                self.oauth_feedback = Some((false, format!("获取 OAuth2 令牌失败：{err}")));
                self.push_toast(ToastTone::Error, "获取 OAuth2 令牌失败", cx);
            }
        }
        cx.notify();
    }

    /// SEC-06: clear the cached OAuth 2.0 access / refresh tokens (request or
    /// inherited collection auth).
    pub fn clear_oauth_token(&mut self, cx: &mut Context<Self>) {
        let active_cid = self.active_collection().map(|c| c.id.clone());
        if self.auth_kind == AuthKind::Inherit {
            if let Some(cid) = active_cid.as_deref() {
                if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                    col.auth.oauth_access_token.clear();
                    col.auth.oauth_refresh_token.clear();
                    col.auth.oauth_expires_at_ms = 0;
                }
            }
            self.oauth_feedback = Some((true, "已清除集合授权缓存的 OAuth2 访问令牌与刷新令牌".into()));
            self.persist(cx);
        } else {
            self.oauth_access_token.clear();
            self.oauth_refresh_token.clear();
            self.oauth_expires_at_ms = 0;
            self.oauth_feedback = Some((true, "已清除缓存的 OAuth2 访问令牌与刷新令牌".into()));
            self.mark_dirty(cx);
            self.persist(cx);
        }
        self.push_toast(ToastTone::Info, "已清除 OAuth2 令牌缓存", cx);
        cx.notify();
    }

    /// Write a refreshed OAuth token cache back to the editor or collection.
    fn store_refreshed_oauth(&mut self, auth: &AuthData, cx: &App) {
        if self.auth_kind == AuthKind::Inherit {
            if let Some(cid) = self.active_collection().map(|c| c.id.clone()) {
                if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                    col.auth.oauth_access_token = auth.oauth_access_token.clone();
                    col.auth.oauth_refresh_token = auth.oauth_refresh_token.clone();
                    col.auth.oauth_expires_at_ms = auth.oauth_expires_at_ms;
                }
            }
        } else {
            self.oauth_access_token = auth.oauth_access_token.clone();
            self.oauth_refresh_token = auth.oauth_refresh_token.clone();
            self.oauth_expires_at_ms = auth.oauth_expires_at_ms;
        }
        let _ = cx;
    }

    pub fn toggle_follow_redirects(&mut self, cx: &mut Context<Self>) {
        self.follow_redirects = !self.follow_redirects;
        self.mark_dirty(cx);
        cx.notify();
    }

    pub fn max_redirects_setting(&self, cx: &App) -> (u32, Option<String>) {
        let raw = self.max_redirects_input.read(cx).value().to_string();
        match raw.trim().parse::<u32>() {
            Ok(n) if (1..=50).contains(&n) => (n, None),
            _ => (
                self.max_redirects.clamp(1, 50),
                Some(format!(
                    "最大重定向次数无效（需 1–50），使用 {}",
                    self.max_redirects.clamp(1, 50)
                )),
            ),
        }
    }

    pub fn toggle_verify_tls(&mut self, cx: &mut Context<Self>) {
        self.verify_tls = !self.verify_tls;
        self.mark_dirty(cx);
        cx.notify();
    }

    pub fn set_http_version(&mut self, version: RequestHttpVersion, cx: &mut Context<Self>) {
        if self.http_version != version {
            self.http_version = version;
            self.mark_dirty(cx);
            cx.notify();
        }
    }

    pub fn script_timeout_setting(&self, cx: &App) -> (u64, Option<String>) {
        let raw = self.script_timeout_input.read(cx).value().to_string();
        parse_script_timeout_ms(&raw, self.script_timeout_ms)
    }

    pub fn script_memory_limit_setting(&self, cx: &App) -> (u32, Option<String>) {
        let raw = self.script_memory_limit_input.read(cx).value().to_string();
        parse_script_memory_limit_mb(&raw, self.script_memory_limit_mb)
    }

    pub fn toggle_scripts_enabled(&mut self, cx: &mut Context<Self>) {
        self.scripts_enabled = !self.scripts_enabled;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_runner_stop_on_script_error(&mut self, cx: &mut Context<Self>) {
        self.runner_stop_on_script_error = !self.runner_stop_on_script_error;
        self.persist(cx);
        cx.notify();
    }

    fn runner_options_locked(&self) -> bool {
        matches!(
            self.runner_status,
            RunnerStatus::Running | RunnerStatus::Paused
        )
    }

    pub fn toggle_runner_continue_on_error(&mut self, cx: &mut Context<Self>) {
        if self.runner_options_locked() {
            return;
        }
        self.runner_continue_on_error = !self.runner_continue_on_error;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_runner_save_responses(&mut self, cx: &mut Context<Self>) {
        if self.runner_options_locked() {
            return;
        }
        self.runner_save_responses = !self.runner_save_responses;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_runner_reset_variables(&mut self, cx: &mut Context<Self>) {
        if self.runner_options_locked() {
            return;
        }
        self.runner_reset_variables = !self.runner_reset_variables;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_runner_keep_session_variables(&mut self, cx: &mut Context<Self>) {
        if self.runner_options_locked() {
            return;
        }
        self.runner_keep_session_variables = !self.runner_keep_session_variables;
        self.persist(cx);
        cx.notify();
    }

    fn persist_script_settings(&mut self, cx: &App) {
        if self.instance_lock.is_none() {
            return;
        }
        let (timeout_ms, _) = self.script_timeout_setting(cx);
        let (memory_mb, _) = self.script_memory_limit_setting(cx);
        self.script_timeout_ms = timeout_ms;
        self.script_memory_limit_mb = memory_mb;
        if let Some(mut state) = apilogue_storage::load_state(&self.data_dir) {
            state.script_timeout_ms = timeout_ms;
            state.script_memory_limit_mb = memory_mb;
            state.scripts_enabled = self.scripts_enabled;
            state.runner_stop_on_script_error = self.runner_stop_on_script_error;
            let _ = apilogue_storage::save_state(&self.data_dir, &state);
        }
    }

    pub fn cycle_method(&mut self, cx: &mut Context<Self>) {
        self.method = self.method.next();
        self.mark_dirty(cx);
        cx.notify();
    }

    /* ----------------------------- collections & tabs ----------------------------- */

    pub fn find_request(&self, id: &str) -> Option<&RequestData> {
        request_in(&self.collections, id)
    }

    /// (collection name, request name) for the request loaded in the editor.
    pub fn active_request_names(&self) -> Option<(String, String)> {
        let id = self.active_request.as_deref()?;
        for col in &self.collections {
            if let Some(req) = col.requests.iter().find(|r| r.id == id) {
                return Some((col.name.clone(), req.name.clone()));
            }
        }
        None
    }

    pub fn collection_id_of_request(&self, id: &str) -> Option<String> {
        self.collections
            .iter()
            .find(|c| c.requests.iter().any(|r| r.id == id))
            .map(|c| c.id.clone())
    }

    /// Clear the collection tree quick filter (COL-09).
    pub fn clear_tree_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tree_filter_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    /// Toggle the favorite / pin flag of a collection, folder or request
    /// (COL-03 收藏置顶; pinned items render before their siblings).
    pub fn toggle_favorite(&mut self, target: ContextMenuTarget, cx: &mut Context<Self>) {
        match &target {
            ContextMenuTarget::Collection(id) => {
                if let Some(col) = self.collections.iter_mut().find(|c| &c.id == id) {
                    col.favorite = !col.favorite;
                }
            }
            ContextMenuTarget::Folder(id) => {
                'outer: for col in &mut self.collections {
                    if let Some(folder) = col.folders.iter_mut().find(|f| &f.id == id) {
                        folder.favorite = !folder.favorite;
                        break 'outer;
                    }
                }
            }
            ContextMenuTarget::Request(id) => {
                if let Some(req) = request_in_mut(&mut self.collections, id) {
                    req.favorite = !req.favorite;
                }
            }
            ContextMenuTarget::Tab(_)
            | ContextMenuTarget::History(_)
            | ContextMenuTarget::Response => return,
        }
        let pinned = self.favorite_of(&target);
        self.persist(cx);
        self.push_toast(
            ToastTone::Info,
            if pinned {
                "已收藏置顶"
            } else {
                "已取消收藏"
            },
            cx,
        );
        cx.notify();
    }

    /// Whether a collection / folder / request is currently pinned.
    pub fn favorite_of(&self, target: &ContextMenuTarget) -> bool {
        match target {
            ContextMenuTarget::Collection(id) => self
                .collections
                .iter()
                .find(|c| &c.id == id)
                .is_some_and(|c| c.favorite),
            ContextMenuTarget::Folder(id) => self
                .collections
                .iter()
                .flat_map(|c| c.folders.iter())
                .find(|f| &f.id == id)
                .is_some_and(|f| f.favorite),
            ContextMenuTarget::Request(id) => request_in(&self.collections, id)
                .is_some_and(|r| r.favorite),
            ContextMenuTarget::Tab(_)
            | ContextMenuTarget::History(_)
            | ContextMenuTarget::Response => false,
        }
    }

    /// Collection that owns the currently active request (if any).
    pub fn active_collection(&self) -> Option<&CollectionData> {
        let id = self.active_request.as_deref()?;
        self.collections
            .iter()
            .find(|c| c.requests.iter().any(|r| r.id == id))
    }

    /// Auth currently typed in the request editor's Auth tab.
    fn editor_auth_data(&self, cx: &App) -> AuthData {
        AuthData {
            kind: self.auth_kind.id().to_string(),
            token: self.auth_token_input.read(cx).value().to_string(),
            username: self.auth_user_input.read(cx).value().to_string(),
            password: self.auth_pass_input.read(cx).value().to_string(),
            api_key_name: self.auth_key_name_input.read(cx).value().to_string(),
            api_key_value: self.auth_key_value_input.read(cx).value().to_string(),
            api_key_in: self.auth_location.id().to_string(),
            oauth_token_url: self.oauth_token_url_input.read(cx).value().to_string(),
            oauth_client_id: self.oauth_client_id_input.read(cx).value().to_string(),
            oauth_client_secret: self.oauth_client_secret_input.read(cx).value().to_string(),
            oauth_scope: self.oauth_scope_input.read(cx).value().to_string(),
            oauth_access_token: self.oauth_access_token.clone(),
            oauth_refresh_token: self.oauth_refresh_token.clone(),
            oauth_expires_at_ms: self.oauth_expires_at_ms,
        }
    }

    /// Load an `AuthData` snapshot (including OAuth 2.0 fields + cache) into
    /// the editor auth inputs and cached token state.
    fn set_editor_auth_from_data(
        &mut self,
        auth: &AuthData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auth_kind = AuthKind::from_id(&auth.kind);
        self.auth_location = AuthLocation::from_id(&auth.api_key_in);
        self.auth_token_input
            .update(cx, |s, cx| s.set_value(auth.token.clone(), window, cx));
        self.auth_user_input
            .update(cx, |s, cx| s.set_value(auth.username.clone(), window, cx));
        self.auth_pass_input
            .update(cx, |s, cx| s.set_value(auth.password.clone(), window, cx));
        self.auth_key_name_input
            .update(cx, |s, cx| s.set_value(auth.api_key_name.clone(), window, cx));
        self.auth_key_value_input
            .update(cx, |s, cx| s.set_value(auth.api_key_value.clone(), window, cx));
        self.oauth_token_url_input.update(cx, |s, cx| {
            s.set_value(auth.oauth_token_url.clone(), window, cx)
        });
        self.oauth_client_id_input.update(cx, |s, cx| {
            s.set_value(auth.oauth_client_id.clone(), window, cx)
        });
        self.oauth_client_secret_input.update(cx, |s, cx| {
            s.set_value(auth.oauth_client_secret.clone(), window, cx)
        });
        self.oauth_scope_input
            .update(cx, |s, cx| s.set_value(auth.oauth_scope.clone(), window, cx));
        self.oauth_access_token = auth.oauth_access_token.clone();
        self.oauth_refresh_token = auth.oauth_refresh_token.clone();
        self.oauth_expires_at_ms = auth.oauth_expires_at_ms;
        self.oauth_feedback = None;
    }

    /// Auth that will actually be applied for the active editor request:
    /// explicit request auth, or the owning collection's auth when "继承".
    pub fn effective_editor_auth(&self, cx: &App) -> AuthData {
        if self.auth_kind == AuthKind::Inherit {
            self.active_collection()
                .map(|c| concrete_auth(&c.auth))
                .unwrap_or_default()
        } else {
            concrete_auth(&self.editor_auth_data(cx))
        }
    }

    /// Mark the editor dirty and mirror its fields into the active saved request.
    /// Also writes an auto-saved draft (`draft.json`) so unsaved edits survive
    /// an unexpected exit (COL-08).
    pub fn mark_dirty(&mut self, cx: &App) {
        self.dirty = true;
        self.curl_copied = false;
        self.sync_active_request_from_editor(cx);
        self.save_active_draft();
    }

    fn save_active_draft(&self) {
        // DATA-11: a read-only instance (lock held elsewhere) never writes.
        if self.instance_lock.is_none() {
            return;
        }
        let Some(id) = self.active_request.as_deref() else {
            return;
        };
        let Some(req) = request_in(&self.collections, id).cloned() else {
            return;
        };
        let draft = RequestDraftData {
            request_id: id.to_string(),
            request: req,
        };
        if let Err(err) = apilogue_storage::save_draft(&self.data_dir, &draft) {
            eprintln!("apilogue: failed to save draft: {err}");
        }
    }

    /// Copy the current editor fields into the active saved request (in memory).
    pub fn sync_active_request_from_editor(&mut self, cx: &App) -> bool {
        let Some(id) = self.active_request.clone() else {
            return false;
        };
        let method = self.method.as_str().to_string();
        let url = self.url_input.read(cx).value().to_string();
        let headers_text = self.headers_input.read(cx).value().to_string();
        let body_text = self.body_input.read(cx).value().to_string();
        let auth = self.editor_auth_data(cx);
        let body_mode = self.request_body_kind.id().to_string();
        let form_fields = self.current_form_fields(cx);
        let binary_path = self.binary_path_input.read(cx).value().to_string();
        let pre_request_script = self.pre_script_input.read(cx).value().to_string();
        let test_script = self.test_script_input.read(cx).value().to_string();
        let description = self.description_input.read(cx).value().to_string();
        let timeout_ms = self.timeout_setting(cx).0;
        let follow_redirects = self.follow_redirects;
        let max_redirects = self.max_redirects_setting(cx).0;
        let verify_tls = self.verify_tls;
        let proxy = self.proxy_input.read(cx).value().to_string();
        let http_version = self.http_version.id().to_string();
        let path_vars = self.current_path_values(cx);
        let Some(req) = request_in_mut(&mut self.collections, &id) else {
            return false;
        };
        req.method = method;
        req.url = url;
        req.path_vars = path_vars;
        req.headers_text = headers_text;
        req.body_text = body_text;
        req.body_mode = body_mode;
        req.form_fields = form_fields;
        req.binary_path = binary_path;
        req.pre_request_script = pre_request_script;
        req.test_script = test_script;
        req.description = description;
        req.auth = auth;
        req.timeout_ms = timeout_ms;
        req.follow_redirects = follow_redirects;
        req.max_redirects = max_redirects;
        req.verify_tls = verify_tls;
        req.proxy = proxy;
        req.http_version = http_version;
        true
    }

    fn load_request_into_editor(
        &mut self,
        req: &RequestData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.var_completion = None;
        self.method = Method::from_name(&req.method).unwrap_or(Method::Get);
        self.url_input
            .update(cx, |s, cx| s.set_value(req.url.clone(), window, cx));
        self.headers_input
            .update(cx, |s, cx| s.set_value(req.headers_text.clone(), window, cx));
        self.body_input
            .update(cx, |s, cx| s.set_value(req.body_text.clone(), window, cx));
        self.request_body_kind = resolve_body_kind(&req.body_mode, &req.body_text);
        self.binary_path_input
            .update(cx, |s, cx| s.set_value(req.binary_path.clone(), window, cx));
        let fields = req.form_fields.clone();
        self.rebuild_form_rows(&fields, window, cx);
        self.pre_script_input.update(cx, |s, cx| {
            s.set_value(req.pre_request_script.clone(), window, cx)
        });
        self.test_script_input
            .update(cx, |s, cx| s.set_value(req.test_script.clone(), window, cx));
        self.description_input
            .update(cx, |s, cx| s.set_value(req.description.clone(), window, cx));
        let req_auth = req.auth.clone();
        self.set_editor_auth_from_data(&req_auth, window, cx);
        let timeout_ms = req.timeout_ms.max(1);
        self.timeout_ms = timeout_ms;
        self.timeout_input
            .update(cx, |s, cx| s.set_value(timeout_ms.to_string(), window, cx));
        self.follow_redirects = req.follow_redirects;
        let max_redirects = req.max_redirects.clamp(1, 50);
        self.max_redirects = max_redirects;
        self.max_redirects_input
            .update(cx, |s, cx| s.set_value(max_redirects.to_string(), window, cx));
        self.verify_tls = req.verify_tls;
        self.proxy_input
            .update(cx, |s, cx| s.set_value(req.proxy.clone(), window, cx));
        self.http_version = RequestHttpVersion::from_id(&req.http_version);
        self.rebuild_param_rows_from_url(window, cx);
        self.rebuild_path_rows(&req.path_vars, window, cx);
        self.warnings.clear();
        self.script_snippet_notice = None;
        self.body_format_feedback = None;
        self.dirty = false;
        self.curl_copied = false;
        self.example_saved = None;
        self.selected_example = None;
        self.clean_request_snapshot = Some(req.clone());
    }

    /// Ask the unsaved-changes prompt before performing `action` (COL-08).
    fn request_unsaved(&mut self, action: PendingAction, cx: &mut Context<Self>) {
        self.pending_action = Some(action);
        self.show_unsaved_prompt = true;
        self.show_tab_menu = false;
        self.show_response_view = false;
        self.context_menu = None;
        cx.notify();
    }

    /// Dismiss the unsaved prompt without doing anything.
    pub fn cancel_unsaved(&mut self, cx: &mut Context<Self>) {
        self.pending_action = None;
        self.show_unsaved_prompt = false;
        cx.notify();
    }

    /// Revert the active request's unsaved editor edits to the last saved copy.
    fn discard_active_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.active_request.clone() {
            if let Some(snapshot) = self.clean_request_snapshot.clone() {
                if let Some(req) = request_in_mut(&mut self.collections, &id) {
                    *req = snapshot.clone();
                }
                self.load_request_into_editor(&snapshot, window, cx);
            }
        }
        self.dirty = false;
        self.curl_copied = false;
        if self.instance_lock.is_some() {
            apilogue_storage::clear_draft(&self.data_dir);
        }
    }

    /// Apply the user's choice in the unsaved-changes prompt and run the
    /// deferred navigation / close action (COL-08).
    pub fn resolve_unsaved(
        &mut self,
        choice: UnsavedChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if choice == UnsavedChoice::Cancel {
            self.cancel_unsaved(cx);
            return;
        }
        let action = self.pending_action.take();
        self.show_unsaved_prompt = false;
        if choice == UnsavedChoice::Save {
            self.persist(cx);
        } else {
            self.discard_active_changes(window, cx);
        }
        if let Some(action) = action {
            match action {
                PendingAction::OpenRequest(id) => self.perform_open_request(id, window, cx),
                PendingAction::CloseTab(id) => self.perform_close_tab(&id, window, cx),
                PendingAction::RestoreHistory(index) => {
                    self.perform_restore_history(index, window, cx)
                }
                PendingAction::CloseOtherTabs(keep) => {
                    self.perform_close_other_tabs(&keep, window, cx)
                }
                PendingAction::CloseAllTabs => self.perform_close_all_tabs(cx),
            }
        }
        cx.notify();
    }

    /// Open a saved request in a tab (adding the tab when needed) and load it.
    /// When the active request has unsaved edits, prompts first (COL-08).
    pub fn open_request(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if request_in(&self.collections, &id).is_none() {
            return;
        }
        if self.active_request.as_deref() == Some(id.as_str()) {
            if !self.open_tabs.contains(&id) {
                self.open_tabs.push(id);
                self.persist(cx);
                cx.notify();
            }
            return;
        }
        if self.dirty {
            self.request_unsaved(PendingAction::OpenRequest(id), cx);
            return;
        }
        self.perform_open_request(id, window, cx);
    }

    fn perform_open_request(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(req) = request_in(&self.collections, &id).cloned() else {
            return;
        };
        if self.active_request.as_deref() != Some(id.as_str()) {
            self.persist(cx);
            self.load_request_into_editor(&req, window, cx);
            self.active_request = Some(id.clone());
            self.dirty = false;
        }
        if !self.open_tabs.contains(&id) {
            self.open_tabs.push(id);
        }
        self.persist(cx);
        cx.notify();
    }

    /// Close a tab; the request stays in its collection. If the active tab has
    /// unsaved edits, prompts first (COL-08).
    pub fn close_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open_tabs.iter().any(|t| t == id) {
            return;
        }
        let was_active = self.active_request.as_deref() == Some(id);
        if was_active && self.dirty {
            self.request_unsaved(PendingAction::CloseTab(id.to_string()), cx);
            return;
        }
        self.perform_close_tab(id, window, cx);
    }

    fn perform_close_tab(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self.open_tabs.iter().position(|t| t == id) else {
            return;
        };
        let was_active = self.active_request.as_deref() == Some(id);
        if was_active {
            self.persist(cx);
        }
        self.open_tabs.remove(pos);
        if self.rename_target == Some(RenameTarget::Request(id.to_string())) {
            self.rename_target = None;
        }
        if was_active {
            let next = next_tab_index(self.open_tabs.len(), pos)
                .map(|idx| self.open_tabs[idx].clone());
            match next {
                Some(next_id) => {
                    let req = request_in(&self.collections, &next_id).cloned();
                    self.active_request = Some(next_id);
                    if let Some(req) = req {
                        self.load_request_into_editor(&req, window, cx);
                    }
                }
                None => {
                    // No tabs left: keep the editor content as an unsaved draft.
                    self.active_request = None;
                    self.dirty = false;
                    self.clean_request_snapshot = None;
                }
            }
            self.persist(cx);
        } else if !self.dirty {
            // Closing an inactive tab must not autosave an unrelated dirty editor.
            self.persist(cx);
        }
        cx.notify();
    }

    /// Close every tab except `keep_id` (tab right-click menu, UX-21).
    pub fn close_other_tabs(&mut self, keep_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.len() <= 1 || !self.open_tabs.iter().any(|id| id == keep_id) {
            return;
        }
        if self.dirty && self.active_request.as_deref() != Some(keep_id) {
            self.request_unsaved(
                PendingAction::CloseOtherTabs(keep_id.to_string()),
                cx,
            );
            return;
        }
        self.perform_close_other_tabs(keep_id, window, cx);
    }

    fn perform_close_other_tabs(
        &mut self,
        keep_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tabs.retain(|id| id == keep_id);
        if self.active_request.as_deref() != Some(keep_id) {
            if let Some(req) = request_in(&self.collections, keep_id).cloned() {
                self.active_request = Some(keep_id.to_string());
                self.load_request_into_editor(&req, window, cx);
            }
        }
        self.persist(cx);
        cx.notify();
    }

    /// Close all open tabs (tab right-click menu, UX-21).
    pub fn close_all_tabs(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.open_tabs.is_empty() {
            return;
        }
        if self.dirty && self.active_request.is_some() {
            self.request_unsaved(PendingAction::CloseAllTabs, cx);
            return;
        }
        self.perform_close_all_tabs(cx);
    }

    fn perform_close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.open_tabs.clear();
        self.active_request = None;
        self.rename_target = None;
        self.dirty = false;
        self.clean_request_snapshot = None;
        self.persist(cx);
        cx.notify();
    }

    /// Open / close the tab overflow menu (COL-07).
    pub fn toggle_tab_menu(&mut self, cx: &mut Context<Self>) {
        self.show_tab_menu = !self.show_tab_menu;
        if self.show_tab_menu {
            self.show_response_view = false;
            self.show_env_menu = false;
            self.context_menu = None;
        }
        cx.notify();
    }

    pub fn close_tab_menu(&mut self, cx: &mut Context<Self>) {
        if self.show_tab_menu {
            self.show_tab_menu = false;
            cx.notify();
        }
    }

    /// Open / close the top-bar environment quick switcher and variable viewer (ENV-09).
    pub fn toggle_env_menu(&mut self, cx: &mut Context<Self>) {
        self.show_env_menu = !self.show_env_menu;
        if self.show_env_menu {
            // Re-open masked every time so secrets are not exposed accidentally.
            self.env_menu_reveal = false;
            self.env_menu_show_globals = false;
            self.show_tab_menu = false;
            self.show_response_view = false;
            self.context_menu = None;
            self.response_field_menu = None;
        }
        cx.notify();
    }

    pub fn close_env_menu(&mut self, cx: &mut Context<Self>) {
        if self.show_env_menu {
            self.show_env_menu = false;
            cx.notify();
        }
    }

    /// Toggle Secret masking inside the environment quick viewer (ENV-09).
    pub fn toggle_env_menu_reveal(&mut self, cx: &mut Context<Self>) {
        self.env_menu_reveal = !self.env_menu_reveal;
        cx.notify();
    }

    /// Switch the quick viewer between active environment variables and Global
    /// Variables (ENV-13).
    pub fn set_env_menu_show_globals(&mut self, show_globals: bool, cx: &mut Context<Self>) {
        if self.env_menu_show_globals != show_globals {
            self.env_menu_show_globals = show_globals;
            cx.notify();
        }
    }

    /// Current variables for the quick viewer, reading the live edited scope so
    /// unsaved edits on the environment page are reflected (ENV-09 / ENV-13).
    pub fn quick_viewer_variables(&self, show_globals: bool, cx: &App) -> Vec<VariableData> {
        if show_globals {
            if self.viewing_global {
                self.current_env_variables(cx)
            } else {
                self.globals.clone()
            }
        } else if self.viewing_global {
            self.environments
                .iter()
                .find(|e| e.id == self.active_environment)
                .map(|e| e.variables.clone())
                .unwrap_or_default()
        } else {
            self.current_env_variables(cx)
        }
    }

    pub fn add_collection(&mut self, cx: &mut Context<Self>) {
        let id = new_id("col");
        self.collections.push(CollectionData {
            id,
            name: "新建集合".into(),
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: Vec::new(),
            requests: Vec::new(),
            ..Default::default()
        });
        self.collapsed_collections.clear();
        self.persist(cx);
        cx.notify();
    }

    pub fn delete_collection(&mut self, id: &str, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(collection) = self.collections.iter().find(|c| c.id == id) else {
            return;
        };
        let name = collection.name.clone();
        let requests = collection.requests.len();
        let folders = collection.folders.len();
        let message = if requests + folders == 0 {
            format!("将把集合「{name}」移入回收站，可从回收站恢复。")
        } else {
            format!(
                "将把集合「{name}」及其 {requests} 个请求、{folders} 个文件夹移入回收站，可从回收站恢复。"
            )
        };
        self.open_confirm(
            ConfirmAction::DeleteCollection(id.to_string()),
            "删除集合？",
            message,
            "移入回收站",
            cx,
        );
    }

    fn delete_collection_now(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self.collections.iter().position(|c| c.id == id) else {
            return;
        };
        let removed_ids: Vec<String> = self.collections[pos]
            .requests
            .iter()
            .map(|r| r.id.clone())
            .collect();
        let removed_folder_ids: Vec<String> = self.collections[pos]
            .folders
            .iter()
            .map(|f| f.id.clone())
            .collect();
        let was_active = self
            .active_request
            .as_ref()
            .is_some_and(|a| removed_ids.contains(a));
        if was_active {
            self.sync_active_request_from_editor(cx);
        }
        // COL-12: soft-delete — keep the full collection snapshot in the recycle bin.
        let trashed = {
            let collection = self.collections[pos].clone();
            TrashEntry {
                id: new_id("trash"),
                kind: TrashKind::Collection,
                name: collection.name.clone(),
                origin: String::new(),
                deleted_at: now_display(),
                collection_id: collection.id.clone(),
                collection: Some(collection),
                folders: Vec::new(),
                requests: Vec::new(),
            }
        };
        self.push_trash(trashed);
        let old_active_idx = self
            .open_tabs
            .iter()
            .position(|t| Some(t) == self.active_request.as_ref());
        self.collections.remove(pos);
        self.collapsed_collections.retain(|c| c != id);
        self.collapsed_folders
            .retain(|f| !removed_folder_ids.contains(f));
        if self.script_target.as_ref().is_some_and(|t| match t {
            ScriptTarget::Collection(tid) => tid == id,
            ScriptTarget::Folder(fid) => removed_folder_ids.contains(fid),
        }) {
            self.show_collection_scripts = false;
            self.script_target = None;
        }
        match &self.rename_target {
            Some(RenameTarget::Collection(t)) if t == id => self.rename_target = None,
            Some(RenameTarget::Request(t)) if removed_ids.contains(t) => self.rename_target = None,
            _ => {}
        }
        self.open_tabs
            .retain(|t| request_in(&self.collections, t).is_some());
        if was_active {
            let next = old_active_idx
                .and_then(|idx| next_tab_index(self.open_tabs.len(), idx))
                .map(|idx| self.open_tabs[idx].clone());
            match next {
                Some(next_id) => {
                    let req = request_in(&self.collections, &next_id).cloned();
                    self.active_request = Some(next_id);
                    if let Some(req) = req {
                        self.load_request_into_editor(&req, window, cx);
                    }
                }
                None => {
                    self.active_request = None;
                    self.dirty = false;
                }
            }
        }
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_collection(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.collapsed_collections.iter().position(|c| c == id) {
            self.collapsed_collections.remove(pos);
        } else {
            self.collapsed_collections.push(id.to_string());
        }
        self.persist_layout();
        cx.notify();
    }

    pub fn toggle_folder(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.collapsed_folders.iter().position(|f| f == id) {
            self.collapsed_folders.remove(pos);
        } else {
            self.collapsed_folders.push(id.to_string());
        }
        self.persist_layout();
        cx.notify();
    }

    /// Switch the workspace sidebar tab and persist the layout (COL-11).
    pub fn set_sidebar_tab(&mut self, tab: SidebarTab, cx: &mut Context<Self>) {
        if self.sidebar_tab != tab {
            self.sidebar_tab = tab;
            self.persist_layout();
        }
        cx.notify();
    }

    fn load_script_modal(
        &mut self,
        target: ScriptTarget,
        pre: String,
        test: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.collection_pre_script_input
            .update(cx, |s, cx| s.set_value(pre, window, cx));
        self.collection_test_script_input
            .update(cx, |s, cx| s.set_value(test, window, cx));
        self.script_target = Some(target);
        self.show_collection_scripts = true;
        self.show_snippets = false;
        cx.notify();
    }

    /// Open the collection configuration modal on the Scripts tab (COL-06).
    pub fn open_collection_scripts(
        &mut self,
        collection_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_collection_config(
            collection_id,
            CollectionModalTab::Scripts,
            window,
            cx,
        );
    }

    /// Open the collection configuration modal on a specific tab (COL-06).
    pub fn open_collection_config(
        &mut self,
        collection_id: &str,
        tab: CollectionModalTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(col) = self
            .collections
            .iter()
            .find(|c| c.id == collection_id)
            .cloned()
        else {
            return;
        };
        let target = ScriptTarget::Collection(collection_id.to_string());
        self.collection_modal_tab = tab;
        self.load_script_modal(
            target,
            col.pre_request_script.clone(),
            col.test_script.clone(),
            window,
            cx,
        );
        self.collection_description_input
            .update(cx, |s, cx| s.set_value(col.description.clone(), window, cx));
        let collection_auth = concrete_auth(&col.auth);
        self.collection_auth_kind = AuthKind::from_id(&collection_auth.kind);
        if self.collection_auth_kind == AuthKind::Inherit {
            self.collection_auth_kind = AuthKind::None;
        }
        self.collection_auth_location = AuthLocation::from_id(&collection_auth.api_key_in);
        self.collection_auth_token_input
            .update(cx, |s, cx| s.set_value(collection_auth.token.clone(), window, cx));
        self.collection_auth_user_input
            .update(cx, |s, cx| s.set_value(collection_auth.username.clone(), window, cx));
        self.collection_auth_pass_input
            .update(cx, |s, cx| s.set_value(collection_auth.password.clone(), window, cx));
        self.collection_auth_key_name_input.update(cx, |s, cx| {
            s.set_value(collection_auth.api_key_name.clone(), window, cx)
        });
        self.collection_auth_key_value_input.update(cx, |s, cx| {
            s.set_value(collection_auth.api_key_value.clone(), window, cx)
        });
        self.collection_oauth_token_url_input.update(cx, |s, cx| {
            s.set_value(collection_auth.oauth_token_url.clone(), window, cx)
        });
        self.collection_oauth_client_id_input.update(cx, |s, cx| {
            s.set_value(collection_auth.oauth_client_id.clone(), window, cx)
        });
        self.collection_oauth_client_secret_input.update(cx, |s, cx| {
            s.set_value(collection_auth.oauth_client_secret.clone(), window, cx)
        });
        self.collection_oauth_scope_input.update(cx, |s, cx| {
            s.set_value(collection_auth.oauth_scope.clone(), window, cx)
        });
        self.collection_oauth_access_token = collection_auth.oauth_access_token.clone();
        self.collection_oauth_refresh_token = collection_auth.oauth_refresh_token.clone();
        self.collection_oauth_expires_at_ms = collection_auth.oauth_expires_at_ms;
        self.oauth_feedback = None;
        self.rebuild_collection_var_rows(&col.variables, window, cx);
    }

    /// Open the folder-level config modal (scripts + description) for `folder_id`.
    pub fn open_folder_scripts(
        &mut self,
        folder_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = self
            .collections
            .iter()
            .flat_map(|c| c.folders.iter())
            .find(|f| f.id == folder_id)
            .map(|f| {
                (
                    f.pre_request_script.clone(),
                    f.test_script.clone(),
                    f.description.clone(),
                )
            });
        let Some((pre, test, description)) = found else {
            return;
        };
        self.collection_modal_tab = CollectionModalTab::Scripts;
        let target = ScriptTarget::Folder(folder_id.to_string());
        self.load_script_modal(target, pre, test, window, cx);
        self.collection_description_input
            .update(cx, |s, cx| s.set_value(description, window, cx));
    }

    pub fn close_collection_scripts(&mut self, cx: &mut Context<Self>) {
        self.show_collection_scripts = false;
        self.script_target = None;
        self.collection_var_rows.clear();
        self._collection_var_subscriptions.clear();
        cx.notify();
    }

    pub fn set_collection_modal_tab(&mut self, tab: CollectionModalTab, cx: &mut Context<Self>) {
        if matches!(self.script_target, Some(ScriptTarget::Folder(_)))
            && !matches!(
                tab,
                CollectionModalTab::Scripts | CollectionModalTab::Description
            )
        {
            return;
        }
        self.collection_modal_tab = tab;
        cx.notify();
    }

    /// MOCK-04: open the aggregated collection documentation preview modal.
    pub fn open_collection_docs(&mut self, collection_id: &str, cx: &mut Context<Self>) {
        if !self.collections.iter().any(|c| c.id == collection_id) {
            return;
        }
        self.context_menu = None;
        self.response_field_menu = None;
        self.show_collection_scripts = false;
        self.script_target = None;
        self.show_examples = false;
        self.selected_example = None;
        self.show_curl_import = false;
        self.show_bundle_export = false;
        self.pending_bundle = None;
        self.show_tab_menu = false;
        self.show_env_menu = false;
        self.show_env_batch = false;
        self.var_completion = None;
        self.show_request_preview = false;
        self.request_preview = None;
        self.show_response_view = false;
        self.show_snapshots = false;
        self.show_compare = false;
        self.show_trash = false;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_merge_wizard = false;
        self.pending_remote_sync = None;
        self.show_find_replace = false;
        self.show_search = false;
        self.confirm_dialog = None;
        self.docs_collection_id = Some(collection_id.to_string());
        self.docs_feedback = None;
        self.show_collection_docs = true;
        cx.notify();
    }

    pub fn close_collection_docs(&mut self, cx: &mut Context<Self>) {
        self.show_collection_docs = false;
        self.docs_collection_id = None;
        self.docs_feedback = None;
        cx.notify();
    }

    fn docs_target_collection(&self) -> Option<&CollectionData> {
        let id = self.docs_collection_id.as_deref()?;
        self.collections.iter().find(|c| c.id == id)
    }

    pub fn copy_collection_docs_markdown(&mut self, cx: &mut Context<Self>) {
        let Some(markdown) = self
            .docs_target_collection()
            .map(crate::docs::build_collection_doc_markdown)
        else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(markdown));
        self.docs_feedback = Some((true, "已复制集合文档 Markdown 到剪贴板".into()));
        self.push_toast(ToastTone::Success, "已复制集合文档 Markdown", cx);
        cx.notify();
    }

    fn export_collection_docs_as(
        &mut self,
        html: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(collection) = self.docs_target_collection().cloned() else {
            return;
        };
        let content = if html {
            crate::docs::build_collection_doc_html(&collection)
        } else {
            crate::docs::build_collection_doc_markdown(&collection)
        };
        let stem = sanitize_file_stem(&collection.name, "apilogue-collection");
        let default_name = format!("{stem}-docs.{}", if html { "html" } else { "md" });
        let label = if html { "HTML" } else { "Markdown" };
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some(default_name.as_str()));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, content.as_bytes()) {
                        Ok(_) => {
                            this.docs_feedback = Some((
                                true,
                                format!("已导出 {label} 文档到 {}", path.display()),
                            ));
                            this.push_toast(
                                ToastTone::Success,
                                format!("集合文档 {label} 已导出"),
                                cx,
                            );
                        }
                        Err(err) => {
                            let message = format!("导出集合文档 {label} 失败：{err}");
                            this.docs_feedback = Some((false, message));
                            this.push_toast(ToastTone::Error, "导出集合文档失败", cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn export_collection_docs_markdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.export_collection_docs_as(false, window, cx);
    }

    pub fn export_collection_docs_html(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_collection_docs_as(true, window, cx);
    }

    pub fn set_collection_auth_kind(&mut self, kind: AuthKind, cx: &mut Context<Self>) {
        if kind == AuthKind::Inherit {
            return;
        }
        self.collection_auth_kind = kind;
        self.oauth_feedback = None;
        cx.notify();
    }

    /// SEC-06: fetch a token for the collection-level OAuth2 config in the
    /// collection configuration modal.
    pub fn fetch_collection_oauth_token(&mut self, cx: &mut Context<Self>) {
        let mut auth = AuthData {
            kind: AuthKind::OAuth2.id().to_string(),
            oauth_token_url: self
                .collection_oauth_token_url_input
                .read(cx)
                .value()
                .to_string(),
            oauth_client_id: self
                .collection_oauth_client_id_input
                .read(cx)
                .value()
                .to_string(),
            oauth_client_secret: self
                .collection_oauth_client_secret_input
                .read(cx)
                .value()
                .to_string(),
            oauth_scope: self.collection_oauth_scope_input.read(cx).value().to_string(),
            oauth_access_token: self.collection_oauth_access_token.clone(),
            oauth_refresh_token: self.collection_oauth_refresh_token.clone(),
            oauth_expires_at_ms: self.collection_oauth_expires_at_ms,
            ..AuthData::default()
        };
        let vars = self.variable_map_for(self.collected_target_collection().as_deref(), cx);
        let now_ms = now_unix_ms() as u64;
        match fetch_oauth_token_for(&mut auth, &vars, now_ms) {
            Ok(()) => {
                self.collection_oauth_access_token = auth.oauth_access_token.clone();
                self.collection_oauth_refresh_token = auth.oauth_refresh_token.clone();
                self.collection_oauth_expires_at_ms = auth.oauth_expires_at_ms;
                self.oauth_feedback = Some((
                    true,
                    oauth_token_status_text(&self.collection_oauth_access_token, self.collection_oauth_expires_at_ms),
                ));
                if let Some(col) = self.collected_target_collection().and_then(|cid| {
                    self.collections.iter_mut().find(|c| c.id == cid)
                }) {
                    col.auth.oauth_access_token = auth.oauth_access_token;
                    col.auth.oauth_refresh_token = auth.oauth_refresh_token;
                    col.auth.oauth_expires_at_ms = auth.oauth_expires_at_ms;
                }
                self.push_toast(ToastTone::Success, "已获取 OAuth2 令牌", cx);
            }
            Err(err) => {
                self.oauth_feedback = Some((false, format!("获取 OAuth2 令牌失败：{err}")));
                self.push_toast(ToastTone::Error, "获取 OAuth2 令牌失败", cx);
            }
        }
        cx.notify();
    }

    /// SEC-06: clear the cached OAuth2 tokens for the collection config.
    pub fn clear_collection_oauth_token(&mut self, cx: &mut Context<Self>) {
        self.collection_oauth_access_token.clear();
        self.collection_oauth_refresh_token.clear();
        self.collection_oauth_expires_at_ms = 0;
        if let Some(col) = self.collected_target_collection().and_then(|cid| {
            self.collections.iter_mut().find(|c| c.id == cid)
        }) {
            col.auth.oauth_access_token.clear();
            col.auth.oauth_refresh_token.clear();
            col.auth.oauth_expires_at_ms = 0;
        }
        self.oauth_feedback = Some((true, "已清除缓存的 OAuth2 访问令牌与刷新令牌".into()));
        self.push_toast(ToastTone::Info, "已清除 OAuth2 令牌缓存", cx);
        cx.notify();
    }

    /// Collection id targeted by the open collection config modal.
    fn collected_target_collection(&self) -> Option<String> {
        match &self.script_target {
            Some(ScriptTarget::Collection(id)) => Some(id.clone()),
            _ => None,
        }
    }

    pub fn set_collection_auth_location(
        &mut self,
        location: AuthLocation,
        cx: &mut Context<Self>,
    ) {
        self.collection_auth_location = location;
        cx.notify();
    }

    /// Rebuild the editable collection variable rows for `vars`.
    fn rebuild_collection_var_rows(
        &mut self,
        vars: &[VariableData],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.collection_var_rows.clear();
        self._collection_var_subscriptions.clear();
        for v in vars {
            self.push_collection_var_row(v.clone(), window, cx);
        }
        cx.notify();
    }

    fn push_collection_var_row(
        &mut self,
        v: VariableData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = cx.new(|cx| InputState::new(window, cx).default_value(v.key));
        let value = cx.new(|cx| InputState::new(window, cx).default_value(v.value));
        let desc = cx.new(|cx| InputState::new(window, cx).default_value(v.description));
        for input in [&key, &value, &desc] {
            let sub = cx.subscribe_in(
                input,
                window,
                |_this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                },
            );
            self._collection_var_subscriptions.push(sub);
        }
        self.collection_var_rows.push(EnvVarRow {
            enabled: v.enabled,
            secret: v.secret,
            key,
            value,
            desc,
        });
    }

    pub fn add_collection_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let v = var("", "", "", false, true);
        self.push_collection_var_row(v, window, cx);
        cx.notify();
    }

    pub fn delete_collection_variable(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.collection_var_rows.len() {
            self.collection_var_rows.remove(index);
            cx.notify();
        }
    }

    pub fn toggle_collection_variable_enabled(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.collection_var_rows.get_mut(index) {
            row.enabled = !row.enabled;
            cx.notify();
        }
    }

    pub fn toggle_collection_variable_secret(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.collection_var_rows.get_mut(index) {
            row.secret = !row.secret;
            cx.notify();
        }
    }

    /// Snapshot of the editable collection variable rows in the config modal.
    pub fn current_collection_variables(&self, cx: &App) -> Vec<VariableData> {
        self.collection_var_rows
            .iter()
            .map(|row| VariableData {
                key: row.key.read(cx).value().to_string(),
                value: row.value.read(cx).value().to_string(),
                description: row.desc.read(cx).value().to_string(),
                secret: row.secret,
                enabled: row.enabled,
            })
            .collect()
    }

    pub fn save_collection_scripts(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.script_target.clone() else {
            self.close_collection_scripts(cx);
            return;
        };
        let pre = self.collection_pre_script_input.read(cx).value().to_string();
        let test = self.collection_test_script_input.read(cx).value().to_string();
        match target {
            ScriptTarget::Collection(cid) => {
                let description = self
                    .collection_description_input
                    .read(cx)
                    .value()
                    .to_string();
                let auth = AuthData {
                    kind: self.collection_auth_kind.id().to_string(),
                    token: self.collection_auth_token_input.read(cx).value().to_string(),
                    username: self.collection_auth_user_input.read(cx).value().to_string(),
                    password: self.collection_auth_pass_input.read(cx).value().to_string(),
                    api_key_name: self
                        .collection_auth_key_name_input
                        .read(cx)
                        .value()
                        .to_string(),
                    api_key_value: self
                        .collection_auth_key_value_input
                        .read(cx)
                        .value()
                        .to_string(),
                    api_key_in: self.collection_auth_location.id().to_string(),
                    oauth_token_url: self
                        .collection_oauth_token_url_input
                        .read(cx)
                        .value()
                        .to_string(),
                    oauth_client_id: self
                        .collection_oauth_client_id_input
                        .read(cx)
                        .value()
                        .to_string(),
                    oauth_client_secret: self
                        .collection_oauth_client_secret_input
                        .read(cx)
                        .value()
                        .to_string(),
                    oauth_scope: self
                        .collection_oauth_scope_input
                        .read(cx)
                        .value()
                        .to_string(),
                    oauth_access_token: self.collection_oauth_access_token.clone(),
                    oauth_refresh_token: self.collection_oauth_refresh_token.clone(),
                    oauth_expires_at_ms: self.collection_oauth_expires_at_ms,
                };
                let variables = self.current_collection_variables(cx);
                if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                    col.pre_request_script = pre;
                    col.test_script = test;
                    col.description = description;
                    col.auth = auth;
                    col.variables = variables;
                }
            }
            ScriptTarget::Folder(fid) => {
                let description = self
                    .collection_description_input
                    .read(cx)
                    .value()
                    .to_string();
                'outer: for col in &mut self.collections {
                    if let Some(folder) = col.folders.iter_mut().find(|f| f.id == fid) {
                        folder.pre_request_script = pre;
                        folder.test_script = test;
                        folder.description = description;
                        break 'outer;
                    }
                }
            }
        }
        self.show_collection_scripts = false;
        self.script_target = None;
        self.collection_var_rows.clear();
        self._collection_var_subscriptions.clear();
        self.persist(cx);
        cx.notify();
    }

    /// Title of the script modal target (`集合` or `集合 / 文件夹`).
    pub fn script_target_title(&self) -> String {
        match &self.script_target {
            Some(ScriptTarget::Collection(cid)) => self
                .collections
                .iter()
                .find(|c| &c.id == cid)
                .map(|c| c.name.clone())
                .unwrap_or_default(),
            Some(ScriptTarget::Folder(fid)) => {
                for col in &self.collections {
                    if let Some(folder) = col.folders.iter().find(|f| &f.id == fid) {
                        return format!("{} / {}", col.name, folder.name);
                    }
                }
                String::new()
            }
            None => String::new(),
        }
    }

    /// Collection + folder-level scripts inherited by the active request
    /// (collection -> outermost folder -> ... -> innermost folder).
    fn active_inherited_scripts(&self) -> (String, String) {
        let Some(rid) = self.active_request.as_deref() else {
            return (String::new(), String::new());
        };
        for col in &self.collections {
            if let Some(req) = col.requests.iter().find(|r| r.id == rid) {
                return inherited_scripts_for_request(col, req);
            }
        }
        (String::new(), String::new())
    }

    /// Create an empty folder under `collection_id` (optionally nested in `parent_id`).
    pub fn add_folder(
        &mut self,
        collection_id: &str,
        parent_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let id = new_id("fld");
        let Some(col) = self.collections.iter_mut().find(|c| c.id == collection_id) else {
            return;
        };
        let mut name = "新建文件夹".to_string();
        let mut n = 2;
        while col.folders.iter().any(|f| f.name == name) {
            name = format!("新建文件夹 {n}");
            n += 1;
        }
        col.folders.push(FolderData {
            id,
            name,
            description: String::new(),
            parent_id: parent_id.map(str::to_string),
            pre_request_script: String::new(),
            test_script: String::new(),
            favorite: false,
        });
        self.collapsed_collections.retain(|c| c != collection_id);
        if let Some(pid) = parent_id {
            self.collapsed_folders.retain(|f| f != pid);
        }
        self.persist(cx);
        cx.notify();
    }

    /// Delete a folder, its nested folders and every request inside them.
    pub fn delete_folder(&mut self, folder_id: &str, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, collection_name)) = self.collections.iter().find_map(|c| {
            c.folders
                .iter()
                .find(|f| f.id == folder_id)
                .map(|f| (f.name.clone(), c.name.clone()))
        }) else {
            return;
        };
        self.open_confirm(
            ConfirmAction::DeleteFolder(folder_id.to_string()),
            "删除文件夹？",
            format!(
                "将把「{collection_name} / {name}」及其内部所有子文件夹与请求移入回收站，可从回收站恢复。"
            ),
            "移入回收站",
            cx,
        );
    }

    fn delete_folder_now(&mut self, folder_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ci) = self
            .collections
            .iter()
            .position(|c| c.folders.iter().any(|f| f.id == folder_id))
        else {
            return;
        };
        let mut folder_ids = vec![folder_id.to_string()];
        let mut idx = 0;
        while idx < folder_ids.len() {
            let current = folder_ids[idx].clone();
            for folder in &self.collections[ci].folders {
                if folder.parent_id.as_deref() == Some(current.as_str()) {
                    folder_ids.push(folder.id.clone());
                }
            }
            idx += 1;
        }
        let removed_requests: Vec<String> = self.collections[ci]
            .requests
            .iter()
            .filter(|r| {
                r.folder_id
                    .as_deref()
                    .is_some_and(|fid| folder_ids.iter().any(|id| id == fid))
            })
            .map(|r| r.id.clone())
            .collect();
        let was_active = self
            .active_request
            .as_ref()
            .is_some_and(|a| removed_requests.contains(a));
        if was_active {
            self.sync_active_request_from_editor(cx);
        }
        let old_active_idx = self
            .open_tabs
            .iter()
            .position(|t| Some(t) == self.active_request.as_ref());
        // COL-12: soft-delete — keep the folder subtree + its requests for restore.
        let trashed = {
            let collection = &self.collections[ci];
            let root = collection
                .folders
                .iter()
                .find(|f| f.id == folder_id)
                .cloned();
            root.map(|root| {
                let parent_path = folder_path_names(&collection.folders, root.parent_id.as_deref());
                let origin = if parent_path.is_empty() {
                    collection.name.clone()
                } else {
                    format!("{} / {}", collection.name, parent_path.join(" / "))
                };
                let folders: Vec<FolderData> = folder_ids
                    .iter()
                    .filter_map(|fid| collection.folders.iter().find(|f| &f.id == fid).cloned())
                    .collect();
                let requests: Vec<RequestData> = collection
                    .requests
                    .iter()
                    .filter(|r| removed_requests.contains(&r.id))
                    .cloned()
                    .collect();
                TrashEntry {
                    id: new_id("trash"),
                    kind: TrashKind::Folder,
                    name: root.name.clone(),
                    origin,
                    deleted_at: now_display(),
                    collection_id: collection.id.clone(),
                    collection: None,
                    folders,
                    requests,
                }
            })
        };
        if let Some(entry) = trashed {
            self.push_trash(entry);
        }
        self.collections[ci]
            .folders
            .retain(|f| !folder_ids.contains(&f.id));
        self.collections[ci]
            .requests
            .retain(|r| !removed_requests.contains(&r.id));
        self.collapsed_folders.retain(|f| !folder_ids.contains(f));
        self.open_tabs.retain(|t| !removed_requests.contains(t));
        match &self.rename_target {
            Some(RenameTarget::Folder(id)) if folder_ids.contains(id) => self.rename_target = None,
            Some(RenameTarget::Request(id)) if removed_requests.contains(id) => {
                self.rename_target = None
            }
            _ => {}
        }
        if self.script_target.as_ref().is_some_and(|t| match t {
            ScriptTarget::Folder(id) => folder_ids.contains(id),
            _ => false,
        }) {
            self.show_collection_scripts = false;
            self.script_target = None;
        }
        if was_active {
            let next = old_active_idx
                .and_then(|i| next_tab_index(self.open_tabs.len(), i))
                .map(|i| self.open_tabs[i].clone());
            match next {
                Some(next_id) => {
                    let req = request_in(&self.collections, &next_id).cloned();
                    self.active_request = Some(next_id);
                    if let Some(req) = req {
                        self.load_request_into_editor(&req, window, cx);
                    }
                }
                None => {
                    self.active_request = None;
                    self.dirty = false;
                }
            }
        }
        self.persist(cx);
        cx.notify();
    }

    pub fn open_context_menu(
        &mut self,
        target: ContextMenuTarget,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.show_response_view = false;
        self.response_field_menu = None;
        let x = crate::scale::to_logical(x);
        let y = crate::scale::to_logical(y);
        self.context_menu = Some(ContextMenuState { target, x, y });
        cx.notify();
    }

    pub fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    /// Copy a saved request as cURL from the context menu (opens it first).
    pub fn copy_request_curl(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_request(id.to_string(), window, cx);
        self.copy_curl(cx);
    }

    /// Move a request into a target collection / folder, optionally before a
    /// sibling request (drag & drop reorder, COL-04).
    pub fn move_request_to(
        &mut self,
        request_id: &str,
        target_collection_id: &str,
        target_folder_id: Option<&str>,
        before_request_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some((src_ci, src_ri)) = self.collections.iter().enumerate().find_map(|(ci, c)| {
            c.requests
                .iter()
                .position(|r| r.id == request_id)
                .map(|ri| (ci, ri))
        }) else {
            return;
        };
        let Some(dst_ci) = self
            .collections
            .iter()
            .position(|c| c.id == target_collection_id)
        else {
            return;
        };
        let folder_id = target_folder_id
            .map(str::to_string)
            .filter(|fid| self.collections[dst_ci].folders.iter().any(|f| &f.id == fid));
        let mut req = self.collections[src_ci].requests.remove(src_ri);
        req.folder_id = folder_id.clone();
        let insert_at = before_request_id
            .and_then(|before| {
                self.collections[dst_ci]
                    .requests
                    .iter()
                    .position(|r| r.id == before)
            })
            .unwrap_or(self.collections[dst_ci].requests.len());
        self.collections[dst_ci]
            .requests
            .insert(insert_at, req);
        self.collapsed_collections
            .retain(|c| c != target_collection_id);
        if let Some(fid) = &folder_id {
            self.collapsed_folders.retain(|f| f != fid);
        }
        self.rename_target = None;
        self.persist(cx);
        cx.notify();
    }

    /// Move a folder (with its nested folders and requests) into a target
    /// collection and optional parent folder (drag & drop, COL-04). Moving a
    /// folder into itself or one of its descendants is ignored.
    pub fn move_folder_to(
        &mut self,
        folder_id: &str,
        target_collection_id: &str,
        new_parent_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(src_ci) = self
            .collections
            .iter()
            .position(|c| c.folders.iter().any(|f| f.id == folder_id))
        else {
            return;
        };
        let Some(dst_ci) = self
            .collections
            .iter()
            .position(|c| c.id == target_collection_id)
        else {
            return;
        };
        let mut moved_ids = vec![folder_id.to_string()];
        let mut idx = 0;
        while idx < moved_ids.len() {
            let current = moved_ids[idx].clone();
            for folder in &self.collections[src_ci].folders {
                if folder.parent_id.as_deref() == Some(current.as_str()) {
                    moved_ids.push(folder.id.clone());
                }
            }
            idx += 1;
        }
        let parent = match new_parent_id {
            Some(p) if moved_ids.iter().any(|m| m == p) => return,
            Some(p)
                if self.collections[dst_ci]
                    .folders
                    .iter()
                    .any(|f| f.id == p) =>
            {
                Some(p.to_string())
            }
            _ => None,
        };

        let mut moved_folders = Vec::new();
        let mut remaining_folders = Vec::new();
        for folder in self.collections[src_ci].folders.drain(..) {
            if moved_ids.contains(&folder.id) {
                moved_folders.push(folder);
            } else {
                remaining_folders.push(folder);
            }
        }
        self.collections[src_ci].folders = remaining_folders;
        let mut moved_requests = Vec::new();
        let mut remaining_requests = Vec::new();
        for req in self.collections[src_ci].requests.drain(..) {
            let in_moved = req
                .folder_id
                .as_deref()
                .is_some_and(|fid| moved_ids.iter().any(|m| m == fid));
            if in_moved {
                moved_requests.push(req);
            } else {
                remaining_requests.push(req);
            }
        }
        self.collections[src_ci].requests = remaining_requests;

        if let Some(root) = moved_folders.iter_mut().find(|f| f.id == folder_id) {
            root.parent_id = parent.clone();
        }
        self.collections[dst_ci].folders.extend(moved_folders);
        self.collections[dst_ci].requests.extend(moved_requests);
        self.collapsed_collections
            .retain(|c| c != target_collection_id);
        if let Some(pid) = &parent {
            self.collapsed_folders.retain(|f| f != pid);
        }
        self.rename_target = None;
        self.persist(cx);
        cx.notify();
    }

    fn add_request_with_folder(
        &mut self,
        collection_id: &str,
        folder_id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = new_id("req");
        let Some(col) = self.collections.iter_mut().find(|c| c.id == collection_id) else {
            return;
        };
        if let Some(fid) = &folder_id {
            if !col.folders.iter().any(|f| &f.id == fid) {
                return;
            }
        }
        col.requests.push(RequestData {
            id: id.clone(),
            name: "新建请求".into(),
            folder_id: folder_id.clone(),
            description: String::new(),
            method: "GET".into(),
            url: "{{base_url}}".into(),
            path_vars: Vec::new(),
            headers_text: "Accept: application/json".into(),
            body_text: String::new(),
            body_mode: "none".into(),
            form_fields: Vec::new(),
            binary_path: String::new(),
            pre_request_script: String::new(),
            test_script: String::new(),
            // New requests inherit the collection-level auth by default (COL-06).
            auth: AuthData {
                kind: "inherit".into(),
                ..AuthData::default()
            },
            timeout_ms: 30_000,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: String::new(),
            http_version: "auto".into(),
            favorite: false,
            examples: Vec::new(),
        });
        self.collapsed_collections.retain(|c| c != collection_id);
        if let Some(fid) = &folder_id {
            self.collapsed_folders.retain(|f| f != fid);
        }
        self.open_request(id, window, cx);
    }

    pub fn add_request(&mut self, collection_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.add_request_with_folder(collection_id, None, window, cx);
    }

    pub fn add_request_in_folder(
        &mut self,
        collection_id: &str,
        folder_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_request_with_folder(collection_id, Some(folder_id.to_string()), window, cx);
    }

    pub fn add_request_in_active_collection(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut target: Option<(String, Option<String>)> = self
            .active_request
            .as_deref()
            .and_then(|id| {
                self.collections.iter().find_map(|c| {
                    c.requests
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| (c.id.clone(), r.folder_id.clone()))
                })
            })
            .or_else(|| {
                self.collections
                    .first()
                    .map(|c| (c.id.clone(), None))
            });
        if target.is_none() {
            self.add_collection(cx);
            target = self
                .collections
                .last()
                .map(|c| (c.id.clone(), None));
        }
        if let Some((cid, folder)) = target {
            self.add_request_with_folder(&cid, folder, window, cx);
        }
    }

    pub fn delete_request(&mut self, id: &str, _window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, collection_name)) = self.collections.iter().find_map(|c| {
            c.requests
                .iter()
                .find(|r| r.id == id)
                .map(|r| (r.name.clone(), c.name.clone()))
        }) else {
            return;
        };
        self.open_confirm(
            ConfirmAction::DeleteRequest(id.to_string()),
            "删除请求？",
            format!("将把「{collection_name} / {name}」移入回收站，可从回收站恢复。"),
            "移入回收站",
            cx,
        );
    }

    fn delete_request_now(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pos) = self
            .collections
            .iter()
            .position(|c| c.requests.iter().any(|r| r.id == id))
        else {
            return;
        };
        let was_active = self.active_request.as_deref() == Some(id);
        if was_active {
            self.persist(cx);
        }
        let ci = self
            .collections
            .iter()
            .position(|c| c.requests.iter().any(|r| r.id == id))
            .unwrap_or(pos);
        let ri = self.collections[ci]
            .requests
            .iter()
            .position(|r| r.id == id)
            .unwrap_or(0);
        // COL-12: soft-delete — keep a request snapshot in the recycle bin.
        let trashed = {
            let collection = &self.collections[ci];
            let req = collection.requests[ri].clone();
            let folder_path = folder_path_names(&collection.folders, req.folder_id.as_deref());
            let origin = if folder_path.is_empty() {
                collection.name.clone()
            } else {
                format!("{} / {}", collection.name, folder_path.join(" / "))
            };
            TrashEntry {
                id: new_id("trash"),
                kind: TrashKind::Request,
                name: req.name.clone(),
                origin,
                deleted_at: now_display(),
                collection_id: collection.id.clone(),
                collection: None,
                folders: Vec::new(),
                requests: vec![req],
            }
        };
        self.push_trash(trashed);
        self.collections[ci].requests.remove(ri);
        let tab_pos = self.open_tabs.iter().position(|t| t == id);
        if let Some(tp) = tab_pos {
            self.open_tabs.remove(tp);
        }
        if self.rename_target == Some(RenameTarget::Request(id.to_string())) {
            self.rename_target = None;
        }
        if was_active {
            let next = tab_pos
                .and_then(|tp| next_tab_index(self.open_tabs.len(), tp))
                .map(|idx| self.open_tabs[idx].clone());
            match next {
                Some(next_id) => {
                    let req = request_in(&self.collections, &next_id).cloned();
                    self.active_request = Some(next_id);
                    if let Some(req) = req {
                        self.load_request_into_editor(&req, window, cx);
                    }
                }
                None => {
                    self.active_request = None;
                    self.dirty = false;
                }
            }
        }
        self.persist(cx);
        cx.notify();
    }

    /// Push a recycle-bin entry (newest first) and cap the list (COL-12).
    fn push_trash(&mut self, entry: TrashEntry) {
        self.trash.insert(0, entry);
        let limit = self.cleanup_policy.normalized().trash_max as usize;
        self.trash.truncate(limit);
    }

    /// Open the recycle bin modal (COL-12).
    pub fn open_trash(&mut self, cx: &mut Context<Self>) {
        self.show_trash = true;
        self.trash_feedback = None;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_response_view = false;
        self.show_tab_menu = false;
        self.context_menu = None;
        cx.notify();
    }

    pub fn close_trash(&mut self, cx: &mut Context<Self>) {
        if self.show_trash {
            self.show_trash = false;
            self.trash_feedback = None;
            cx.notify();
        }
    }

    /// Restore a recycle-bin entry back into the collection tree (COL-12).
    pub fn restore_trash_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.trash.get(index).cloned() else {
            return;
        };
        match restore_trashed_entry_into(&mut self.collections, &entry) {
            Ok(done) => {
                if index < self.trash.len() {
                    self.trash.remove(index);
                }
                if let Some(cid) = &done.collection_id {
                    self.collapsed_collections.retain(|c| c != cid);
                }
                for fid in &done.expand_folders {
                    self.collapsed_folders.retain(|f| f != fid);
                }
                self.trash_feedback = Some((true, done.message));
                self.persist(cx);
            }
            Err(message) => {
                self.trash_feedback = Some((false, message));
            }
        }
        cx.notify();
    }

    /// Ask before permanently removing one recycle-bin entry (UX-11 / COL-12).
    pub fn permanently_delete_trash_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(entry) = self.trash.get(index) else {
            return;
        };
        let entry_id = entry.id.clone();
        let kind = entry.kind.label();
        let name = entry.name.clone();
        self.open_confirm(
            ConfirmAction::PermanentlyDeleteTrash(entry_id),
            "永久删除？",
            format!("将永久删除{kind}「{name}」，此操作无法撤销，也无法从回收站恢复。"),
            "永久删除",
            cx,
        );
    }

    fn permanently_delete_trash_entry_now(&mut self, entry_id: &str, cx: &mut Context<Self>) {
        let Some(index) = self.trash.iter().position(|e| e.id == entry_id) else {
            return;
        };
        let entry = self.trash.remove(index);
        self.trash_feedback = Some((
            true,
            format!("已永久删除{}「{}」", entry.kind.label(), entry.name),
        ));
        self.persist(cx);
        cx.notify();
    }

    /// Ask before permanently clearing the whole recycle bin (UX-11 / COL-12).
    pub fn empty_trash(&mut self, cx: &mut Context<Self>) {
        let count = self.trash.len();
        if count == 0 {
            return;
        }
        self.open_confirm(
            ConfirmAction::EmptyTrash,
            "清空回收站？",
            format!("将永久删除回收站中的 {count} 项内容，此操作无法撤销。"),
            "清空回收站",
            cx,
        );
    }

    fn empty_trash_now(&mut self, cx: &mut Context<Self>) {
        if self.trash.is_empty() {
            return;
        }
        let count = self.trash.len();
        self.trash.clear();
        self.trash_feedback = Some((true, format!("已清空回收站（{count} 项）")));
        self.persist(cx);
        cx.notify();
    }

    /* ----------------------------- cookie jar (REQ-15) ----------------------------- */

    /// Open the Cookie Manager modal.
    pub fn open_cookies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_cookies = true;
        self.cookie_feedback = None;
        self.cookie_edit_index = None;
        self.cookie_filter_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.clear_cookie_form_inputs(window, cx);
        self.show_response_view = false;
        self.show_tab_menu = false;
        self.show_charset_menu = false;
        self.show_snapshots = false;
        self.show_compare = false;
        self.show_trash = false;
        self.show_snippets = false;
        self.show_search = false;
        self.show_find_replace = false;
        self.show_curl_import = false;
        self.show_collection_scripts = false;
        self.show_bundle_export = false;
        self.context_menu = None;
        self.response_field_menu = None;
        cx.notify();
    }

    pub fn close_cookies(&mut self, cx: &mut Context<Self>) {
        if self.show_cookies {
            self.show_cookies = false;
            self.cookie_feedback = None;
            self.cookie_edit_index = None;
            cx.notify();
        }
    }

    /// Toggle automatic capture / sending of cookies (persisted).
    pub fn toggle_cookie_jar(&mut self, cx: &mut Context<Self>) {
        self.cookie_jar_enabled = !self.cookie_jar_enabled;
        self.cookie_feedback = Some((
            true,
            if self.cookie_jar_enabled {
                "已启用自动 Cookie Jar：响应的 Set-Cookie 会自动保存，匹配域名 / 路径 / Secure 的请求会自动携带 Cookie".to_string()
            } else {
                "已停用自动 Cookie Jar：不再自动保存或发送 Cookie，已有 Cookie 仍保留在管理器中".to_string()
            },
        ));
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_cookie_reveal(&mut self, cx: &mut Context<Self>) {
        self.cookie_reveal_values = !self.cookie_reveal_values;
        cx.notify();
    }

    /// Clear the add / edit form inputs.
    fn clear_cookie_form_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [
            &self.cookie_name_input,
            &self.cookie_value_input,
            &self.cookie_domain_input,
            &self.cookie_path_input,
        ] {
            input.update(cx, |state, cx| state.set_value("", window, cx));
        }
    }

    /// Load a stored cookie into the form for editing.
    pub fn edit_cookie(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cookie) = self.cookies.get(index).cloned() else {
            return;
        };
        let domain = if cookie.host_only {
            cookie.domain.clone()
        } else {
            format!(".{}", cookie.domain)
        };
        self.cookie_name_input.update(cx, |state, cx| {
            state.set_value(cookie.name.clone(), window, cx)
        });
        self.cookie_value_input.update(cx, |state, cx| {
            state.set_value(cookie.value.clone(), window, cx)
        });
        self.cookie_domain_input.update(cx, |state, cx| {
            state.set_value(domain.clone(), window, cx)
        });
        self.cookie_path_input.update(cx, |state, cx| {
            state.set_value(cookie.path.clone(), window, cx)
        });
        self.cookie_edit_index = Some(index);
        self.cookie_feedback = None;
        cx.notify();
    }

    pub fn cancel_cookie_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cookie_edit_index = None;
        self.cookie_feedback = None;
        self.clear_cookie_form_inputs(window, cx);
        cx.notify();
    }

    /// Add a session cookie from the form, or save changes when editing.
    pub fn save_cookie_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.cookie_name_input.read(cx).value().trim().to_string();
        let value = self.cookie_value_input.read(cx).value().to_string();
        let raw_domain = self.cookie_domain_input.read(cx).value().to_string();
        let raw_path = self.cookie_path_input.read(cx).value().to_string();

        if name.is_empty() {
            self.cookie_feedback = Some((false, "请输入 Cookie 名称".to_string()));
            cx.notify();
            return;
        }
        if !apilogue_core::is_valid_cookie_name(&name) {
            self.cookie_feedback = Some((
                false,
                "Cookie 名称只能包含可见 ASCII 字符，且不能含空格、分号、逗号、等号等分隔符"
                    .to_string(),
            ));
            cx.notify();
            return;
        }
        if value.chars().any(|c| c.is_control()) {
            self.cookie_feedback = Some((
                false,
                "Cookie 值不能包含换行或其他控制字符".to_string(),
            ));
            cx.notify();
            return;
        }
        let Some((domain, host_only)) = normalize_cookie_domain_input(&raw_domain) else {
            self.cookie_feedback = Some((
                false,
                "请输入有效域名（如 api.example.com；前导点 .example.com 表示匹配子域名）"
                    .to_string(),
            ));
            cx.notify();
            return;
        };
        let Some(path) = normalize_cookie_path_input(&raw_path) else {
            self.cookie_feedback = Some((
                false,
                "Cookie 路径必须以 / 开头，且不能包含空白字符".to_string(),
            ));
            cx.notify();
            return;
        };

        if let Some(index) = self.cookie_edit_index {
            if index >= self.cookies.len() {
                self.cookie_edit_index = None;
                self.cookie_feedback = Some((false, "所选 Cookie 已不存在".to_string()));
                cx.notify();
                return;
            }
            let duplicate_key = self.cookies.iter().enumerate().any(|(i, c)| {
                i != index && c.name == name && c.domain == domain && c.path == path
            });
            if duplicate_key {
                self.cookie_feedback = Some((
                    false,
                    "已存在同名、同域名、同路径的 Cookie，请直接编辑它或更换路径".to_string(),
                ));
                cx.notify();
                return;
            }
            let cookie = &mut self.cookies[index];
            cookie.name = name.clone();
            cookie.value = value;
            cookie.domain = domain;
            cookie.host_only = host_only;
            cookie.path = path;
            self.cookie_feedback = Some((true, format!("已更新 Cookie「{name}」")));
            self.cookie_edit_index = None;
        } else {
            let existing = self
                .cookies
                .iter()
                .position(|c| c.name == name && c.domain == domain && c.path == path);
            if let Some(index) = existing {
                let cookie = &mut self.cookies[index];
                cookie.value = value;
                cookie.host_only = host_only;
                self.cookie_feedback = Some((
                    true,
                    format!("已覆盖现有 Cookie「{name}」（保留其过期时间与属性）"),
                ));
            } else {
                self.cookies.push(CookieData {
                    name: name.clone(),
                    value,
                    domain,
                    host_only,
                    path,
                    expires_at: None,
                    secure: false,
                    http_only: false,
                    same_site: None,
                    created_at: now_unix(),
                });
                while self.cookies.len() > MAX_COOKIES {
                    if let Some((oldest, _)) = self
                        .cookies
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, cookie)| cookie.created_at)
                    {
                        self.cookies.remove(oldest);
                    } else {
                        break;
                    }
                }
                self.cookie_feedback = Some((
                    true,
                    format!(
                        "已添加会话 Cookie「{name}」（关闭应用后失效；带 Expires / Max-Age 的响应 Cookie 会自动持久保存）"
                    ),
                ));
            }
        }
        self.clear_cookie_form_inputs(window, cx);
        self.persist(cx);
        cx.notify();
    }

    pub fn delete_cookie(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index >= self.cookies.len() {
            return;
        }
        let removed = self.cookies.remove(index);
        if self.cookie_edit_index.is_some() {
            self.cookie_edit_index = None;
            self.clear_cookie_form_inputs(window, cx);
        }
        self.cookie_feedback = Some((true, format!("已删除 Cookie「{}」", removed.name)));
        self.persist(cx);
        cx.notify();
    }

    /// Remove session cookies (in-memory only); persistent cookies stay.
    pub fn clear_session_cookies(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.cookies.len();
        self.cookies.retain(|cookie| cookie.expires_at.is_some());
        let removed = before - self.cookies.len();
        if removed == 0 {
            self.cookie_feedback = Some((false, "没有会话 Cookie 可清除".to_string()));
            cx.notify();
            return;
        }
        if self.cookie_edit_index.is_some() {
            self.cookie_edit_index = None;
            self.clear_cookie_form_inputs(window, cx);
        }
        self.cookie_feedback = Some((true, format!("已清除 {removed} 个会话 Cookie")));
        self.push_toast(
            ToastTone::Success,
            format!("已清除 {removed} 个会话 Cookie"),
            cx,
        );
        self.persist(cx);
        cx.notify();
    }

    /// Ask before clearing every cookie in the jar (UX-11).
    pub fn request_clear_cookies(&mut self, cx: &mut Context<Self>) {
        let count = self.cookies.len();
        if count == 0 {
            self.cookie_feedback = Some((false, "Cookie Jar 已是空的".to_string()));
            cx.notify();
            return;
        }
        self.open_confirm(
            ConfirmAction::ClearCookies,
            "清空全部 Cookie？",
            format!("将清空 Cookie Jar 中的 {count} 个 Cookie（含持久 Cookie 与会话 Cookie），此操作无法撤销。"),
            "清空 Cookie",
            cx,
        );
    }

    fn clear_cookies_now(&mut self, cx: &mut Context<Self>) {
        if self.cookies.is_empty() {
            return;
        }
        let count = self.cookies.len();
        self.cookies.clear();
        self.cookie_edit_index = None;
        self.cookie_feedback = Some((true, format!("已清空 {count} 个 Cookie")));
        self.persist(cx);
        cx.notify();
    }

    /// Apply the Cookie Jar returned by a script run (`pm.sendRequest`,
    /// SCR-19) back into app state. Ignored while the automatic jar is off.
    fn apply_script_cookie_jar(&mut self, jar: &[apilogue_core::Cookie]) {
        if !self.cookie_jar_enabled {
            return;
        }
        let cookies = jar_from_script(jar, now_unix());
        if cookies != self.cookies {
            self.cookies = cookies;
        }
    }

    pub fn begin_rename(
        &mut self,
        target: RenameTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = match &target {
            RenameTarget::Collection(id) => self
                .collections
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.name.clone()),
            RenameTarget::Folder(id) => self
                .collections
                .iter()
                .flat_map(|c| c.folders.iter())
                .find(|f| &f.id == id)
                .map(|f| f.name.clone()),
            RenameTarget::Request(id) => request_in(&self.collections, id).map(|r| r.name.clone()),
            RenameTarget::Environment(id) => self
                .environments
                .iter()
                .find(|e| &e.id == id)
                .map(|e| e.name.clone()),
        };
        let Some(name) = current else {
            return;
        };
        self.rename_target = Some(target);
        self.rename_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    pub fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.rename_target.take() else {
            return;
        };
        let name = self.rename_input.read(cx).value().trim().to_string();
        if !name.is_empty() {
            match &target {
                RenameTarget::Collection(id) => {
                    if let Some(col) = self.collections.iter_mut().find(|c| &c.id == id) {
                        col.name = name;
                    }
                }
                RenameTarget::Folder(id) => {
                    'outer: for col in &mut self.collections {
                        if let Some(folder) = col.folders.iter_mut().find(|f| &f.id == id) {
                            folder.name = name;
                            break 'outer;
                        }
                    }
                }
                RenameTarget::Request(id) => {
                    if let Some(req) = request_in_mut(&mut self.collections, id) {
                        req.name = name;
                    }
                }
                RenameTarget::Environment(id) => {
                    if let Some(env) = self.environments.iter_mut().find(|e| &e.id == id) {
                        env.name = name;
                    }
                }
            }
            self.persist(cx);
        }
        cx.notify();
    }

    /// Duplicate a saved request right after the original and open the copy.
    pub fn duplicate_request(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ci) = self
            .collections
            .iter()
            .position(|c| c.requests.iter().any(|r| r.id == id))
        else {
            return;
        };
        let Some(ri) = self.collections[ci]
            .requests
            .iter()
            .position(|r| r.id == id)
        else {
            return;
        };
        let mut copy = self.collections[ci].requests[ri].clone();
        let new_id = new_id("req");
        copy.id = new_id.clone();
        copy.name = format!("{} 副本", copy.name);
        self.collections[ci].requests.insert(ri + 1, copy);
        self.open_request(new_id, window, cx);
    }

    /* ----------------------------- curl import / export ----------------------------- */

    fn curl_request_from_editor(&self, cx: &App) -> apilogue_core::CurlRequest {
        let url_text = self.url_input.read(cx).value().to_string();
        let headers_text = self.headers_input.read(cx).value().to_string();
        let (mut headers, _) = parse_headers_text(&headers_text);
        let mut body = None;
        let mut form_fields: Vec<apilogue_core::CurlFormField> = Vec::new();
        let mut urlencoded_fields: Vec<KeyValue> = Vec::new();
        let mut binary_path: Option<String> = None;
        match self.request_body_kind {
            RequestBodyKind::None => {}
            RequestBodyKind::Raw => {
                let text = self.body_input.read(cx).value().to_string();
                if !text.is_empty() {
                    body = Some(text);
                }
            }
            RequestBodyKind::FormData => {
                for field in self.current_form_fields(cx) {
                    if !field.enabled || field.key.trim().is_empty() {
                        continue;
                    }
                    form_fields.push(apilogue_core::CurlFormField {
                        name: field.key.trim().to_string(),
                        value: field.value,
                        is_file: field.is_file,
                    });
                }
            }
            RequestBodyKind::UrlEncoded => {
                for field in self.current_form_fields(cx) {
                    if !field.enabled || field.key.trim().is_empty() {
                        continue;
                    }
                    urlencoded_fields.push(KeyValue::new(field.key.trim().to_string(), field.value));
                }
            }
            RequestBodyKind::Binary => {
                let path = self.binary_path_input.read(cx).value().trim().to_string();
                if !path.is_empty() {
                    if !header_exists(&headers, "content-type") {
                        headers.push(KeyValue::new(
                            "Content-Type",
                            apilogue_core::guess_content_type(&path).to_string(),
                        ));
                    }
                    binary_path = Some(path);
                }
            }
        }
        let mut url = url_text;
        let mut basic_auth = None;
        let auth = self.effective_editor_auth(cx);
        let auth_location = AuthLocation::from_id(&auth.api_key_in);
        match AuthKind::from_id(&auth.kind) {
            AuthKind::None | AuthKind::Inherit => {}
            AuthKind::Bearer | AuthKind::OAuth2 => {
                let token = auth_applied_token(&auth).trim().to_string();
                if !token.is_empty() && !header_exists(&headers, "authorization") {
                    headers.push(KeyValue::new("Authorization", format!("Bearer {token}")));
                }
            }
            AuthKind::Basic => {
                if !auth.username.is_empty() || !auth.password.is_empty() {
                    basic_auth = Some((auth.username.clone(), auth.password.clone()));
                }
            }
            AuthKind::ApiKey => {
                let name = auth.api_key_name.trim().to_string();
                if !name.is_empty() && !auth.api_key_value.is_empty() {
                    match auth_location {
                        AuthLocation::Header => {
                            if !header_exists(&headers, &name) {
                                headers.push(KeyValue::new(name, auth.api_key_value.clone()));
                            }
                        }
                        AuthLocation::Query => {
                            let mut params = parse_query(&url);
                            params.push(KeyValue::new(name, auth.api_key_value.clone()));
                            url = build_url_with_query(&url, &params);
                        }
                    }
                }
            }
        }
        let timeout_ms = self.timeout_setting(cx).0;
        apilogue_core::CurlRequest {
            method: self.method.as_str().to_string(),
            url,
            headers,
            body,
            form_fields,
            urlencoded_fields,
            binary_path,
            basic_auth,
            follow_redirects: self.follow_redirects,
            timeout_ms: if timeout_ms == 30_000 {
                None
            } else {
                Some(timeout_ms)
            },
        }
    }

    /// Build a cURL command for the current editor request and copy it.
    pub fn copy_curl(&mut self, cx: &mut Context<Self>) {
        let request = self.curl_request_from_editor(cx);
        let has_credentials = curl_request_contains_credentials(&request);
        let command = apilogue_core::export_curl(&request);
        cx.write_to_clipboard(ClipboardItem::new_string(command));
        self.curl_copied = true;
        if has_credentials {
            self.push_toast(
                ToastTone::Info,
                "已复制 cURL 命令（含凭据，请注意分享安全）",
                cx,
            );
        } else {
            self.push_toast(ToastTone::Success, "已复制 cURL 命令", cx);
        }
        cx.notify();
    }

    /* --------------------------- code snippets (REQ-20) --------------------------- */

    /// Generate code for the current editor request in the current environment.
    fn generate_snippet_for_editor(&self, cx: &App) -> (String, Vec<String>) {
        let active_cid = self.active_collection().map(|c| c.id.clone());
        let mut vars = self.variable_map_for(active_cid.as_deref(), cx);
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }
        let mut warnings = Vec::new();
        let request = self.editor_request_snapshot(cx);
        let auth = self.effective_editor_auth(cx);
        let snippet = build_snippet_request(&request, &auth, &vars, &mut warnings);
        let code = apilogue_core::generate_snippet(&snippet, self.snippet_language);
        let mut unique: Vec<String> = Vec::new();
        for warning in warnings {
            if !unique.contains(&warning) {
                unique.push(warning);
            }
        }
        (code, unique)
    }

    fn refresh_snippet_code(&mut self, cx: &App) {
        let (code, warnings) = self.generate_snippet_for_editor(cx);
        self.snippet_code = code;
        self.snippet_warnings = warnings;
    }

    /// Open the code snippets modal (REQ-20).
    pub fn open_snippets(&mut self, cx: &mut Context<Self>) {
        self.show_snippets = true;
        self.snippet_copied = false;
        self.refresh_snippet_code(cx);
        self.show_response_view = false;
        self.show_tab_menu = false;
        self.show_charset_menu = false;
        self.show_snapshots = false;
        self.show_compare = false;
        self.show_trash = false;
        self.show_cookies = false;
        self.show_search = false;
        self.show_find_replace = false;
        self.show_curl_import = false;
        self.show_collection_scripts = false;
        self.show_bundle_export = false;
        self.context_menu = None;
        self.response_field_menu = None;
        cx.notify();
    }

    pub fn close_snippets(&mut self, cx: &mut Context<Self>) {
        if self.show_snippets {
            self.show_snippets = false;
            self.snippet_copied = false;
            cx.notify();
        }
    }

    pub fn set_snippet_language(&mut self, language: SnippetLanguage, cx: &mut Context<Self>) {
        if self.snippet_language != language {
            self.snippet_language = language;
            self.snippet_copied = false;
            self.refresh_snippet_code(cx);
            cx.notify();
        }
    }

    pub fn copy_snippet(&mut self, cx: &mut Context<Self>) {
        if self.snippet_code.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.snippet_code.clone()));
        self.snippet_copied = true;
        let label = self.snippet_language.label();
        self.push_toast(ToastTone::Success, format!("已复制 {label} 代码片段"), cx);
        cx.notify();
    }

    /// Insert a built-in script snippet into the Pre-request or Tests editor
    /// (SCR-11) and mark the request dirty (writes the auto draft).
    pub fn insert_script_snippet(
        &mut self,
        target: crate::script_snippets::ScriptSnippetTarget,
        title: &str,
        code: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::script_snippets::{merge_script_snippet, ScriptSnippetTarget};
        match target {
            ScriptSnippetTarget::PreRequest => {
                let current = self.pre_script_input.read(cx).value().to_string();
                let combined = merge_script_snippet(&current, code);
                self.pre_script_input.update(cx, |state, cx| {
                    state.set_value(combined, window, cx);
                    state.focus(window, cx);
                });
            }
            ScriptSnippetTarget::Tests => {
                let current = self.test_script_input.read(cx).value().to_string();
                let combined = merge_script_snippet(&current, code);
                self.test_script_input.update(cx, |state, cx| {
                    state.set_value(combined, window, cx);
                    state.focus(window, cx);
                });
            }
        }
        self.script_snippet_notice = Some(format!("已插入：{title}"));
        self.mark_dirty(cx);
        cx.notify();
    }

    pub fn open_curl_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_curl_import = true;
        self.show_cookies = false;
        self.show_snippets = false;
        self.curl_error = None;
        self.curl_input.update(cx, |state, cx| {
            state.set_value(String::new(), window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    pub fn close_curl_import(&mut self, cx: &mut Context<Self>) {
        self.show_curl_import = false;
        self.curl_error = None;
        cx.notify();
    }

    /// Parse the pasted cURL command / HTTP message / URL and add it as a new
    /// saved request (IO-17 smart paste extends the original cURL importer).
    pub fn submit_curl_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.curl_input.read(cx).value().to_string();
        let parsed = match detect_pasted_request(&text) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.curl_error = Some(err);
                cx.notify();
                return;
            }
        };
        let id = self.add_pasted_request(&parsed);
        self.show_curl_import = false;
        self.curl_error = None;
        self.open_request(id, window, cx);
        self.push_toast(
            ToastTone::Success,
            format!("已从「{}」导入请求", parsed.source.label()),
            cx,
        );
    }

    /// Read the clipboard and create a new request from a cURL command, raw
    /// HTTP message or complete URL (IO-17 smart paste).
    pub fn smart_paste_new_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.push_toast(
                ToastTone::Error,
                "剪贴板为空或没有文本内容".to_string(),
                cx,
            );
            return;
        };
        let parsed = match detect_pasted_request(&text) {
            Ok(parsed) => parsed,
            Err(err) => {
                self.push_toast(
                    ToastTone::Error,
                    format!("无法识别剪贴板内容：{err}"),
                    cx,
                );
                return;
            }
        };
        let id = self.add_pasted_request(&parsed);
        self.open_request(id, window, cx);
        self.push_toast(
            ToastTone::Success,
            format!("已从「{}」新建请求", parsed.source.label()),
            cx,
        );
        cx.notify();
    }

    /// Append a request built from `parsed` to the active collection (or the
    /// first collection) and return its id.
    fn add_pasted_request(&mut self, parsed: &PastedRequest) -> String {
        let id = new_id("req");
        let request = request_data_from_pasted(parsed, id.clone());
        let mut target = self
            .active_request
            .as_deref()
            .and_then(|rid| self.collection_id_of_request(rid))
            .or_else(|| self.collections.first().map(|c| c.id.clone()));
        if target.is_none() {
            self.collections.push(CollectionData {
                id: new_id("col"),
                name: "导入的请求".into(),
                pre_request_script: String::new(),
                test_script: String::new(),
                folders: Vec::new(),
                requests: Vec::new(),
                ..Default::default()
            });
            target = self.collections.last().map(|c| c.id.clone());
        }
        if let Some(cid) = target {
            if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                col.requests.push(request);
            }
            self.collapsed_collections.retain(|c| c != &cid);
        }
        id
    }

    /// IO-17: when a cURL command or raw HTTP message is pasted into the URL
    /// field, fill the active request instead of keeping the raw text as URL.
    fn try_convert_pasted_url(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        let single_line = !trimmed.contains('\n') && !trimmed.contains('\r');
        let candidate = !single_line
            || looks_like_curl_command(trimmed)
            || looks_like_http_message(trimmed);
        if !candidate {
            return false;
        }
        let Ok(parsed) = detect_pasted_request(trimmed) else {
            return false;
        };
        if parsed.source == PasteSource::Url {
            return false;
        }
        self.apply_pasted_request_to_editor(&parsed, window, cx);
        self.push_toast(
            ToastTone::Success,
            format!("已识别为「{}」并填充当前请求", parsed.source.label()),
            cx,
        );
        true
    }

    /// Fill the current request editor from a detected pasted request,
    /// replacing method / URL / headers / body / auth / timeout / redirects.
    fn apply_pasted_request_to_editor(
        &mut self,
        parsed: &PastedRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.var_completion = None;
        self.method = Method::from_name(&parsed.method).unwrap_or(Method::Get);
        let url = parsed.url.clone();
        self.url_input
            .update(cx, |s, cx| s.set_value(url, window, cx));
        let headers_text = pasted_headers_text(parsed);
        self.headers_input
            .update(cx, |s, cx| s.set_value(headers_text, window, cx));
        let (body_mode, form_fields, binary_path, body_text) = pasted_body_fields(parsed);
        let body_kind = resolve_body_kind(&body_mode, &body_text);
        self.body_input
            .update(cx, |s, cx| s.set_value(body_text, window, cx));
        self.request_body_kind = body_kind;
        self.binary_path_input
            .update(cx, |s, cx| s.set_value(binary_path, window, cx));
        self.rebuild_form_rows(&form_fields, window, cx);
        let auth = pasted_auth(parsed);
        self.set_editor_auth_from_data(&auth, window, cx);
        if let Some(ms) = parsed.timeout_ms {
            let ms = ms.max(1);
            self.timeout_ms = ms;
            self.timeout_input
                .update(cx, |s, cx| s.set_value(ms.to_string(), window, cx));
        }
        self.follow_redirects = parsed.follow_redirects;
        self.rebuild_param_rows_from_url(window, cx);
        self.rebuild_path_rows_from_url(window, cx);
        self.script_snippet_notice = None;
        self.body_format_feedback = None;
        self.curl_copied = false;
        self.mark_dirty(cx);
        cx.notify();
    }

    /* ----------------------------- postman import ----------------------------- */

    /// Invalidate any running import job (cancelling the background reader) and
    /// return the next job id so stale completion callbacks are ignored.
    fn reset_import_job(&mut self) -> u64 {
        if let Some(control) = self.import_job_cancel.take() {
            control.cancel();
        }
        self.import_job = None;
        self.import_job_id = self.import_job_id.wrapping_add(1);
        self.import_job_id
    }

    pub fn cancel_import_job(&mut self, cx: &mut Context<Self>) {
        if self.import_job.is_none() {
            return;
        }
        self.reset_import_job();
        self.import_preview = None;
        self.import_error = None;
        self.import_done = None;
        self.import_notice = Some("已取消解析（本地数据未改动）".into());
        cx.notify();
    }

    pub fn set_import_source(&mut self, source: ImportSource, cx: &mut Context<Self>) {
        if self.import_source == source {
            return;
        }
        self.reset_import_job();
        self.import_source = source;
        self.import_preview = None;
        self.import_error = None;
        self.import_done = None;
        self.import_notice = None;
        cx.notify();
    }

    pub fn preview_postman_file(&mut self, cx: &mut Context<Self>) {
        let path = self.import_path_input.read(cx).value().to_string();
        self.preview_postman_path(&path, cx);
    }

    /// Read and parse a Postman / OpenAPI document on a background thread
    /// (IO-16): shows live progress, supports cancellation and only swaps the
    /// preview after a successful parse, so failures never touch local data.
    pub fn preview_postman_path(&mut self, path: &str, cx: &mut Context<Self>) {
        let path = path.trim().to_string();
        let job_id = self.reset_import_job();
        self.import_preview = None;
        self.import_error = None;
        self.import_done = None;
        self.import_notice = None;
        if path.is_empty() {
            self.import_error = Some(match self.import_source {
                ImportSource::Postman => "请先选择或填写 Postman Collection JSON 文件路径".into(),
                ImportSource::OpenApi => "请先选择或填写 OpenAPI / Swagger 文件路径".into(),
            });
            cx.notify();
            return;
        }
        let source = self.import_source;
        let file_name = std::path::Path::new(&path)
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.clone());
        let control = Arc::new(ImportJobControl::new());
        self.import_job_cancel = Some(control.clone());
        self.import_job = Some(ImportJobState {
            id: job_id,
            source,
            file_name,
            path: path.clone(),
            total_bytes: 0,
            bytes_read: 0,
            stage: ImportJobStage::Reading,
            percent: 0,
        });
        cx.notify();

        let bg_control = control.clone();
        let bg_path = path.clone();
        let task = cx.background_spawn(async move {
            let outcome = match read_import_file_cancellable(&bg_path, &bg_control) {
                None => ImportJobOutcome::Canceled,
                Some(Err(err)) => ImportJobOutcome::Error(err),
                Some(Ok(text)) => {
                    if bg_control.is_canceled() {
                        ImportJobOutcome::Canceled
                    } else {
                        bg_control.set_stage(ImportJobStage::Parsing, 28);
                        let parsed = parse_import_document_text(source, &text);
                        if bg_control.is_canceled() {
                            ImportJobOutcome::Canceled
                        } else {
                            match parsed {
                                Ok(collection) => {
                                    bg_control.set_stage(ImportJobStage::Building, 88);
                                    let source_name = std::path::Path::new(&bg_path)
                                        .file_name()
                                        .map(|name| name.to_string_lossy().to_string())
                                        .unwrap_or_else(|| bg_path.clone());
                                    ImportJobOutcome::Success {
                                        source_name,
                                        source_path: bg_path,
                                        collection,
                                    }
                                }
                                Err(err) => ImportJobOutcome::Error(err),
                            }
                        }
                    }
                }
            };
            bg_control.finish();
            outcome
        });

        let poll_control = control.clone();
        cx.spawn(async move |this, cx| {
            let mut tick: u32 = 0;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(60))
                    .await;
                if poll_control.is_finished() {
                    break;
                }
                let snap = poll_control.snapshot();
                tick = tick.saturating_add(1);
                let base = snap.percent as u32;
                let percent = match snap.stage {
                    ImportJobStage::Reading => base,
                    ImportJobStage::Parsing => (base + (tick / 2).min(44)).min(78),
                    ImportJobStage::Building => (base + (tick / 3).min(8)).min(96),
                } as u8;
                let alive = this
                    .update(cx, |this, cx| {
                        if this.import_job_id != job_id {
                            return false;
                        }
                        let Some(job) = this.import_job.as_mut() else {
                            return false;
                        };
                        job.stage = snap.stage;
                        job.bytes_read = snap.bytes_read;
                        job.total_bytes = snap.total_bytes;
                        job.percent = percent;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.import_job_id != job_id {
                    return;
                }
                this.import_job = None;
                this.import_job_cancel = None;
                match outcome {
                    ImportJobOutcome::Success {
                        source_name,
                        source_path,
                        collection,
                    } => {
                        this.import_preview = Some(ImportPreview {
                            source_name,
                            source_path,
                            collection,
                        });
                        this.import_error = None;
                        this.import_done = None;
                        this.import_notice = None;
                    }
                    ImportJobOutcome::Error(err) => {
                        this.import_error = Some(err);
                        this.import_preview = None;
                    }
                    ImportJobOutcome::Canceled => {
                        this.import_notice = Some("已取消解析（本地数据未改动）".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// UX-20: accept OS file drop on the Import page — fill the path input and
    /// start parsing/previewing the dropped file (same pipeline as「选择文件…」).
    pub fn accept_import_drop(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = first_dropped_file(paths) else {
            return;
        };
        let label = dropped_file_label(path);
        let text = path.to_string_lossy().to_string();
        self.import_path_input
            .update(cx, |state, cx| state.set_value(text.clone(), window, cx));
        self.preview_postman_path(&text, cx);
        self.push_toast(ToastTone::Info, format!("已拖入文件：{label}"), cx);
        cx.notify();
    }

    /// UX-20: accept OS file drop onto a form-data file field row.
    pub fn drop_file_on_form_row(
        &mut self,
        index: usize,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = first_dropped_file(paths) else {
            return;
        };
        let Some(row) = self.form_rows.get(index) else {
            return;
        };
        if !row.is_file {
            return;
        }
        let label = dropped_file_label(path);
        let text = path.to_string_lossy().to_string();
        let value = row.value.clone();
        value.update(cx, |state, cx| state.set_value(text, window, cx));
        self.body_format_feedback = None;
        self.mark_dirty(cx);
        self.push_toast(ToastTone::Info, format!("已拖入文件：{label}"), cx);
        cx.notify();
    }

    /// UX-20: accept OS file drop anywhere in the form-data editor. Fills the
    /// first existing file field, or creates a new file field when none exists.
    pub fn drop_file_on_form_body(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = first_dropped_file(paths) else {
            return;
        };
        if let Some(index) = self.form_rows.iter().position(|row| row.is_file) {
            self.drop_file_on_form_row(index, paths, window, cx);
            return;
        }
        let label = dropped_file_label(path);
        let text = path.to_string_lossy().to_string();
        let mut fields = self.current_form_fields(cx);
        fields.push(FormFieldData::new("file", &text, true, true));
        self.rebuild_form_rows(&fields, window, cx);
        self.body_format_feedback = None;
        self.mark_dirty(cx);
        self.push_toast(ToastTone::Info, format!("已拖入文件：{label}"), cx);
        cx.notify();
    }

    /// UX-20: accept OS file drop onto the binary body file path field.
    pub fn drop_file_on_binary(
        &mut self,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = first_dropped_file(paths) else {
            return;
        };
        let label = dropped_file_label(path);
        let text = path.to_string_lossy().to_string();
        self.binary_path_input
            .update(cx, |state, cx| state.set_value(text, window, cx));
        self.body_format_feedback = None;
        self.mark_dirty(cx);
        self.push_toast(ToastTone::Info, format!("已拖入文件：{label}"), cx);
        cx.notify();
    }

    pub fn pick_import_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = match self.import_source {
            ImportSource::Postman => "选择 Postman Collection JSON",
            ImportSource::OpenApi => "选择 OpenAPI / Swagger 文档（.yaml / .yml / .json）",
        };
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.import_path_input
                        .update(cx, |s, cx| s.set_value(text.clone(), window, cx));
                    this.preview_postman_path(&text, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn clear_import(&mut self, cx: &mut Context<Self>) {
        self.reset_import_job();
        self.import_preview = None;
        self.import_error = None;
        self.import_done = None;
        self.import_notice = None;
        cx.notify();
    }

    /// Export a collection as Postman Collection v2.1 JSON via a save dialog (IO-03).
    pub fn export_collection_postman(
        &mut self,
        collection_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Include unsaved edits of the active request in the exported snapshot.
        self.sync_active_request_from_editor(cx);
        let Some(collection) = self
            .collections
            .iter()
            .find(|c| c.id == collection_id)
            .cloned()
        else {
            self.collection_export_feedback = Some((false, "找不到要导出的集合".into()));
            self.push_toast(ToastTone::Error, "导出集合失败：找不到要导出的集合", cx);
            cx.notify();
            return;
        };
        let collection_name = collection.name.clone();
        let request_count = collection.requests.len();
        let include_secrets = self.export_include_secrets;
        let has_credentials = collection_contains_credentials(&collection);
        let (export_collection, redacted_any) = if include_secrets {
            (collection, false)
        } else {
            redact_collection_for_export(&collection)
        };
        let text = export_postman_collection(&collection_to_postman(&export_collection));
        let file_name = postman_collection_file_name(&collection_name);
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some(file_name.as_str()));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, text.as_bytes()) {
                        Ok(_) => {
                            let reminder = if include_secrets && has_credentials {
                                "（包含凭据，请注意文件安全）"
                            } else if redacted_any {
                                "（敏感值已掩码为 ***，模板变量保留）"
                            } else {
                                ""
                            };
                            this.collection_export_feedback = Some((
                                true,
                                format!(
                                    "已导出集合「{collection_name}」（{request_count} 个请求）到 {}{reminder}",
                                    path.display()
                                ),
                            ));
                            if include_secrets && has_credentials {
                                this.push_toast(
                                    ToastTone::Info,
                                    "已导出 Postman 集合（含凭据，请注意安全）",
                                    cx,
                                );
                            } else if redacted_any {
                                this.push_toast(
                                    ToastTone::Info,
                                    "已导出 Postman 集合（敏感值已脱敏为 ***）",
                                    cx,
                                );
                            } else {
                                this.push_toast(ToastTone::Success, "已导出 Postman 集合", cx);
                            }
                        }
                        Err(err) => {
                            this.collection_export_feedback =
                                Some((false, format!("导出集合失败：{err}")));
                            this.push_toast(ToastTone::Error, "导出 Postman 集合失败", cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Confirm the previewed Postman collection: create a new collection with
    /// its variables / auth / scripts and keep request scripts verbatim.
    pub fn submit_import(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(preview) = self.import_preview.clone() else {
            return;
        };
        if preview.collection.requests.is_empty() {
            self.import_error = Some("集合中没有可导入的请求".into());
            cx.notify();
            return;
        }
        let col_data = &preview.collection;
        let base_name = if col_data.name.trim().is_empty() {
            "Postman 导入".to_string()
        } else {
            col_data.name.trim().to_string()
        };
        let mut collection_name = base_name.clone();
        let mut suffix = 2;
        while self
            .collections
            .iter()
            .any(|c| c.name == collection_name)
        {
            collection_name = format!("{base_name} ({suffix})");
            suffix += 1;
        }

        let mut warnings = col_data.warnings.clone();
        warnings.extend(postman_script_compat(col_data).warnings);
        let mut scripts = 0usize;
        let mut folders: Vec<FolderData> = Vec::new();
        let mut folder_paths: Vec<(Vec<String>, String)> = Vec::new();
        let mut requests: Vec<RequestData> = Vec::with_capacity(col_data.requests.len());
        let mut first_request_id: Option<String> = None;

        for r in &col_data.requests {
            let full_name = if r.folder.is_empty() {
                r.name.clone()
            } else if r.name.is_empty() {
                r.folder.join(" / ")
            } else {
                format!("{} / {}", r.folder.join(" / "), r.name)
            };
            let folder_id = ensure_import_folder(&mut folders, &mut folder_paths, &r.folder);
            let display_name = if r.name.trim().is_empty() {
                full_name.clone()
            } else {
                r.name.clone()
            };
            let method = match Method::from_name(&r.method) {
                Some(m) => m.as_str().to_string(),
                None => {
                    warnings.push(format!(
                        "请求 `{full_name}` 使用了暂不支持的方法 `{}`，已按 GET 导入",
                        r.method
                    ));
                    "GET".to_string()
                }
            };
            let mut headers = r.headers.clone();
            let has_ct = |headers: &[(String, String)]| {
                headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            };
            let mut body_mode = "none".to_string();
            let mut body_text = String::new();
            let mut form_fields: Vec<FormFieldData> = Vec::new();
            let mut binary_path = String::new();
            match &r.body {
                apilogue_core::PostmanBody::None => {}
                apilogue_core::PostmanBody::Raw {
                    content_type,
                    content,
                } => {
                    body_mode = "raw".into();
                    body_text = content.clone();
                    if !has_ct(&headers) {
                        headers.push(("Content-Type".into(), content_type.clone()));
                    }
                }
                apilogue_core::PostmanBody::FormData { fields } => {
                    body_mode = "form_data".into();
                    form_fields = fields
                        .iter()
                        .map(|f| {
                            FormFieldData::new(f.key.clone(), f.value.clone(), f.is_file, f.enabled)
                        })
                        .collect();
                }
                apilogue_core::PostmanBody::UrlEncoded { fields } => {
                    body_mode = "urlencoded".into();
                    form_fields = fields
                        .iter()
                        .map(|f| {
                            FormFieldData::new(f.key.clone(), f.value.clone(), false, f.enabled)
                        })
                        .collect();
                }
                apilogue_core::PostmanBody::File { path } => {
                    body_mode = "binary".into();
                    binary_path = path.clone();
                    if !path.is_empty() && !has_ct(&headers) {
                        headers.push((
                            "Content-Type".into(),
                            apilogue_core::guess_content_type(path).to_string(),
                        ));
                    }
                }
                apilogue_core::PostmanBody::Graphql { query, variables } => {
                    body_mode = "raw".into();
                    let vars_value: serde_json::Value = if variables.trim().is_empty() {
                        serde_json::json!({})
                    } else {
                        match serde_json::from_str::<serde_json::Value>(variables) {
                            Ok(v) => v,
                            Err(_) => {
                                warnings.push(format!(
                                    "请求 `{full_name}` 的 GraphQL variables 不是合法 JSON，已按字符串保留"
                                ));
                                serde_json::Value::String(variables.clone())
                            }
                        }
                    };
                    let payload = serde_json::json!({ "query": query, "variables": vars_value });
                    body_text = serde_json::to_string_pretty(&payload).unwrap_or_default();
                    if !has_ct(&headers) {
                        headers.push(("Content-Type".into(), "application/json".into()));
                    }
                }
            }
            let headers_text = headers
                .iter()
                .map(|(k, v)| format!("{k}: {v}"))
                .collect::<Vec<_>>()
                .join("\n");
            let explicit_collection_auth = col_data
                .auth
                .as_ref()
                .filter(|a| !matches!(a, PostmanAuth::NoAuth));
            let auth = if explicit_collection_auth.is_some()
                && r.auth.as_ref() == explicit_collection_auth
            {
                // The Postman request inherited the collection auth: keep the
                // inheritance link instead of copying credentials.
                AuthData {
                    kind: "inherit".into(),
                    ..AuthData::default()
                }
            } else {
                postman_auth_to_auth_data(r.auth.as_ref())
            };
            if !r.pre_request_script.trim().is_empty() {
                scripts += 1;
            }
            if !r.test_script.trim().is_empty() {
                scripts += 1;
            }
            let id = new_id("req");
            if first_request_id.is_none() {
                first_request_id = Some(id.clone());
            }
            requests.push(RequestData {
                id,
                name: display_name,
                folder_id,
                description: String::new(),
                method,
                url: r.url.clone(),
                path_vars: Vec::new(),
                headers_text,
                body_text,
                body_mode,
                form_fields,
                binary_path,
                pre_request_script: r.pre_request_script.clone(),
                test_script: r.test_script.clone(),
                auth,
                timeout_ms: r.timeout_ms.unwrap_or(30_000).max(1),
                follow_redirects: r.follow_redirects,
                max_redirects: 10,
                verify_tls: true,
                proxy: String::new(),
                http_version: "auto".into(),
                favorite: false,
                examples: Vec::new(),
            });
        }

        if !col_data.pre_request_script.trim().is_empty() {
            scripts += 1;
        }
        if !col_data.test_script.trim().is_empty() {
            scripts += 1;
        }
        let request_count = requests.len();
        // Postman collection variables now live on the collection itself
        // (COL-06: pm.collectionVariables / {{name}} resolution).
        let variables: Vec<VariableData> = col_data
            .variables
            .iter()
            .filter(|v| !v.key.trim().is_empty())
            .map(|v| VariableData {
                key: v.key.trim().to_string(),
                value: v.value.clone(),
                description: "Postman 集合变量".into(),
                secret: false,
                enabled: true,
            })
            .collect();
        let variable_count = variables.len();
        let collection_auth = postman_auth_to_auth_data(col_data.auth.as_ref());
        let collection_id = new_id("col");
        self.collections.push(CollectionData {
            id: collection_id.clone(),
            name: collection_name.clone(),
            description: col_data.description.clone(),
            auth: collection_auth,
            variables,
            pre_request_script: col_data.pre_request_script.clone(),
            test_script: col_data.test_script.clone(),
            folders,
            requests,
            favorite: false,
        });
        self.collapsed_collections.clear();

        self.import_preview = None;
        self.import_error = None;
        self.import_notice = None;
        self.import_done = Some(ImportDone {
            collection_name,
            requests: request_count,
            env_name: None,
            variables: variable_count,
            scripts,
            warnings,
            first_request_id,
        });
        self.persist(cx);
        cx.notify();
    }

    pub fn go_imported_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go(View::Main(MainScreen::Workspace), cx);
        if let Some(id) = self
            .import_done
            .as_ref()
            .and_then(|done| done.first_request_id.clone())
        {
            self.open_request(id, window, cx);
        }
        cx.notify();
    }

    /* ----------------------------- config bundle (.apilogue) ----------------------------- */

    pub fn open_bundle_export(&mut self, cx: &mut Context<Self>) {
        self.show_cookies = false;
        self.show_snippets = false;
        self.bundle_export_include_history = false;
        self.bundle_export_include_credentials = false;
        self.show_bundle_export = true;
        cx.notify();
    }

    pub fn close_bundle_export(&mut self, cx: &mut Context<Self>) {
        self.show_bundle_export = false;
        cx.notify();
    }

    pub fn toggle_bundle_export_history(&mut self, cx: &mut Context<Self>) {
        self.bundle_export_include_history = !self.bundle_export_include_history;
        cx.notify();
    }

    pub fn toggle_bundle_export_credentials(&mut self, cx: &mut Context<Self>) {
        self.bundle_export_include_credentials = !self.bundle_export_include_credentials;
        cx.notify();
    }

    /// Toggle the IO-15 "include secret values" switch used by Postman
    /// collection / environment and .env exports (session only, default off).
    pub fn toggle_export_include_secrets(&mut self, cx: &mut Context<Self>) {
        self.export_include_secrets = !self.export_include_secrets;
        cx.notify();
    }

    /// Export all local configuration as a `.apilogue` JSON bundle (IO-10).
    pub fn export_bundle_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist(cx);
        let state = self.current_state_data(cx);
        let include_history = self.bundle_export_include_history;
        let include_credentials = self.bundle_export_include_credentials;
        let collections = state.collections.len();
        let requests: usize = state.collections.iter().map(|c| c.requests.len()).sum();
        let environments = state.environments.len();
        let globals = state.globals.len();
        let history = state.history.len();
        let mut bundle = bundle_from_state(
            &state,
            BundleExportOptions {
                include_history,
                include_credentials,
            },
        );
        bundle.app_version = APP_VERSION.to_string();
        let json = match bundle_to_json(&bundle) {
            Ok(json) => json,
            Err(err) => {
                self.show_bundle_export = false;
                self.bundle_feedback = Some((false, err));
                self.push_toast(ToastTone::Error, "导出配置数据包失败", cx);
                cx.notify();
                return;
            }
        };
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some("apilogue-backup.apilogue"));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, json.as_bytes()) {
                        Ok(_) => {
                            this.show_bundle_export = false;
                            let mut msg = format!(
                                "已导出配置数据包到 {}（集合 {collections}，请求 {requests}，环境 {environments}，全局变量 {globals}",
                                path.display()
                            );
                            if include_history {
                                msg.push_str(&format!("，历史 {history} 条"));
                            }
                            if include_credentials {
                                msg.push_str("；已包含明文凭据");
                            } else {
                                msg.push_str("；已剔除凭据");
                            }
                            msg.push('）');
                            this.bundle_feedback = Some((true, msg));
                            this.push_toast(ToastTone::Success, "配置数据包已导出", cx);
                        }
                        Err(err) => {
                            this.show_bundle_export = false;
                            this.bundle_feedback =
                                Some((false, format!("导出配置数据包失败：{err}")));
                            this.push_toast(ToastTone::Error, "导出配置数据包失败", cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Pick and validate a `.apilogue` bundle; shows a preview modal on success.
    pub fn import_bundle_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 Apilogue 配置数据包 (.apilogue)".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                let content = std::fs::read_to_string(&path);
                let _ = this.update_in(cx, |this, _window, cx| {
                    match content {
                        Err(err) => {
                            this.bundle_feedback =
                                Some((false, format!("读取配置数据包失败：{err}")));
                        }
                        Ok(text) => match parse_bundle_json(&text) {
                            Err(err) => {
                                this.bundle_feedback = Some((false, err));
                            }
                            Ok(bundle) => {
                                this.bundle_feedback = None;
                                let selection = BundleSelection::all(&bundle);
                                this.pending_bundle = Some(BundlePending {
                                    file_name,
                                    bundle,
                                    selection,
                                });
                            }
                        },
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn close_pending_bundle(&mut self, cx: &mut Context<Self>) {
        self.pending_bundle = None;
        cx.notify();
    }

    /// Toggle one collection in the bundle import selection (IO-13).
    pub fn toggle_bundle_collection(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pending) = &mut self.pending_bundle {
            if let Some(collection) = pending.bundle.collections.get(index) {
                let id = collection.id.clone();
                if let Some(pos) = pending.selection.collections.iter().position(|x| *x == id) {
                    pending.selection.collections.remove(pos);
                } else {
                    pending.selection.collections.push(id);
                }
            }
        }
        self.bundle_feedback = None;
        cx.notify();
    }

    /// Toggle one environment in the bundle import selection (IO-13).
    pub fn toggle_bundle_environment(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(pending) = &mut self.pending_bundle {
            if let Some(env) = pending.bundle.environments.get(index) {
                let id = env.id.clone();
                if let Some(pos) = pending
                    .selection
                    .environments
                    .iter()
                    .position(|x| *x == id)
                {
                    pending.selection.environments.remove(pos);
                } else {
                    pending.selection.environments.push(id);
                }
            }
        }
        self.bundle_feedback = None;
        cx.notify();
    }

    /// Select all or clear all collections / environments in the bundle modal.
    pub fn set_all_bundle_items(&mut self, selected: bool, cx: &mut Context<Self>) {
        if let Some(pending) = &mut self.pending_bundle {
            pending.selection = if selected {
                BundleSelection::all(&pending.bundle)
            } else {
                BundleSelection::default()
            };
        }
        self.bundle_feedback = None;
        cx.notify();
    }

    /// Apply the previewed bundle using the chosen import mode (IO-11) and
    /// only the selected collections / environments (IO-13).
    pub fn apply_pending_bundle(
        &mut self,
        mode: BundleImportMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self.pending_bundle.as_ref() else {
            return;
        };
        if !pending.selection.has_importable_selection(&pending.bundle) {
            self.bundle_feedback = Some((false, "请至少选择一个集合或环境再导入".into()));
            self.push_toast(ToastTone::Error, "请至少选择一个集合或环境", cx);
            cx.notify();
            return;
        }
        let pending = self.pending_bundle.take().unwrap();
        let bundle = pending.bundle;
        let selection = pending.selection;
        let mut state = self.current_state_data(cx);
        let summary = apply_bundle_with_selection(
            &mut state,
            &bundle,
            mode,
            &selection,
            &mut |prefix| new_id(prefix),
        );
        match mode {
            BundleImportMode::Merge | BundleImportMode::Copy => {
                self.collections = state.collections;
                self.environments = state.environments;
                self.globals = state.globals;
                self.history = state.history;
                if !self
                    .environments
                    .iter()
                    .any(|e| e.id == self.active_environment)
                {
                    self.active_environment = self
                        .environments
                        .first()
                        .map(|e| e.id.clone())
                        .unwrap_or_default();
                }
                self.viewing_global = false;
                self.rename_target = None;
                self.rebuild_env_rows(window, cx);
                self.warnings.clear();
                self.persist(cx);
            }
            BundleImportMode::Replace => {
                let collections_empty = state.collections.is_empty();
                let globals_empty = state.globals.is_empty();
                self.history = state.history.clone();
                self.theme = if state.theme == "daylight" {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                let webdav = state.webdav.clone();
                self.webdav_url_input
                    .update(cx, |s, cx| s.set_value(webdav.base_url, window, cx));
                self.webdav_dir_input
                    .update(cx, |s, cx| s.set_value(webdav.remote_dir, window, cx));
                self.webdav_user_input
                    .update(cx, |s, cx| s.set_value(webdav.username, window, cx));
                self.webdav_pass_input
                    .update(cx, |s, cx| s.set_value(webdav.password, window, cx));
                self.webdav_ca_input.update(cx, |s, cx| {
                    s.set_value(webdav.ca_cert_path.clone(), window, cx)
                });
                self.webdav_allow_insecure = webdav.allow_insecure_http;
                self.webdav_initial_sync_confirmed = webdav.initial_sync_confirmed;
                self.show_merge_wizard = false;
                self.pending_remote_sync = None;
                self.sync_scope_collections = webdav.sync_collections;
                self.sync_scope_environments = webdav.sync_environments;
                self.sync_scope_globals = webdav.sync_globals;
                self.sync_scope_settings = webdav.sync_settings;
                self.sync_scope_history = webdav.sync_history;
                self.conflict_policy =
                    apilogue_sync::ConflictPolicy::from_id(&webdav.conflict_policy);
                let snapshot = apilogue_sync::SyncSnapshot {
                    url: state.url.clone(),
                    method: state.method.clone(),
                    headers_text: state.headers_text.clone(),
                    body_text: state.body_text.clone(),
                    body_mode: state.body_mode.clone(),
                    form_fields: state.form_fields.clone(),
                    binary_path: state.binary_path.clone(),
                    pre_request_script: state.pre_request_script.clone(),
                    test_script: state.test_script.clone(),
                    auth: state.auth.clone(),
                    timeout_ms: state.timeout_ms,
                    follow_redirects: state.follow_redirects,
                    max_redirects: state.max_redirects.clamp(1, 50),
                    verify_tls: state.verify_tls,
                    proxy: state.proxy.clone(),
                    http_version: state.http_version.clone(),
                    active_environment: state.active_environment.clone(),
                    environments: state.environments.clone(),
                    globals: state.globals.clone(),
                    collections: state.collections.clone(),
                    script_timeout_ms: state.script_timeout_ms,
                    script_memory_limit_mb: state.script_memory_limit_mb,
                    scripts_enabled: state.scripts_enabled,
                    runner_stop_on_script_error: state.runner_stop_on_script_error,
                    includes_settings: true,
                    history: None,
                };
                self.apply_sync_snapshot(snapshot, window, cx);
                if globals_empty {
                    self.globals.clear();
                }
                if collections_empty {
                    self.collections.clear();
                    self.open_tabs.clear();
                    self.active_request = None;
                    self.dirty = false;
                }
                self.rename_target = None;
                self.rebuild_env_rows(window, cx);
                self.persist(cx);
            }
        }
        self.bundle_feedback = Some((true, describe_bundle_summary(mode, &summary)));
        cx.notify();
    }

    /* ----------------------------- global search ----------------------------- */

    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.context_menu = None;
        self.response_field_menu = None;
        self.show_response_view = false;
        self.show_env_menu = false;
        self.show_env_batch = false;
        self.var_completion = None;
        self.show_request_preview = false;
        self.request_preview = None;
        self.show_merge_wizard = false;
        self.pending_remote_sync = None;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_collection_docs = false;
        self.docs_collection_id = None;
        self.docs_feedback = None;
        self.show_examples = false;
        self.selected_example = None;
        self.confirm_dialog = None;
        self.show_search = true;
        self.search_selected = 0;
        self.search_scroll_handle.scroll_to_item(0);
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    pub fn close_search(&mut self, cx: &mut Context<Self>) {
        self.show_search = false;
        cx.notify();
    }

    /// Move the selected search result by `delta` (wraps around, COL-09).
    pub fn move_search_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().to_string();
        let total = search_workspace(&self.collections, &self.environments, &self.globals, &query)
            .len();
        if total == 0 {
            return;
        }
        let next = move_selection_index(self.search_selected, total, delta);
        if next != self.search_selected {
            self.search_selected = next;
            self.search_scroll_handle.scroll_to_item(next);
            cx.notify();
        }
    }

    /// Select a search result under the pointer (COL-09).
    pub fn select_search_hit(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.search_selected != index {
            self.search_selected = index;
            cx.notify();
        }
    }

    /// Run the current query and open the selected result (Enter, COL-09).
    pub fn submit_search_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().to_string();
        let hits: Vec<SearchHit> =
            search_workspace(&self.collections, &self.environments, &self.globals, &query);
        if hits.is_empty() {
            return;
        }
        let idx = self.search_selected.min(hits.len() - 1);
        let hit = hits.into_iter().nth(idx).unwrap();
        self.open_search_result(hit.action, window, cx);
    }

    /// Execute a global-search result: jump to the request / environment / page or run a command.
    pub fn open_search_result(
        &mut self,
        action: SearchAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_search = false;
        match action {
            SearchAction::OpenRequest(id) => {
                if request_in(&self.collections, &id).is_some() {
                    self.go(View::Main(MainScreen::Workspace), cx);
                    self.open_request(id, window, cx);
                }
            }
            SearchAction::OpenEnvironment(id) => {
                self.go(View::Main(MainScreen::Environment), cx);
                self.switch_environment(id, window, cx);
            }
            SearchAction::OpenGlobals => {
                self.go(View::Main(MainScreen::Environment), cx);
                self.switch_to_globals(window, cx);
            }
            SearchAction::OpenRunner => self.go(View::Main(MainScreen::Runner), cx),
            SearchAction::OpenImport => self.go(View::Main(MainScreen::Import), cx),
            SearchAction::OpenEnvironmentPage => self.go(View::Main(MainScreen::Environment), cx),
            SearchAction::OpenWebdav => self.go(View::Settings(SettingsTab::WebDav), cx),
            SearchAction::ToggleTheme => {
                let mode = if self.theme == ThemeMode::Dark {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
                self.set_theme(mode, cx);
            }
            SearchAction::OpenCurlImport => {
                self.go(View::Main(MainScreen::Workspace), cx);
                self.open_curl_import(window, cx);
            }
            SearchAction::NewCollection => {
                self.go(View::Main(MainScreen::Workspace), cx);
                self.add_collection(cx);
            }
            SearchAction::FindReplace => {
                self.go(View::Main(MainScreen::Workspace), cx);
                self.open_find_replace(window, cx);
            }
        }
        cx.notify();
    }

    /* ----------------------------- collection runner ----------------------------- */

    pub fn runner_active_collection_id(&self) -> Option<String> {
        self.runner_collection_id
            .clone()
            .filter(|id| self.collections.iter().any(|c| &c.id == id))
            .or_else(|| self.collections.first().map(|c| c.id.clone()))
    }

    pub fn set_runner_collection(&mut self, id: String, cx: &mut Context<Self>) {
        if matches!(
            self.runner_status,
            RunnerStatus::Running | RunnerStatus::Paused
        ) {
            return;
        }
        self.runner_collection_id = Some(id);
        self.persist(cx);
        cx.notify();
    }

    pub fn clear_runner_logs(&mut self, cx: &mut Context<Self>) {
        self.runner_logs.clear();
        cx.notify();
    }

    fn push_runner_log(&mut self, kind: RunnerLogKind, message: impl Into<String>) {
        self.runner_logs.insert(
            0,
            RunnerLog {
                time: now_hms(),
                kind,
                message: message.into(),
            },
        );
        let limit = self.cleanup_policy.normalized().runner_log_max as usize;
        self.runner_logs.truncate(limit);
    }

    fn load_runner_data_file(&mut self, path: &str) {
        let path = path.trim();
        if path.is_empty() {
            self.runner_data = None;
            self.runner_data_info = None;
            return;
        }
        let file_name = std::path::Path::new(path)
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string());
        let parsed = std::fs::read(path)
            .map_err(|e| format!("无法读取数据文件 `{path}`：{e}"))
            .and_then(|bytes| apilogue_core::parse_runner_data(&file_name, &bytes));
        match parsed {
            Ok(data) => {
                self.runner_data_info = Some(RunnerDataInfo {
                    file_name,
                    rows: data.rows.len(),
                    columns: data.columns.clone(),
                    error: None,
                });
                self.runner_data = Some(data);
            }
            Err(err) => {
                self.runner_data_info = Some(RunnerDataInfo {
                    file_name,
                    rows: 0,
                    columns: Vec::new(),
                    error: Some(err),
                });
                self.runner_data = None;
            }
        }
    }

    pub fn preview_runner_data(&mut self, cx: &mut Context<Self>) {
        let path = self.runner_data_path_input.read(cx).value().to_string();
        self.load_runner_data_file(&path);
        cx.notify();
    }

    pub fn pick_runner_data_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 CSV / JSON 数据文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.runner_data_path_input
                        .update(cx, |s, cx| s.set_value(text.clone(), window, cx));
                    this.load_runner_data_file(&text);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn export_runner_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_runner_report_format(RunnerReportFormat::Json, window, cx);
    }

    pub fn export_runner_html_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_runner_report_format(RunnerReportFormat::Html, window, cx);
    }

    pub fn export_runner_junit_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_runner_report_format(RunnerReportFormat::Junit, window, cx);
    }

    fn export_runner_report_format(
        &mut self,
        format_kind: RunnerReportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.runner_results.is_empty() {
            self.push_runner_log(RunnerLogKind::Info, "暂无可导出的运行结果");
            cx.notify();
            return;
        }
        let collection_name = self
            .runner_active_collection_id()
            .and_then(|id| self.collections.iter().find(|c| c.id == id))
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let environment = self.active_env_name();
        let (report, default_name, label) = match format_kind {
            RunnerReportFormat::Json => (
                build_runner_report(
                    &collection_name,
                    &environment,
                    self.runner_iterations,
                    &self.runner_results,
                ),
                "apilogue-runner-report.json",
                "JSON",
            ),
            RunnerReportFormat::Html => (
                build_runner_html_report(
                    &collection_name,
                    &environment,
                    self.runner_iterations,
                    &self.runner_results,
                ),
                "apilogue-runner-report.html",
                "HTML",
            ),
            RunnerReportFormat::Junit => (
                build_runner_junit_report(
                    &collection_name,
                    &environment,
                    self.runner_iterations,
                    &self.runner_results,
                ),
                "apilogue-runner-report.junit.xml",
                "JUnit",
            ),
        };
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some(default_name));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, report.as_bytes()) {
                        Ok(_) => {
                            this.push_runner_log(
                                RunnerLogKind::Ok,
                                format!("{label} 报告已导出：{}", path.display()),
                            );
                            this.push_toast(ToastTone::Success, format!("{label} 报告已导出"), cx);
                        }
                        Err(err) => {
                            this.push_runner_log(
                                RunnerLogKind::Fail,
                                format!("{label} 报告导出失败：{err}"),
                            );
                            this.push_toast(ToastTone::Error, format!("{label} 报告导出失败"), cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn start_runner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.runner_status,
            RunnerStatus::Running | RunnerStatus::Paused
        ) {
            return;
        }
        let Some(cid) = self.runner_active_collection_id() else {
            self.runner_results.clear();
            self.runner_logs.clear();
            self.push_runner_log(RunnerLogKind::Info, "还没有集合，请先在工作区创建集合与请求");
            cx.notify();
            return;
        };
        let Some(collection) = self
            .collections
            .iter()
            .find(|c| c.id == cid)
            .cloned()
        else {
            return;
        };
        self.runner_collection_id = Some(cid);
        self.runner_results.clear();
        self.runner_logs.clear();
        if collection.requests.is_empty() {
            self.runner_status = RunnerStatus::Idle;
            self.runner_total = 0;
            self.runner_done = 0;
            self.runner_current_index = 0;
            self.runner_iteration = 0;
            self.push_runner_log(
                RunnerLogKind::Info,
                format!("集合「{}」中没有可运行的请求", collection.name),
            );
            cx.notify();
            return;
        }
        let data_path = self
            .runner_data_path_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        self.load_runner_data_file(&data_path);
        if let Some(err) = self
            .runner_data_info
            .as_ref()
            .and_then(|info| info.error.clone())
        {
            self.runner_status = RunnerStatus::Idle;
            self.runner_total = 0;
            self.runner_done = 0;
            self.runner_current_index = 0;
            self.runner_iteration = 0;
            self.push_runner_log(RunnerLogKind::Fail, format!("数据文件错误：{err}"));
            cx.notify();
            return;
        }
        let data_rows = self.runner_data.as_ref().map(|d| d.rows.len()).unwrap_or(0);
        let data_info = self
            .runner_data_info
            .as_ref()
            .filter(|info| info.error.is_none())
            .cloned();
        let (iterations, truncated) = if data_rows > 0 {
            (data_rows.min(200), data_rows > 200)
        } else {
            (
                self.runner_iterations_input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .unwrap_or(1)
                    .min(50),
                false,
            )
        };
        let delay_ms = parse_runner_delay(&self.runner_delay_input.read(cx).value());
        let retries = parse_runner_retries(&self.runner_retries_input.read(cx).value());
        self.runner_delay_ms = delay_ms;
        self.runner_retries = retries;
        self.runner_current_attempt = 1;
        self.runner_var_baseline = Some(self.capture_runner_var_baseline());
        self.runner_reset_applied_iteration = 0;
        self.runner_local_vars.clear();
        self.runner_local_iteration = 0;
        self.runner_run_id = self.runner_run_id.wrapping_add(1);
        self.runner_iterations = iterations;
        self.runner_total = iterations * collection.requests.len();
        self.runner_done = 0;
        self.runner_current_index = 0;
        self.runner_iteration = 1;
        self.runner_running_request = None;
        self.runner_status = RunnerStatus::Running;
        self.persist(cx);
        let mut start_msg = format!(
            "开始运行 {} · {} 个请求 × {} 次迭代",
            collection.name,
            collection.requests.len(),
            iterations
        );
        if let Some(info) = &data_info {
            start_msg.push_str(&format!(
                " · 数据文件 {}（{} 行）",
                info.file_name, info.rows
            ));
        }
        if delay_ms > 0 {
            start_msg.push_str(&format!(" · 请求间隔 {delay_ms} ms"));
        }
        start_msg.push_str(&format!(" · 环境 {}", self.active_env_name()));
        self.push_runner_log(RunnerLogKind::Info, start_msg);
        if truncated {
            self.push_runner_log(RunnerLogKind::Info, "数据文件超过 200 行，仅运行前 200 行");
        }
        cx.notify();
        self.run_next_runner_job(window, cx);
    }

    pub fn pause_runner(&mut self, cx: &mut Context<Self>) {
        if self.runner_status != RunnerStatus::Running {
            return;
        }
        self.runner_status = RunnerStatus::Paused;
        let msg = if self.runner_running_request.is_some() {
            "已暂停：等待当前请求完成后停止调度"
        } else {
            "已暂停运行"
        };
        self.push_runner_log(RunnerLogKind::Info, msg);
        cx.notify();
    }

    pub fn resume_runner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner_status != RunnerStatus::Paused {
            return;
        }
        self.runner_status = RunnerStatus::Running;
        self.push_runner_log(RunnerLogKind::Info, "继续运行");
        cx.notify();
        // If a request was in flight when paused, its completion callback will
        // schedule the next job; otherwise schedule it now.
        if self.runner_running_request.is_none() {
            self.run_next_runner_job(window, cx);
        }
    }

    pub fn stop_runner(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(
            self.runner_status,
            RunnerStatus::Running | RunnerStatus::Paused
        ) {
            return;
        }
        self.runner_status = RunnerStatus::Stopped;
        self.runner_running_request = None;
        self.runner_current_attempt = 1;
        self.runner_run_id = self.runner_run_id.wrapping_add(1);
        self.push_runner_log(RunnerLogKind::Info, "已停止运行");
        self.restore_runner_vars_if_needed(window, cx);
        cx.notify();
    }

    fn capture_runner_var_baseline(&self) -> RunnerVarBaseline {
        RunnerVarBaseline {
            environments: self.environments.clone(),
            globals: self.globals.clone(),
            collections: self
                .collections
                .iter()
                .map(|c| (c.id.clone(), c.variables.clone()))
                .collect(),
        }
    }

    fn restore_runner_var_baseline(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(baseline) = self.runner_var_baseline.clone() else {
            return false;
        };
        let changed = apply_runner_var_baseline(
            &mut self.environments,
            &mut self.globals,
            &mut self.collections,
            &baseline,
        );
        if changed {
            self.rebuild_env_rows(window, cx);
            self.persist(cx);
        }
        changed
    }

    fn restore_runner_vars_if_needed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner_keep_session_variables {
            return;
        }
        if self.restore_runner_var_baseline(window, cx) {
            self.push_runner_log(RunnerLogKind::Info, "已恢复运行前变量（未保持会话变量）");
        }
    }

    fn stop_runner_with_reason(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        kind: RunnerLogKind,
        message: impl Into<String>,
    ) {
        self.runner_status = RunnerStatus::Stopped;
        self.runner_running_request = None;
        self.runner_current_attempt = 1;
        self.runner_run_id = self.runner_run_id.wrapping_add(1);
        self.push_runner_log(kind, message);
        self.push_runner_summary_log();
        self.restore_runner_vars_if_needed(window, cx);
        cx.notify();
    }

    fn push_runner_summary_log(&mut self) {
        let passed = self.runner_results.iter().filter(|r| r.passed()).count();
        let skipped = self.runner_results.iter().filter(|r| r.skipped).count();
        let failed = self
            .runner_results
            .len()
            .saturating_sub(passed + skipped);
        let total_tests: usize = self.runner_results.iter().map(|r| r.tests.len()).sum();
        let passed_asserts: usize = self
            .runner_results
            .iter()
            .map(|r| r.tests.iter().filter(|t| t.passed && !t.skipped).count())
            .sum();
        let skipped_part = if skipped > 0 {
            format!(" / {skipped} 跳过")
        } else {
            String::new()
        };
        self.push_runner_log(
            if failed == 0 {
                RunnerLogKind::Ok
            } else {
                RunnerLogKind::Fail
            },
            format!(
                "运行完成：{} 通过 / {} 失败{} · 断言 {}/{}",
                passed, failed, skipped_part, passed_asserts, total_tests
            ),
        );
    }

    fn schedule_next_runner_job(
        &mut self,
        window: &mut Window,
        delay_ms: u64,
        run_id: u64,
        cx: &mut Context<Self>,
    ) {
        if delay_ms == 0 {
            self.run_next_runner_job(window, cx);
            return;
        }
        let task = cx.background_spawn(async move {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        });
        cx.spawn_in(window, async move |this, cx| {
            task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.runner_run_id == run_id && this.runner_status == RunnerStatus::Running {
                    this.run_next_runner_job(window, cx);
                }
            });
        })
        .detach();
    }

    fn run_next_runner_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.runner_status != RunnerStatus::Running {
            return;
        }
        let Some(cid) = self.runner_active_collection_id() else {
            self.runner_status = RunnerStatus::Stopped;
            return;
        };
        let Some(collection) = self
            .collections
            .iter()
            .find(|c| c.id == cid)
            .cloned()
        else {
            return;
        };
        if collection.requests.is_empty()
            || self.runner_iteration == 0
            || self.runner_iteration > self.runner_iterations
            || self.runner_done >= RUNNER_MAX_JOBS
        {
            self.runner_status = RunnerStatus::Finished;
            self.runner_running_request = None;
            cx.notify();
            return;
        }
        if self.runner_collection_id.as_deref() != Some(collection.id.as_str()) {
            self.runner_status = RunnerStatus::Stopped;
            return;
        }
        // RUN-15: `pm.variables` local scope is isolated per iteration.
        if self.runner_local_iteration != self.runner_iteration {
            self.runner_local_iteration = self.runner_iteration;
            self.runner_local_vars.clear();
        }
        // RUN-04: reset script-modified variables once at the start of each new
        // iteration.
        if self.runner_reset_variables
            && self.runner_iteration > 1
            && self.runner_reset_applied_iteration != self.runner_iteration
        {
            self.runner_reset_applied_iteration = self.runner_iteration;
            self.restore_runner_var_baseline(window, cx);
            self.push_runner_log(
                RunnerLogKind::Info,
                format!(
                    "已重置变量到运行前状态（第 {} 次迭代）",
                    self.runner_iteration
                ),
            );
        }
        let req_index = self.runner_current_index.min(collection.requests.len() - 1);
        let job_iteration = self.runner_iteration;
        let mut request = collection.requests[req_index].clone();
        request.auth = effective_request_auth(&collection, &request);
        // SEC-02 / SEC-03: apply global proxy / TLS defaults to runner requests;
        // a request-level proxy still takes precedence.
        let network = self.network_config(cx);
        let (effective_proxy, proxy_warning) =
            effective_proxy_for_request(&network, &request.proxy);
        request.proxy = effective_proxy.unwrap_or_default();
        request.verify_tls = request.verify_tls && network.verify_tls;
        let runner_proxy_bypass = network_proxy_bypass(&network);
        let runner_ca_cert = {
            let v = network.ca_cert_path.trim();
            if v.is_empty() { None } else { Some(v.to_string()) }
        };
        let runner_client_cert = {
            let v = network.client_cert_path.trim();
            if v.is_empty() { None } else { Some(v.to_string()) }
        };
        let runner_client_cert_password = {
            let v = network.client_cert_password.trim();
            if v.is_empty() { None } else { Some(v.to_string()) }
        };
        if let Some(warning) = proxy_warning {
            self.push_runner_log(RunnerLogKind::Info, format!("代理配置提示：{warning}"));
        }
        let request_id = request.id.clone();
        let run_id = self.runner_run_id;
        let job_delay_ms = self.runner_delay_ms;
        self.runner_running_request = Some(request_id);
        let iteration_data = self
            .runner_data
            .as_ref()
            .and_then(|data| data.rows.get(job_iteration.saturating_sub(1)).cloned())
            .unwrap_or_default();
        let mut vars = self.variable_map_for(Some(&collection.id), cx);
        for (key, value) in &iteration_data {
            vars.insert(key.clone(), value.clone());
        }
        // RUN-15: local runner variables override env / collection / globals /
        // iteration data, without persisting them.
        for (key, value) in &self.runner_local_vars {
            vars.insert(key.clone(), value.clone());
        }
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }
        let mut script_vars = self.script_variables_for(Some(&collection.id), cx);
        script_vars.iteration_data = iteration_data;
        script_vars.local = self.runner_local_vars.clone();
        let mutation_cid = collection.id.clone();
        cx.notify();
        let (collection_pre_script, collection_test_script) =
            inherited_scripts_for_request(&collection, &request);
        let jar_cookies = self.cookies.clone();
        let cookie_jar_enabled = self.cookie_jar_enabled;
        let (script_timeout_ms, _) = self.script_timeout_setting(cx);
        let (script_memory_mb, _) = self.script_memory_limit_setting(cx);
        let script_memory_bytes = script_memory_mb as usize * 1024 * 1024;
        let scripts_enabled = self.scripts_enabled;
        let save_responses = self.runner_save_responses;
        let task = cx.background_spawn(async move {
            execute_runner_request(
                request,
                collection_pre_script,
                collection_test_script,
                job_iteration,
                vars,
                script_vars,
                jar_cookies,
                cookie_jar_enabled,
                script_timeout_ms,
                script_memory_bytes,
                scripts_enabled,
                save_responses,
                runner_proxy_bypass,
                runner_ca_cert,
                runner_client_cert,
                runner_client_cert_password,
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let output = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.runner_run_id != run_id
                    || !matches!(
                        this.runner_status,
                        RunnerStatus::Running | RunnerStatus::Paused
                    )
                {
                    return;
                }
                if !output.mutations.is_empty() {
                    // RUN-15: track local (`pm.variables`) mutations for the
                    // rest of this runner iteration without persisting them.
                    for m in &output.mutations {
                        if m.scope == "variables" {
                            let key = m.key.trim().to_string();
                            if key.is_empty() {
                                continue;
                            }
                            match &m.value {
                                Some(value) => {
                                    this.runner_local_vars.insert(key, value.clone());
                                }
                                None => {
                                    this.runner_local_vars.remove(&key);
                                }
                            }
                        }
                    }
                    this.apply_script_mutations(
                        &output.mutations,
                        Some(&mutation_cid),
                        window,
                        cx,
                    );
                }
                if this.cookie_jar_enabled {
                    if let Some(jar) = &output.cookie_jar {
                        this.apply_script_cookie_jar(jar);
                    } else if !output.set_cookies.is_empty() {
                        absorb_set_cookie_records(
                            &mut this.cookies,
                            &output.set_cookies,
                            now_unix(),
                        );
                    }
                }
                this.runner_done += 1;
                let attempt = this.runner_current_attempt;
                let mut result = output.result;
                result.attempt = attempt;
                let next_request = output.next_request;
                let time = now_hms();
                if result.skipped {
                    this.runner_logs.insert(
                        0,
                        RunnerLog {
                            time: time.clone(),
                            kind: RunnerLogKind::Info,
                            message: format!(
                                "↷ {} · 迭代 {} · 已跳过（pm.execution.skipRequest）",
                                result.request_name, result.iteration
                            ),
                        },
                    );
                } else {
                    this.runner_logs.insert(
                        0,
                        RunnerLog {
                            time: time.clone(),
                            kind: RunnerLogKind::Request,
                            message: format!(
                                "{} {}",
                                result.method,
                                redact_sensitive_url(&result.url)
                            ),
                        },
                    );
                }
                for entry in &result.logs {
                    this.runner_logs.insert(
                        0,
                        RunnerLog {
                            time: time.clone(),
                            kind: RunnerLogKind::Script,
                            message: format!("[{}] {}", entry.level, entry.message),
                        },
                    );
                }
                this.runner_logs.truncate(200);
                if !result.skipped {
                    let passed_tests = result.tests.iter().filter(|t| t.passed && !t.skipped).count();
                    let total_tests = result.tests.len();
                    let elapsed_text = result
                        .elapsed_ms
                        .map(|ms| format!("{ms} ms"))
                        .unwrap_or_else(|| "—".to_string());
                    let status_text = result
                        .status
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "—".to_string());
                    if let Some(err) = &result.error {
                        this.push_runner_log(
                            RunnerLogKind::Fail,
                            format!(
                                "✗ {} · 迭代 {} · {}",
                                result.request_name,
                                result.iteration,
                                err.lines().next().unwrap_or(err)
                            ),
                        );
                    }
                    if result.passed() {
                        this.push_runner_log(
                            RunnerLogKind::Ok,
                            format!(
                                "✓ {} · 迭代 {} · HTTP {} · {} · 断言 {}/{}",
                                result.request_name,
                                result.iteration,
                                status_text,
                                elapsed_text,
                                passed_tests,
                                total_tests
                            ),
                        );
                    } else {
                        this.push_runner_log(
                            RunnerLogKind::Fail,
                            format!(
                                "✗ {} · 迭代 {} · HTTP {} · 断言 {}/{}",
                                result.request_name,
                                result.iteration,
                                status_text,
                                passed_tests,
                                total_tests
                            ),
                        );
                    }
                }
                let script_error = runner_script_error(&result);
                let stop_now = this.runner_stop_on_script_error && script_error && !result.skipped;
                let request_failed = !result.passed() && !result.skipped;
                let max_attempts = this.runner_retries.saturating_add(1);
                let retry_reason = if runner_should_retry(&result, attempt, this.runner_retries) {
                    Some(
                        result
                            .error
                            .as_deref()
                            .and_then(|e| e.lines().next())
                            .or_else(|| {
                                result
                                    .tests
                                    .iter()
                                    .find(|t| !t.passed)
                                    .map(|t| t.name.as_str())
                            })
                            .unwrap_or("请求失败")
                            .to_string(),
                    )
                } else {
                    None
                };
                let retry_name = result.request_name.clone();
                this.runner_results.insert(0, result);
                this.runner_running_request = None;
                this.persist(cx);
                if let Some(reason) = retry_reason {
                    this.runner_current_attempt = attempt.saturating_add(1);
                    this.runner_current_index = req_index;
                    this.runner_iteration = job_iteration;
                    this.push_runner_log(
                        RunnerLogKind::Info,
                        format!(
                            "请求「{retry_name}」第 {attempt}/{max_attempts} 次尝试失败（{reason}），开始重试"
                        ),
                    );
                    if this.runner_status == RunnerStatus::Running {
                        cx.notify();
                        this.schedule_next_runner_job(window, job_delay_ms, run_id, cx);
                    } else {
                        // Paused: resume_runner retries the same request.
                        cx.notify();
                    }
                    return;
                }
                this.runner_current_attempt = 1;
                if stop_now {
                    this.stop_runner_with_reason(
                        window,
                        cx,
                        RunnerLogKind::Fail,
                        "检测到脚本错误，已按配置停止运行",
                    );
                    return;
                }
                if request_failed && !this.runner_continue_on_error {
                    this.stop_runner_with_reason(
                        window,
                        cx,
                        RunnerLogKind::Fail,
                        "检测到请求失败，已按配置停止运行",
                    );
                    return;
                }
                if this.runner_done >= RUNNER_MAX_JOBS {
                    this.stop_runner_with_reason(
                        window,
                        cx,
                        RunnerLogKind::Fail,
                        format!("已达到最大执行步数（{RUNNER_MAX_JOBS}），已停止运行"),
                    );
                    return;
                }
                let requests: Vec<RequestData> = this
                    .collections
                    .iter()
                    .find(|c| c.id == mutation_cid)
                    .map(|c| c.requests.clone())
                    .unwrap_or_default();
                match resolve_runner_next(
                    &requests,
                    req_index,
                    job_iteration,
                    this.runner_iterations,
                    next_request.as_ref(),
                ) {
                    RunnerAdvance::Next { index, iteration } => {
                        this.runner_current_index = index;
                        this.runner_iteration = iteration;
                        if this.runner_status == RunnerStatus::Running {
                            cx.notify();
                            this.schedule_next_runner_job(window, job_delay_ms, run_id, cx);
                        } else {
                            // Paused: the result is recorded; resume_runner schedules the next job.
                            cx.notify();
                        }
                    }
                    RunnerAdvance::Finished => {
                        this.runner_status = RunnerStatus::Finished;
                        this.push_runner_summary_log();
                        this.restore_runner_vars_if_needed(window, cx);
                        cx.notify();
                    }
                    RunnerAdvance::StopByScript => {
                        this.stop_runner_with_reason(
                            window,
                            cx,
                            RunnerLogKind::Info,
                            "脚本请求停止运行（setNextRequest(null)）",
                        );
                    }
                    RunnerAdvance::UnknownTarget(target) => {
                        this.stop_runner_with_reason(
                            window,
                            cx,
                            RunnerLogKind::Fail,
                            format!("setNextRequest 未找到请求「{target}」，已停止运行"),
                        );
                    }
                }
            });
        })
        .detach();
    }

    /* ----------------------------- webdav sync ----------------------------- */

    /// Snapshot of the global proxy / TLS settings (SEC-02 / SEC-03).
    pub fn network_config(&self, cx: &App) -> NetworkSettingsData {
        NetworkSettingsData {
            proxy_mode: self.network_proxy_mode.id().to_string(),
            proxy_host: self
                .network_proxy_host_input
                .read(cx)
                .value()
                .trim()
                .to_string(),
            proxy_port: self
                .network_proxy_port_input
                .read(cx)
                .value()
                .trim()
                .to_string(),
            proxy_username: self
                .network_proxy_user_input
                .read(cx)
                .value()
                .trim()
                .to_string(),
            proxy_password: self.network_proxy_pass_input.read(cx).value().to_string(),
            proxy_bypass: self
                .network_proxy_bypass_input
                .read(cx)
                .value()
                .trim()
                .to_string(),
            verify_tls: self.network_verify_tls,
            ca_cert_path: self.network_ca_cert_input.read(cx).value().trim().to_string(),
            client_cert_path: self
                .network_client_cert_input
                .read(cx)
                .value()
                .trim()
                .to_string(),
            client_cert_password: self
                .network_client_cert_pass_input
                .read(cx)
                .value()
                .to_string(),
        }
    }

    /// SEC-04: pick a custom root CA PEM bundle for the global network settings.
    pub fn pick_network_ca_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择自定义 CA 证书（PEM）".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.network_ca_cert_input
                        .update(cx, |state, cx| state.set_value(text, window, cx));
                    this.persist(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// SEC-04: pick a client certificate (PKCS#12 / PEM) for network settings.
    pub fn pick_network_client_cert_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择客户端证书（.p12 / .pfx / .pem）".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.network_client_cert_input
                        .update(cx, |state, cx| state.set_value(text, window, cx));
                    this.persist(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn set_network_proxy_mode(&mut self, mode: NetworkProxyMode, cx: &mut Context<Self>) {
        if self.network_proxy_mode == mode {
            return;
        }
        self.network_proxy_mode = mode;
        self.persist(cx);
        cx.notify();
    }

    /// SEC-03: global TLS certificate verification switch (default on).
    pub fn toggle_network_verify_tls(&mut self, cx: &mut Context<Self>) {
        self.network_verify_tls = !self.network_verify_tls;
        self.persist(cx);
        cx.notify();
    }

    /// Parse the cleanup policy inputs (DATA-12), returning normalized values
    /// and any clamping / invalid-input warnings.
    pub fn cleanup_policy_setting(&self, cx: &App) -> (CleanupPolicyData, Vec<String>) {
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let mut warnings = Vec::new();
        let (history_max, w) = parse_cleanup_limit(&read(&self.cleanup_history_max_input), 1, 500, MAX_HISTORY as u32, "历史记录最大条数");
        warnings.extend(w);
        let (snapshot_max, w) = parse_cleanup_limit(&read(&self.cleanup_snapshot_max_input), 1, 100, MAX_SNAPSHOTS as u32, "响应快照最大条数");
        warnings.extend(w);
        let (trash_max, w) = parse_cleanup_limit(&read(&self.cleanup_trash_max_input), 1, 100, MAX_TRASH as u32, "回收站最大条数");
        warnings.extend(w);
        let (history_retention_days, w) = parse_cleanup_limit(&read(&self.cleanup_history_days_input), 0, 3650, 0, "历史记录保留天数");
        warnings.extend(w);
        let (snapshot_retention_days, w) = parse_cleanup_limit(&read(&self.cleanup_snapshot_days_input), 0, 3650, 0, "响应快照保留天数");
        warnings.extend(w);
        let (runner_log_max, w) = parse_cleanup_limit(&read(&self.cleanup_runner_log_input), 20, 2000, 200, "Runner 日志最大条数");
        warnings.extend(w);
        let (sync_log_max, w) = parse_cleanup_limit(&read(&self.cleanup_sync_log_input), 10, 500, 50, "同步日志最大条数");
        warnings.extend(w);
        (
            CleanupPolicyData {
                history_max,
                snapshot_max,
                trash_max,
                history_retention_days,
                snapshot_retention_days,
                runner_log_max,
                sync_log_max,
            }
            .normalized(),
            warnings,
        )
    }

    fn write_cleanup_inputs(
        &self,
        policy: &CleanupPolicyData,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (input, value) in [
            (&self.cleanup_history_max_input, policy.history_max.to_string()),
            (&self.cleanup_snapshot_max_input, policy.snapshot_max.to_string()),
            (&self.cleanup_trash_max_input, policy.trash_max.to_string()),
            (
                &self.cleanup_history_days_input,
                policy.history_retention_days.to_string(),
            ),
            (
                &self.cleanup_snapshot_days_input,
                policy.snapshot_retention_days.to_string(),
            ),
            (&self.cleanup_runner_log_input, policy.runner_log_max.to_string()),
            (&self.cleanup_sync_log_input, policy.sync_log_max.to_string()),
        ] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }

    /// DATA-12: apply the edited cleanup policy immediately to persisted data
    /// and session logs, normalize the inputs and report removed counts.
    pub fn apply_cleanup_policy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (policy, warnings) = self.cleanup_policy_setting(cx);
        self.cleanup_policy = policy.clone();
        self.write_cleanup_inputs(&policy, window, cx);
        let mut state = self.current_state_data(cx);
        let report = enforce_retention(&mut state, now_unix_ms() as u64);
        self.history = state.history;
        self.snapshots = state.snapshots;
        self.trash = state.trash;
        let runner_before = self.runner_logs.len();
        self.runner_logs.truncate(policy.runner_log_max as usize);
        let sync_before = self.sync_logs.len();
        self.sync_logs.truncate(policy.sync_log_max as usize);
        let logs_removed =
            runner_before.saturating_sub(self.runner_logs.len()) + sync_before.saturating_sub(self.sync_logs.len());
        self.persist(cx);
        let total = report.total() + logs_removed;
        let mut message = if total == 0 {
            format!(
                "已应用清理策略；当前没有需要清理的记录（历史 {} / {}，快照 {} / {}，回收站 {} / {}）",
                self.history.len(),
                policy.history_max,
                self.snapshots.len(),
                policy.snapshot_max,
                self.trash.len(),
                policy.trash_max
            )
        } else {
            format!(
                "已清理：历史 -{}、响应快照 -{}、回收站 -{}、日志 -{}；当前历史 {} / {}，快照 {} / {}，回收站 {} / {}",
                report.history_removed,
                report.snapshots_removed,
                report.trash_removed,
                logs_removed,
                self.history.len(),
                policy.history_max,
                self.snapshots.len(),
                policy.snapshot_max,
                self.trash.len(),
                policy.trash_max
            )
        };
        if !warnings.is_empty() {
            message.push_str("；已规范化输入：");
            message.push_str(&warnings.join("；"));
        }
        self.cleanup_feedback = Some((true, message));
        self.push_toast(ToastTone::Success, "清理策略已应用", cx);
        cx.notify();
    }

    pub fn reset_cleanup_policy_defaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let policy = CleanupPolicyData::default().normalized();
        self.cleanup_policy = policy.clone();
        self.write_cleanup_inputs(&policy, window, cx);
        self.persist(cx);
        self.cleanup_feedback = Some((
            true,
            "已恢复默认清理策略：历史 50 / 快照 20 / 回收站 50，保留天数不限，Runner 日志 200 / 同步日志 50。"
                .into(),
        ));
        self.push_toast(ToastTone::Info, "已恢复默认清理策略", cx);
        cx.notify();
    }

    /// Parse automatic backup inputs (DATA-05), preserving toggle flags and
    /// last backup timestamp.
    pub fn auto_backup_setting(&self, cx: &App) -> (AutoBackupData, Vec<String>) {
        let mut warnings = Vec::new();
        let raw_interval = self
            .auto_backup_interval_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let (interval_minutes, warning) =
            parse_cleanup_limit(&raw_interval, 1, 1440, 30, "自动备份间隔（分钟）");
        warnings.extend(warning);
        let raw_max = self
            .auto_backup_max_files_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let (max_files, warning) =
            parse_cleanup_limit(&raw_max, 1, 100, 10, "自动备份保留文件数");
        warnings.extend(warning);
        (
            AutoBackupData {
                enabled: self.auto_backup.enabled,
                interval_minutes,
                max_files,
                include_history: self.auto_backup.include_history,
                include_credentials: self.auto_backup.include_credentials,
                last_backup_ms: self.auto_backup.last_backup_ms,
            }
            .normalized(),
            warnings,
        )
    }

    pub fn toggle_auto_backup_enabled(&mut self, cx: &mut Context<Self>) {
        self.auto_backup.enabled = !self.auto_backup.enabled;
        if self.auto_backup.enabled {
            // Force an immediate first backup on enable.
            self.auto_backup.last_backup_ms = 0;
        }
        self.persist(cx);
        if self.auto_backup.enabled {
            let ok = self
                .auto_backup_feedback
                .as_ref()
                .map(|(ok, _)| *ok)
                .unwrap_or(false);
            if ok {
                self.push_toast(ToastTone::Success, "已启用自动备份并创建首个备份", cx);
            } else {
                self.push_toast(ToastTone::Info, "已启用自动备份", cx);
            }
        } else {
            self.auto_backup_feedback =
                Some((true, "已关闭自动备份；已有 backups/ 目录文件保留".into()));
            self.push_toast(ToastTone::Info, "已关闭自动备份", cx);
        }
        cx.notify();
    }

    pub fn toggle_auto_backup_history(&mut self, cx: &mut Context<Self>) {
        self.auto_backup.include_history = !self.auto_backup.include_history;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_auto_backup_credentials(&mut self, cx: &mut Context<Self>) {
        self.auto_backup.include_credentials = !self.auto_backup.include_credentials;
        self.persist(cx);
        if self.auto_backup.include_credentials {
            self.push_toast(
                ToastTone::Info,
                "自动备份将包含明文凭据，请妥善保管 backups/ 目录",
                cx,
            );
        }
        cx.notify();
    }

    /// Manually create one `.apilogue` backup snapshot now (works even when
    /// automatic backup is disabled).
    pub fn backup_now(&mut self, cx: &mut Context<Self>) {
        if self.instance_lock.is_none() {
            self.auto_backup_feedback =
                Some((false, "只读模式：未持有数据目录写锁，无法创建备份".into()));
            self.push_toast(ToastTone::Error, "只读模式下无法创建备份", cx);
            cx.notify();
            return;
        }
        let state = self.current_state_data(cx);
        let now = now_unix_ms() as u64;
        let settings = self.auto_backup.normalized();
        match write_backup_bundle(
            &state,
            &self.data_dir,
            settings.include_history,
            settings.include_credentials,
            now,
            settings.max_files,
        ) {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.display().to_string());
                let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                self.auto_backup.last_backup_ms = now;
                self.auto_backup_feedback = Some((
                    true,
                    format!("已创建备份 backups/{name}（{} 字节，保留最近 {} 个）", size, settings.max_files),
                ));
                self.persist(cx);
                self.push_toast(ToastTone::Success, "已创建配置备份", cx);
            }
            Err(err) => {
                self.auto_backup_feedback = Some((false, format!("创建备份失败：{err}")));
                self.push_toast(ToastTone::Error, "创建配置备份失败", cx);
            }
        }
        cx.notify();
    }

    /// DATA-10: recompute the mode label for the active data directory.
    fn refresh_data_dir_mode(&mut self) {
        self.data_dir_mode = apilogue_storage::data_dir_mode_for(
            &self.data_dir,
            std::env::var("APILOGUE_DATA_DIR").ok().as_deref(),
            apilogue_storage::current_exe_dir().as_deref(),
            &apilogue_storage::platform_data_dir(),
        );
    }

    /* ----------------------------- local Mock Server (MOCK-02/03/07/08) ----------------------------- */

    /// Parse the Mock configuration inputs while keeping flags / rules.
    pub fn mock_setting(&self, cx: &App) -> (MockSettingsData, Vec<String>) {
        let mut warnings = Vec::new();
        let raw_port = self.mock_port_input.read(cx).value().trim().to_string();
        let (port, warning) = parse_cleanup_limit(&raw_port, 1, 65_535, 18080, "Mock 服务端口");
        warnings.extend(warning);
        let raw_delay = self.mock_delay_input.read(cx).value().trim().to_string();
        let (delay_ms, warning) =
            parse_cleanup_limit(&raw_delay, 0, 60_000, 0, "Mock 默认延迟（毫秒）");
        warnings.extend(warning);
        (
            MockSettingsData {
                port: port as u16,
                auto_port: self.mock.auto_port,
                cors_enabled: self.mock.cors_enabled,
                default_delay_ms: delay_ms,
                environment_id: self.mock.environment_id.clone(),
                https_enabled: self.mock.https_enabled,
                identity_path: self
                    .mock_identity_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string(),
                identity_password: self
                    .mock_identity_pass_input
                    .read(cx)
                    .value()
                    .to_string(),
                rules: self.mock.rules.clone(),
            }
            .normalized(),
            warnings,
        )
    }

    pub fn toggle_mock_auto_port(&mut self, cx: &mut Context<Self>) {
        self.mock.auto_port = !self.mock.auto_port;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_mock_cors(&mut self, cx: &mut Context<Self>) {
        self.mock.cors_enabled = !self.mock.cors_enabled;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_mock_https(&mut self, cx: &mut Context<Self>) {
        self.mock.https_enabled = !self.mock.https_enabled;
        self.persist(cx);
        cx.notify();
    }

    /// Empty id / `"active"` means follow the active environment at start.
    pub fn set_mock_environment(&mut self, environment_id: &str, cx: &mut Context<Self>) {
        self.mock.environment_id = environment_id.to_string();
        self.persist(cx);
        cx.notify();
    }

    pub fn pick_mock_identity_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 Mock HTTPS 服务器证书（PKCS#12）".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.mock_identity_input
                        .update(cx, |state, cx| state.set_value(text, window, cx));
                    this.persist(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn load_mock_rule_into_form(
        &mut self,
        rule_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rule) = self.mock.rules.iter().find(|r| r.id == rule_id).cloned() else {
            return;
        };
        self.mock_selected_rule = Some(rule.id.clone());
        self.mock_rule_name_input
            .update(cx, |s, cx| s.set_value(rule.name.clone(), window, cx));
        self.mock_rule_method_input
            .update(cx, |s, cx| s.set_value(rule.method.clone(), window, cx));
        self.mock_rule_path_input
            .update(cx, |s, cx| s.set_value(rule.path.clone(), window, cx));
        self.mock_rule_example_input
            .update(cx, |s, cx| s.set_value(rule.example_name.clone(), window, cx));
        self.mock_rule_status_input
            .update(cx, |s, cx| s.set_value(if rule.status == 0 { String::new() } else { rule.status.to_string() }, window, cx));
        self.mock_rule_delay_input
            .update(cx, |s, cx| s.set_value(if rule.delay_ms == 0 { String::new() } else { rule.delay_ms.to_string() }, window, cx));
        cx.notify();
    }

    pub fn select_mock_rule(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load_mock_rule_into_form(id, window, cx);
    }

    /// Add rules for every request that has saved response examples and no rule
    /// yet (MOCK-02): request name as rule name, empty overrides = derived.
    pub fn add_mock_rules_from_examples(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut added: Vec<MockRuleData> = Vec::new();
        for collection in &self.collections {
            for request in &collection.requests {
                if request.examples.is_empty() {
                    continue;
                }
                let exists = self.mock.rules.iter().any(|rule| {
                    rule.collection_id == collection.id && rule.request_id == request.id
                });
                if exists {
                    continue;
                }
                added.push(MockRuleData {
                    id: new_id("mock-rule"),
                    name: request.name.clone(),
                    collection_id: collection.id.clone(),
                    request_id: request.id.clone(),
                    example_name: String::new(),
                    method: String::new(),
                    path: String::new(),
                    status: 0,
                    delay_ms: 0,
                    enabled: true,
                });
            }
        }
        if added.is_empty() {
            self.mock_feedback = Some((
                true,
                "没有新的响应示例可生成规则（可先在响应工具栏保存响应示例，或已有规则已覆盖全部示例请求）".into(),
            ));
            self.push_toast(ToastTone::Info, "没有可新增的 Mock 规则", cx);
            cx.notify();
            return;
        }
        let count = added.len();
        let first_id = added[0].id.clone();
        self.mock.rules.extend(added);
        self.persist(cx);
        self.load_mock_rule_into_form(&first_id, window, cx);
        self.mock_feedback = Some((
            true,
            format!("已从响应示例添加 {count} 条 Mock 规则；可继续调整示例名 / 方法 / 路径 / 状态码 / 延迟"),
        ));
        self.push_toast(ToastTone::Success, format!("已添加 {count} 条 Mock 规则"), cx);
        cx.notify();
    }

    pub fn toggle_mock_rule(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(rule) = self.mock.rules.iter_mut().find(|r| r.id == id) {
            rule.enabled = !rule.enabled;
            self.persist(cx);
        }
        cx.notify();
    }

    pub fn delete_mock_rule(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.mock.rules.len();
        self.mock.rules.retain(|rule| rule.id != id);
        if before == self.mock.rules.len() {
            return;
        }
        if self.mock_selected_rule.as_deref() == Some(id) {
            self.mock_selected_rule = None;
            for input in [
                &self.mock_rule_name_input,
                &self.mock_rule_method_input,
                &self.mock_rule_path_input,
                &self.mock_rule_example_input,
                &self.mock_rule_status_input,
                &self.mock_rule_delay_input,
            ] {
                input.update(cx, |s, cx| s.set_value(String::new(), window, cx));
            }
        }
        self.mock_feedback = Some((true, "已删除 Mock 规则（重新启动服务后生效）".into()));
        self.persist(cx);
        self.push_toast(ToastTone::Info, "已删除 Mock 规则", cx);
        cx.notify();
    }

    pub fn save_mock_rule(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.mock_selected_rule.clone() else {
            self.mock_feedback = Some((false, "请先在左侧选择一条 Mock 规则".into()));
            self.push_toast(ToastTone::Error, "请先选择 Mock 规则", cx);
            cx.notify();
            return;
        };
        let status_raw = self.mock_rule_status_input.read(cx).value().trim().to_string();
        let status = if status_raw.is_empty() || status_raw == "0" {
            0u16
        } else {
            match status_raw.parse::<u16>() {
                Ok(value) if (100..=599).contains(&value) => value,
                _ => {
                    self.mock_feedback = Some((false, format!("状态码覆盖无效：`{status_raw}`（需为 100–599 或留空）")));
                    self.push_toast(ToastTone::Error, "Mock 规则状态码无效", cx);
                    cx.notify();
                    return;
                }
            }
        };
        let delay_raw = self.mock_rule_delay_input.read(cx).value().trim().to_string();
        let delay_ms = if delay_raw.is_empty() {
            0u32
        } else {
            match delay_raw.parse::<u32>() {
                Ok(value) if value <= 60_000 => value,
                _ => {
                    self.mock_feedback = Some((false, format!("延迟无效：`{delay_raw}`（需为 0–60000 毫秒或留空）")));
                    self.push_toast(ToastTone::Error, "Mock 规则延迟无效", cx);
                    cx.notify();
                    return;
                }
            }
        };
        let name = self.mock_rule_name_input.read(cx).value().trim().to_string();
        let method = self
            .mock_rule_method_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_uppercase();
        let path = self.mock_rule_path_input.read(cx).value().trim().to_string();
        let example_name = self
            .mock_rule_example_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if let Some(rule) = self.mock.rules.iter_mut().find(|r| r.id == id) {
            if !name.is_empty() {
                rule.name = name;
            }
            rule.method = method;
            rule.path = path;
            rule.example_name = example_name;
            rule.status = status;
            rule.delay_ms = delay_ms;
        }
        let label = self
            .mock
            .rules
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        self.mock_feedback = Some((
            true,
            format!("已保存 Mock 规则「{label}」（服务运行中时需重新启动生效）"),
        ));
        self.persist(cx);
        self.push_toast(ToastTone::Success, "已保存 Mock 规则", cx);
        cx.notify();
    }

    /// Enabled globals + selected environment variables for Mock templates.
    fn mock_variables(&self, cx: &App) -> BTreeMap<String, String> {
        let mut vars = BTreeMap::new();
        let globals: Vec<VariableData> = if self.viewing_global {
            self.current_env_variables(cx)
        } else {
            self.globals.clone()
        };
        for var in globals {
            if var.enabled && !var.key.trim().is_empty() {
                vars.insert(var.key.trim().to_string(), var.value);
            }
        }
        let selected = if self.mock.environment_id.trim().is_empty() {
            self.active_environment.as_str()
        } else {
            self.mock.environment_id.trim()
        };
        let env_vars: Vec<VariableData> = if !self.viewing_global
            && selected == self.active_environment
        {
            self.current_env_variables(cx)
        } else {
            self.environments
                .iter()
                .find(|env| env.id == selected)
                .map(|env| env.variables.clone())
                .unwrap_or_default()
        };
        for var in env_vars {
            if var.enabled && !var.key.trim().is_empty() {
                vars.insert(var.key.trim().to_string(), var.value);
            }
        }
        vars
    }

    /// Build server routes from enabled rules + saved response examples.
    /// Returns routes plus skipped-rule warnings (missing request / example).
    fn build_mock_routes(&self, cx: &App) -> (Vec<apilogue_mock::MockRoute>, Vec<String>) {
        let vars = self.mock_variables(cx);
        let mut routes = Vec::new();
        let mut warnings = Vec::new();
        for rule in &self.mock.rules {
            if !rule.enabled {
                continue;
            }
            let label = if rule.name.trim().is_empty() {
                rule.id.clone()
            } else {
                rule.name.clone()
            };
            let Some(request) = self
                .collections
                .iter()
                .find(|c| c.id == rule.collection_id)
                .and_then(|c| c.requests.iter().find(|r| r.id == rule.request_id))
            else {
                warnings.push(format!("规则「{label}」引用的请求已不存在，已跳过"));
                continue;
            };
            let Some(example) = find_example_for_rule(&request.examples, &rule.example_name)
                .cloned()
            else {
                warnings.push(format!(
                    "规则「{label}」未找到示例「{}」，已跳过",
                    rule.example_name.trim()
                ));
                continue;
            };
            let method = if rule.method.trim().is_empty() {
                request.method.trim().to_ascii_uppercase()
            } else {
                rule.method.trim().to_ascii_uppercase()
            };
            let path = if rule.path.trim().is_empty() {
                derive_mock_path(&request.url, &vars)
            } else {
                rule.path.trim().to_string()
            };
            let mut route_vars = vars.clone();
            for path_var in &request.path_vars {
                if !path_var.name.trim().is_empty() {
                    let resolved =
                        apilogue_core::resolve_template(path_var.value.trim(), &vars).text;
                    if !resolved.is_empty() {
                        route_vars.insert(path_var.name.trim().to_string(), resolved);
                    }
                }
            }
            let mut headers: Vec<(String, String)> = example
                .headers
                .iter()
                .filter(|(name, _)| {
                    !matches!(
                        name.trim().to_ascii_lowercase().as_str(),
                        "content-length" | "connection" | "transfer-encoding" | "keep-alive"
                    )
                })
                .cloned()
                .collect();
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            {
                headers.push(("Content-Type".into(), "application/json; charset=utf-8".into()));
            }
            let status = if rule.status != 0 {
                rule.status
            } else {
                example.status.max(100)
            };
            let delay_ms = if rule.delay_ms > 0 {
                rule.delay_ms as u64
            } else {
                self.mock.default_delay_ms as u64
            };
            routes.push(apilogue_mock::MockRoute {
                id: rule.id.clone(),
                name: if rule.name.trim().is_empty() {
                    request.name.clone()
                } else {
                    rule.name.clone()
                },
                method,
                path,
                status,
                headers,
                body: example.body_text.clone(),
                delay_ms,
                variables: route_vars,
            });
        }
        (routes, warnings)
    }

    pub fn start_mock_server(&mut self, cx: &mut Context<Self>) {
        if self.mock_server.is_some() {
            self.mock_feedback = Some((true, "Mock 服务已在运行中".into()));
            cx.notify();
            return;
        }
        let (settings, mut warnings) = self.mock_setting(cx);
        self.mock = settings.clone();
        let (routes, route_warnings) = self.build_mock_routes(cx);
        warnings.extend(route_warnings);
        let tls = if settings.https_enabled {
            let path = self
                .mock_identity_input
                .read(cx)
                .value()
                .trim()
                .to_string();
            if path.is_empty() {
                self.mock_feedback = Some((
                    false,
                    "已启用 HTTPS，但未选择 PKCS#12 服务器证书（.p12 / .pfx）".into(),
                ));
                self.push_toast(ToastTone::Error, "Mock HTTPS 证书未配置", cx);
                cx.notify();
                return;
            }
            Some(apilogue_mock::MockTlsConfig {
                p12_path: path,
                password: self.mock_identity_pass_input.read(cx).value().to_string(),
            })
        } else {
            None
        };
        let config = apilogue_mock::MockServerConfig {
            port: settings.port,
            auto_port: settings.auto_port,
            cors_enabled: settings.cors_enabled,
            routes: routes.clone(),
            tls,
        };
        match apilogue_mock::MockServer::start(config) {
            Ok(server) => {
                self.mock_base_url = server.base_url();
                let port = server.local_addr().port();
                let skipped = if warnings.is_empty() {
                    String::new()
                } else {
                    format!("；已跳过：{}", warnings.join("；"))
                };
                let message = format!(
                    "Mock 服务已启动：{}（{} 条路由，监听 127.0.0.1:{}{}）{skipped}",
                    self.mock_base_url,
                    routes.len(),
                    port,
                    if settings.cors_enabled {
                        "，CORS 开启"
                    } else {
                        "，CORS 关闭"
                    }
                );
                self.mock_server = Some(server);
                self.mock_feedback = Some((true, message));
                self.persist(cx);
                self.push_toast(ToastTone::Success, "Mock 服务已启动", cx);
            }
            Err(err) => {
                self.mock_feedback = Some((false, format!("Mock 服务启动失败：{err}")));
                self.push_toast(ToastTone::Error, "Mock 服务启动失败", cx);
            }
        }
        cx.notify();
    }

    pub fn stop_mock_server(&mut self, cx: &mut Context<Self>) {
        if let Some(server) = self.mock_server.take() {
            server.shutdown();
            self.mock_base_url.clear();
            self.mock_feedback = Some((true, "Mock 服务已停止".into()));
            self.push_toast(ToastTone::Info, "Mock 服务已停止", cx);
        } else {
            self.mock_feedback = Some((true, "当前没有运行中的 Mock 服务".into()));
        }
        cx.notify();
    }

    pub fn clear_mock_logs(&mut self, cx: &mut Context<Self>) {
        if let Some(server) = &self.mock_server {
            server.clear_logs();
        }
        cx.notify();
    }

    pub fn refresh_mock_logs(&mut self, cx: &mut Context<Self>) {
        // Logs are pulled directly from the running server during render;
        // this just triggers a repaint.
        cx.notify();
    }

    /// DATA-13: copy a Markdown summary of the data directory layout / backup
    /// rules to the clipboard.
    pub fn copy_data_directory_structure(&mut self, cx: &mut Context<Self>) {
        let text = data_directory_structure_markdown(&self.data_dir);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.push_toast(ToastTone::Success, "已复制数据目录结构说明", cx);
        cx.notify();
    }

    /// DATA-11: try to take the exclusive instance write lock for `data_dir`.
    fn acquire_instance_lock(&mut self) -> bool {
        match apilogue_storage::InstanceLock::acquire(&self.data_dir) {
            Ok(lock) => {
                self.instance_lock = Some(lock);
                self.instance_lock_holder = None;
                self.instance_lock_error = None;
                self.lock_feedback = Some((true, "已获取数据目录写锁，本地写入可用".into()));
                true
            }
            Err(apilogue_storage::LockError::Locked { info }) => {
                self.instance_lock = None;
                let detail = info
                    .as_ref()
                    .map(|info| format!("（PID {}）", info.pid))
                    .unwrap_or_default();
                self.instance_lock_error = Some("数据目录已被其他实例占用".into());
                self.lock_feedback = Some((
                    false,
                    format!("数据目录已被其他 Apilogue 实例{detail}占用，仍处于只读模式；关闭该实例后重试"),
                ));
                self.instance_lock_holder = info;
                false
            }
            Err(apilogue_storage::LockError::Io(err)) => {
                self.instance_lock = None;
                self.instance_lock_holder = None;
                self.instance_lock_error = Some(err.clone());
                self.lock_feedback =
                    Some((false, format!("无法获取数据目录写锁：{err}；仍处于只读模式")));
                false
            }
        }
    }

    /// DATA-11: retry acquiring the instance write lock after the holder exits.
    pub fn retry_instance_lock(&mut self, cx: &mut Context<Self>) {
        if self.instance_lock.is_some() {
            self.lock_feedback = Some((true, "当前实例已持有数据目录写锁".into()));
            self.push_toast(ToastTone::Info, "已持有数据目录写锁", cx);
            cx.notify();
            return;
        }
        if self.acquire_instance_lock() {
            self.persist(cx);
            self.push_toast(ToastTone::Success, "已获取数据目录写锁，恢复正常写入", cx);
        } else {
            self.push_toast(ToastTone::Error, "数据目录仍被占用，保持只读模式", cx);
        }
        cx.notify();
    }

    /// DATA-10: switch the active data directory, migrating existing local
    /// data (state / layout / draft / backups / git) into the target. When
    /// `remember_custom` is set the pointer is written into the platform
    /// default directory so the choice survives restarts (unless overridden
    /// by `APILOGUE_DATA_DIR` or portable mode).
    pub fn apply_data_dir(&mut self, target: PathBuf, remember_custom: bool, cx: &mut Context<Self>) {
        if target.as_os_str().is_empty() {
            self.data_dir_feedback = Some((false, "数据目录路径不能为空".into()));
            self.push_toast(ToastTone::Error, "数据目录路径无效", cx);
            cx.notify();
            return;
        }
        if target == self.data_dir {
            if remember_custom {
                if let Err(err) = apilogue_storage::save_data_location(
                    &apilogue_storage::platform_data_dir(),
                    &target,
                ) {
                    self.data_dir_feedback = Some((false, format!("无法保存数据目录设置：{err}")));
                } else {
                    self.data_dir_feedback = Some((true, "当前已使用该数据目录".into()));
                }
            }
            self.refresh_data_dir_mode();
            cx.notify();
            return;
        }
        if let Err(err) = std::fs::create_dir_all(&target) {
            self.data_dir_feedback = Some((
                false,
                format!("无法创建数据目录 {}：{err}", target.display()),
            ));
            self.push_toast(ToastTone::Error, "切换数据目录失败", cx);
            cx.notify();
            return;
        }
        let previous = self.data_dir.clone();
        let copied = match apilogue_storage::copy_data_dir(&previous, &target) {
            Ok(count) => count,
            Err(err) => {
                self.data_dir_feedback = Some((
                    false,
                    format!("迁移本地数据失败：{err}（仍使用原目录 {}）", previous.display()),
                ));
                self.push_toast(ToastTone::Error, "迁移本地数据失败", cx);
                cx.notify();
                return;
            }
        };
        if remember_custom {
            if let Err(err) = apilogue_storage::save_data_location(
                &apilogue_storage::platform_data_dir(),
                &target,
            ) {
                self.data_dir_feedback = Some((false, format!("无法保存数据目录设置：{err}")));
                self.push_toast(ToastTone::Error, "切换数据目录失败", cx);
                cx.notify();
                return;
            }
        }
        // Release the old directory's write lock and take the new one.
        self.instance_lock = None;
        self.instance_lock_holder = None;
        self.instance_lock_error = None;
        self.lock_feedback = None;
        self.data_dir = target.clone();
        let writable = self.acquire_instance_lock();
        self.refresh_data_dir_mode();
        self.auto_backup_feedback = None;
        self.cleanup_feedback = None;
        if writable {
            self.persist(cx);
        }
        let mut message = format!(
            "已切换数据目录到 {}，并迁移 {copied} 个文件（原目录 {} 保留为备份）",
            target.display(),
            previous.display()
        );
        if !writable {
            message.push_str("；目标目录写锁被占用，当前只读");
        }
        self.data_dir_feedback = Some((writable, message));
        self.push_toast(
            if writable {
                ToastTone::Success
            } else {
                ToastTone::Info
            },
            if writable {
                "数据目录已切换"
            } else {
                "数据目录已切换（只读）"
            },
            cx,
        );
        cx.notify();
    }

    /// DATA-10: open the native directory picker and switch to the chosen dir.
    pub fn pick_data_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("选择数据目录".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let _ = this.update_in(cx, |this, _window, cx| {
                    this.apply_data_dir(path, true, cx);
                });
            }
        })
        .detach();
    }

    /// DATA-10: clear the custom pointer and migrate data back to the default
    /// (platform / portable / env) data directory.
    pub fn reset_data_directory(&mut self, cx: &mut Context<Self>) {
        if let Err(err) =
            apilogue_storage::clear_data_location(&apilogue_storage::platform_data_dir())
        {
            self.data_dir_feedback = Some((false, format!("无法清除自定义目录设置：{err}")));
            self.push_toast(ToastTone::Error, "恢复默认数据目录失败", cx);
            cx.notify();
            return;
        }
        let target = apilogue_storage::default_data_dir();
        if target == self.data_dir {
            self.refresh_data_dir_mode();
            self.data_dir_feedback = Some((true, "当前已使用默认数据目录".into()));
            self.persist(cx);
            self.push_toast(ToastTone::Info, "当前已是默认数据目录", cx);
            cx.notify();
            return;
        }
        self.apply_data_dir(target, false, cx);
    }

    /// DATA-10: enable / disable portable mode by creating / removing the
    /// `apilogue.portable` marker next to the executable and migrating data
    /// to `<exe_dir>/data`.
    pub fn toggle_portable_mode(&mut self, cx: &mut Context<Self>) {
        let Some(exe_dir) = apilogue_storage::current_exe_dir() else {
            self.data_dir_feedback = Some((false, "无法定位可执行文件所在目录".into()));
            self.push_toast(ToastTone::Error, "无法启用便携模式", cx);
            cx.notify();
            return;
        };
        let marker = apilogue_storage::portable_marker_path(&exe_dir);
        if marker.is_file() {
            if let Err(err) = std::fs::remove_file(&marker) {
                self.data_dir_feedback = Some((
                    false,
                    format!("无法移除便携模式标记 {}：{err}", marker.display()),
                ));
                self.push_toast(ToastTone::Error, "退出便携模式失败", cx);
                cx.notify();
                return;
            }
            let target = apilogue_storage::default_data_dir();
            if target == self.data_dir {
                self.refresh_data_dir_mode();
                self.data_dir_feedback = Some((true, "已退出便携模式；数据目录保持不变".into()));
                self.persist(cx);
                self.push_toast(ToastTone::Info, "已退出便携模式", cx);
                cx.notify();
                return;
            }
            self.apply_data_dir(target, false, cx);
            if let Some((_, message)) = &mut self.data_dir_feedback {
                *message = format!("已退出便携模式：{message}");
            }
            self.data_dir_mode = apilogue_storage::data_dir_mode_for(
                &self.data_dir,
                std::env::var("APILOGUE_DATA_DIR").ok().as_deref(),
                Some(&exe_dir),
                &apilogue_storage::platform_data_dir(),
            );
            cx.notify();
        } else {
            if let Err(err) = std::fs::write(&marker, "portable\n") {
                self.data_dir_feedback = Some((
                    false,
                    format!(
                        "无法创建便携模式标记 {}：{err}（请确认对程序所在目录有写权限）",
                        marker.display()
                    ),
                ));
                self.push_toast(ToastTone::Error, "无法启用便携模式", cx);
                cx.notify();
                return;
            }
            let target = apilogue_storage::portable_data_dir(&exe_dir);
            if target == self.data_dir {
                self.refresh_data_dir_mode();
                self.data_dir_feedback = Some((
                    true,
                    format!("已启用便携模式，数据保存在 {}", target.display()),
                ));
                self.persist(cx);
                self.push_toast(ToastTone::Success, "已启用便携模式", cx);
                cx.notify();
                return;
            }
            self.apply_data_dir(target, false, cx);
            if let Some((_, message)) = &mut self.data_dir_feedback {
                *message = format!("已启用便携模式：{message}");
            }
            self.data_dir_mode = apilogue_storage::DataDirMode::Portable;
            self.persist(cx);
            cx.notify();
        }
    }

    pub fn webdav_config(&self, cx: &App) -> WebDavData {
        let dir = self.webdav_dir_input.read(cx).value().trim().to_string();
        WebDavData {
            base_url: self.webdav_url_input.read(cx).value().trim().to_string(),
            remote_dir: if dir.is_empty() {
                "Apilogue".to_string()
            } else {
                dir
            },
            username: self.webdav_user_input.read(cx).value().trim().to_string(),
            password: self.webdav_pass_input.read(cx).value().to_string(),
            sync_collections: self.sync_scope_collections,
            sync_environments: self.sync_scope_environments,
            sync_globals: self.sync_scope_globals,
            sync_settings: self.sync_scope_settings,
            sync_history: self.sync_scope_history,
            conflict_policy: self.conflict_policy.id().to_string(),
            allow_insecure_http: self.webdav_allow_insecure,
            ca_cert_path: self.webdav_ca_input.read(cx).value().trim().to_string(),
            initial_sync_confirmed: self.webdav_initial_sync_confirmed,
        }
    }

    /// DAV-16: toggle the explicit opt-in for plain HTTP WebDAV connections.
    pub fn toggle_webdav_allow_insecure(&mut self, cx: &mut Context<Self>) {
        self.webdav_allow_insecure = !self.webdav_allow_insecure;
        self.persist(cx);
        cx.notify();
    }

    /// Pick a PEM root CA certificate file for self-signed WebDAV servers.
    pub fn pick_webdav_ca_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 CA 证书（PEM）".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.webdav_ca_input
                        .update(cx, |state, cx| state.set_value(text, window, cx));
                    this.persist(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn set_conflict_policy(
        &mut self,
        policy: apilogue_sync::ConflictPolicy,
        cx: &mut Context<Self>,
    ) {
        self.conflict_policy = policy;
        self.persist(cx);
        cx.notify();
    }

    pub fn set_sync_direction(&mut self, direction: SyncDirection, cx: &mut Context<Self>) {
        self.sync_direction = direction;
        cx.notify();
    }

    /// Current WebDAV sync scope (DAV-04).
    pub fn current_sync_scope(&self) -> apilogue_sync::SyncScope {
        apilogue_sync::SyncScope {
            collections: self.sync_scope_collections,
            environments: self.sync_scope_environments,
            globals: self.sync_scope_globals,
            settings: self.sync_scope_settings,
            history: self.sync_scope_history,
        }
    }

    /// Toggle one module of the WebDAV sync scope and persist it (DAV-04).
    pub fn toggle_sync_scope_item(&mut self, item: SyncScopeItem, cx: &mut Context<Self>) {
        match item {
            SyncScopeItem::Collections => {
                self.sync_scope_collections = !self.sync_scope_collections
            }
            SyncScopeItem::Environments => {
                self.sync_scope_environments = !self.sync_scope_environments
            }
            SyncScopeItem::Globals => self.sync_scope_globals = !self.sync_scope_globals,
            SyncScopeItem::Settings => self.sync_scope_settings = !self.sync_scope_settings,
            SyncScopeItem::History => self.sync_scope_history = !self.sync_scope_history,
        }
        self.persist(cx);
        cx.notify();
    }

    pub fn push_sync_log(&mut self, level: SyncLogLevel, message: impl Into<String>) {
        self.sync_logs.insert(
            0,
            SyncLogEntry {
                time: now_hms(),
                level,
                message: message.into(),
            },
        );
        let limit = self.cleanup_policy.normalized().sync_log_max as usize;
        self.sync_logs.truncate(limit);
    }

    fn build_sync_snapshot(&mut self, cx: &App) -> apilogue_sync::SyncSnapshot {
        self.sync_active_request_from_editor(cx);
        let mut environments = self.environments.clone();
        let mut globals = self.globals.clone();
        if self.viewing_global {
            globals = self.current_env_variables(cx);
        } else if let Some(env) = environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            env.variables = self.current_env_variables(cx);
        }
        let (timeout_ms, _) = self.timeout_setting(cx);
        apilogue_sync::SyncSnapshot {
            url: self.url_input.read(cx).value().to_string(),
            method: self.method.as_str().to_string(),
            headers_text: self.headers_input.read(cx).value().to_string(),
            body_text: self.body_input.read(cx).value().to_string(),
            body_mode: self.request_body_kind.id().to_string(),
            form_fields: self.current_form_fields(cx),
            binary_path: self.binary_path_input.read(cx).value().to_string(),
            pre_request_script: self.pre_script_input.read(cx).value().to_string(),
            test_script: self.test_script_input.read(cx).value().to_string(),
            auth: self.editor_auth_data(cx),
            timeout_ms,
            follow_redirects: self.follow_redirects,
            max_redirects: self.max_redirects_setting(cx).0,
            verify_tls: self.verify_tls,
            proxy: self.proxy_input.read(cx).value().trim().to_string(),
            http_version: self.http_version.id().to_string(),
            active_environment: self.active_environment.clone(),
            environments,
            globals,
            collections: self.collections.clone(),
            script_timeout_ms: self.script_timeout_setting(cx).0,
            script_memory_limit_mb: self.script_memory_limit_setting(cx).0,
            scripts_enabled: self.scripts_enabled,
            runner_stop_on_script_error: self.runner_stop_on_script_error,
            includes_settings: true,
            history: Some(self.history.clone()),
        }
    }

    fn apply_sync_snapshot(
        &mut self,
        snapshot: apilogue_sync::SyncSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.apply_sync_snapshot_with_scope(
            snapshot,
            apilogue_sync::SyncScope::ALL,
            true,
            window,
            cx,
        );
    }

    /// Apply a remote snapshot according to `scope` (DAV-04). `fallback_empty`
    /// preserves the legacy bundle-replace behaviour where empty modules fall
    /// back to the built-in defaults; WebDAV downloads skip empty modules so
    /// partial syncs never reset local data. Returns the applied module labels.
    fn apply_sync_snapshot_with_scope(
        &mut self,
        snapshot: apilogue_sync::SyncSnapshot,
        scope: apilogue_sync::SyncScope,
        fallback_empty: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<&'static str> {
        let mut plan = apilogue_sync::sync_apply_plan(&snapshot, scope);
        if fallback_empty {
            plan.collections = scope.collections;
            plan.environments = scope.environments;
            plan.globals = scope.globals;
            plan.settings = scope.settings && snapshot.includes_settings;
            plan.history = scope.history && snapshot.history.is_some();
        }
        let labels = plan.labels();
        if !plan.any() {
            return labels;
        }
        // DAV-21: capture local editing state before remote modules touch the
        // editor/collections so unsaved edits are never silently overwritten.
        let protect_edits = !fallback_empty;
        let dirty_req = if protect_edits && self.dirty {
            Some(self.editor_request_snapshot(cx))
        } else {
            None
        };
        let dirty_origin_collection = dirty_req
            .as_ref()
            .and_then(|req| self.collection_id_of_request(&req.id));
        let old_collections = if protect_edits && plan.collections {
            Some(self.collections.clone())
        } else {
            None
        };
        let old_open_tabs = self.open_tabs.clone();
        let active_before = self.active_request.clone();
        if plan.history {
            if let Some(history) = &snapshot.history {
                self.history = history.clone();
            }
        }
        if plan.settings {
            if let Some(method) = Method::from_name(&snapshot.method) {
                self.method = method;
            }
            self.url_input
                .update(cx, |s, cx| s.set_value(snapshot.url.clone(), window, cx));
            self.headers_input
                .update(cx, |s, cx| s.set_value(snapshot.headers_text.clone(), window, cx));
            self.request_body_kind = resolve_body_kind(&snapshot.body_mode, &snapshot.body_text);
            self.body_input
                .update(cx, |s, cx| s.set_value(snapshot.body_text.clone(), window, cx));
            self.binary_path_input
                .update(cx, |s, cx| s.set_value(snapshot.binary_path.clone(), window, cx));
            self.rebuild_form_rows(&snapshot.form_fields, window, cx);
            self.pre_script_input.update(cx, |s, cx| {
                s.set_value(snapshot.pre_request_script.clone(), window, cx)
            });
            self.test_script_input.update(cx, |s, cx| {
                s.set_value(snapshot.test_script.clone(), window, cx)
            });
            let snapshot_auth = snapshot.auth.clone();
            self.set_editor_auth_from_data(&snapshot_auth, window, cx);
            self.timeout_ms = snapshot.timeout_ms.max(1);
            let timeout_text = self.timeout_ms.to_string();
            self.timeout_input
                .update(cx, |s, cx| s.set_value(timeout_text, window, cx));
            self.follow_redirects = snapshot.follow_redirects;
            let max_redirects = snapshot.max_redirects.clamp(1, 50);
            self.max_redirects = max_redirects;
            self.max_redirects_input
                .update(cx, |s, cx| s.set_value(max_redirects.to_string(), window, cx));
            self.verify_tls = snapshot.verify_tls;
            self.proxy_input
                .update(cx, |s, cx| s.set_value(snapshot.proxy.clone(), window, cx));
            self.http_version = RequestHttpVersion::from_id(&snapshot.http_version);
            self.script_timeout_ms = snapshot.script_timeout_ms.clamp(50, 600_000);
            self.script_timeout_input.update(cx, |s, cx| {
                s.set_value(self.script_timeout_ms.to_string(), window, cx)
            });
            self.script_memory_limit_mb = snapshot.script_memory_limit_mb.min(4096);
            self.script_memory_limit_input.update(cx, |s, cx| {
                s.set_value(self.script_memory_limit_mb.to_string(), window, cx)
            });
            self.scripts_enabled = snapshot.scripts_enabled;
            self.runner_stop_on_script_error = snapshot.runner_stop_on_script_error;
            self.viewing_global = false;
        }
        if plan.environments {
            self.environments = if snapshot.environments.is_empty() {
                default_environments()
            } else {
                snapshot.environments.clone()
            };
        }
        if plan.globals {
            self.globals = if snapshot.globals.is_empty() {
                default_globals()
            } else {
                snapshot.globals.clone()
            };
        }
        if plan.collections {
            self.collections = if snapshot.collections.is_empty() {
                default_collections()
            } else {
                snapshot.collections.clone()
            };
        }
        if plan.settings || plan.environments {
            let env_exists =
                |envs: &[EnvironmentData], id: &str| envs.iter().any(|e| e.id == id);
            let preferred = if plan.settings {
                Some(snapshot.active_environment.as_str())
            } else {
                None
            };
            if let Some(pref) = preferred {
                if env_exists(&self.environments, pref) {
                    self.active_environment = pref.to_string();
                } else if !env_exists(&self.environments, &self.active_environment) {
                    self.active_environment = self
                        .environments
                        .first()
                        .map(|e| e.id.clone())
                        .unwrap_or_default();
                }
            } else if !env_exists(&self.environments, &self.active_environment) {
                self.active_environment = self
                    .environments
                    .first()
                    .map(|e| e.id.clone())
                    .unwrap_or_default();
            }
        }
        if plan.collections {
            let valid_ids: Vec<String> = self
                .collections
                .iter()
                .flat_map(|c| c.requests.iter().map(|r| r.id.clone()))
                .collect();
            self.open_tabs.retain(|id| valid_ids.contains(id));
            let keep_active = self
                .active_request
                .as_deref()
                .map(|a| valid_ids.iter().any(|id| id == a))
                .unwrap_or(false);
            if !keep_active {
                self.active_request = self
                    .open_tabs
                    .first()
                    .cloned()
                    .or_else(|| first_request_id(&self.collections));
            }
            if let Some(id) = &self.active_request {
                if !self.open_tabs.contains(id) {
                    self.open_tabs.push(id.clone());
                }
            }
            self.rename_target = None;
        }
        if plan.settings || plan.collections {
            self.dirty = false;
            if plan.collections {
                let active_req = self
                    .active_request
                    .as_deref()
                    .and_then(|id| request_in(&self.collections, id))
                    .cloned();
                if let Some(req) = active_req {
                    self.load_request_into_editor(&req, window, cx);
                } else {
                    self.description_input
                        .update(cx, |s, cx| s.set_value(String::new(), window, cx));
                }
            }
            self.rebuild_param_rows_from_url(window, cx);
            self.rebuild_path_rows_from_url(window, cx);
            self.warnings.clear();
        }
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        if protect_edits {
            self.protect_unsaved_edits_after_sync(
                dirty_req,
                dirty_origin_collection,
                plan.collections || plan.settings,
                window,
                cx,
            );
            if plan.collections {
                if let Some(old) = old_collections {
                    let (updated, removed) = changed_open_tabs(
                        &old,
                        &self.collections,
                        &old_open_tabs,
                        active_before.as_deref(),
                    );
                    if !updated.is_empty() {
                        let msg = format!(
                            "远端更新了 {} 个已打开标签：{}（切换标签时加载最新内容）",
                            updated.len(),
                            preview_tab_names(&updated)
                        );
                        self.push_sync_log(SyncLogLevel::Info, msg.clone());
                        self.push_toast(ToastTone::Info, msg, cx);
                    }
                    if !removed.is_empty() {
                        let msg = format!(
                            "远端删除了 {} 个已打开请求：{}（已关闭对应标签）",
                            removed.len(),
                            preview_tab_names(&removed)
                        );
                        self.push_sync_log(SyncLogLevel::Info, msg.clone());
                        self.push_toast(ToastTone::Info, msg, cx);
                    }
                }
            }
        }
        labels
    }

    /// DAV-21: after a WebDAV sync was applied, restore unsaved editor edits
    /// that the remote update would otherwise overwrite. When the edited
    /// request was deleted remotely, keep the local content as a duplicate.
    fn protect_unsaved_edits_after_sync(
        &mut self,
        dirty: Option<RequestData>,
        origin_collection: Option<String>,
        remote_touched_editor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dirty) = dirty else {
            return;
        };
        if !remote_touched_editor {
            self.dirty = true;
            self.save_active_draft();
            self.push_sync_log(
                SyncLogLevel::Info,
                "检测到未保存编辑：本次同步未修改当前请求，编辑器内容与草稿已保留",
            );
            return;
        }
        if request_in(&self.collections, &dirty.id).is_some() {
            let remote_version = request_in(&self.collections, &dirty.id).cloned();
            let original_name = dirty.name.clone();
            self.load_request_into_editor(&dirty, window, cx);
            self.clean_request_snapshot = remote_version;
            self.dirty = true;
            self.save_active_draft();
            let msg = format!(
                "检测到未保存编辑：请求「{original_name}」的本地编辑与草稿已保留（远端更新已写入底层集合，保存将覆盖远端版本）"
            );
            self.push_sync_log(SyncLogLevel::Info, msg.clone());
            self.push_toast(ToastTone::Info, msg, cx);
            return;
        }
        // The remote deleted the request being edited: keep a local duplicate.
        let original_name = dirty.name.clone();
        let mut copy = dirty;
        copy.id = new_id("req");
        copy.name = format!("{original_name}（同步冲突副本）");
        let folder_valid = copy
            .folder_id
            .as_deref()
            .map(|fid| {
                self.collections
                    .iter()
                    .any(|c| c.folders.iter().any(|f| f.id == fid))
            })
            .unwrap_or(false);
        if !folder_valid {
            copy.folder_id = None;
        }
        let target = origin_collection
            .filter(|cid| self.collections.iter().any(|c| &c.id == cid))
            .or_else(|| self.collections.first().map(|c| c.id.clone()));
        if let Some(cid) = target {
            if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                col.requests.push(copy.clone());
            }
        } else {
            self.collections.push(CollectionData {
                id: new_id("col"),
                name: "同步冲突副本".into(),
                requests: vec![copy.clone()],
                ..Default::default()
            });
        }
        let copy_id = copy.id.clone();
        if !self.open_tabs.contains(&copy_id) {
            self.open_tabs.push(copy_id.clone());
        }
        self.active_request = Some(copy_id);
        let loaded = copy.clone();
        self.load_request_into_editor(&loaded, window, cx);
        self.persist(cx);
        let msg = format!(
            "正在编辑的请求「{original_name}」在远端已不存在，本地未保存内容已保留为副本请求「{}」",
            copy.name
        );
        self.push_sync_log(SyncLogLevel::Info, msg.clone());
        self.push_toast(ToastTone::Info, msg, cx);
    }

    /// DAV-06: persist the first-sync wizard confirmation flag without touching
    /// the editor or draft state.
    fn persist_initial_sync_flag(&mut self, confirmed: bool) {
        if self.instance_lock.is_none() {
            return;
        }
        self.webdav_initial_sync_confirmed = confirmed;
        if let Some(mut state) = apilogue_storage::load_state(&self.data_dir) {
            state.webdav.initial_sync_confirmed = confirmed;
            let _ = apilogue_storage::save_state(&self.data_dir, &state);
        }
    }

    fn mark_initial_sync_confirmed(&mut self) {
        if self.webdav_initial_sync_confirmed {
            return;
        }
        self.persist_initial_sync_flag(true);
    }

    /// Reset the first-sync wizard so the next bidirectional sync asks for a
    /// merge strategy again (DAV-06).
    pub fn reset_initial_sync_wizard(&mut self, cx: &mut Context<Self>) {
        self.persist(cx);
        self.persist_initial_sync_flag(false);
        self.push_sync_log(
            SyncLogLevel::Info,
            "已重置首次同步向导；下次双向同步会重新询问合并策略",
        );
        cx.notify();
    }

    fn write_conflict_copy(
        &self,
        snapshot: &apilogue_sync::SyncSnapshot,
    ) -> Result<PathBuf, String> {
        let path = self
            .data_dir
            .join(format!("sync-conflict-{}.json", now_unix_ms()));
        let bytes = serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// DAV-06: apply the user's first-sync merge strategy choice.
    pub fn resolve_merge_wizard(
        &mut self,
        choice: MergeWizardChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pending = self.pending_remote_sync.take();
        self.show_merge_wizard = false;
        match choice {
            MergeWizardChoice::Newer => {
                self.mark_initial_sync_confirmed();
                self.webdav_sync(window, cx);
            }
            MergeWizardChoice::LocalFirst => {
                self.mark_initial_sync_confirmed();
                self.webdav_upload(window, cx);
            }
            MergeWizardChoice::RemoteFirst => {
                self.mark_initial_sync_confirmed();
                self.webdav_download(window, cx);
            }
            MergeWizardChoice::KeepBoth => {
                let summary = apilogue_sync::SyncChangeSummary {
                    conflicts: 1,
                    ..Default::default()
                };
                self.sync_summary = Some(summary);
                let saved = pending.map(|bundle| self.write_conflict_copy(&bundle.snapshot));
                match saved {
                    Some(Ok(path)) => {
                        self.sync_status = SyncStatus::Ok("冲突 · 已保留双方副本".into());
                        self.push_sync_log(
                            SyncLogLevel::Info,
                            format!(
                                "保留双方副本：本地未改动，远端快照已保存到 {}；如需继续请分别执行「仅上传」或「仅下载」",
                                path.display()
                            ),
                        );
                        self.push_sync_log(
                            SyncLogLevel::Info,
                            format!("结果摘要：{}", summary.label()),
                        );
                    }
                    Some(Err(err)) => {
                        self.sync_status = SyncStatus::Error("冲突副本保存失败".into());
                        self.push_sync_log(
                            SyncLogLevel::Error,
                            format!(
                                "保留双方副本失败：无法保存远端快照（{err}），本地与远端均未改动"
                            ),
                        );
                    }
                    None => {
                        self.sync_status = SyncStatus::Idle;
                        self.push_sync_log(
                            SyncLogLevel::Info,
                            "保留双方副本：已取消，本地与远端均未改动",
                        );
                    }
                }
            }
        }
        cx.notify();
    }

    /// DAV-06: dismiss the wizard without syncing; both sides stay untouched.
    pub fn cancel_merge_wizard(&mut self, cx: &mut Context<Self>) {
        self.show_merge_wizard = false;
        self.pending_remote_sync = None;
        self.sync_status = SyncStatus::Idle;
        self.push_sync_log(
            SyncLogLevel::Info,
            "已取消首次同步向导，本地与远端均未改动",
        );
        cx.notify();
    }

    pub fn webdav_test(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cfg = self.webdav_config(cx);
        self.sync_status = SyncStatus::Busy("正在测试连接…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            client.test_connection()
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, _window, cx| {
                match result {
                    Ok(info) => {
                        let summary = info.summary();
                        let msg = if info.exists {
                            format!(
                                "连接成功 · 远端目录已存在（HTTP {}）· {summary}",
                                info.status
                            )
                        } else {
                            format!(
                                "连接成功 · 远端目录尚未创建（HTTP {}），上传时自动创建 · {summary}",
                                info.status
                            )
                        };
                        this.sync_connection_info = Some(info);
                        this.push_sync_log(SyncLogLevel::Ok, msg);
                        this.sync_status = SyncStatus::Ok("连接成功".into());
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        this.push_sync_log(SyncLogLevel::Error, format!("连接测试失败：{msg}"));
                        this.sync_status = SyncStatus::Error(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reject sync actions when every module of the scope is unchecked.
    fn sync_scope_empty_guard(&mut self, cx: &mut Context<Self>) -> bool {
        if self.current_sync_scope().any() {
            return false;
        }
        let msg = "请至少勾选一项同步内容（集合 / 环境 / 全局变量 / 工作区设置 / 历史记录）";
        self.push_sync_log(SyncLogLevel::Error, msg);
        self.sync_status = SyncStatus::Error("未选择同步范围".into());
        cx.notify();
        true
    }

    pub fn webdav_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sync_scope_empty_guard(cx) {
            return;
        }
        let cfg = self.webdav_config(cx);
        let scope = self.current_sync_scope();
        let scope_label = scope.label();
        let snapshot = self.build_sync_snapshot(cx);
        self.sync_status = SyncStatus::Busy("正在上传到远端…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            // Merge unselected modules from the remote first so a scoped
            // upload never clobbers data owned by other devices (DAV-04).
            let remote = apilogue_sync::fetch_remote(&client)?;
            let base = remote
                .as_ref()
                .map(|b| b.snapshot.clone())
                .unwrap_or_default();
            let merged = apilogue_sync::merge_snapshot_for_upload(
                remote.as_ref().map(|b| &b.snapshot),
                &snapshot,
                scope,
            );
            let summary = apilogue_sync::summarize_snapshot_diff(&base, &merged, scope);
            apilogue_sync::upload(&client, &merged).map(|manifest| (manifest, summary))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, _window, cx| {
                match result {
                    Ok((manifest, summary)) => {
                        let hash: String = manifest.sha256.chars().take(10).collect();
                        this.mark_initial_sync_confirmed();
                        this.sync_summary = Some(summary);
                        this.push_sync_log(
                            SyncLogLevel::Up,
                            format!(
                                "上传成功（范围：{scope_label}） · {} B · SHA-256 {hash}… · 设备 {}",
                                manifest.size, manifest.device
                            ),
                        );
                        this.push_sync_log(
                            SyncLogLevel::Info,
                            format!("结果摘要：{}", summary.label()),
                        );
                        this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        this.push_sync_log(SyncLogLevel::Error, format!("上传失败：{msg}"));
                        this.sync_status = SyncStatus::Error(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn webdav_download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sync_scope_empty_guard(cx) {
            return;
        }
        let cfg = self.webdav_config(cx);
        let scope = self.current_sync_scope();
        self.sync_status = SyncStatus::Busy("正在从远端下载…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            apilogue_sync::download(&client)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(snapshot) => {
                        let local = this.build_sync_snapshot(cx);
                        let summary =
                            apilogue_sync::summarize_snapshot_diff(&local, &snapshot, scope);
                        let applied = this.apply_sync_snapshot_with_scope(
                            snapshot, scope, false, window, cx,
                        );
                        this.mark_initial_sync_confirmed();
                        this.sync_summary = Some(summary);
                        let msg = if applied.is_empty() {
                            "下载成功 · 远端未包含所选同步范围的数据，本地保持不变".to_string()
                        } else {
                            format!("下载成功 · 已应用：{}", applied.join(" / "))
                        };
                        this.push_sync_log(SyncLogLevel::Down, msg);
                        this.push_sync_log(
                            SyncLogLevel::Info,
                            format!("结果摘要：{}", summary.label()),
                        );
                        this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        this.push_sync_log(SyncLogLevel::Error, format!("下载失败：{msg}"));
                        this.sync_status = SyncStatus::Error(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn webdav_sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sync_scope_empty_guard(cx) {
            return;
        }
        let cfg = self.webdav_config(cx);
        let scope = self.current_sync_scope();
        let scope_label = scope.label();
        let policy = self.conflict_policy;
        let confirmed = self.webdav_initial_sync_confirmed;
        let snapshot = self.build_sync_snapshot(cx);
        let local_mtime =
            apilogue_sync::file_modified_millis(&apilogue_storage::state_path(&self.data_dir));
        self.sync_status = SyncStatus::Busy("正在双向同步…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            let remote = apilogue_sync::fetch_remote(&client)?;
            let base = remote
                .as_ref()
                .map(|b| b.snapshot.clone())
                .unwrap_or_default();
            let merged = apilogue_sync::merge_snapshot_for_upload(
                remote.as_ref().map(|b| &b.snapshot),
                &snapshot,
                scope,
            );
            // DAV-06: when both sides already hold data and differ, the first
            // bidirectional sync asks the user to pick a merge strategy.
            let remote_present = remote.is_some();
            let same_content = remote
                .as_ref()
                .map(|bundle| bundle.snapshot == merged)
                .unwrap_or(true);
            if merge_wizard_required(confirmed, remote_present, same_content) {
                let bundle = remote.expect("checked present");
                return Ok(SyncRunOutcome::NeedsMergeWizard(bundle));
            }
            let outcome = apilogue_sync::sync_auto_with_remote(
                &client,
                &merged,
                local_mtime,
                remote,
                policy,
            )?;
            let summary = match &outcome {
                apilogue_sync::SyncOutcome::Uploaded(_) => {
                    apilogue_sync::summarize_snapshot_diff(&base, &merged, scope)
                }
                _ => apilogue_sync::SyncChangeSummary::default(),
            };
            Ok(SyncRunOutcome::Done(outcome, summary))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(SyncRunOutcome::NeedsMergeWizard(bundle)) => {
                        this.pending_remote_sync = Some(bundle);
                        this.show_merge_wizard = true;
                        this.sync_status = SyncStatus::Idle;
                        this.push_sync_log(
                            SyncLogLevel::Info,
                            "本地与远端均有数据且存在差异：请选择合并策略（首次同步向导）",
                        );
                    }
                    Ok(SyncRunOutcome::Done(outcome, summary)) => match outcome {
                        apilogue_sync::SyncOutcome::UpToDate(_) => {
                            let summary = apilogue_sync::SyncChangeSummary::default();
                            this.mark_initial_sync_confirmed();
                            this.sync_summary = Some(summary);
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("本地与远端一致，无需同步（范围：{scope_label}）"),
                            );
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("结果摘要：{}", summary.label()),
                            );
                            this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                        }
                        apilogue_sync::SyncOutcome::Uploaded(manifest) => {
                            this.mark_initial_sync_confirmed();
                            this.sync_summary = Some(summary);
                            this.push_sync_log(
                                SyncLogLevel::Up,
                                format!(
                                    "双向同步：本地较新，已上传（范围：{scope_label}，{} B）",
                                    manifest.size
                                ),
                            );
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("结果摘要：{}", summary.label()),
                            );
                            this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                        }
                        apilogue_sync::SyncOutcome::Downloaded(remote) => {
                            let local = this.build_sync_snapshot(cx);
                            let summary =
                                apilogue_sync::summarize_snapshot_diff(&local, &remote, scope);
                            let applied = this.apply_sync_snapshot_with_scope(
                                remote, scope, false, window, cx,
                            );
                            this.mark_initial_sync_confirmed();
                            this.sync_summary = Some(summary);
                            let detail = if applied.is_empty() {
                                "远端未包含所选同步范围的数据，本地保持不变".to_string()
                            } else {
                                format!("已应用：{}", applied.join(" / "))
                            };
                            this.push_sync_log(
                                SyncLogLevel::Down,
                                format!("双向同步：远端较新，已下载（范围：{scope_label}）· {detail}"),
                            );
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("结果摘要：{}", summary.label()),
                            );
                            this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                        }
                        apilogue_sync::SyncOutcome::ConflictKept(remote) => {
                            let summary = apilogue_sync::SyncChangeSummary {
                                conflicts: 1,
                                ..Default::default()
                            };
                            this.sync_summary = Some(summary);
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("结果摘要：{}", summary.label()),
                            );
                            let path = this
                                .data_dir
                                .join(format!("sync-conflict-{}.json", now_unix_ms()));
                            let saved = match serde_json::to_vec_pretty(&remote) {
                                Ok(bytes) => std::fs::write(&path, bytes),
                                Err(err) => Err(std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    err,
                                )),
                            };
                            match saved {
                                Ok(_) => {
                                    this.mark_initial_sync_confirmed();
                                    this.push_sync_log(
                                        SyncLogLevel::Info,
                                        format!(
                                            "冲突：本地与远端内容不同，已保留双方副本（本地保持不变，远端快照已保存到 {}）；可稍后选择「仅上传」或「仅下载」",
                                            path.display()
                                        ),
                                    );
                                    this.sync_status =
                                        SyncStatus::Ok("冲突 · 已保留双方副本".into());
                                }
                                Err(err) => {
                                    this.push_sync_log(
                                        SyncLogLevel::Error,
                                        format!(
                                            "冲突：保存远端副本失败（{err}），本地与远端均保持不变"
                                        ),
                                    );
                                    this.sync_status =
                                        SyncStatus::Error("冲突副本保存失败".into());
                                }
                            }
                        }
                    },
                    Err(err) => {
                        let is_conflict =
                            matches!(&err, apilogue_sync::SyncError::Conflict);
                        let msg = err.to_string();
                        if is_conflict {
                            let summary = apilogue_sync::SyncChangeSummary {
                                conflicts: 1,
                                ..Default::default()
                            };
                            this.sync_summary = Some(summary);
                            this.push_sync_log(
                                SyncLogLevel::Info,
                                format!("结果摘要：{}", summary.label()),
                            );
                        }
                        this.push_sync_log(SyncLogLevel::Error, format!("同步失败：{msg}"));
                        this.sync_status = SyncStatus::Error(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sync_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.sync_direction {
            SyncDirection::Both => self.webdav_sync(window, cx),
            SyncDirection::Upload => self.webdav_upload(window, cx),
            SyncDirection::Download => self.webdav_download(window, cx),
        }
    }

    fn timeout_setting(&self, cx: &App) -> (u64, Option<String>) {
        let raw = self.timeout_input.read(cx).value().to_string();
        match raw.trim().parse::<u64>() {
            Ok(ms) if ms > 0 => (ms, None),
            _ => (
                self.timeout_ms.max(1),
                Some(format!(
                    "超时设置无效，已使用 {} ms",
                    self.timeout_ms.max(1)
                )),
            ),
        }
    }

    /* ----------------------------- query params ----------------------------- */

    fn current_param_values(&self, cx: &App) -> Vec<KeyValue> {
        self.param_rows
            .iter()
            .map(|row| KeyValue {
                name: row.key.read(cx).value().to_string(),
                value: row.value.read(cx).value().to_string(),
                enabled: row.enabled,
            })
            .collect()
    }

    fn params_equivalent(a: &[KeyValue], b: &[KeyValue]) -> bool {
        let fa: Vec<(&str, &str)> = a
            .iter()
            .filter(|p| p.enabled)
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect();
        let fb: Vec<(&str, &str)> = b
            .iter()
            .filter(|p| p.enabled)
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect();
        fa == fb
    }

    fn subscribe_param_input(
        &mut self,
        input: &Entity<InputState>,
        target: CompletionTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let comp_input = input.clone();
        let sub = cx.subscribe_in(
            input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.sync_url_from_params(window, cx);
                    this.mark_dirty(cx);
                    this.refresh_completion_input(&comp_input, target, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );
        self._param_subscriptions.push(sub);
    }

    /// Snapshot of current Path Variables row values (REQ-04).
    fn current_path_values(&self, cx: &App) -> Vec<PathVarData> {
        self.path_rows
            .iter()
            .map(|row| PathVarData {
                name: row.name.clone(),
                value: row.value.read(cx).value().to_string(),
            })
            .collect()
    }

    fn subscribe_path_input(
        &mut self,
        input: &Entity<InputState>,
        target: CompletionTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let comp_input = input.clone();
        let sub = cx.subscribe_in(
            input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.mark_dirty(cx);
                    this.refresh_completion_input(&comp_input, target, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );
        self._path_subscriptions.push(sub);
    }

    /// Rebuild Path Variables rows from `:name` placeholders in the current
    /// URL, preserving values from `saved` (REQ-04).
    pub fn rebuild_path_rows(
        &mut self,
        saved: &[PathVarData],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.path_rows.clear();
        self._path_subscriptions.clear();
        let url = self.url_input.read(cx).value().to_string();
        for name in apilogue_core::extract_path_variables(&url) {
            let initial = saved
                .iter()
                .find(|item| item.name == name)
                .map(|item| item.value.clone())
                .unwrap_or_default();
            let value = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(initial)
                    .placeholder("变量值，支持 {{变量}}")
            });
            let target = CompletionTarget::PathVar(self.path_rows.len());
            self.subscribe_path_input(&value, target, window, cx);
            self.path_rows.push(PathRow { name, value });
        }
        cx.notify();
    }

    /// Re-extract path variables after the URL path changed, preserving values
    /// for names that still exist.
    fn rebuild_path_rows_from_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let values = self.current_path_values(cx);
        self.rebuild_path_rows(&values, window, cx);
    }

    /// Rebuild the Query Params table from the current URL text.
    pub fn rebuild_param_rows_from_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.param_rows.clear();
        self._param_subscriptions.clear();
        let url = self.url_input.read(cx).value().to_string();
        let params = apilogue_core::parse_query(&url);
        for p in params {
            let key = cx.new(|cx| InputState::new(window, cx).default_value(p.name));
            let value = cx.new(|cx| InputState::new(window, cx).default_value(p.value));
            let idx = self.param_rows.len();
            self.subscribe_param_input(&key, CompletionTarget::ParamKey(idx), window, cx);
            self.subscribe_param_input(&value, CompletionTarget::ParamValue(idx), window, cx);
            self.param_rows.push(ParamRow {
                enabled: true,
                key,
                value,
            });
        }
        cx.notify();
    }

    /// Called when the URL input text changes: refresh params if the query changed.
    fn on_url_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().to_string();
        let parsed = apilogue_core::parse_query(&url);
        let current = self.current_param_values(cx);
        if !Self::params_equivalent(&current, &parsed) {
            self.rebuild_param_rows_from_url(window, cx);
        }
        let names = apilogue_core::extract_path_variables(&url);
        let same_path_names = names.len() == self.path_rows.len()
            && names
                .iter()
                .zip(self.path_rows.iter())
                .all(|(name, row)| name == &row.name);
        if !same_path_names {
            self.rebuild_path_rows_from_url(window, cx);
        }
    }

    /// Rewrite the URL query string from the current Params rows.
    pub fn sync_url_from_params(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().to_string();
        let params = self.current_param_values(cx);
        let new_url = apilogue_core::build_url_with_query(&url, &params);
        if new_url != url {
            self.url_input
                .update(cx, |state, cx| state.set_value(new_url, window, cx));
        }
    }

    pub fn add_param_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = cx.new(|cx| InputState::new(window, cx));
        let value = cx.new(|cx| InputState::new(window, cx));
        let idx = self.param_rows.len();
        self.subscribe_param_input(&key, CompletionTarget::ParamKey(idx), window, cx);
        self.subscribe_param_input(&value, CompletionTarget::ParamValue(idx), window, cx);
        self.param_rows.push(ParamRow {
            enabled: true,
            key,
            value,
        });
        cx.notify();
    }

    pub fn toggle_param_enabled(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.param_rows.get_mut(index) {
            row.enabled = !row.enabled;
        }
        self.sync_url_from_params(window, cx);
        self.mark_dirty(cx);
        cx.notify();
    }

    pub fn delete_param_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.param_rows.len() {
            self.param_rows.remove(index);
        }
        self.sync_url_from_params(window, cx);
        self.mark_dirty(cx);
        cx.notify();
    }

    /* ----------------------------- request body kinds ----------------------------- */

    pub fn current_form_fields(&self, cx: &App) -> Vec<FormFieldData> {
        self.form_rows
            .iter()
            .map(|row| FormFieldData {
                key: row.key.read(cx).value().to_string(),
                value: row.value.read(cx).value().to_string(),
                is_file: row.is_file,
                enabled: row.enabled,
            })
            .collect()
    }

    fn form_spec_fields(&self, cx: &App) -> Vec<FormField> {
        self.form_rows
            .iter()
            .map(|row| FormField {
                name: row.key.read(cx).value().to_string(),
                value: row.value.read(cx).value().to_string(),
                is_file: row.is_file,
                enabled: row.enabled,
            })
            .collect()
    }

    fn subscribe_form_input(
        &mut self,
        input: &Entity<InputState>,
        target: CompletionTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let comp_input = input.clone();
        let sub = cx.subscribe_in(
            input,
            window,
            move |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.mark_dirty(cx);
                    this.refresh_completion_input(&comp_input, target, cx);
                    cx.notify();
                }
                InputEvent::PressEnter { secondary, shift }
                    if !*secondary && !*shift && this.var_completion.is_some() =>
                {
                    this.accept_variable_completion(window, cx);
                }
                _ => {}
            },
        );
        self._form_subscriptions.push(sub);
    }

    pub fn rebuild_form_rows(
        &mut self,
        fields: &[FormFieldData],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.form_rows.clear();
        self._form_subscriptions.clear();
        for field in fields {
            let key = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(field.key.clone())
                    .placeholder("字段名")
            });
            let value_placeholder = if field.is_file {
                "文件路径，例如 C:\\data\\a.png"
            } else {
                "值，支持 {{变量}}"
            };
            let value = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(field.value.clone())
                    .placeholder(value_placeholder)
            });
            let idx = self.form_rows.len();
            self.subscribe_form_input(&key, CompletionTarget::FormKey(idx), window, cx);
            self.subscribe_form_input(&value, CompletionTarget::FormValue(idx), window, cx);
            self.form_rows.push(FormRow {
                enabled: field.enabled,
                is_file: field.is_file,
                key,
                value,
            });
        }
        cx.notify();
    }

    pub fn set_request_body_kind(&mut self, kind: RequestBodyKind, cx: &mut Context<Self>) {
        if self.request_body_kind == kind {
            return;
        }
        self.request_body_kind = kind;
        self.body_format_feedback = None;
        self.mark_dirty(cx);
        cx.notify();
    }

    /// Format the raw request body as JSON or XML (REQ-27). Invalid syntax keeps
    /// the body unchanged and reports line / column in the inline strip + Toast.
    pub fn format_request_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.request_body_kind != RequestBodyKind::Raw {
            let message = "仅 raw 请求体支持格式化".to_string();
            self.body_format_feedback = Some((false, message.clone()));
            self.push_toast(ToastTone::Error, message, cx);
            cx.notify();
            return;
        }
        let text = self.body_input.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.body_format_feedback = Some((false, "请求体为空，无法格式化".to_string()));
            cx.notify();
            return;
        }
        match apilogue_core::format_request_body(&text) {
            Ok((formatted, kind)) => {
                self.body_input
                    .update(cx, |state, cx| state.set_value(formatted.clone(), window, cx));
                self.body_format_feedback = Some((
                    true,
                    format!("已格式化 {kind}（保留字段顺序、转义与数字写法）"),
                ));
                self.mark_dirty(cx);
                self.push_toast(ToastTone::Success, format!("已格式化 {kind} 请求体"), cx);
                cx.notify();
            }
            Err(err) => {
                let message = err.to_string();
                self.body_format_feedback = Some((false, message.clone()));
                self.push_toast(ToastTone::Error, message, cx);
                cx.notify();
            }
        }
    }

    /// Minify the raw JSON request body (REQ-07 / REQ-27).
    pub fn minify_request_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.request_body_kind != RequestBodyKind::Raw {
            let message = "仅 raw 请求体支持 JSON 压缩".to_string();
            self.body_format_feedback = Some((false, message.clone()));
            self.push_toast(ToastTone::Error, message, cx);
            cx.notify();
            return;
        }
        let text = self.body_input.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.body_format_feedback = Some((false, "请求体为空，无法压缩".to_string()));
            cx.notify();
            return;
        }
        match apilogue_core::minify_json(&text) {
            Ok(minified) => {
                let before = text.chars().count();
                let after = minified.chars().count();
                self.body_input
                    .update(cx, |state, cx| state.set_value(minified, window, cx));
                self.body_format_feedback =
                    Some((true, format!("已压缩 JSON（{before} → {after} 字符）")));
                self.mark_dirty(cx);
                self.push_toast(ToastTone::Success, "已压缩 JSON 请求体", cx);
                cx.notify();
            }
            Err(err) => {
                let message = err.to_string();
                self.body_format_feedback = Some((false, message.clone()));
                self.push_toast(ToastTone::Error, message, cx);
                cx.notify();
            }
        }
    }

    pub fn add_form_row(&mut self, is_file: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut fields = self.current_form_fields(cx);
        fields.push(FormFieldData::new("", "", is_file, true));
        self.rebuild_form_rows(&fields, window, cx);
        self.mark_dirty(cx);
    }

    pub fn delete_form_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut fields = self.current_form_fields(cx);
        if index < fields.len() {
            fields.remove(index);
        }
        self.rebuild_form_rows(&fields, window, cx);
        self.mark_dirty(cx);
    }

    pub fn toggle_form_row_enabled(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut fields = self.current_form_fields(cx);
        if let Some(field) = fields.get_mut(index) {
            field.enabled = !field.enabled;
        }
        self.rebuild_form_rows(&fields, window, cx);
        self.mark_dirty(cx);
    }

    pub fn toggle_form_row_file(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut fields = self.current_form_fields(cx);
        if let Some(field) = fields.get_mut(index) {
            field.is_file = !field.is_file;
        }
        self.rebuild_form_rows(&fields, window, cx);
        self.mark_dirty(cx);
    }

    pub fn pick_binary_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择请求体文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.binary_path_input
                        .update(cx, |state, cx| state.set_value(text, window, cx));
                    this.mark_dirty(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn pick_form_file(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择文件字段的文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let text = path.to_string_lossy().to_string();
                let _ = this.update_in(cx, |this, window, cx| {
                    if let Some(row) = this.form_rows.get(index) {
                        let value = row.value.clone();
                        value.update(cx, |state, cx| state.set_value(text, window, cx));
                    }
                    this.mark_dirty(cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /* ----------------------------- environments ----------------------------- */

    pub fn active_env_name(&self) -> String {
        self.environments
            .iter()
            .find(|e| e.id == self.active_environment)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| "未选择环境".to_string())
    }

    /// Snapshot of the editable rows of the active environment.
    pub fn current_env_variables(&self, cx: &App) -> Vec<VariableData> {
        self.env_rows
            .iter()
            .map(|row| VariableData {
                key: row.key.read(cx).value().to_string(),
                value: row.value.read(cx).value().to_string(),
                description: row.desc.read(cx).value().to_string(),
                secret: row.secret,
                enabled: row.enabled,
            })
            .collect()
    }

    /// Write the current row text back into the viewed scope (environment or globals).
    fn sync_viewed_scope(&mut self, cx: &App) {
        let vars = self.current_env_variables(cx);
        if self.viewing_global {
            self.globals = vars;
        } else if let Some(env) = self
            .environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            env.variables = vars;
        }
    }

    /// (Re)create input entities for the viewed scope (active env or globals).
    fn rebuild_env_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.env_rows.clear();
        self._env_subscriptions.clear();
        let vars = if self.viewing_global {
            self.globals.clone()
        } else {
            self.environments
                .iter()
                .find(|e| e.id == self.active_environment)
                .map(|e| e.variables.clone())
                .unwrap_or_default()
        };
        for v in vars {
            let key = cx.new(|cx| InputState::new(window, cx).default_value(v.key.clone()));
            let value = cx.new(|cx| InputState::new(window, cx).default_value(v.value.clone()));
            let desc =
                cx.new(|cx| InputState::new(window, cx).default_value(v.description.clone()));
            for input in [&key, &value, &desc] {
                let sub = cx.subscribe_in(
                    input,
                    window,
                    |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                        InputEvent::Change => cx.notify(),
                        InputEvent::Blur => this.persist(cx),
                        _ => {}
                    },
                );
                self._env_subscriptions.push(sub);
            }
            self.env_rows.push(EnvVarRow {
                enabled: v.enabled,
                secret: v.secret,
                key,
                value,
                desc,
            });
        }
        cx.notify();
    }

    /// Snapshot of the three variable scopes for `collection_id`: globals,
    /// collection variables (enabled only) and active environment (enabled only).
    fn variable_scopes(
        &self,
        collection_id: Option<&str>,
        cx: &App,
    ) -> (
        BTreeMap<String, String>,
        BTreeMap<String, String>,
        BTreeMap<String, String>,
    ) {
        let mut globals = BTreeMap::new();
        let mut collection = BTreeMap::new();
        let mut environment = BTreeMap::new();
        if self.viewing_global {
            // globals currently live in `env_rows`; the active env lives in `environments`.
            for row in &self.env_rows {
                let key = row.key.read(cx).value().to_string();
                let key = key.trim();
                if row.enabled && !key.is_empty() {
                    globals.insert(key.to_string(), row.value.read(cx).value().to_string());
                }
            }
            if let Some(env) = self
                .environments
                .iter()
                .find(|e| e.id == self.active_environment)
            {
                for v in &env.variables {
                    let key = v.key.trim();
                    if v.enabled && !key.is_empty() {
                        environment.insert(key.to_string(), v.value.clone());
                    }
                }
            }
        } else {
            for g in &self.globals {
                let key = g.key.trim();
                if g.enabled && !key.is_empty() {
                    globals.insert(key.to_string(), g.value.clone());
                }
            }
            for row in &self.env_rows {
                let key = row.key.read(cx).value().to_string();
                let key = key.trim();
                if row.enabled && !key.is_empty() {
                    environment.insert(key.to_string(), row.value.read(cx).value().to_string());
                }
            }
        }
        if let Some(col) = collection_id.and_then(|cid| self.collections.iter().find(|c| c.id == cid)) {
            for v in &col.variables {
                let key = v.key.trim();
                if v.enabled && !key.is_empty() {
                    collection.insert(key.to_string(), v.value.clone());
                }
            }
        }
        (globals, collection, environment)
    }

    /// Resolve variables for a specific collection in scope order:
    /// global < collection variables < active environment (COL-06).
    pub fn variable_map_for(
        &self,
        collection_id: Option<&str>,
        cx: &App,
    ) -> BTreeMap<String, String> {
        let (globals, collection, environment) = self.variable_scopes(collection_id, cx);
        merge_variable_scopes(globals, collection, environment)
    }

    /// Resolve variables in scope order: global < collection < active environment.
    pub fn active_variable_map(&self, cx: &App) -> BTreeMap<String, String> {
        let cid = self.active_collection().map(|c| c.id.clone());
        self.variable_map_for(cid.as_deref(), cx)
    }

    /// Keys of the currently viewed variable scope (active environment or
    /// globals) that are not referenced by any request, collection/folder script
    /// or active auth field, following references through enabled variable values
    /// (ENV-14). Empty keys / duplicate rows are ignored; order follows the table.
    pub fn unused_scope_variable_keys(&self, cx: &App) -> Vec<String> {
        let mut seeds: BTreeSet<String> = BTreeSet::new();
        for collection in &self.collections {
            seeds.extend(collection_variable_references(collection));
        }
        let mut definitions: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for collection in &self.collections {
            for variable in &collection.variables {
                let key = variable.key.trim();
                if variable.enabled && !key.is_empty() {
                    definitions
                        .entry(key.to_string())
                        .or_default()
                        .push(variable.value.clone());
                }
            }
        }
        // `variable_scopes` reflects the live edited rows for the viewed scope
        // plus the effective globals / active environment, collection excluded.
        let (globals, _collection, environment) = self.variable_scopes(None, cx);
        for (key, value) in globals.into_iter().chain(environment.into_iter()) {
            definitions.entry(key).or_default().push(value);
        }
        let used = expand_variable_references(&seeds, &definitions);
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut unused: Vec<String> = Vec::new();
        for row in &self.env_rows {
            let key = row.key.read(cx).value().trim().to_string();
            if key.is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            if !used.contains(&key) {
                unused.push(key);
            }
        }
        unused
    }

    /// Effective enabled variables of the current request scope: global <
    /// collection < environment, values `(raw_value, secret, source)`.
    fn effective_variable_definitions(
        &self,
        cx: &App,
    ) -> BTreeMap<String, (String, bool, &'static str)> {
        let mut defs: BTreeMap<String, (String, bool, &'static str)> = BTreeMap::new();
        if self.viewing_global {
            for row in &self.env_rows {
                let key = row.key.read(cx).value().trim().to_string();
                if row.enabled && !key.is_empty() {
                    defs.insert(
                        key,
                        (
                            row.value.read(cx).value().to_string(),
                            row.secret,
                            "全局",
                        ),
                    );
                }
            }
        } else {
            for v in &self.globals {
                let key = v.key.trim();
                if v.enabled && !key.is_empty() {
                    defs.insert(key.to_string(), (v.value.clone(), v.secret, "全局"));
                }
            }
        }
        if let Some(col) = self.active_collection() {
            for v in &col.variables {
                let key = v.key.trim();
                if v.enabled && !key.is_empty() {
                    defs.insert(key.to_string(), (v.value.clone(), v.secret, "集合"));
                }
            }
        }
        if self.viewing_global {
            if let Some(env) = self
                .environments
                .iter()
                .find(|e| e.id == self.active_environment)
            {
                for v in &env.variables {
                    let key = v.key.trim();
                    if v.enabled && !key.is_empty() {
                        defs.insert(key.to_string(), (v.value.clone(), v.secret, "环境"));
                    }
                }
            }
        } else {
            for row in &self.env_rows {
                let key = row.key.read(cx).value().trim().to_string();
                if row.enabled && !key.is_empty() {
                    defs.insert(
                        key,
                        (
                            row.value.read(cx).value().to_string(),
                            row.secret,
                            "环境",
                        ),
                    );
                }
            }
        }
        defs
    }

    /// Resolve which scope would win for a variable key in the current request
    /// context: Environment > Collection > Global > Dynamic > undefined, with
    /// shadowed lower scopes listed (ENV-11).
    pub fn resolve_variable_scope(&self, raw_key: &str, cx: &App) -> VariableScopeResolution {
        let key = raw_key.trim();
        if key.is_empty() {
            return VariableScopeResolution {
                key: String::new(),
                scope: "未定义",
                detail: "输入变量名查看最终命中作用域".to_string(),
                value: String::new(),
                secret: false,
                overridden: Vec::new(),
            };
        }
        let env_match: Option<(String, bool)> = if self.viewing_global {
            self.environments
                .iter()
                .find(|e| e.id == self.active_environment)
                .and_then(|env| {
                    env.variables
                        .iter()
                        .find(|v| {
                            v.enabled && !v.key.trim().is_empty() && v.key.trim() == key
                        })
                        .map(|v| (v.value.clone(), v.secret))
                })
        } else {
            self.env_rows
                .iter()
                .find(|row| {
                    let k = row.key.read(cx).value();
                    row.enabled && k.trim() == key
                })
                .map(|row| (row.value.read(cx).value().to_string(), row.secret))
        };
        let col_match: Option<(String, bool)> = self.active_collection().and_then(|col| {
            col.variables
                .iter()
                .find(|v| v.enabled && !v.key.trim().is_empty() && v.key.trim() == key)
                .map(|v| (v.value.clone(), v.secret))
        });
        let global_match: Option<(String, bool)> = if self.viewing_global {
            self.env_rows
                .iter()
                .find(|row| {
                    let k = row.key.read(cx).value();
                    row.enabled && k.trim() == key
                })
                .map(|row| (row.value.read(cx).value().to_string(), row.secret))
        } else {
            self.globals
                .iter()
                .find(|v| v.enabled && !v.key.trim().is_empty() && v.key.trim() == key)
                .map(|v| (v.value.clone(), v.secret))
        };
        if let Some((scope, (value, secret), overridden)) =
            resolve_scope_precedence(env_match, col_match, global_match)
        {
            let detail = match scope {
                "Environment" => self.active_env_name(),
                "Collection" => self
                    .active_collection()
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| "（无集合）".to_string()),
                _ => "全局变量".to_string(),
            };
            VariableScopeResolution {
                key: key.to_string(),
                scope,
                detail,
                value,
                secret,
                overridden,
            }
        } else if DYNAMIC_VARIABLE_NAMES.contains(&key) {
            VariableScopeResolution {
                key: key.to_string(),
                scope: "Dynamic",
                detail: "内置动态变量".to_string(),
                value: "发送时自动生成".to_string(),
                secret: false,
                overridden: Vec::new(),
            }
        } else {
            VariableScopeResolution {
                key: key.to_string(),
                scope: "未定义",
                detail: "未命中任何作用域".to_string(),
                value: String::new(),
                secret: false,
                overridden: Vec::new(),
            }
        }
    }

    /// Viable variables for `{{` autocomplete: effective environment / collection
    /// / global variables followed by built-in dynamic variables (ENV-06).
    pub fn completion_variables(&self, cx: &App) -> Vec<VariableCompletionItem> {
        let mut items: Vec<VariableCompletionItem> = self
            .effective_variable_definitions(cx)
            .into_iter()
            .map(|(name, (value, secret, source))| VariableCompletionItem {
                name,
                value,
                source,
                secret,
            })
            .collect();
        for name in DYNAMIC_VARIABLE_NAMES {
            items.push(VariableCompletionItem {
                name: (*name).to_string(),
                value: "发送时自动生成".to_string(),
                source: "动态",
                secret: false,
            });
        }
        items
    }

    /// Refresh the autocomplete popup after an input change (ENV-06). Keeps the
    /// previous state across an Enter-inserted newline so submit can accept it.
    pub fn update_variable_completion(
        &mut self,
        target: CompletionTarget,
        value: &str,
        cursor: usize,
        cx: &mut Context<Self>,
    ) {
        if let Some(existing) = &self.var_completion {
            if existing.target == target
                && is_single_newline_insertion(&existing.value_snapshot, value, existing.cursor)
            {
                return;
            }
        }
        if let Some((trigger_start, query)) = detect_variable_completion(value, cursor) {
            let candidates = self.completion_variables(cx);
            let items = filter_variable_completions(&candidates, &query);
            self.var_completion = Some(VariableCompletionState {
                target,
                trigger_start,
                cursor,
                query,
                items,
                selected: 0,
                value_snapshot: value.to_string(),
            });
        } else {
            self.var_completion = None;
        }
        cx.notify();
    }

    pub fn refresh_completion_input(
        &mut self,
        input: &Entity<InputState>,
        target: CompletionTarget,
        cx: &mut Context<Self>,
    ) {
        let (value, cursor) = {
            let state = input.read(cx);
            (state.value().to_string(), state.cursor())
        };
        self.update_variable_completion(target, &value, cursor, cx);
    }

    pub fn refresh_completion_textarea(
        &mut self,
        input: &Entity<TextareaState>,
        target: CompletionTarget,
        cx: &mut Context<Self>,
    ) {
        let (value, cursor) = {
            let state = input.read(cx);
            (state.value().to_string(), state.cursor())
        };
        self.update_variable_completion(target, &value, cursor, cx);
    }

    pub fn close_variable_completion(&mut self, cx: &mut Context<Self>) {
        if self.var_completion.take().is_some() {
            cx.notify();
        }
    }

    pub fn move_variable_completion(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(state) = self.var_completion.as_mut() else {
            return;
        };
        if state.items.is_empty() {
            return;
        }
        let len = state.items.len() as isize;
        state.selected = (state.selected as isize + delta).rem_euclid(len) as usize;
        let target = state.target;
        let cursor = state.cursor;
        let selected = state.selected;
        self.var_completion_scroll.scroll_to_item(selected);
        self.restore_completion_cursor(target, cursor, cx);
        cx.notify();
    }

    fn restore_completion_cursor(
        &self,
        target: CompletionTarget,
        cursor: usize,
        cx: &mut Context<Self>,
    ) {
        match target {
            CompletionTarget::Url => restore_input_cursor(&self.url_input, cursor, cx),
            CompletionTarget::Headers => restore_textarea_cursor(&self.headers_input, cursor, cx),
            CompletionTarget::Body => restore_textarea_cursor(&self.body_input, cursor, cx),
            CompletionTarget::AuthToken => restore_input_cursor(&self.auth_token_input, cursor, cx),
            CompletionTarget::AuthUser => restore_input_cursor(&self.auth_user_input, cursor, cx),
            CompletionTarget::AuthPass => restore_input_cursor(&self.auth_pass_input, cursor, cx),
            CompletionTarget::AuthKeyName => {
                restore_input_cursor(&self.auth_key_name_input, cursor, cx)
            }
            CompletionTarget::AuthKeyValue => {
                restore_input_cursor(&self.auth_key_value_input, cursor, cx)
            }
            CompletionTarget::BinaryPath => {
                restore_input_cursor(&self.binary_path_input, cursor, cx)
            }
            CompletionTarget::PathVar(idx) => {
                if let Some(row) = self.path_rows.get(idx) {
                    restore_input_cursor(&row.value, cursor, cx);
                }
            }
            CompletionTarget::ParamKey(idx) => {
                if let Some(row) = self.param_rows.get(idx) {
                    restore_input_cursor(&row.key, cursor, cx);
                }
            }
            CompletionTarget::ParamValue(idx) => {
                if let Some(row) = self.param_rows.get(idx) {
                    restore_input_cursor(&row.value, cursor, cx);
                }
            }
            CompletionTarget::FormKey(idx) => {
                if let Some(row) = self.form_rows.get(idx) {
                    restore_input_cursor(&row.key, cursor, cx);
                }
            }
            CompletionTarget::FormValue(idx) => {
                if let Some(row) = self.form_rows.get(idx) {
                    restore_input_cursor(&row.value, cursor, cx);
                }
            }
            CompletionTarget::PreScript => {
                restore_textarea_cursor(&self.pre_script_input, cursor, cx)
            }
            CompletionTarget::TestScript => {
                restore_textarea_cursor(&self.test_script_input, cursor, cx)
            }
        }
    }

    fn apply_completion_to_target(
        &self,
        target: CompletionTarget,
        state: &VariableCompletionState,
        insertion: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let start = state.trigger_start;
        let cursor = state.cursor;
        let snapshot = state.value_snapshot.as_str();
        match target {
            CompletionTarget::Url => apply_input_completion(
                &self.url_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::Headers => apply_textarea_completion(
                &self.headers_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::Body => apply_textarea_completion(
                &self.body_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::AuthToken => apply_input_completion(
                &self.auth_token_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::AuthUser => apply_input_completion(
                &self.auth_user_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::AuthPass => apply_input_completion(
                &self.auth_pass_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::AuthKeyName => apply_input_completion(
                &self.auth_key_name_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::AuthKeyValue => apply_input_completion(
                &self.auth_key_value_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::BinaryPath => apply_input_completion(
                &self.binary_path_input, start, cursor, insertion, snapshot, window, cx,
            ),
            CompletionTarget::PathVar(idx) => self
                .path_rows
                .get(idx)
                .map(|row| {
                    apply_input_completion(
                        &row.value, start, cursor, insertion, snapshot, window, cx,
                    )
                })
                .unwrap_or(false),
            CompletionTarget::ParamKey(idx) => self
                .param_rows
                .get(idx)
                .map(|row| {
                    apply_input_completion(
                        &row.key, start, cursor, insertion, snapshot, window, cx,
                    )
                })
                .unwrap_or(false),
            CompletionTarget::ParamValue(idx) => self
                .param_rows
                .get(idx)
                .map(|row| {
                    apply_input_completion(
                        &row.value, start, cursor, insertion, snapshot, window, cx,
                    )
                })
                .unwrap_or(false),
            CompletionTarget::FormKey(idx) => self
                .form_rows
                .get(idx)
                .map(|row| {
                    apply_input_completion(
                        &row.key, start, cursor, insertion, snapshot, window, cx,
                    )
                })
                .unwrap_or(false),
            CompletionTarget::FormValue(idx) => self
                .form_rows
                .get(idx)
                .map(|row| {
                    apply_input_completion(
                        &row.value, start, cursor, insertion, snapshot, window, cx,
                    )
                })
                .unwrap_or(false),
            CompletionTarget::PreScript => apply_textarea_completion(
                &self.pre_script_input,
                start,
                cursor,
                insertion,
                snapshot,
                window,
                cx,
            ),
            CompletionTarget::TestScript => apply_textarea_completion(
                &self.test_script_input,
                start,
                cursor,
                insertion,
                snapshot,
                window,
                cx,
            ),
        }
    }

    /// Accept the selected autocomplete item, inserting `{{name}}` in place of
    /// the typed `{{query` in the owning input and moving the cursor after it
    /// (ENV-06).
    pub fn accept_variable_completion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.var_completion.clone() else {
            return;
        };
        let Some(item) = state.items.get(state.selected).cloned() else {
            return;
        };
        let insertion = format!("{{{{{}}}}}", item.name);
        let target = state.target;
        let applied = self.apply_completion_to_target(target, &state, &insertion, window, cx);
        self.var_completion = None;
        if applied {
            match target {
                CompletionTarget::Url => {
                    self.mark_dirty(cx);
                    self.on_url_changed(window, cx);
                }
                CompletionTarget::ParamKey(_) | CompletionTarget::ParamValue(_) => {
                    self.sync_url_from_params(window, cx);
                    self.mark_dirty(cx);
                }
                CompletionTarget::Body => {
                    self.body_format_feedback = None;
                    self.mark_dirty(cx);
                }
                _ => self.mark_dirty(cx),
            }
        }
        cx.notify();
    }

    pub fn select_variable_completion(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(state) = self.var_completion.as_mut() {
            if index < state.items.len() && state.selected != index {
                state.selected = index;
                self.var_completion_scroll.scroll_to_item(index);
                cx.notify();
            }
        }
    }

    pub fn select_and_accept_variable_completion(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = self.var_completion.as_mut() {
            if index < state.items.len() {
                state.selected = index;
            }
        }
        self.accept_variable_completion(window, cx);
    }

    /// Variable references of the current request editor with their effective
    /// definition source and current value (ENV-07 / ENV-16). Recomputed on every
    /// render so switching environments or script mutations refresh the bar.
    pub fn active_request_variable_infos(&self, cx: &App) -> Vec<VariableReferenceInfo> {
        let request = self.editor_request_snapshot(cx);
        let auth = self.effective_editor_auth(cx);
        let names = request_variable_names(&request, &auth);
        if names.is_empty() {
            return Vec::new();
        }
        let vars = self.active_variable_map(cx);
        let defs = self.effective_variable_definitions(cx);
        names
            .into_iter()
            .map(|name| {
                if let Some((raw, secret, source)) = defs.get(&name) {
                    let resolution = apilogue_core::resolve_template(raw, &vars);
                    VariableReferenceInfo {
                        name,
                        defined: true,
                        secret: *secret,
                        source,
                        value: raw.clone(),
                        has_cycle: !resolution.cycles.is_empty(),
                    }
                } else {
                    VariableReferenceInfo {
                        name,
                        defined: false,
                        secret: false,
                        source: "",
                        value: String::new(),
                        has_cycle: false,
                    }
                }
            })
            .collect()
    }

    pub fn enable_count(&self, env: &EnvironmentData) -> usize {
        if env.id == self.active_environment && !self.viewing_global {
            self.env_rows.iter().filter(|r| r.enabled).count()
        } else {
            env.variables.iter().filter(|v| v.enabled).count()
        }
    }

    /// Switch the active environment (loads its rows and saves the old one).
    pub fn switch_environment(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_environment == id && !self.viewing_global {
            return;
        }
        self.sync_viewed_scope(cx);
        self.viewing_global = false;
        self.active_environment = id;
        self.env_feedback = None;
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
    }

    /// Switch the variable table to edit global variables.
    pub fn switch_to_globals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.viewing_global {
            return;
        }
        self.sync_viewed_scope(cx);
        self.viewing_global = true;
        self.env_feedback = None;
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
    }

    /// Import `KEY=VALUE` entries from a `.env` file into the viewed scope.
    pub fn import_dotenv_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 .env 文件".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                let content = std::fs::read_to_string(&path);
                let _ = this.update_in(cx, |this, window, cx| {
                    match content {
                        Err(err) => {
                            this.env_feedback =
                                Some((false, format!("读取 .env 文件失败：{err}")));
                        }
                        Ok(text) => {
                            let parsed = apilogue_core::parse_dotenv(&text);
                            if parsed.entries.is_empty() {
                                let mut msg = format!("{file_name} 中没有可导入的变量");
                                if !parsed.skipped.is_empty() {
                                    msg.push_str(&format!(
                                        "（忽略 {} 行无效内容）",
                                        parsed.skipped.len()
                                    ));
                                }
                                this.env_feedback = Some((false, msg));
                            } else {
                                this.sync_viewed_scope(cx);
                                let (scope_name, added, updated) = if this.viewing_global {
                                    let (a, u) = merge_dotenv_vars(&mut this.globals, &parsed.entries);
                                    ("全局变量".to_string(), a, u)
                                } else {
                                    let env_name = this.active_env_name();
                                    let active_id = this.active_environment.clone();
                                    let (a, u) = match this
                                        .environments
                                        .iter_mut()
                                        .find(|e| e.id == active_id)
                                    {
                                        Some(env) => {
                                            merge_dotenv_vars(&mut env.variables, &parsed.entries)
                                        }
                                        None => (0, 0),
                                    };
                                    (env_name, a, u)
                                };
                                this.rebuild_env_rows(window, cx);
                                this.persist(cx);
                                let mut msg = format!(
                                    "已从 {file_name} 导入 {} 个变量到「{scope_name}」（新增 {added}，更新 {updated}）",
                                    added + updated
                                );
                                if !parsed.skipped.is_empty() {
                                    msg.push_str(&format!(
                                        "；忽略 {} 行无效内容",
                                        parsed.skipped.len()
                                    ));
                                }
                                this.env_feedback = Some((true, msg));
                            }
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Export enabled variables of the viewed scope to a `.env` file.
    pub fn export_dotenv_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_viewed_scope(cx);
        let scope_label = if self.viewing_global {
            "全局变量".to_string()
        } else {
            self.active_env_name()
        };
        let vars: Vec<VariableData> = if self.viewing_global {
            self.globals.clone()
        } else {
            self.environments
                .iter()
                .find(|e| e.id == self.active_environment)
                .map(|e| e.variables.clone())
                .unwrap_or_default()
        };
        let (text, exported, skipped, masked) = build_export_dotenv_text(
            &scope_label,
            &vars,
            self.export_include_secrets,
        );
        if exported == 0 {
            self.env_feedback = Some((
                false,
                format!("「{scope_label}」没有已启用的变量可导出"),
            ));
            cx.notify();
            return;
        }
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some("apilogue.env"));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, text.as_bytes()) {
                        Ok(_) => {
                            let mut msg = format!("已导出 {exported} 个变量到 {}", path.display());
                            if skipped > 0 {
                                msg.push_str(&format!("（跳过 {skipped} 个已禁用/空名变量）"));
                            }
                            if masked > 0 {
                                msg.push_str(&format!("（{masked} 个敏感值已掩码为 ***）"));
                            }
                            this.env_feedback = Some((true, msg));
                        }
                        Err(err) => {
                            this.env_feedback = Some((false, format!("导出 .env 失败：{err}")));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Import a Postman Environment JSON file as a new environment and switch to it (IO-04).
    pub fn import_postman_environment_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择 Postman Environment JSON".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let Some(path) = paths.into_iter().next() else {
                    return;
                };
                let file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path.to_string_lossy().to_string());
                let content = std::fs::read_to_string(&path);
                let _ = this.update_in(cx, |this, window, cx| {
                    match content {
                        Err(err) => {
                            this.env_feedback =
                                Some((false, format!("读取环境文件失败：{err}")));
                        }
                        Ok(text) => match parse_postman_environment(&text) {
                            Err(err) => {
                                this.env_feedback = Some((false, err));
                            }
                            Ok(parsed) => {
                                if parsed.values.is_empty() {
                                    let mut msg = format!("{file_name} 中没有可导入的变量");
                                    if parsed.skipped > 0 {
                                        msg.push_str(&format!(
                                            "（忽略 {} 条无效项）",
                                            parsed.skipped
                                        ));
                                    }
                                    this.env_feedback = Some((false, msg));
                                } else {
                                    let skipped = parsed.skipped;
                                    let total = parsed.values.len();
                                    let disabled =
                                        parsed.values.iter().filter(|v| !v.enabled).count();
                                    let secrets =
                                        parsed.values.iter().filter(|v| v.secret).count();
                                    let base_name = parsed.name.trim().to_string();
                                    let mut name = if base_name.is_empty() {
                                        "导入的环境".to_string()
                                    } else {
                                        base_name.clone()
                                    };
                                    let mut suffix = 2;
                                    while this.environments.iter().any(|e| e.name == name) {
                                        name = if base_name.is_empty() {
                                            format!("导入的环境 ({suffix})")
                                        } else {
                                            format!("{base_name} ({suffix})")
                                        };
                                        suffix += 1;
                                    }
                                    let variables: Vec<VariableData> = parsed
                                        .values
                                        .into_iter()
                                        .map(|v| VariableData {
                                            key: v.key,
                                            value: v.value,
                                            description: "从 Postman 环境导入".into(),
                                            secret: v.secret,
                                            enabled: v.enabled,
                                        })
                                        .collect();
                                    this.sync_viewed_scope(cx);
                                    let env_id = new_id("env");
                                    this.environments.push(EnvironmentData {
                                        id: env_id.clone(),
                                        name: name.clone(),
                                        variables,
                                    });
                                    this.active_environment = env_id;
                                    this.viewing_global = false;
                                    this.rebuild_env_rows(window, cx);
                                    this.persist(cx);
                                    let mut msg = format!(
                                        "已从 {file_name} 导入环境「{name}」：{total} 个变量"
                                    );
                                    if secrets > 0 {
                                        msg.push_str(&format!("（{secrets} 个 Secret）"));
                                    }
                                    if disabled > 0 {
                                        msg.push_str(&format!("，{disabled} 个禁用"));
                                    }
                                    if skipped > 0 {
                                        msg.push_str(&format!("；忽略 {skipped} 条无效项"));
                                    }
                                    this.env_feedback = Some((true, msg));
                                }
                            }
                        },
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Export the viewed scope (active environment or globals) as a Postman Environment JSON (IO-04).
    pub fn export_postman_environment_file(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_viewed_scope(cx);
        let is_global = self.viewing_global;
        let scope_label = if is_global {
            "全局变量".to_string()
        } else {
            self.active_env_name()
        };
        let vars: Vec<VariableData> = if is_global {
            self.globals.clone()
        } else {
            self.environments
                .iter()
                .find(|e| e.id == self.active_environment)
                .map(|e| e.variables.clone())
                .unwrap_or_default()
        };
        if vars.is_empty() {
            self.env_feedback = Some((
                false,
                format!("「{scope_label}」没有变量可导出为 Postman 环境"),
            ));
            cx.notify();
            return;
        }
        let total = vars.len();
        let disabled = vars.iter().filter(|v| !v.enabled).count();
        let secrets = vars.iter().filter(|v| v.secret).count();
        let include_secrets = self.export_include_secrets;
        let masked = if include_secrets {
            0
        } else {
            vars.iter().filter(|v| export_variable_is_masked(v)).count()
        };
        let env = build_export_postman_environment(&scope_label, is_global, &vars, include_secrets);
        let text = export_postman_environment(&env);
        let file_name = postman_environment_file_name(&scope_label);
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some(file_name.as_str()));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, text.as_bytes()) {
                        Ok(_) => {
                            let mut msg =
                                format!("已导出 {total} 个变量到 {}", path.display());
                            if include_secrets && secrets > 0 {
                                msg.push_str(&format!("（{secrets} 个 Secret 明文写入）"));
                            } else if masked > 0 {
                                msg.push_str(&format!("（{masked} 个敏感值已掩码为 ***）"));
                            }
                            if disabled > 0 {
                                msg.push_str(&format!("，{disabled} 个禁用变量保留 enabled=false"));
                            }
                            this.env_feedback = Some((true, msg));
                        }
                        Err(err) => {
                            this.env_feedback =
                                Some((false, format!("导出 Postman 环境失败：{err}")));
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Append a new empty variable to the viewed scope.
    pub fn add_env_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_viewed_scope(cx);
        if self.viewing_global {
            self.globals.push(var("", "", "", false, true));
        } else if let Some(env) = self
            .environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            env.variables.push(var("", "", "", false, true));
        }
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
    }

    pub fn delete_env_variable(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_viewed_scope(cx);
        if self.viewing_global {
            if index < self.globals.len() {
                self.globals.remove(index);
            }
        } else if let Some(env) = self
            .environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            if index < env.variables.len() {
                env.variables.remove(index);
            }
        }
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
    }

    /// Ask before removing every unused variable in the currently viewed scope
    /// (ENV-14). Shows the count and first few names in the confirm dialog.
    pub fn request_clean_unused_variables(&mut self, cx: &mut Context<Self>) {
        let keys = self.unused_scope_variable_keys(cx);
        if keys.is_empty() {
            self.push_toast(ToastTone::Info, "当前作用域没有未使用的变量", cx);
            cx.notify();
            return;
        }
        let scope = if self.viewing_global {
            "全局变量"
        } else {
            "当前环境"
        };
        let preview = if keys.len() <= 6 {
            keys.join("、")
        } else {
            format!("{} 等 {} 个", keys[..6].join("、"), keys.len())
        };
        let count = keys.len();
        self.open_confirm(
            ConfirmAction::CleanUnusedVariables,
            "清理未使用变量？",
            format!(
                "将删除{scope}中 {count} 个未被任何请求引用的变量：{preview}。删除后无法恢复，是否继续？"
            ),
            &format!("清理 {count} 个变量"),
            cx,
        );
    }

    fn clean_unused_variables_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let unused: BTreeSet<String> = self
            .unused_scope_variable_keys(cx)
            .into_iter()
            .collect();
        if unused.is_empty() {
            return;
        }
        let vars = self.current_env_variables(cx);
        let before = vars.len();
        let kept: Vec<VariableData> = vars
            .into_iter()
            .filter(|v| {
                let key = v.key.trim();
                key.is_empty() || !unused.contains(key)
            })
            .collect();
        let removed = before.saturating_sub(kept.len());
        if removed == 0 {
            return;
        }
        if self.viewing_global {
            self.globals = kept;
        } else if let Some(env) = self
            .environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            env.variables = kept;
        }
        self.env_feedback = Some((true, format!("已清理 {removed} 个未使用变量")));
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
    }

    /// Open the text-mode batch editor for the currently viewed environment /
    /// globals scope (ENV-03).
    pub fn open_env_batch_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vars = self.current_env_variables(cx);
        let text = format_env_batch_text(&vars, !self.reveal_secrets);
        self.env_batch_input.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.focus(window, cx);
        });
        self.env_batch_error = None;
        self.show_env_batch = true;
        self.show_env_menu = false;
        cx.notify();
    }

    pub fn close_env_batch_editor(&mut self, cx: &mut Context<Self>) {
        if self.show_env_batch {
            self.show_env_batch = false;
            self.env_batch_error = None;
            cx.notify();
        }
    }

    /// Parse and apply the batch editor content to the viewed scope (ENV-03).
    pub fn apply_env_batch_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.env_batch_input.read(cx).value().to_string();
        let existing = self.current_env_variables(cx);
        let mask_secrets = !self.reveal_secrets;
        match apply_env_batch_text(&existing, &text, mask_secrets) {
            Ok((vars, added, updated, removed)) => {
                if self.viewing_global {
                    self.globals = vars;
                } else if let Some(env) = self
                    .environments
                    .iter_mut()
                    .find(|e| e.id == self.active_environment)
                {
                    env.variables = vars;
                }
                let msg = format!("批量编辑已应用：新增 {added}、更新 {updated}、删除 {removed}");
                self.env_feedback = Some((true, msg.clone()));
                self.show_env_batch = false;
                self.env_batch_error = None;
                self.rebuild_env_rows(window, cx);
                self.persist(cx);
                self.push_toast(ToastTone::Success, msg, cx);
                cx.notify();
            }
            Err(err) => {
                self.env_batch_error = Some(err);
                cx.notify();
            }
        }
    }

    /// Create a new empty environment and switch to it.
    pub fn add_environment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_viewed_scope(cx);
        let id = new_id("env");
        self.environments.push(EnvironmentData {
            id: id.clone(),
            name: "新建环境".into(),
            variables: Vec::new(),
        });
        self.viewing_global = false;
        self.active_environment = id;
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
    }

    /// Duplicate an environment (with all its variables) and switch to the copy.
    pub fn duplicate_environment(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_viewed_scope(cx);
        let Some(idx) = self.environments.iter().position(|e| e.id == id) else {
            return;
        };
        let mut copy = self.environments[idx].clone();
        let new_id = new_id("env");
        copy.id = new_id.clone();
        copy.name = format!("{} 副本", copy.name);
        self.environments.insert(idx + 1, copy);
        self.viewing_global = false;
        self.active_environment = new_id;
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
    }

    /// Delete an environment (the last remaining one cannot be deleted).
    pub fn delete_environment(&mut self, id: &str, _window: &mut Window, cx: &mut Context<Self>) {
        if self.environments.len() <= 1 {
            return;
        }
        let Some(env) = self.environments.iter().find(|e| e.id == id) else {
            return;
        };
        let name = env.name.clone();
        let count = env.variables.len();
        let message = if count == 0 {
            format!("将删除环境「{name}」及其变量，此操作无法撤销。")
        } else {
            format!("将删除环境「{name}」及其 {count} 个变量，此操作无法撤销。")
        };
        self.open_confirm(
            ConfirmAction::DeleteEnvironment(id.to_string()),
            "删除环境？",
            message,
            "删除环境",
            cx,
        );
    }

    fn delete_environment_now(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.environments.len() <= 1 {
            return;
        }
        let Some(pos) = self.environments.iter().position(|e| e.id == id) else {
            return;
        };
        self.sync_viewed_scope(cx);
        let was_active = self.active_environment == id;
        self.environments.remove(pos);
        if self.rename_target == Some(RenameTarget::Environment(id.to_string())) {
            self.rename_target = None;
        }
        let active_missing = !self
            .environments
            .iter()
            .any(|e| e.id == self.active_environment);
        if was_active || active_missing {
            let idx = next_tab_index(self.environments.len(), pos).unwrap_or(0);
            self.active_environment = self.environments[idx].id.clone();
            self.viewing_global = false;
            self.rebuild_env_rows(window, cx);
        }
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_env_variable_enabled(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.env_rows.get_mut(index) {
            row.enabled = !row.enabled;
            self.persist(cx);
            cx.notify();
        }
    }

    pub fn toggle_env_variable_secret(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.env_rows.get_mut(index) {
            row.secret = !row.secret;
            self.persist(cx);
            cx.notify();
        }
    }

    pub fn toggle_reveal_secrets(&mut self, cx: &mut Context<Self>) {
        self.reveal_secrets = !self.reveal_secrets;
        cx.notify();
    }

    /// Save the editable workspace state to the local data directory.
    /// Build the serializable snapshot of all in-memory app state, syncing the
    /// active editor back into the saved request and viewed variable scope.
    fn current_state_data(&mut self, cx: &App) -> AppStateData {
        self.sync_active_request_from_editor(cx);
        self.dirty = false;
        let (cleanup_policy, _) = self.cleanup_policy_setting(cx);
        self.cleanup_policy = cleanup_policy.clone();
        let (auto_backup, _) = self.auto_backup_setting(cx);
        self.auto_backup = auto_backup.clone();
        let (mock_settings, _) = self.mock_setting(cx);
        self.mock = mock_settings.clone();
        let mut environments = self.environments.clone();
        let mut globals = self.globals.clone();
        if self.viewing_global {
            globals = self.current_env_variables(cx);
        } else if let Some(env) = environments
            .iter_mut()
            .find(|e| e.id == self.active_environment)
        {
            env.variables = self.current_env_variables(cx);
        }
        AppStateData {
            schema_version: apilogue_storage::STATE_SCHEMA_VERSION,
            theme: match self.theme {
                ThemeMode::Dark => "midnight".to_string(),
                ThemeMode::Light => "daylight".to_string(),
            },
            method: self.method.as_str().to_string(),
            url: self.url_input.read(cx).value().to_string(),
            headers_text: self.headers_input.read(cx).value().to_string(),
            body_text: self.body_input.read(cx).value().to_string(),
            body_mode: self.request_body_kind.id().to_string(),
            form_fields: self.current_form_fields(cx),
            binary_path: self.binary_path_input.read(cx).value().to_string(),
            pre_request_script: self.pre_script_input.read(cx).value().to_string(),
            test_script: self.test_script_input.read(cx).value().to_string(),
            history: self.history.clone(),
            active_environment: self.active_environment.clone(),
            environments,
            globals,
            auth: self.editor_auth_data(cx),
            timeout_ms: self.timeout_setting(cx).0,
            follow_redirects: self.follow_redirects,
            max_redirects: self.max_redirects_setting(cx).0,
            verify_tls: self.verify_tls,
            proxy: self.proxy_input.read(cx).value().trim().to_string(),
            http_version: self.http_version.id().to_string(),
            webdav: self.webdav_config(cx),
            network: self.network_config(cx),
            collections: self.collections.clone(),
            open_tabs: self.open_tabs.clone(),
            active_request: self.active_request.clone(),
            runner: RunnerConfigData {
                collection_id: self.runner_collection_id.clone().unwrap_or_default(),
                iterations: self
                    .runner_iterations_input
                    .read(cx)
                    .value()
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .unwrap_or(1)
                    .min(50),
                data_path: self
                    .runner_data_path_input
                    .read(cx)
                    .value()
                    .trim()
                    .to_string(),
                delay_ms: parse_runner_delay(&self.runner_delay_input.read(cx).value()),
                retries: parse_runner_retries(&self.runner_retries_input.read(cx).value()),
                continue_on_error: self.runner_continue_on_error,
                save_responses: self.runner_save_responses,
                reset_variables_each_iteration: self.runner_reset_variables,
                keep_session_variables: self.runner_keep_session_variables,
            },
            response_view: normalized_response_view(self.response_view.clone()),
            ui_scale: self.ui_scale,
            code_font_size: self.code_font_size,
            mono_font: self.mono_font.id().to_string(),
            trash: self.trash.clone(),
            snapshots: self.snapshots.clone(),
            cookies: self.cookies.clone(),
            cookie_jar_enabled: self.cookie_jar_enabled,
            script_timeout_ms: self.script_timeout_setting(cx).0,
            script_memory_limit_mb: self.script_memory_limit_setting(cx).0,
            scripts_enabled: self.scripts_enabled,
            runner_stop_on_script_error: self.runner_stop_on_script_error,
            update_channel: self.update_channel.id().to_string(),
            cleanup: cleanup_policy,
            auto_backup,
            git_friendly_store: self.git_friendly_store,
            history_redact_sensitive: self.history_redact_sensitive,
            mock: self.mock.clone(),
            onboarding_completed: self.onboarding_completed,
        }
    }

    /// Snapshot of layout-only state saved to `layout.json` (COL-11).
    fn layout_data(&self) -> WorkspaceLayoutData {
        WorkspaceLayoutData {
            collapsed_collections: self.collapsed_collections.clone(),
            collapsed_folders: self.collapsed_folders.clone(),
            sidebar_width: self.sidebar_width,
            sidebar_tab: self.sidebar_tab.id().to_string(),
            window: Some(self.window_placement.to_state()),
        }
    }

    /// UX-09: window bounds changed (move / resize / maximize). Update the
    /// cached placement immediately and debounce the `layout.json` write so
    /// drag-resizing doesn't hammer the disk.
    fn on_window_bounds_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_display_metrics(window, cx);
        let placement = crate::window_state::placement_from_window_bounds(&window.window_bounds());
        if placement == self.window_placement {
            return;
        }
        self.window_placement = placement;
        self.window_save_gen = self.window_save_gen.wrapping_add(1);
        let generation = self.window_save_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.window_save_gen == generation {
                    this.persist_layout();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// UX-18: refresh the cached monitor DPI / visible logical size.
    fn update_display_metrics(&mut self, window: &Window, cx: &App) {
        self.display_scale_factor = window.scale_factor();
        if let Some(display) = window.display(cx) {
            let b = display.visible_bounds();
            self.display_logical_size =
                (f32::from(b.size.width), f32::from(b.size.height));
        }
    }

    /// Persist layout-only state without touching unsaved request edits (COL-11).
    pub fn persist_layout(&self) {
        if self.instance_lock.is_none() {
            return;
        }
        if let Err(err) = apilogue_storage::save_layout(&self.data_dir, &self.layout_data()) {
            eprintln!("apilogue: failed to save workspace layout: {err}");
        }
    }

    pub fn persist(&mut self, cx: &App) {
        // DATA-11: without the exclusive write lock (another instance owns the
        // data directory) all local writes are skipped (read-only mode).
        if self.instance_lock.is_none() {
            return;
        }
        let mut state = self.current_state_data(cx);
        // DATA-05: periodic local backup snapshots written on save.
        if self.auto_backup.enabled {
            let settings = self.auto_backup.normalized();
            let now = now_unix_ms() as u64;
            let interval_ms = settings.interval_minutes as u64 * 60_000;
            let due = settings.last_backup_ms == 0
                || now.saturating_sub(settings.last_backup_ms) >= interval_ms;
            if due {
                match write_backup_bundle(
                    &state,
                    &self.data_dir,
                    settings.include_history,
                    settings.include_credentials,
                    now,
                    settings.max_files,
                ) {
                    Ok(path) => {
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string());
                        let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
                        self.auto_backup.last_backup_ms = now;
                        state.auto_backup = self.auto_backup.normalized();
                        self.auto_backup_feedback = Some((
                            true,
                            format!(
                                "已自动备份到 backups/{name}（{} 字节，保留最近 {} 个）",
                                size, settings.max_files
                            ),
                        ));
                    }
                    Err(err) => {
                        self.auto_backup_feedback =
                            Some((false, format!("自动备份失败：{err}")));
                        eprintln!("apilogue: automatic backup failed: {err}");
                    }
                }
            }
        }
        if let Err(err) = apilogue_storage::save_state(&self.data_dir, &state) {
            eprintln!("apilogue: failed to save local state: {err}");
        }
        // AUTO-04 / AUTO-06: optional Git-friendly mirror of collections /
        // environments / globals (redacted, deterministic pretty JSON).
        if self.git_friendly_store {
            match apilogue_storage::write_git_friendly_store(&self.data_dir, &state) {
                Ok(summary) => {
                    let stale = if summary.removed_stale > 0 {
                        format!("，清理 {} 个过期文件", summary.removed_stale)
                    } else {
                        String::new()
                    };
                    self.git_store_feedback = Some((
                        true,
                        format!(
                            "已更新 Git 友好存储：集合 {} · 环境 {} · 全局变量 {}（{} 个文件{}）",
                            summary.collections,
                            summary.environments,
                            summary.globals,
                            summary.files,
                            stale
                        ),
                    ));
                }
                Err(err) => {
                    self.git_store_feedback =
                        Some((false, format!("写入 Git 友好存储失败：{err}")));
                    eprintln!("apilogue: failed to write git-friendly store: {err}");
                }
            }
        } else {
            self.git_store_feedback = None;
        }
        self.persist_layout();
        if let Some(id) = self.active_request.as_deref() {
            if let Some(req) = request_in(&self.collections, id) {
                self.clean_request_snapshot = Some(req.clone());
            }
        }
        // Explicit save makes any auto-saved draft obsolete (COL-08).
        apilogue_storage::clear_draft(&self.data_dir);
    }

    /// AUTO-04: toggle the Git-friendly workspace mirror (About → 本地数据).
    pub fn toggle_git_friendly_store(&mut self, cx: &mut Context<Self>) {
        self.git_friendly_store = !self.git_friendly_store;
        self.persist(cx);
        if self.git_friendly_store {
            self.push_toast(ToastTone::Success, "已启用 Git 友好存储并写出镜像", cx);
        } else {
            self.git_store_feedback =
                Some((true, "已关闭自动写入；已有 git/ 目录文件保留".into()));
            self.push_toast(ToastTone::Info, "已关闭 Git 友好存储", cx);
        }
        cx.notify();
    }

    /// Manually write / refresh the Git-friendly mirror even without new edits.
    pub fn write_git_store_now(&mut self, cx: &mut Context<Self>) {
        self.persist(cx);
        let ok = self
            .git_store_feedback
            .as_ref()
            .map(|(ok, _)| *ok)
            .unwrap_or(false);
        if ok {
            self.push_toast(ToastTone::Success, "已写入 Git 友好存储镜像", cx);
        } else {
            self.push_toast(ToastTone::Error, "写入 Git 友好存储失败", cx);
        }
        cx.notify();
    }

    /// Snapshot of the current editor as a `RequestData` (used for history and
    /// saving history entries as requests).
    fn editor_request_snapshot(&self, cx: &App) -> RequestData {
        let name = self
            .active_request_names()
            .map(|(_, n)| n)
            .unwrap_or_else(|| "历史请求".to_string());
        let folder_id = self
            .active_request
            .as_deref()
            .and_then(|id| request_in(&self.collections, id))
            .and_then(|r| r.folder_id.clone());
        let favorite = self
            .active_request
            .as_deref()
            .and_then(|id| request_in(&self.collections, id))
            .map(|r| r.favorite)
            .unwrap_or(false);
        RequestData {
            id: self.active_request.clone().unwrap_or_default(),
            name,
            folder_id,
            method: self.method.as_str().to_string(),
            url: self.url_input.read(cx).value().to_string(),
            path_vars: self.current_path_values(cx),
            headers_text: self.headers_input.read(cx).value().to_string(),
            body_text: self.body_input.read(cx).value().to_string(),
            body_mode: self.request_body_kind.id().to_string(),
            form_fields: self.current_form_fields(cx),
            binary_path: self.binary_path_input.read(cx).value().to_string(),
            pre_request_script: self.pre_script_input.read(cx).value().to_string(),
            test_script: self.test_script_input.read(cx).value().to_string(),
            description: self.description_input.read(cx).value().to_string(),
            auth: self.editor_auth_data(cx),
            timeout_ms: self.timeout_setting(cx).0,
            follow_redirects: self.follow_redirects,
            max_redirects: self.max_redirects_setting(cx).0,
            verify_tls: self.verify_tls,
            proxy: self.proxy_input.read(cx).value().to_string(),
            http_version: self.http_version.id().to_string(),
            favorite,
            examples: Vec::new(),
        }
    }

    /// SEC-08: toggle redaction of request bodies in history snapshots for
    /// requests that carry sensitive headers.
    pub fn toggle_history_redact_sensitive(&mut self, cx: &mut Context<Self>) {
        self.history_redact_sensitive = !self.history_redact_sensitive;
        self.persist(cx);
        if self.history_redact_sensitive {
            self.push_toast(ToastTone::Success, "已开启历史脱敏：敏感请求不记录请求体", cx);
        } else {
            self.push_toast(ToastTone::Info, "已关闭历史脱敏：历史将记录完整请求体", cx);
        }
        cx.notify();
    }

    fn push_history(
        &mut self,
        method: String,
        url: String,
        status: Option<u16>,
        elapsed_ms: Option<u64>,
        ok: bool,
        request: Option<RequestData>,
    ) {
        // SEC-08: when enabled, requests with sensitive headers keep their
        // history snapshot without request body content.
        let request = request.map(|mut request| {
            redact_history_request(&mut request, self.history_redact_sensitive);
            request
        });
        self.history.insert(
            0,
            HistoryEntry {
                method,
                url,
                status,
                elapsed_ms,
                ok,
                time: now_display(),
                timestamp_ms: now_unix_ms() as u64,
                request,
            },
        );
        let limit = self.cleanup_policy.normalized().history_max as usize;
        self.history.truncate(limit);
    }

    /// Restore a history entry into the request editor (full snapshot when
    /// available, otherwise method + URL as in older state files).
    pub fn restore_history(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.dirty && self.active_request.is_some() {
            self.request_unsaved(PendingAction::RestoreHistory(index), cx);
            return;
        }
        self.perform_restore_history(index, window, cx);
    }

    fn perform_restore_history(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };
        if let Some(snapshot) = &entry.request {
            let mut snapshot = snapshot.clone();
            if snapshot.method.trim().is_empty() {
                snapshot.method = entry.method.clone();
            }
            if snapshot.url.trim().is_empty() {
                snapshot.url = entry.url.clone();
            }
            if Method::from_name(&snapshot.method).is_none() {
                snapshot.method = "GET".into();
            }
            self.load_request_into_editor(&snapshot, window, cx);
        } else {
            if let Some(method) = Method::from_name(&entry.method) {
                self.method = method;
            }
            let url = entry.url.clone();
            self.url_input
                .update(cx, |state, cx| state.set_value(url, window, cx));
            self.rebuild_param_rows_from_url(window, cx);
            self.rebuild_path_rows_from_url(window, cx);
            self.description_input
                .update(cx, |state, cx| state.set_value(String::new(), window, cx));
        }
        self.warnings.clear();
        self.persist(cx);
        cx.notify();
    }

    /// Save a history entry as a new request in the active collection.
    pub fn save_history_as_request(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };
        let mut request = entry.request.clone().unwrap_or_else(|| RequestData {
            id: String::new(),
            name: String::new(),
            folder_id: None,
            description: String::new(),
            method: entry.method.clone(),
            url: entry.url.clone(),
            path_vars: Vec::new(),
            headers_text: "Accept: application/json".into(),
            body_text: String::new(),
            body_mode: "none".into(),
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
        });
        let id = new_id("req");
        request.id = id.clone();
        request.name = history_request_name(&entry.method, &entry.url);
        if request.method.trim().is_empty() {
            request.method = entry.method.clone();
        }
        if request.url.trim().is_empty() {
            request.url = entry.url.clone();
        }
        if Method::from_name(&request.method).is_none() {
            request.method = "GET".into();
        }
        let mut target = self
            .active_request
            .as_deref()
            .and_then(|rid| self.collection_id_of_request(rid))
            .or_else(|| self.collections.first().map(|c| c.id.clone()));
        if target.is_none() {
            self.add_collection(cx);
            target = self.collections.last().map(|c| c.id.clone());
        }
        if let Some(cid) = target {
            if let Some(col) = self.collections.iter_mut().find(|c| c.id == cid) {
                col.requests.push(request);
            }
            self.collapsed_collections.retain(|c| c != &cid);
        }
        self.open_request(id, window, cx);
    }

    pub fn delete_history_entry(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.history.len() {
            self.history.remove(index);
            self.persist(cx);
            cx.notify();
        }
    }

    /// Save the current response body to a user-chosen file.
    pub fn save_response_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ResponseState::Success(data) = &self.response else {
            return;
        };
        let body = data.body_text.clone();
        let is_json = data
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("json"))
            || serde_json::from_str::<serde_json::Value>(&body).is_ok();
        let suggested = if is_json { "response.json" } else { "response.txt" };
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some(suggested));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, body.as_bytes()) {
                        Ok(_) => {
                            this.response_saved = Some(path.to_string_lossy().to_string());
                        this.response_field_notice = None;
                        }
                        Err(err) => {
                            this.warnings = vec![format!("保存响应失败：{err}")];
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Open / close the response view settings popover (RES-17).
    pub fn toggle_response_view_panel(&mut self, cx: &mut Context<Self>) {
        self.show_response_view = !self.show_response_view;
        self.context_menu = None;
        cx.notify();
    }

    pub fn close_response_view_panel(&mut self, cx: &mut Context<Self>) {
        if self.show_response_view {
            self.show_response_view = false;
            cx.notify();
        }
    }

    pub fn toggle_response_wrap(&mut self, cx: &mut Context<Self>) {
        self.response_view.wrap_lines = !self.response_view.wrap_lines;
        self.persist(cx);
        cx.notify();
    }

    pub fn set_response_font_size(&mut self, size: u32, cx: &mut Context<Self>) {
        let size = size.clamp(10, 18);
        self.code_font_size = size;
        self.response_view.font_size = size;
        self.persist(cx);
        cx.notify();
    }

    /// Set the global code font size (10–18 px; UX-10). Applies to request
    /// editors, script / description editors, response body and consoles.
    pub fn set_code_font_size(&mut self, size: u32, cx: &mut Context<Self>) {
        let size = normalize_code_font_size(size);
        if size != self.code_font_size || self.response_view.font_size != size {
            self.code_font_size = size;
            self.response_view.font_size = size;
            self.persist(cx);
            cx.notify();
        }
    }

    /// Step the global code font size up / down by one pixel (UX-10).
    pub fn step_code_font_size(&mut self, delta: i32, cx: &mut Context<Self>) {
        let size = crate::scale::stepped_code_font_size(self.code_font_size, delta);
        self.set_code_font_size(size, cx);
    }

    /// Switch the monospace font family used by code editors, response viewer,
    /// logs and script previews (UX-17). Persisted to `state.json`.
    pub fn set_mono_font(&mut self, font: MonoFont, cx: &mut Context<Self>) {
        if font != self.mono_font {
            self.mono_font = font;
            self.persist(cx);
            self.push_toast(
                ToastTone::Info,
                format!("等宽字体已切换为 {}", font.label()),
                cx,
            );
            cx.notify();
        }
    }

    /// Set the interface zoom (90 / 100 / 110 / 125%; UX-10). Takes effect on
    /// the next render and is persisted to `state.json`.
    pub fn set_ui_scale(&mut self, percent: u32, cx: &mut Context<Self>) {
        let scale = normalize_ui_scale(percent);
        if scale != self.ui_scale {
            self.ui_scale = scale;
            self.show_env_menu = false;
            self.show_tab_menu = false;
            self.context_menu = None;
            self.response_field_menu = None;
            self.show_response_view = false;
            self.var_completion = None;
            self.persist(cx);
            self.push_toast(ToastTone::Info, format!("界面缩放已设为 {scale}%"), cx);
            cx.notify();
        }
    }

    pub fn set_response_indent_width(&mut self, width: u32, cx: &mut Context<Self>) {
        self.response_view.indent_width = if width >= 4 { 4 } else { 2 };
        self.persist(cx);
        cx.notify();
    }

    pub fn reset_response_view(&mut self, cx: &mut Context<Self>) {
        self.response_view = ResponseViewData::default();
        self.response_view.font_size = self.code_font_size;
        self.persist(cx);
        cx.notify();
    }

    /// Toggle the request / response split direction (UX-02).
    pub fn toggle_response_layout(&mut self, cx: &mut Context<Self>) {
        self.response_view.layout = match self.response_view.layout {
            ResponseLayout::Vertical => ResponseLayout::Horizontal,
            ResponseLayout::Horizontal => ResponseLayout::Vertical,
        };
        self.persist(cx);
        cx.notify();
    }

    /// Start dragging the request / response split divider (UX-02).
    pub fn begin_split_drag(&mut self, cx: &mut Context<Self>) {
        self.dragging_split = true;
        self.show_response_view = false;
        self.context_menu = None;
        cx.notify();
    }

    /// Update split size while dragging; coordinates are window-local pixels.
    pub fn update_split_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if !self.dragging_split {
            return;
        }
        let x = crate::scale::to_logical(x);
        let y = crate::scale::to_logical(y);
        match self.response_view.layout {
            ResponseLayout::Vertical => {
                let height = ((y - 84.0).round() as i32).clamp(220, 640) as u32;
                if height != self.response_view.vertical_split {
                    self.response_view.vertical_split = height;
                    cx.notify();
                }
            }
            ResponseLayout::Horizontal => {
                let width =
                    ((x - self.sidebar_width as f32).round() as i32).clamp(360, 600) as u32;
                if width != self.response_view.horizontal_split {
                    self.response_view.horizontal_split = width;
                    cx.notify();
                }
            }
        }
    }

    /// Finish a split drag and persist the new size (UX-02).
    pub fn end_split_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging_split {
            self.dragging_split = false;
            self.persist(cx);
            cx.notify();
        }
    }

    /// Start dragging the sidebar resize handle (COL-11).
    pub fn begin_sidebar_drag(&mut self, cursor_x: f32, cx: &mut Context<Self>) {
        self.dragging_sidebar = true;
        self.dragging_split = false;
        let cursor_x = crate::scale::to_logical(cursor_x);
        self.sidebar_drag_grab = (self.sidebar_width as f32 - cursor_x).clamp(0.0, 6.0);
        self.show_response_view = false;
        self.context_menu = None;
        cx.notify();
    }

    /// Update the sidebar width while dragging; `x` is window-local pixels.
    pub fn update_sidebar_drag(&mut self, x: f32, cx: &mut Context<Self>) {
        if !self.dragging_sidebar {
            return;
        }
        let x = crate::scale::to_logical(x);
        let width = normalized_sidebar_width((x + self.sidebar_drag_grab).max(0.0).round() as u32);
        if width != self.sidebar_width {
            self.sidebar_width = width;
            cx.notify();
        }
    }

    /// Finish a sidebar drag, persist the width and release the handle (COL-11).
    pub fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging_sidebar {
            self.dragging_sidebar = false;
            self.sidebar_drag_grab = 0.0;
            self.persist_layout();
            cx.notify();
        }
    }

    /// Toggle case-sensitive response search (RES-19).
    pub fn toggle_response_search_case_sensitive(&mut self, cx: &mut Context<Self>) {
        self.response_search_case_sensitive = !self.response_search_case_sensitive;
        self.response_search_current = 0;
        cx.notify();
    }

    /// Toggle regular-expression mode for response search (RES-19).
    pub fn toggle_response_search_regex(&mut self, cx: &mut Context<Self>) {
        self.response_search_regex = !self.response_search_regex;
        self.response_search_current = 0;
        cx.notify();
    }

    /// Jump to the next / previous response search match (wraps around, RES-19).
    pub fn jump_response_search(&mut self, forward: bool, cx: &mut Context<Self>) {
        let query = self
            .response_search_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if query.is_empty() {
            return;
        }
        let Some(lines) = crate::screens::workspace::response_search_line_texts(self) else {
            return;
        };
        let Ok(Some((ranges, total))) = response_search_analysis(
            &query,
            &lines,
            self.response_search_case_sensitive,
            self.response_search_regex,
        ) else {
            return;
        };
        if total == 0 {
            return;
        }
        self.response_search_current =
            next_response_match(self.response_search_current, total, forward);
        if let Some((line_idx, match_idx)) = locate_response_match(&ranges, self.response_search_current)
        {
            let match_start = ranges[line_idx][match_idx].0;
            self.response_tab = ResponseTab::Body;
            self.response_page =
                line_idx / crate::screens::workspace::RESPONSE_PAGE_SIZE;
            crate::screens::workspace::scroll_response_to_match(self, line_idx, match_start);
        }
        cx.notify();
    }

    /// Jump to a 0-based page in the paged response Body viewer (RES-11).
    pub fn set_response_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.response_page != page {
            self.response_page = page;
            self.response_scroll_handle.scroll_to_top_of_item(0);
            cx.notify();
        }
    }

    /// Collapse every foldable node in the Pretty response and return to page 1.
    pub fn collapse_all_response_folds(&mut self, cx: &mut Context<Self>) {
        let paths = crate::screens::workspace::response_fold_paths(self);
        if paths.is_empty() {
            self.push_toast(ToastTone::Info, "当前响应没有可折叠节点", cx);
            return;
        }
        self.response_collapsed_folds = paths.into_iter().collect();
        self.response_page = 0;
        self.response_scroll_handle.scroll_to_top_of_item(0);
        cx.notify();
    }

    /// Expand every collapsed node in the Pretty response.
    pub fn expand_all_response_folds(&mut self, cx: &mut Context<Self>) {
        if self.response_collapsed_folds.is_empty() {
            return;
        }
        self.response_collapsed_folds.clear();
        cx.notify();
    }

    /// Collapse / expand a JSON object or array in the Pretty response body
    /// (RES-02). Folds are stored by JSONPath so nested toggles stay stable.
    pub fn toggle_response_fold(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.response_collapsed_folds.remove(path) {
            self.response_collapsed_folds.insert(path.to_string());
        }
        cx.notify();
    }

    /// Open / close the manual response charset selector (RES-18).
    pub fn toggle_charset_menu(&mut self, cx: &mut Context<Self>) {
        self.show_charset_menu = !self.show_charset_menu;
        if self.show_charset_menu {
            self.show_response_view = false;
            self.context_menu = None;
            self.show_tab_menu = false;
        }
        cx.notify();
    }

    pub fn close_charset_menu(&mut self, cx: &mut Context<Self>) {
        if self.show_charset_menu {
            self.show_charset_menu = false;
            cx.notify();
        }
    }

    /// Re-decode the current response body with the selected charset; `None`
    /// restores automatic Content-Type / BOM / UTF-8 detection (RES-18).
    pub fn set_response_charset(&mut self, label: Option<String>, cx: &mut Context<Self>) {
        let normalized = label.filter(|l| !l.is_empty() && l != "auto");
        self.response_charset_override = normalized.clone();
        self.show_charset_menu = false;
        self.response_page = 0;
        if let ResponseState::Success(data) = &mut self.response {
            let content_type = data
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let (text, used, had_errors) = apilogue_http::decode_text(
                &data.body_bytes,
                &content_type,
                normalized.as_deref(),
            );
            data.body_text = text;
            data.charset = used;
            data.decode_error = had_errors;
        }
        cx.notify();
    }

    /// Save the current request + response as a snapshot (RES-16).
    pub fn save_response_snapshot(&mut self, cx: &mut Context<Self>) {
        let ResponseState::Success(data) = &self.response else {
            return;
        };
        let request = self.editor_request_snapshot(cx);
        let snapshot = make_response_snapshot(new_id("snap"), now_display(), request, data);
        self.snapshots.insert(0, snapshot);
        let limit = self.cleanup_policy.normalized().snapshot_max as usize;
        self.snapshots.truncate(limit);
        self.selected_snapshot = self.snapshots.first().map(|s| s.id.clone());
        self.snapshot_saved = true;
        self.response_field_notice = None;
        self.persist(cx);
        self.push_toast(ToastTone::Success, "已保存请求/响应快照", cx);
        cx.notify();
    }

    /// Open the saved snapshots modal (RES-16).
    /* ----------------------------- response examples (MOCK-01 / MOCK-09) ----------------------------- */

    /// Saved response examples of the currently opened request.
    pub fn active_request_examples(&self) -> &[ResponseExampleData] {
        self.active_request
            .as_deref()
            .and_then(|id| request_in(&self.collections, id))
            .map(|request| request.examples.as_slice())
            .unwrap_or(&[])
    }

    /// Save the current successful response as an example on the active request.
    pub fn save_response_example(&mut self, cx: &mut Context<Self>) {
        let ResponseState::Success(data) = &self.response else {
            self.push_toast(ToastTone::Info, "仅成功的响应可以保存为示例", cx);
            cx.notify();
            return;
        };
        let Some(request_id) = self.active_request.clone() else {
            self.push_toast(
                ToastTone::Error,
                "请先打开或保存一个请求，再保存响应示例",
                cx,
            );
            cx.notify();
            return;
        };
        let status = data.status;
        let status_text = data.status_text.clone();
        let headers = data.headers.clone();
        let body_text = data.body_text.clone();
        let elapsed_ms = data.elapsed_ms as u64;
        let Some(request) = request_in_mut(&mut self.collections, &request_id) else {
            return;
        };
        let base_name = |n: usize| {
            let suffix = format!("{status} {}", status_text.trim()).trim().to_string();
            format!("示例 {n} · {suffix}")
        };
        let mut n = request.examples.len() + 1;
        let mut name = base_name(n);
        while request.examples.iter().any(|example| example.name == name) {
            n += 1;
            name = base_name(n);
        }
        let example = make_response_example(
            new_id("ex"),
            name.clone(),
            status,
            status_text,
            headers,
            &body_text,
            elapsed_ms,
            now_display(),
        );
        request.examples.insert(0, example);
        request.examples.truncate(MAX_RESPONSE_EXAMPLES);
        self.example_saved = Some(name.clone());
        self.persist(cx);
        self.push_toast(
            ToastTone::Success,
            format!("已保存响应示例「{name}」"),
            cx,
        );
        cx.notify();
    }

    pub fn open_examples(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_examples = true;
        self.show_snapshots = false;
        self.show_compare = false;
        self.compare_picking = None;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_response_view = false;
        self.show_charset_menu = false;
        self.show_collection_docs = false;
        self.docs_collection_id = None;
        self.context_menu = None;
        self.show_tab_menu = false;
        let chosen = {
            let examples = self.active_request_examples();
            let selected_valid = self
                .selected_example
                .as_deref()
                .is_some_and(|id| examples.iter().any(|example| example.id == id));
            if selected_valid {
                self.selected_example
                    .as_deref()
                    .and_then(|id| examples.iter().find(|example| example.id == id))
            } else {
                examples.first()
            }
            .map(|example| (example.id.clone(), example.name.clone()))
        };
        self.selected_example = chosen.as_ref().map(|(id, _)| id.clone());
        let name = chosen.map(|(_, name)| name).unwrap_or_default();
        self.example_name_input
            .update(cx, |state, cx| state.set_value(name, window, cx));
        cx.notify();
    }

    pub fn close_examples(&mut self, cx: &mut Context<Self>) {
        if self.show_examples {
            self.show_examples = false;
            self.selected_example = None;
            cx.notify();
        }
    }

    pub fn select_example(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self
            .active_request_examples()
            .iter()
            .find(|example| example.id == id)
            .map(|example| example.name.clone())
        else {
            return;
        };
        self.selected_example = Some(id.to_string());
        self.example_name_input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    /// Rename the selected response example from `example_name_input`.
    pub fn rename_example(&mut self, cx: &mut Context<Self>) {
        let Some(example_id) = self.selected_example.clone() else {
            return;
        };
        let name = self
            .example_name_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() {
            self.push_toast(ToastTone::Error, "示例名称不能为空", cx);
            cx.notify();
            return;
        }
        let Some(request_id) = self.active_request.clone() else {
            return;
        };
        let mut updated = false;
        let mut duplicate = false;
        if let Some(request) = request_in_mut(&mut self.collections, &request_id) {
            if request
                .examples
                .iter()
                .any(|example| example.id != example_id && example.name == name)
            {
                duplicate = true;
            } else if let Some(example) = request
                .examples
                .iter_mut()
                .find(|example| example.id == example_id)
            {
                example.name = name.clone();
                updated = true;
            }
        }
        if duplicate {
            self.push_toast(ToastTone::Error, "已存在同名响应示例", cx);
            cx.notify();
            return;
        }
        if updated {
            self.persist(cx);
            self.push_toast(ToastTone::Success, "已重命名响应示例", cx);
            cx.notify();
        }
    }

    /// Delete one response example from the active request.
    pub fn delete_example(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(request_id) = self.active_request.clone() else {
            return;
        };
        let mut removed_name: Option<String> = None;
        if let Some(request) = request_in_mut(&mut self.collections, &request_id) {
            if let Some(pos) = request.examples.iter().position(|example| example.id == id) {
                removed_name = Some(request.examples.remove(pos).name);
            }
        }
        let Some(name) = removed_name else {
            return;
        };
        if self.selected_example.as_deref() == Some(id) {
            let examples = self.active_request_examples();
            let next = examples.first().map(|example| {
                (example.id.clone(), example.name.clone())
            });
            self.selected_example = next.as_ref().map(|(eid, _)| eid.clone());
            let next_name = next.map(|(_, name)| name).unwrap_or_default();
            self.example_name_input
                .update(cx, |state, cx| state.set_value(next_name, window, cx));
        }
        self.persist(cx);
        self.push_toast(
            ToastTone::Info,
            format!("已删除响应示例「{name}」"),
            cx,
        );
        cx.notify();
    }

    pub fn open_snapshots(&mut self, cx: &mut Context<Self>) {
        self.show_snapshots = true;
        self.show_examples = false;
        self.selected_example = None;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_compare = false;
        self.compare_picking = None;
        self.show_response_view = false;
        self.show_charset_menu = false;
        self.context_menu = None;
        self.show_tab_menu = false;
        let selected_valid = self
            .selected_snapshot
            .as_ref()
            .is_some_and(|id| self.snapshots.iter().any(|s| &s.id == id));
        if !selected_valid {
            self.selected_snapshot = self.snapshots.first().map(|s| s.id.clone());
        }
        cx.notify();
    }

    pub fn close_snapshots(&mut self, cx: &mut Context<Self>) {
        if self.show_snapshots {
            self.show_snapshots = false;
            cx.notify();
        }
    }

    pub fn select_snapshot(&mut self, id: String, cx: &mut Context<Self>) {
        if self.selected_snapshot.as_deref() != Some(id.as_str()) {
            self.selected_snapshot = Some(id);
            cx.notify();
        }
    }

    /// Ask before deleting one saved snapshot (UX-11 / RES-16).
    pub fn delete_snapshot(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(snap) = self.snapshots.iter().find(|s| s.id == id) else {
            return;
        };
        let name = snap.name.clone();
        self.open_confirm(
            ConfirmAction::DeleteSnapshot(id.to_string()),
            "删除快照？",
            format!("将永久删除快照「{name}」（请求与响应详情），此操作无法撤销。"),
            "删除快照",
            cx,
        );
    }

    fn delete_snapshot_now(&mut self, id: &str, cx: &mut Context<Self>) {
        self.snapshots.retain(|s| s.id != id);
        if self.selected_snapshot.as_deref() == Some(id) {
            self.selected_snapshot = self.snapshots.first().map(|s| s.id.clone());
        }
        self.persist(cx);
        cx.notify();
    }

    /// Ask before removing every saved snapshot (UX-11 / RES-16).
    pub fn clear_snapshots(&mut self, cx: &mut Context<Self>) {
        let count = self.snapshots.len();
        if count == 0 {
            return;
        }
        self.open_confirm(
            ConfirmAction::ClearSnapshots,
            "清空全部快照？",
            format!("将永久删除已保存的 {count} 个请求 / 响应快照，此操作无法撤销。"),
            "清空快照",
            cx,
        );
    }

    fn clear_snapshots_now(&mut self, cx: &mut Context<Self>) {
        if self.snapshots.is_empty() {
            return;
        }
        self.snapshots.clear();
        self.selected_snapshot = None;
        self.persist(cx);
        cx.notify();
    }

    /// Whether a comparison source id resolves to a response (RES-20).
    pub fn compare_source_available(&self, id: &str) -> bool {
        if id == "current" {
            matches!(self.response, ResponseState::Success(_))
        } else {
            self.snapshots.iter().any(|s| s.id == id)
        }
    }

    /// Resolve a comparison source into `(display_label, body_text)` (RES-20).
    pub fn comparison_source(&self, id: &str) -> Option<(String, String)> {
        if id == "current" {
            if let ResponseState::Success(data) = &self.response {
                return Some((
                    format!("当前响应 · {}", data.status),
                    data.body_text.clone(),
                ));
            }
            return None;
        }
        self.snapshots.iter().find(|s| s.id == id).map(|snap| {
            (
                format!("快照 · {}（{}）", snap.name, snap.saved_at),
                snap.response.body_text.clone(),
            )
        })
    }

    /// Open the response comparison modal (RES-20).
    pub fn open_compare(&mut self, cx: &mut Context<Self>) {
        self.show_compare = true;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_snapshots = false;
        self.show_charset_menu = false;
        self.show_response_view = false;
        self.context_menu = None;
        self.show_tab_menu = false;
        self.compare_picking = None;
        let left_ok = self
            .compare_left
            .as_deref()
            .is_some_and(|id| self.compare_source_available(id));
        let right_ok = self
            .compare_right
            .as_deref()
            .is_some_and(|id| self.compare_source_available(id));
        if left_ok && right_ok {
            cx.notify();
            return;
        }
        self.compare_left = None;
        self.compare_right = None;
        let has_current = matches!(self.response, ResponseState::Success(_));
        let first_snapshot = self.snapshots.first().map(|s| s.id.clone());
        let second_snapshot = self.snapshots.get(1).map(|s| s.id.clone());
        if let (Some(older), Some(newer)) = (second_snapshot, first_snapshot.clone()) {
            self.compare_left = Some(older);
            self.compare_right = Some(newer);
        } else if has_current && first_snapshot.is_some() {
            self.compare_left = Some("current".to_string());
            self.compare_right = first_snapshot;
        } else if let Some(only) = first_snapshot {
            self.compare_left = Some(only);
        } else if has_current {
            self.compare_left = Some("current".to_string());
        }
        cx.notify();
    }

    pub fn close_compare(&mut self, cx: &mut Context<Self>) {
        if self.show_compare {
            self.show_compare = false;
            self.compare_picking = None;
            cx.notify();
        }
    }

    pub fn open_compare_picker(&mut self, side: CompareSide, cx: &mut Context<Self>) {
        self.compare_picking = Some(side);
        cx.notify();
    }

    pub fn cancel_compare_picker(&mut self, cx: &mut Context<Self>) {
        if self.compare_picking.take().is_some() {
            cx.notify();
        }
    }

    pub fn select_compare_source(
        &mut self,
        side: CompareSide,
        source: String,
        cx: &mut Context<Self>,
    ) {
        if !self.compare_source_available(&source) {
            return;
        }
        match side {
            CompareSide::Left => self.compare_left = Some(source),
            CompareSide::Right => self.compare_right = Some(source),
        }
        self.compare_picking = None;
        cx.notify();
    }

    pub fn swap_compare_sides(&mut self, cx: &mut Context<Self>) {
        if self.compare_left.is_some() || self.compare_right.is_some() {
            std::mem::swap(&mut self.compare_left, &mut self.compare_right);
            cx.notify();
        }
    }

    /// Open the right-click extraction menu for a Pretty JSON line (RES-21).
    pub fn open_response_field_menu(
        &mut self,
        path: String,
        value: String,
        fragment: String,
        x: f32,
        y: f32,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.show_tab_menu = false;
        self.show_response_view = false;
        let x = crate::scale::to_logical(x);
        let y = crate::scale::to_logical(y);
        let x = x.clamp(8.0, crate::scale::logical_viewport_width() + 16.0 - 236.0);
        let y = y.clamp(8.0, crate::scale::logical_viewport_height() - 196.0);
        self.response_field_menu = Some(ResponseFieldMenu {
            x,
            y,
            path,
            value,
            fragment,
        });
        cx.notify();
    }

    pub fn close_response_field_menu(&mut self, cx: &mut Context<Self>) {
        if self.response_field_menu.take().is_some() {
            cx.notify();
        }
    }

    /// Copy JSONPath / field value / pretty fragment of the response field (RES-21).
    pub fn copy_response_field(&mut self, copy: ResponseFieldCopy, cx: &mut Context<Self>) {
        let Some(menu) = self.response_field_menu.take() else {
            return;
        };
        let (text, notice) = match copy {
            ResponseFieldCopy::Path => (menu.path, "已复制 JSONPath"),
            ResponseFieldCopy::Value => (menu.value, "已复制字段值"),
            ResponseFieldCopy::Fragment => (menu.fragment, "已复制格式化片段"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.response_field_notice = Some(notice.to_string());
        self.push_toast(ToastTone::Success, notice, cx);
        cx.notify();
    }

    /// Open the cross-collection find & replace modal (COL-14).
    pub fn open_find_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_find_replace = true;
        self.find_feedback = None;
        self.show_cookies = false;
        self.show_snippets = false;
        self.show_search = false;
        self.show_response_view = false;
        self.show_tab_menu = false;
        self.show_env_menu = false;
        self.show_env_batch = false;
        self.var_completion = None;
        self.show_request_preview = false;
        self.request_preview = None;
        self.show_merge_wizard = false;
        self.pending_remote_sync = None;
        self.show_charset_menu = false;
        self.show_snapshots = false;
        self.show_compare = false;
        self.show_trash = false;
        self.show_curl_import = false;
        self.show_collection_scripts = false;
        self.show_collection_docs = false;
        self.docs_collection_id = None;
        self.docs_feedback = None;
        self.show_examples = false;
        self.selected_example = None;
        self.context_menu = None;
        self.response_field_menu = None;
        self.confirm_dialog = None;
        self.find_query_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub fn close_find_replace(&mut self, cx: &mut Context<Self>) {
        if self.show_find_replace {
            self.show_find_replace = false;
            self.find_feedback = None;
            cx.notify();
        }
    }

    pub fn toggle_find_case_sensitive(&mut self, cx: &mut Context<Self>) {
        self.find_case_sensitive = !self.find_case_sensitive;
        self.find_feedback = None;
        cx.notify();
    }

    pub fn toggle_find_regex(&mut self, cx: &mut Context<Self>) {
        self.find_regex = !self.find_regex;
        self.find_feedback = None;
        cx.notify();
    }

    /// Whether a modal / popover is open that should swallow workspace-wide
    /// keyboard shortcuts (Ctrl+Enter / Ctrl+S / Ctrl+N, UX-05).
    fn workspace_shortcuts_blocked(&self) -> bool {
        self.show_update
            || self.show_onboarding
            || self.show_unsaved_prompt
            || self.confirm_dialog.is_some()
            || self.show_collection_scripts
            || self.show_collection_docs
            || self.show_examples
            || self.show_curl_import
            || self.show_search
            || self.show_find_replace
            || self.show_response_view
            || self.show_charset_menu
            || self.show_snapshots
            || self.show_compare
            || self.show_trash
            || self.show_cookies
            || self.show_snippets
            || self.show_bundle_export
            || self.pending_bundle.is_some()
            || self.show_tab_menu
            || self.show_env_menu
            || self.show_env_batch
            || self.show_request_preview
            || self.show_merge_wizard
            || self.context_menu.is_some()
            || self.response_field_menu.is_some()
            || self.rename_target.is_some()
    }

    fn workspace_shortcuts_available(&self) -> bool {
        matches!(self.view, View::Main(MainScreen::Workspace))
            && !self.workspace_shortcuts_blocked()
    }

    /// Save the active request + workspace state (`Ctrl+S`, UX-05). Clears the
    /// unsaved marker and marks the current auto draft obsolete.
    pub fn save_active_request(&mut self, cx: &mut Context<Self>) {
        self.persist(cx);
        let message = if self.active_request.is_some() {
            "已保存当前请求与工作区"
        } else {
            "已保存工作区"
        };
        self.push_toast(ToastTone::Success, message, cx);
        cx.notify();
    }

    fn open_confirm(
        &mut self,
        action: ConfirmAction,
        title: &str,
        message: String,
        confirm_label: &str,
        cx: &mut Context<Self>,
    ) {
        self.context_menu = None;
        self.show_tab_menu = false;
        self.show_response_view = false;
        self.response_field_menu = None;
        self.confirm_dialog = Some(ConfirmDialogState {
            title: title.to_string(),
            message,
            confirm_label: confirm_label.to_string(),
            action,
        });
        cx.notify();
    }

    pub fn close_confirm(&mut self, cx: &mut Context<Self>) {
        if self.confirm_dialog.take().is_some() {
            cx.notify();
        }
    }

    /// Show a transient toast notification in the top-right corner (UX-11).
    pub fn push_toast(&mut self, tone: ToastTone, message: impl Into<String>, cx: &mut Context<Self>) {
        let id = new_id("toast");
        self.toasts.insert(
            0,
            ToastState {
                id: id.clone(),
                tone,
                message: message.into(),
            },
        );
        if self.toasts.len() > 4 {
            self.toasts.truncate(4);
        }
        let lifetime = toast_lifetime_ms(tone);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(lifetime))
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(pos) = this.toasts.iter().position(|toast| toast.id == id) {
                    this.toasts.remove(pos);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn dismiss_toast(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.toasts.iter().position(|toast| toast.id == id) {
            self.toasts.remove(pos);
            cx.notify();
        }
    }

    /// Execute the confirmed destructive action (UX-11).
    pub fn confirm_accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.confirm_dialog.take() else {
            return;
        };
        let toast_message = match &dialog.action {
            ConfirmAction::DeleteCollection(_)
            | ConfirmAction::DeleteFolder(_)
            | ConfirmAction::DeleteRequest(_) => "已移入回收站",
            ConfirmAction::DeleteEnvironment(_) => "已删除环境",
            ConfirmAction::DeleteSnapshot(_) => "已删除快照",
            ConfirmAction::ClearSnapshots => "已清空全部快照",
            ConfirmAction::ClearHistory => "已清空请求历史",
            ConfirmAction::ClearCookies => "已清空 Cookie Jar",
            ConfirmAction::CleanUnusedVariables => "已清理未使用变量",
            ConfirmAction::PermanentlyDeleteTrash(_) => "已永久删除回收站条目",
            ConfirmAction::EmptyTrash => "已清空回收站",
        };
        match dialog.action {
            ConfirmAction::DeleteCollection(id) => {
                self.delete_collection_now(&id, window, cx)
            }
            ConfirmAction::DeleteFolder(id) => self.delete_folder_now(&id, window, cx),
            ConfirmAction::DeleteRequest(id) => self.delete_request_now(&id, window, cx),
            ConfirmAction::DeleteEnvironment(id) => {
                self.delete_environment_now(&id, window, cx)
            }
            ConfirmAction::DeleteSnapshot(id) => self.delete_snapshot_now(&id, cx),
            ConfirmAction::ClearSnapshots => self.clear_snapshots_now(cx),
            ConfirmAction::ClearHistory => self.clear_history_now(cx),
            ConfirmAction::ClearCookies => self.clear_cookies_now(cx),
            ConfirmAction::CleanUnusedVariables => {
                self.clean_unused_variables_now(window, cx)
            }
            ConfirmAction::PermanentlyDeleteTrash(id) => {
                self.permanently_delete_trash_entry_now(&id, cx)
            }
            ConfirmAction::EmptyTrash => self.empty_trash_now(cx),
        }
        self.push_toast(ToastTone::Success, toast_message, cx);
        cx.notify();
    }

    /// Ask before clearing all request history (UX-11).
    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        let count = self.history.len();
        if count == 0 {
            return;
        }
        self.open_confirm(
            ConfirmAction::ClearHistory,
            "清空请求历史？",
            format!("将清空全部 {count} 条请求历史记录（含请求快照），此操作无法撤销。"),
            "清空历史",
            cx,
        );
    }

    fn clear_history_now(&mut self, cx: &mut Context<Self>) {
        self.history.clear();
        self.persist(cx);
        cx.notify();
    }

    /// Apply the current find & replace query to collections, scripts,
    /// variables and environment definitions, then persist and refresh the
    /// active request editor / environment rows (COL-14).
    pub fn apply_find_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.find_query_input.read(cx).value().to_string();
        if query.is_empty() {
            self.find_feedback = Some((false, "请输入查找内容".to_string()));
            self.push_toast(ToastTone::Error, "请输入查找内容", cx);
            cx.notify();
            return;
        }
        let replacement = self.find_replace_input.read(cx).value().to_string();
        let count = match crate::app::apply_find_replace_checked(
            &mut self.collections,
            &mut self.environments,
            &mut self.globals,
            &query,
            &replacement,
            self.find_case_sensitive,
            self.find_regex,
        ) {
            Ok(count) => count,
            Err(err) => {
                self.find_feedback = Some((false, err.clone()));
                self.push_toast(ToastTone::Error, err, cx);
                cx.notify();
                return;
            }
        };
        if count == 0 {
            self.find_feedback = Some((false, "没有可替换的匹配项".to_string()));
            self.push_toast(ToastTone::Error, "没有可替换的匹配项", cx);
            cx.notify();
            return;
        }
        if let Some(active_id) = self.active_request.clone() {
            if let Some(req) = request_in(&self.collections, &active_id).cloned() {
                self.load_request_into_editor(&req, window, cx);
            }
        }
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        self.find_feedback = Some((true, format!("已替换 {count} 处匹配并保存到本地配置")));
        self.push_toast(ToastTone::Success, format!("已替换 {count} 处匹配并保存"), cx);
        cx.notify();
    }

    /// Copy the raw response headers (status line + headers) to the clipboard.
    pub fn copy_response_headers(&mut self, cx: &mut Context<Self>) {
        let text = match &self.response {
            ResponseState::Success(data) => format_raw_headers(
                &data.http_version,
                data.status,
                &data.status_text,
                &data.headers,
            ),
            _ => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        self.response_field_notice = None;
        self.push_toast(ToastTone::Success, "已复制原始响应头", cx);
        cx.notify();
    }

    /// Copy the current response body to the system clipboard.
    pub fn copy_response(&mut self, cx: &mut Context<Self>) {
        let text = match &self.response {
            ResponseState::Success(data) => data.body_text.clone(),
            ResponseState::Sample => crate::screens::workspace::SAMPLE_RESPONSE_TEXT.to_string(),
            _ => return,
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        self.response_field_notice = None;
        self.push_toast(ToastTone::Success, "已复制响应体", cx);
        cx.notify();
    }

    fn script_variables_for(
        &self,
        collection_id: Option<&str>,
        cx: &App,
    ) -> apilogue_script::ScriptVariables {
        let (globals, collection, environment) = self.variable_scopes(collection_id, cx);
        apilogue_script::ScriptVariables {
            environment,
            globals,
            collection,
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        }
    }

    fn script_request_snapshot(&self, cx: &App) -> apilogue_script::ScriptRequest {
        let headers_text = self.headers_input.read(cx).value().to_string();
        let (headers, _) = parse_headers_text(&headers_text);
        let body = if self.request_body_kind == RequestBodyKind::Raw {
            let text = self.body_input.read(cx).value().to_string();
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        } else {
            None
        };
        apilogue_script::ScriptRequest {
            method: self.method.as_str().to_string(),
            url: self.url_input.read(cx).value().to_string(),
            headers: headers.into_iter().map(|h| (h.name, h.value)).collect(),
            body,
        }
    }

    /// Apply variable mutations requested by a script (environment / globals /
    /// collection variables). `collection_id` picks which collection receives
    /// `pm.collectionVariables` writes (active request's collection by default).
    fn apply_script_mutations(
        &mut self,
        mutations: &[apilogue_script::VariableMutation],
        collection_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut changed = false;
        let mut touched_env = false;
        let mut touched_globals = false;
        let target_collection = collection_id
            .map(str::to_string)
            .or_else(|| self.active_collection().map(|c| c.id.clone()));
        for m in mutations {
            let key = m.key.trim().to_string();
            if key.is_empty() {
                continue;
            }
            match m.scope.as_str() {
                "environment" => {
                    if let Some(env) = self
                        .environments
                        .iter_mut()
                        .find(|e| e.id == self.active_environment)
                    {
                        match &m.value {
                            Some(value) => {
                                if let Some(existing) = env.variables.iter_mut().find(|v| v.key == key)
                                {
                                    existing.value = value.clone();
                                    existing.enabled = true;
                                } else {
                                    env.variables.push(var(&key, value, "由脚本设置", false, true));
                                }
                            }
                            None => env.variables.retain(|v| v.key != key),
                        }
                        changed = true;
                        touched_env = true;
                    }
                }
                "globals" => {
                    match &m.value {
                        Some(value) => {
                            if let Some(existing) = self.globals.iter_mut().find(|v| v.key == key) {
                                existing.value = value.clone();
                                existing.enabled = true;
                            } else {
                                self.globals.push(var(&key, value, "由脚本设置", false, true));
                            }
                        }
                        None => self.globals.retain(|v| v.key != key),
                    }
                    changed = true;
                    touched_globals = true;
                }
                "collection" => {
                    if let Some(col) = target_collection
                        .as_deref()
                        .and_then(|cid| self.collections.iter_mut().find(|c| c.id == cid))
                    {
                        match &m.value {
                            Some(value) => {
                                if let Some(existing) =
                                    col.variables.iter_mut().find(|v| v.key == key)
                                {
                                    existing.value = value.clone();
                                    existing.enabled = true;
                                } else {
                                    col.variables
                                        .push(var(&key, value, "由脚本设置", false, true));
                                }
                            }
                            None => col.variables.retain(|v| v.key != key),
                        }
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        if touched_env || touched_globals {
            self.rebuild_env_rows(window, cx);
        }
        changed
    }

    /// Prepare and execute the current request on GPUI's background executor.
    /// Pre-request scripts run first (and may mutate variables); Tests scripts
    /// run after the response arrives and record assertions / console output.
    /// Build the final resolved request for preview without sending it (REQ-21).
    pub fn build_request_preview(&self, cx: &App) -> RequestPreview {
        let raw_url = self.url_input.read(cx).value().to_string();
        let headers_text = self.headers_input.read(cx).value().to_string();
        let body_text = self.body_input.read(cx).value().to_string();
        let (headers, mut pre_warnings) = parse_headers_text(&headers_text);

        let mut spec = RequestSpec::new(self.method, raw_url.clone());
        spec.headers = headers;
        let form_fields = self.form_spec_fields(cx);
        let binary_path = self.binary_path_input.read(cx).value().trim().to_string();
        spec.body = match self.request_body_kind {
            RequestBodyKind::None => None,
            RequestBodyKind::Raw => {
                if body_text.trim().is_empty() {
                    None
                } else {
                    let content_type = if serde_json::from_str::<serde_json::Value>(&body_text).is_ok()
                    {
                        "application/json".to_string()
                    } else {
                        "text/plain; charset=utf-8".to_string()
                    };
                    Some(Body::Raw {
                        content_type,
                        content: body_text,
                    })
                }
            }
            RequestBodyKind::FormData => {
                if form_fields
                    .iter()
                    .any(|f| f.enabled && !f.name.trim().is_empty())
                {
                    Some(Body::FormData { fields: form_fields })
                } else {
                    None
                }
            }
            RequestBodyKind::UrlEncoded => {
                if form_fields
                    .iter()
                    .any(|f| f.enabled && !f.name.trim().is_empty())
                {
                    Some(Body::UrlEncoded { fields: form_fields })
                } else {
                    None
                }
            }
            RequestBodyKind::Binary => Some(Body::Binary {
                content_type: apilogue_core::guess_content_type(&binary_path).to_string(),
                path: binary_path,
            }),
        };
        let (timeout_ms, timeout_warning) = self.timeout_setting(cx);
        let (max_redirects, max_redirects_warning) = self.max_redirects_setting(cx);
        spec.timeout_ms = Some(timeout_ms);
        spec.follow_redirects = self.follow_redirects;
        spec.max_redirects = max_redirects as usize;
        let network = self.network_config(cx);
        let (effective_proxy, proxy_warning) =
            effective_proxy_for_request(&network, &self.proxy_input.read(cx).value());
        spec.verify_tls = self.verify_tls && network.verify_tls;
        spec.proxy = effective_proxy;
        spec.proxy_bypass = network_proxy_bypass(&network);
        spec.http_version = self.http_version.id().to_string();
        if let Some(w) = proxy_warning {
            pre_warnings.push(w);
        }

        let active_cid = self.active_collection().map(|c| c.id.clone());
        let mut vars = self.variable_map_for(active_cid.as_deref(), cx);
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }
        if let Some(w) = timeout_warning {
            pre_warnings.push(w);
        }
        let (_, script_timeout_warning) = self.script_timeout_setting(cx);
        if let Some(w) = script_timeout_warning {
            pre_warnings.push(w);
        }
        let (_, script_memory_warning) = self.script_memory_limit_setting(cx);
        if let Some(w) = script_memory_warning {
            pre_warnings.push(w);
        }
        if let Some(w) = max_redirects_warning {
            pre_warnings.push(w);
        }
        let path_values = self.current_path_values(cx);
        spec.url = substitute_request_path_vars(&raw_url, &path_values, &vars, &mut pre_warnings);
        let effective_auth = self.effective_editor_auth(cx);
        apply_auth(
            &mut spec,
            AuthKind::from_id(&effective_auth.kind),
            AuthLocation::from_id(&effective_auth.api_key_in),
            auth_applied_token(&effective_auth),
            &effective_auth.username,
            &effective_auth.password,
            &effective_auth.api_key_name,
            &effective_auth.api_key_value,
            &vars,
            &mut pre_warnings,
        );

        match apilogue_core::prepare(&spec, &vars) {
            Ok((mut prepared, mut warnings)) => {
                warnings.extend(pre_warnings);
                apply_network_tls(&mut prepared, &network);
                if self.cookie_jar_enabled {
                    apply_cookie_jar_to_headers(
                        &mut prepared.headers,
                        &self.cookies,
                        &prepared.url,
                        now_unix(),
                    );
                }
                let (body_display, body_bytes_len, body_is_binary, body_truncated) =
                    match prepared.body.as_ref() {
                        None => (String::new(), 0, false, false),
                        Some(bytes) => {
                            let len = bytes.len();
                            if let Ok(text) = std::str::from_utf8(bytes) {
                                let looks_binary = text
                                    .chars()
                                    .any(|c| c == '\0' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t')));
                                if !looks_binary {
                                    const MAX_PREVIEW_CHARS: usize = 12_000;
                                    let total = text.chars().count();
                                    let truncated = total > MAX_PREVIEW_CHARS;
                                    let display: String = text.chars().take(MAX_PREVIEW_CHARS).collect();
                                    (
                                        if truncated {
                                            format!("{display}\n… 已截断（仅显示前 {MAX_PREVIEW_CHARS} / {total} 字符）")
                                        } else {
                                            display
                                        },
                                        len,
                                        false,
                                        truncated,
                                    )
                                } else {
                                    (hex_dump(bytes, 4096), len, true, len > 4096)
                                }
                            } else {
                                (hex_dump(bytes, 4096), len, true, len > 4096)
                            }
                        }
                    };
                RequestPreview {
                    method: self.method.as_str().to_string(),
                    url: prepared.url,
                    headers: prepared.headers,
                    body_display,
                    body_bytes_len,
                    body_is_binary,
                    body_truncated,
                    warnings,
                    error: None,
                }
            }
            Err(err) => RequestPreview {
                method: self.method.as_str().to_string(),
                url: spec.url,
                headers: Vec::new(),
                body_display: String::new(),
                body_bytes_len: 0,
                body_is_binary: false,
                body_truncated: false,
                warnings: pre_warnings,
                error: Some(err.to_string()),
            },
        }
    }

    pub fn open_request_preview(&mut self, cx: &mut Context<Self>) {
        self.request_preview = Some(self.build_request_preview(cx));
        self.show_request_preview = true;
        self.show_tab_menu = false;
        self.show_env_menu = false;
        self.context_menu = None;
        self.response_field_menu = None;
        self.var_completion = None;
        cx.notify();
    }

    pub fn close_request_preview(&mut self, cx: &mut Context<Self>) {
        if self.show_request_preview {
            self.show_request_preview = false;
            self.request_preview = None;
            cx.notify();
        }
    }

    pub fn copy_request_preview(&mut self, cx: &mut Context<Self>) {
        let Some(preview) = &self.request_preview else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(format_request_preview_text(preview)));
        self.push_toast(ToastTone::Success, "已复制最终请求预览", cx);
        cx.notify();
    }

    pub fn send_request(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.response, ResponseState::Loading) {
            return;
        }
        self.copied = false;
        self.response_saved = None;
        self.response_preview_image = None;
        self.response_search_current = 0;
        self.response_page = 0;
        self.response_collapsed_folds.clear();
        self.response_charset_override = None;
        self.show_charset_menu = false;
        self.response_field_menu = None;
        self.response_field_notice = None;
        self.snapshot_saved = false;
        self.example_saved = None;
        self.test_results.clear();
        self.script_logs.clear();
        self.script_error = None;

        let raw_url = self.url_input.read(cx).value().to_string();
        let history_request = self.editor_request_snapshot(cx);
        let active_cid = self.active_collection().map(|c| c.id.clone());
        let (collection_pre_script, collection_test_script) = self.active_inherited_scripts();
        let request_pre_script = self.pre_script_input.read(cx).value().to_string();
        // SCR-02: collection scripts run first, then request-level scripts.
        let scripts_enabled = self.scripts_enabled;
        let (script_run_timeout_ms, script_timeout_warning) = self.script_timeout_setting(cx);
        let (script_memory_mb, script_memory_warning) = self.script_memory_limit_setting(cx);
        let script_memory_bytes = script_memory_mb as usize * 1024 * 1024;
        let mut request_local_vars: BTreeMap<String, String> = BTreeMap::new();
        let pre_script = compose_script(&[&collection_pre_script, &request_pre_script]);
        if scripts_enabled && !pre_script.trim().is_empty() {
            let script_req = self.script_request_snapshot(cx);
            let script_vars = self.script_variables_for(active_cid.as_deref(), cx);
            let mut script_options = script_options_for_jar(
                &self.cookies,
                self.cookie_jar_enabled,
                self.timeout_setting(cx).0,
            );
            script_options.memory_limit_bytes = script_memory_bytes;
            let outcome = apilogue_script::run_script_with_options(
                &pre_script,
                apilogue_script::ScriptPhase::PreRequest,
                &script_req,
                None,
                &script_vars,
                script_run_timeout_ms,
                &script_options,
            );
            if let Some(jar) = &outcome.cookie_jar {
                self.apply_script_cookie_jar(jar);
            }
            for m in &outcome.mutations {
                if m.scope == "variables" {
                    let key = m.key.trim().to_string();
                    if key.is_empty() {
                        continue;
                    }
                    match &m.value {
                        Some(value) => {
                            request_local_vars.insert(key, value.clone());
                        }
                        None => {
                            request_local_vars.remove(&key);
                        }
                    }
                }
            }
            self.script_logs.extend(outcome.logs);
            self.test_results.extend(outcome.tests);
            if !outcome.mutations.is_empty() {
                self.apply_script_mutations(
                    &outcome.mutations,
                    active_cid.as_deref(),
                    window,
                    cx,
                );
            }
            if let Some(err) = outcome.error {
                let first_line = err.lines().next().unwrap_or(&err).to_string();
                let message = format!("Pre-request 脚本执行失败：{first_line}");
                self.script_error = Some(format!("Pre-request 脚本错误：{err}"));
                let method_str = self.method.as_str().to_string();
                self.push_history(
                    method_str,
                    raw_url,
                    None,
                    None,
                    false,
                    Some(history_request.clone()),
                );
                self.response = ResponseState::Error(message);
                self.persist(cx);
                cx.notify();
                return;
            }
        }

        let headers_text = self.headers_input.read(cx).value().to_string();
        let body_text = self.body_input.read(cx).value().to_string();
        let (headers, header_notes) = parse_headers_text(&headers_text);

        let mut spec = RequestSpec::new(self.method, raw_url.clone());
        spec.headers = headers;
        let form_fields = self.form_spec_fields(cx);
        let binary_path = self.binary_path_input.read(cx).value().trim().to_string();
        spec.body = match self.request_body_kind {
            RequestBodyKind::None => None,
            RequestBodyKind::Raw => {
                if body_text.trim().is_empty() {
                    None
                } else {
                    let content_type =
                        if serde_json::from_str::<serde_json::Value>(&body_text).is_ok() {
                            "application/json".to_string()
                        } else {
                            "text/plain; charset=utf-8".to_string()
                        };
                    Some(Body::Raw {
                        content_type,
                        content: body_text,
                    })
                }
            }
            RequestBodyKind::FormData => {
                if form_fields
                    .iter()
                    .any(|f| f.enabled && !f.name.trim().is_empty())
                {
                    Some(Body::FormData { fields: form_fields })
                } else {
                    None
                }
            }
            RequestBodyKind::UrlEncoded => {
                if form_fields
                    .iter()
                    .any(|f| f.enabled && !f.name.trim().is_empty())
                {
                    Some(Body::UrlEncoded { fields: form_fields })
                } else {
                    None
                }
            }
            RequestBodyKind::Binary => Some(Body::Binary {
                content_type: apilogue_core::guess_content_type(&binary_path).to_string(),
                path: binary_path,
            }),
        };
        let (timeout_ms, timeout_warning) = self.timeout_setting(cx);
        let (max_redirects, max_redirects_warning) = self.max_redirects_setting(cx);
        spec.timeout_ms = Some(timeout_ms);
        spec.follow_redirects = self.follow_redirects;
        spec.max_redirects = max_redirects as usize;
        let network = self.network_config(cx);
        let (effective_proxy, proxy_warning) =
            effective_proxy_for_request(&network, &self.proxy_input.read(cx).value());
        spec.verify_tls = self.verify_tls && network.verify_tls;
        spec.proxy = effective_proxy;
        spec.proxy_bypass = network_proxy_bypass(&network);
        spec.http_version = self.http_version.id().to_string();

        let mut vars = self.variable_map_for(active_cid.as_deref(), cx);
        // RUN-15: `pm.variables.set` from the pre-request script feeds template
        // resolution and the Tests script of this request only.
        for (key, value) in &request_local_vars {
            vars.insert(key.clone(), value.clone());
        }
        // Developer/demo override, e.g. point {{base_url}} at a local test server.
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }

        let mut pre_warnings = header_notes;
        if let Some(w) = timeout_warning {
            pre_warnings.push(w);
        }
        if let Some(w) = script_timeout_warning {
            pre_warnings.push(w);
        }
        if let Some(w) = script_memory_warning {
            pre_warnings.push(w);
        }
        if let Some(w) = max_redirects_warning {
            pre_warnings.push(w);
        }
        if let Some(w) = proxy_warning {
            pre_warnings.push(w);
        }
        let path_values = self.current_path_values(cx);
        spec.url = substitute_request_path_vars(&raw_url, &path_values, &vars, &mut pre_warnings);
        let mut effective_auth = self.effective_editor_auth(cx);
        // SEC-06: refresh expired / missing OAuth2 tokens automatically before
        // applying the Authorization header.
        if AuthKind::from_id(&effective_auth.kind) == AuthKind::OAuth2 {
            let now_ms = now_unix_ms() as u64;
            if apilogue_core::oauth_token_needs_refresh(
                &effective_auth.oauth_access_token,
                effective_auth.oauth_expires_at_ms,
                now_ms,
            ) {
                match fetch_oauth_token_for(&mut effective_auth, &vars, now_ms) {
                    Ok(()) => {
                        self.store_refreshed_oauth(&effective_auth, cx);
                        self.oauth_feedback = Some((
                            true,
                            format!(
                                "已自动刷新 OAuth2 令牌：{}",
                                oauth_token_status_text(
                                    &effective_auth.oauth_access_token,
                                    effective_auth.oauth_expires_at_ms
                                )
                            ),
                        ));
                        self.persist(cx);
                    }
                    Err(err) => {
                        let message = format!("OAuth2 Token 获取失败：{err}");
                        self.oauth_feedback = Some((false, message.clone()));
                        self.warnings = pre_warnings;
                        let method_str = self.method.as_str().to_string();
                        self.push_history(
                            method_str,
                            raw_url,
                            None,
                            None,
                            false,
                            Some(history_request.clone()),
                        );
                        self.response = ResponseState::Error(message);
                        self.persist(cx);
                        cx.notify();
                        return;
                    }
                }
            }
        }
        apply_auth(
            &mut spec,
            AuthKind::from_id(&effective_auth.kind),
            AuthLocation::from_id(&effective_auth.api_key_in),
            auth_applied_token(&effective_auth),
            &effective_auth.username,
            &effective_auth.password,
            &effective_auth.api_key_name,
            &effective_auth.api_key_value,
            &vars,
            &mut pre_warnings,
        );

        match apilogue_core::prepare(&spec, &vars) {
            Ok((mut prepared, mut warnings)) => {
                warnings.extend(pre_warnings);
                self.warnings = warnings;
                apply_network_tls(&mut prepared, &network);
                if self.cookie_jar_enabled {
                    apply_cookie_jar_to_headers(
                        &mut prepared.headers,
                        &self.cookies,
                        &prepared.url,
                        now_unix(),
                    );
                }
                self.response = ResponseState::Loading;
                self.persist(cx);
                cx.notify();

                let method_str = self.method.as_str().to_string();
                let request_test_script = self.test_script_input.read(cx).value().to_string();
                let test_script =
                    compose_script(&[&collection_test_script, &request_test_script]);
                let test_request = apilogue_script::ScriptRequest {
                    method: prepared.method.as_str().to_string(),
                    url: prepared.url.clone(),
                    headers: prepared.headers.clone(),
                    body: prepared
                        .body
                        .as_ref()
                        .map(|bytes| String::from_utf8_lossy(bytes).to_string()),
                };
                let history_snapshot = history_request;
                let script_cid = active_cid.clone();
                let script_send_timeout_ms = timeout_ms;
                let background = cx.background_spawn(async move { apilogue_http::send(&prepared) });
                cx.spawn_in(window, async move |this, cx| {
                    let result = background.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        if let Ok(data) = &result {
                            if this.cookie_jar_enabled && !data.set_cookies.is_empty() {
                                let records: Vec<(String, String)> = data
                                    .set_cookies
                                    .iter()
                                    .map(|record| (record.url.clone(), record.value.clone()))
                                    .collect();
                                absorb_set_cookie_records(
                                    &mut this.cookies,
                                    &records,
                                    now_unix(),
                                );
                            }
                            if scripts_enabled && !test_script.trim().is_empty() {
                                let script_resp = apilogue_script::ScriptResponse {
                                    code: data.status,
                                    status: data.status_text.clone(),
                                    headers: data.headers.clone(),
                                    body: data.body_text.clone(),
                                    response_time_ms: data.elapsed_ms as u64,
                                    response_size: data.body_bytes_len,
                                };
                                let mut vars = this.script_variables_for(script_cid.as_deref(), cx);
                                vars.local = request_local_vars.clone();
                                let mut script_options = script_options_for_jar(
                                    &this.cookies,
                                    this.cookie_jar_enabled,
                                    script_send_timeout_ms,
                                );
                                script_options.memory_limit_bytes = script_memory_bytes;
                                let outcome = apilogue_script::run_script_with_options(
                                    &test_script,
                                    apilogue_script::ScriptPhase::Tests,
                                    &test_request,
                                    Some(&script_resp),
                                    &vars,
                                    script_run_timeout_ms,
                                    &script_options,
                                );
                                if let Some(jar) = &outcome.cookie_jar {
                                    this.apply_script_cookie_jar(jar);
                                }
                                this.script_logs.extend(outcome.logs);
                                this.test_results.extend(outcome.tests);
                                if !outcome.mutations.is_empty() {
                                    this.apply_script_mutations(
                                        &outcome.mutations,
                                        script_cid.as_deref(),
                                        window,
                                        cx,
                                    );
                                }
                                if let Some(err) = outcome.error {
                                    this.script_error = Some(format!("Tests 脚本错误：{err}"));
                                    this.test_results.push(apilogue_script::TestResult {
                                        name: "Tests 脚本执行错误".into(),
                                        passed: false,
                                        error: Some(err),
                                        skipped: false,
                                        line: None,
                                    });
                                }
                            }
                        }
                        let (status, elapsed, ok) = match &result {
                            Ok(data) => (Some(data.status), Some(data.elapsed_ms as u64), true),
                            Err(_) => (None, None, false),
                        };
                        this.push_history(
                            method_str,
                            raw_url,
                            status,
                            elapsed,
                            ok,
                            Some(history_snapshot),
                        );
                        this.response_preview_image = match &result {
                            Ok(data) => this.prepare_image_preview(data),
                            Err(_) => None,
                        };
                        this.response = match result {
                            Ok(data) => ResponseState::Success(data),
                            Err(err) => ResponseState::Error(err.to_string()),
                        };
                        this.persist(cx);
                        cx.notify();
                    });
                })
                .detach();
            }
            Err(err) => {
                self.warnings = pre_warnings;
                let method_str = self.method.as_str().to_string();
                self.push_history(
                    method_str,
                    raw_url,
                    None,
                    None,
                    false,
                    Some(history_request.clone()),
                );
                self.response = ResponseState::Error(err.to_string());
                self.persist(cx);
                cx.notify();
            }
        }
    }

    /// Write an image response body to a temp file under the data dir so the
    /// Preview tab can render it with GPUI's image element (RES-04).
    fn prepare_image_preview(&self, data: &apilogue_http::HttpResponseData) -> Option<PathBuf> {
        let content_type = data
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.to_ascii_lowercase())?;
        let ext = if content_type.starts_with("image/png") {
            "png"
        } else if content_type.starts_with("image/jpeg") || content_type.starts_with("image/jpg") {
            "jpg"
        } else if content_type.starts_with("image/gif") {
            "gif"
        } else if content_type.starts_with("image/webp") {
            "webp"
        } else {
            return None;
        };
        if data.body_bytes.is_empty() {
            return None;
        }
        let _ = std::fs::create_dir_all(&self.data_dir);
        let path = self.data_dir.join(format!("response-preview.{ext}"));
        std::fs::write(&path, &data.body_bytes).ok()?;
        Some(path)
    }

    pub fn t(&self) -> Tokens {
        tokens(self.theme)
    }

    pub fn go(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        self.show_env_menu = false;
        self.env_menu_reveal = false;
        self.env_menu_show_globals = false;
        self.show_env_batch = false;
        self.env_batch_error = None;
        self.var_completion = None;
        self.show_request_preview = false;
        self.request_preview = None;
        self.show_merge_wizard = false;
        self.pending_remote_sync = None;
        self.show_collection_docs = false;
        self.docs_collection_id = None;
        self.docs_feedback = None;
        self.show_examples = false;
        self.selected_example = None;
        self.show_onboarding = false;
        cx.notify();
    }

    /* ----------------------------- onboarding (UX-22) ----------------------------- */

    /// Close the first-run guide and remember that it was completed/skipped.
    pub fn finish_onboarding(&mut self, cx: &mut Context<Self>) {
        self.show_onboarding = false;
        if !self.onboarding_completed {
            self.onboarding_completed = true;
            self.persist(cx);
        }
        cx.notify();
    }

    /// Re-open the welcome guide from the About page without resetting state.
    pub fn open_onboarding(&mut self, cx: &mut Context<Self>) {
        self.show_onboarding = true;
        self.show_update = false;
        self.show_search = false;
        self.show_find_replace = false;
        self.show_tab_menu = false;
        self.show_env_menu = false;
        self.show_request_preview = false;
        self.context_menu = None;
        self.response_field_menu = None;
        cx.notify();
    }

    pub fn onboarding_open_workspace(&mut self, cx: &mut Context<Self>) {
        self.finish_onboarding(cx);
        self.go(View::Main(MainScreen::Workspace), cx);
    }

    pub fn onboarding_open_import(&mut self, cx: &mut Context<Self>) {
        self.finish_onboarding(cx);
        self.go(View::Main(MainScreen::Import), cx);
    }

    pub fn onboarding_open_curl(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_onboarding(cx);
        self.go(View::Main(MainScreen::Workspace), cx);
        self.open_curl_import(window, cx);
    }

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme = mode;
        self.persist(cx);
        cx.notify();
    }

    /// Export the plain-text diagnostics report via a save dialog (DATA-08).
    pub fn export_diagnostics_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let report = build_diagnostics_report(&self.data_dir);
        let directory = std::env::current_dir().unwrap_or_else(|_| self.data_dir.clone());
        let rx = cx.prompt_for_new_path(&directory, Some("apilogue-diagnostics.txt"));
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update_in(cx, |this, _window, cx| {
                    match std::fs::write(&path, report.as_bytes()) {
                        Ok(_) => this.push_toast(
                            ToastTone::Success,
                            format!("已导出诊断报告到 {}", path.display()),
                            cx,
                        ),
                        Err(err) => this.push_toast(
                            ToastTone::Error,
                            format!("导出诊断报告失败：{err}"),
                            cx,
                        ),
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn set_update_channel(&mut self, channel: UpdateChannel, cx: &mut Context<Self>) {
        if self.update_channel == channel {
            return;
        }
        self.update_channel = channel;
        self.persist(cx);
        self.push_toast(
            ToastTone::Info,
            format!("更新通道已切换为{}", channel.label()),
            cx,
        );
        cx.notify();
    }

    pub fn is_settings(&self) -> bool {
        matches!(self.view, View::Settings(_))
    }

    /* ----------------------------- titlebar ----------------------------- */

    fn titlebar(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        let left = row()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .child(
                row()
                    .id("tb-logo")
                    .gap(px(7.))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Main(MainScreen::Workspace), cx)
                    }))
                    .child(icon_box(Ic::LogoA, t.on_accent, 16., 26., 8., t.accent))
                    .child(bold("Apilogue", 14., t.text)),
            )
            .child(vline(&t, 16.))
            .child(
                row()
                    .h(px(26.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(t.line)
                    .bg(t.panel)
                    .child(normal("个人工作区", 12., t.text_2))
                    .child(icon(Ic::ChevDown, t.text_muted, 11.)),
            );

        let search = row()
            .id("tb-search")
            .cursor_pointer()
            .hover(move |s| s.border_color(t.accent_line))
            .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx)))
            .w(px(430.))
            .h(px(28.))
            .px(px(10.))
            .gap(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(t.line)
            .bg(t.input)
            .child(icon(Ic::Search, t.text_faint, 13.))
            .child(normal("搜索集合、请求或命令…", 12., t.text_faint))
            .child(div().flex_1())
            .child(kbd(&t, primary_label()))
            .child(kbd(&t, "K"));

        let settings_active = self.is_settings();
        let (sync_dot, sync_text) = match &self.sync_status {
            SyncStatus::Idle => (t.text_faint, "WebDAV 未同步".to_string()),
            SyncStatus::Busy(_) => (t.accent, "正在同步…".to_string()),
            SyncStatus::Ok(_) => (t.ok, "已同步 · 刚刚".to_string()),
            SyncStatus::Error(_) => (t.danger, "同步失败".to_string()),
        };
        let mut right = row().flex_1().justify_end().h_full().gap(px(6.));
        right = right
            .child(
                row()
                    .gap(px(6.))
                    .px(px(6.))
                    .child(dot(7., sync_dot))
                    .child(normal(sync_text, 11.5, t.text_muted)),
            )
            .child(
                row()
                    .gap(px(5.))
                    .h(px(28.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.panel_2))
                    .child(icon(Ic::Globe, t.text_muted, 13.))
                    .child(normal("简体中文", 12., t.text_muted)),
            )
            .child(
                div()
                    .id("tb-settings")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go(View::Settings(SettingsTab::WebDav), cx)
                    }))
                    .child(icon_btn(
                        Ic::Settings,
                        if settings_active { t.accent_text } else { t.text_muted },
                        15.,
                        28.,
                        t.panel_2,
                    )),
            );

        // window controls
        let win_btn = |ic: Ic, danger: bool| {
            div()
                .w(px(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| {
                    if danger {
                        s.bg(rgb(0xe5484d)).text_color(rgb(0xffffff))
                    } else {
                        s.bg(t.panel_2)
                    }
                })
                .child(icon(ic, if danger { t.text_muted } else { t.text_muted }, 12.))
        };
        right = right
            .child(
                div().h_full().flex().items_center().ml(px(4.)).child(
                    div()
                        .flex()
                        .h_full()
                        .child(win_btn(Ic::Min, false))
                        .child(win_btn(Ic::Max, false))
                        .child(win_btn(Ic::Close, true)),
                ),
            );

        div()
            .flex_none()
            .h(px(44.))
            .w_full()
            .flex()
            .items_center()
            .bg(t.chrome)
            .border_b_1()
            .border_color(t.line)
            .pl(px(14.))
            .child(left)
            .child(search)
            .child(right)
            .into_any_element()
    }

    /* ----------------------------- status bar ----------------------------- */

    fn status_item(&self, ic: Option<Ic>, label: impl Into<SharedString>, color: Rgba) -> AnyElement {
        let mut el = row().gap(px(5.));
        if let Some(ic) = ic {
            el = el.child(icon(ic, color, 11.));
        }
        el.child(txt(label, 11., color, FontWeight::NORMAL)).into_any_element()
    }

    fn statusbar(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        let faint = t.text_faint;
        let muted = t.text_muted;

        let mut left = row().gap(px(7.));
        match self.view {
            View::Main(MainScreen::Runner) => {
                let (prefix, text) = match self.runner_status {
                    RunnerStatus::Idle => ("就绪", "未运行".to_string()),
                    RunnerStatus::Running => (
                        "运行中",
                        format!("已执行 {} / {}", self.runner_done, self.runner_total),
                    ),
                    RunnerStatus::Paused => (
                        "已暂停",
                        format!("已执行 {} / {}", self.runner_done, self.runner_total),
                    ),
                    RunnerStatus::Finished => {
                        let passed = self.runner_results.iter().filter(|r| r.passed()).count();
                        let failed = self.runner_results.len().saturating_sub(passed);
                        ("已完成", format!("{passed} 通过 / {failed} 失败"))
                    }
                    RunnerStatus::Stopped => (
                        "已停止",
                        format!("已执行 {} / {}", self.runner_done, self.runner_total),
                    ),
                };
                left = left
                    .child(icon(Ic::Play, muted, 11.))
                    .child(normal(format!("集合运行器{prefix} · {text}"), 11., muted));
            }
            View::Main(MainScreen::Workspace) => {
                left = left
                    .child(icon(Ic::Shield, faint, 11.))
                    .child(normal("离线优先 · 数据仅存本地", 11., faint))
                    .child(dot(3., t.line_3))
                    .child(normal(
                        format!(
                            "{} 发送 · {} 保存 · {} 新建请求",
                            shortcut_label("Enter"),
                            shortcut_label("S"),
                            shortcut_label("N")
                        ),
                        10.5,
                        muted,
                    ));
            }
            View::Main(MainScreen::Import) => {
                left = left
                    .child(icon(Ic::Shield, faint, 11.))
                    .child(normal("离线优先 · 数据仅存本地", 11., faint));
            }
            _ => {
                left = left
                    .child(icon(Ic::Shield, faint, 11.))
                    .child(normal("离线优先 · 数据仅存本地", 11., faint));
            }
        }

        let (sync_dot, sync_label) = match &self.sync_status {
            SyncStatus::Idle => (faint, "WebDAV 未同步"),
            SyncStatus::Busy(_) => (t.accent, "WebDAV 同步中"),
            SyncStatus::Ok(_) => (t.ok, "WebDAV 已同步"),
            SyncStatus::Error(_) => (t.danger, "WebDAV 同步失败"),
        };
        let sync_chip = || {
            row()
                .gap(px(5.))
                .child(dot(6., sync_dot))
                .child(normal(sync_label, 11., faint))
        };
        let mut right = row().gap(px(14.));
        match self.view {
            View::Main(MainScreen::Workspace) | View::Main(MainScreen::Environment) => {
                right = right
                    .child(self.status_item(Some(Ic::Braces), "UTF-8 · JSON", faint))
                    .child(sync_chip());
            }
            View::Main(MainScreen::Runner) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(sync_chip());
            }
            View::Main(MainScreen::Import) | View::Settings(SettingsTab::WebDav) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(sync_chip());
            }
            View::Settings(SettingsTab::Network) => {
                right = right
                    .child(self.status_item(
                        Some(Ic::Wifi),
                        if self.network_verify_tls {
                            "TLS 校验开启"
                        } else {
                            "TLS 校验已关闭"
                        },
                        if self.network_verify_tls {
                            faint
                        } else {
                            t.warn_text
                        },
                    ))
                    .child(sync_chip());
            }
            View::Settings(SettingsTab::Data) => {
                let policy = self.cleanup_policy.normalized();
                right = right
                    .child(self.status_item(
                        Some(Ic::Database),
                        format!(
                            "历史 {} / {} · 快照 {} / {}",
                            self.history.len(),
                            policy.history_max,
                            self.snapshots.len(),
                            policy.snapshot_max
                        ),
                        faint,
                    ))
                    .child(sync_chip());
            }
            View::Settings(SettingsTab::Mock) => {
                let running = self.mock_server.is_some();
                right = right
                    .child(self.status_item(
                        Some(Ic::Terminal),
                        if running {
                            format!("Mock 运行中 · {}", self.mock_base_url)
                        } else {
                            "Mock 服务未运行".to_string()
                        },
                        if running { t.ok_text } else { faint },
                    ))
                    .child(sync_chip());
            }
            View::Settings(SettingsTab::Appearance | SettingsTab::About) => {
                right = right
                    .child(self.status_item(
                        Some(Ic::Sun),
                        format!("主题：{}", self.theme.name()),
                        faint,
                    ))
                    .child(sync_chip());
            }
        }

        let version = div()
            .id("status-version")
            .cursor_pointer()
            .rounded(px(4.))
            .px(px(4.))
            .hover(move |s| s.bg(t.panel_2))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_update = true;
                cx.notify();
            }))
            .child(normal(format!("v{APP_VERSION}"), 11., faint));

        div()
            .flex_none()
            .h(px(26.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(14.))
            .bg(t.chrome)
            .border_t_1()
            .border_color(t.line)
            .child(left)
            .child(div().flex_1())
            .child(right)
            .child(version)
            .into_any_element()
    }

    /* ----------------------------- content ----------------------------- */

    fn content(&self, t: &Tokens, cx: &mut Context<Self>) -> AnyElement {
        let t = *t;
        match self.view {
            View::Main(MainScreen::Workspace) => screens::workspace::render(self, &t, cx),
            View::Main(MainScreen::Environment) => screens::environment::render(self, &t, cx),
            View::Main(MainScreen::Runner) => screens::runner::render(self, &t, cx),
            View::Main(MainScreen::Import) => screens::import::render(self, &t, cx),
            View::Settings(SettingsTab::WebDav) => screens::webdav::render(self, &t, cx),
            View::Settings(SettingsTab::Network) => screens::network::render(self, &t, cx),
            View::Settings(SettingsTab::Mock) => screens::mock::render(self, &t, cx),
            View::Settings(SettingsTab::Data) => screens::data::render(self, &t, cx),
            View::Settings(SettingsTab::Appearance) => screens::appearance::render(self, &t, cx),
            View::Settings(SettingsTab::About) => screens::about::render(self, &t, cx),
        }
    }
}

impl Render for ApilogueApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // UX-10: publish the interface zoom before building any elements so
        // every `px(...)` in UI modules scales consistently.
        crate::scale::set_ui_scale(self.ui_scale);
        crate::fonts::set_mono_font(self.mono_font);
        let t = self.t();
        let content = self.content(&t, cx);
        let titlebar = self.titlebar(&t, cx);
        let statusbar = self.statusbar(&t, cx);
        let update = if self.show_update {
            Some(screens::update::render(&t, cx))
        } else {
            None
        };
        let curl_import = if self.show_curl_import {
            Some(screens::workspace::curl_import_modal(self, &t, cx))
        } else {
            None
        };
        let collection_scripts = if self.show_collection_scripts {
            Some(screens::workspace::collection_scripts_modal(self, &t, cx))
        } else {
            None
        };
        let collection_docs_modal = if self.show_collection_docs {
            Some(screens::docs::collection_docs_modal(self, &t, cx))
        } else {
            None
        };
        let examples_modal = if self.show_examples {
            Some(screens::examples::examples_modal(self, &t, cx))
        } else {
            None
        };
        let bundle_export = if self.show_bundle_export {
            Some(screens::import::bundle_export_modal(self, &t, cx))
        } else {
            None
        };
        let bundle_import = if self.pending_bundle.is_some() {
            Some(screens::import::bundle_import_modal(self, &t, cx))
        } else {
            None
        };
        let response_view_overlay = if self.show_response_view {
            Some(screens::workspace::response_view_overlay(self, &t, cx))
        } else {
            None
        };
        let tab_menu = if self.show_tab_menu {
            Some(screens::workspace::tab_menu_overlay(self, &t, cx))
        } else {
            None
        };
        let env_menu = if self.show_env_menu {
            Some(screens::workspace::env_menu_overlay(self, &t, cx))
        } else {
            None
        };
        let var_completion = if self.var_completion.is_some() {
            Some(screens::workspace::variable_completion_overlay(self, &t, cx))
        } else {
            None
        };
        let context_menu = if self.context_menu.is_some() {
            Some(screens::context_menu::context_menu_overlay(self, &t, cx))
        } else {
            None
        };
        let response_field_menu = if self.response_field_menu.is_some() {
            Some(screens::workspace::response_field_menu_overlay(self, &t, cx))
        } else {
            None
        };
        let search_overlay = if self.show_search {
            Some(screens::search::search_modal(self, &t, cx))
        } else {
            None
        };
        let unsaved_modal = if self.show_unsaved_prompt {
            Some(screens::workspace::unsaved_prompt_modal(self, &t, cx))
        } else {
            None
        };
        let trash_modal = if self.show_trash {
            Some(screens::workspace::trash_modal(self, &t, cx))
        } else {
            None
        };
        let charset_modal = if self.show_charset_menu {
            Some(screens::workspace::charset_modal(self, &t, cx))
        } else {
            None
        };
        let snapshots_modal = if self.show_snapshots {
            Some(screens::workspace::snapshots_modal(self, &t, cx))
        } else {
            None
        };
        let cookies_modal = if self.show_cookies {
            Some(screens::cookies::cookies_modal(self, &t, cx))
        } else {
            None
        };
        let env_batch_modal = if self.show_env_batch {
            Some(screens::environment::env_batch_modal(self, &t, cx))
        } else {
            None
        };
        let request_preview_modal = if self.show_request_preview {
            Some(screens::workspace::request_preview_modal(self, &t, cx))
        } else {
            None
        };
        let snippets_modal = if self.show_snippets {
            Some(screens::snippets::snippet_modal(self, &t, cx))
        } else {
            None
        };
        let compare_modal = if self.show_compare {
            Some(screens::compare::compare_modal(self, &t, cx))
        } else {
            None
        };
        let find_replace_modal = if self.show_find_replace {
            Some(screens::find_replace::find_replace_modal(self, &t, cx))
        } else {
            None
        };
        let merge_wizard_modal = if self.show_merge_wizard {
            Some(screens::webdav::merge_wizard_modal(self, &t, cx))
        } else {
            None
        };
        let confirm_modal = if self.confirm_dialog.is_some() {
            Some(screens::confirm::confirm_modal(self, &t, cx))
        } else {
            None
        };
        let onboarding_modal = if self.show_onboarding {
            Some(screens::onboarding::onboarding_modal(self, &t, cx))
        } else {
            None
        };
        let toast_layer = if self.toasts.is_empty() {
            None
        } else {
            Some(screens::toast::toast_overlay(self, &t, cx))
        };

        let mut root = div()
            .id("app-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.bg)
            .text_color(t.text)
            .font(crate::fonts::ui_text_font())
            .on_key_down(cx.listener(
                |this, event: &gpui_kit::KeyDownEvent, window, cx| {
                    // UX-17: during IME composition / dead-key / AltGr character
                    // input let the focused input consume the key instead of
                    // triggering global shortcuts or closing overlays with Esc.
                    if event.prefer_character_input {
                        return;
                    }
                    let key = event.keystroke.key.to_ascii_lowercase();
                    let primary = event.keystroke.modifiers.secondary(cx);
                    if primary
                        && event.keystroke.modifiers.shift
                        && key == "f"
                    {
                        cx.stop_propagation();
                        this.open_find_replace(window, cx);
                    } else if primary && key.eq_ignore_ascii_case("k") {
                        cx.stop_propagation();
                        this.open_search(window, cx);
                    } else if this.var_completion.is_some()
                        && !primary
                        && !event.keystroke.modifiers.alt
                        && matches!(key.as_str(), "down" | "arrowdown" | "arrow_down")
                    {
                        cx.stop_propagation();
                        this.move_variable_completion(1, cx);
                    } else if this.var_completion.is_some()
                        && !primary
                        && !event.keystroke.modifiers.alt
                        && matches!(key.as_str(), "up" | "arrowup" | "arrow_up")
                    {
                        cx.stop_propagation();
                        this.move_variable_completion(-1, cx);
                    } else if this.var_completion.is_some()
                        && matches!(key.as_str(), "escape" | "esc")
                    {
                        cx.stop_propagation();
                        this.close_variable_completion(cx);
                    } else if let Some(shortcut) = workspace_shortcut(
                        &key,
                        primary,
                        event.keystroke.modifiers.shift,
                        event.keystroke.modifiers.alt,
                    ) {
                        if this.workspace_shortcuts_available() {
                            cx.stop_propagation();
                            match shortcut {
                                WorkspaceShortcut::Send => this.send_request(window, cx),
                                WorkspaceShortcut::Save => this.save_active_request(cx),
                                WorkspaceShortcut::NewRequest => {
                                    this.add_request_in_active_collection(window, cx)
                                }
                            }
                        }
                    } else if this.show_search
                        && matches!(key.as_str(), "up" | "arrowup" | "arrow_up")
                    {
                        cx.stop_propagation();
                        this.move_search_selection(-1, cx);
                    } else if this.show_search
                        && matches!(key.as_str(), "down" | "arrowdown" | "arrow_down")
                    {
                        cx.stop_propagation();
                        this.move_search_selection(1, cx);
                    } else if key == "escape" || key == "esc" {
                        if this.show_onboarding {
                            cx.stop_propagation();
                            this.finish_onboarding(cx);
                        } else if this.show_unsaved_prompt {
                            cx.stop_propagation();
                            this.cancel_unsaved(cx);
                        } else if this.confirm_dialog.is_some() {
                            cx.stop_propagation();
                            this.close_confirm(cx);
                        } else if this.show_collection_docs {
                            cx.stop_propagation();
                            this.close_collection_docs(cx);
                        } else if this.show_examples {
                            cx.stop_propagation();
                            this.close_examples(cx);
                        } else if this.show_merge_wizard {
                            cx.stop_propagation();
                            this.cancel_merge_wizard(cx);
                        } else if this.show_request_preview {
                            cx.stop_propagation();
                            this.close_request_preview(cx);
                        } else if this.show_find_replace {
                            cx.stop_propagation();
                            this.close_find_replace(cx);
                        } else if this.show_trash {
                            cx.stop_propagation();
                            this.close_trash(cx);
                        } else if this.show_cookies {
                            cx.stop_propagation();
                            this.close_cookies(cx);
                        } else if this.show_env_batch {
                            cx.stop_propagation();
                            this.close_env_batch_editor(cx);
                        } else if this.show_snippets {
                            cx.stop_propagation();
                            this.close_snippets(cx);
                        } else if this.show_search {
                            cx.stop_propagation();
                            this.close_search(cx);
                        } else if this.show_charset_menu {
                            cx.stop_propagation();
                            this.close_charset_menu(cx);
                        } else if this.show_snapshots {
                            cx.stop_propagation();
                            this.close_snapshots(cx);
                        } else if this.show_compare {
                            cx.stop_propagation();
                            if this.compare_picking.is_some() {
                                this.cancel_compare_picker(cx);
                            } else {
                                this.close_compare(cx);
                            }
                        } else if this.response_field_menu.is_some() {
                            cx.stop_propagation();
                            this.close_response_field_menu(cx);
                        } else if this.show_env_menu {
                            cx.stop_propagation();
                            this.close_env_menu(cx);
                        } else if this.show_tab_menu {
                            cx.stop_propagation();
                            this.close_tab_menu(cx);
                        } else if this.show_response_view {
                            cx.stop_propagation();
                            this.close_response_view_panel(cx);
                        }
                    }
                },
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.var_completion.is_some() {
                        this.var_completion = None;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(
                |this, event: &gpui_kit::MouseMoveEvent, _window, cx| {
                    if this.dragging_sidebar {
                        this.update_sidebar_drag(f32::from(event.position.x), cx);
                    } else if this.dragging_split {
                        this.update_split_drag(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                            cx,
                        );
                    }
                },
            ))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.end_split_drag(cx);
                this.end_sidebar_drag(cx);
            }))
            .child(titlebar)
            .child(div().flex_1().min_h_0().w_full().flex().flex_col().child(content))
            .child(statusbar);

        if let Some(update) = update {
            root = root.child(update);
        }
        if let Some(modal) = curl_import {
            root = root.child(modal);
        }
        if let Some(modal) = collection_scripts {
            root = root.child(modal);
        }
        if let Some(modal) = collection_docs_modal {
            root = root.child(modal);
        }
        if let Some(modal) = examples_modal {
            root = root.child(modal);
        }
        if let Some(modal) = bundle_export {
            root = root.child(modal);
        }
        if let Some(modal) = bundle_import {
            root = root.child(modal);
        }
        if let Some(panel) = response_view_overlay {
            root = root.child(panel);
        }
        if let Some(menu) = tab_menu {
            root = root.child(menu);
        }
        if let Some(menu) = env_menu {
            root = root.child(menu);
        }
        if let Some(popup) = var_completion {
            root = root.child(popup);
        }
        if let Some(menu) = context_menu {
            root = root.child(menu);
        }
        if let Some(menu) = response_field_menu {
            root = root.child(menu);
        }
        if let Some(overlay) = search_overlay {
            root = root.child(overlay);
        }
        if let Some(modal) = unsaved_modal {
            root = root.child(modal);
        }
        if let Some(modal) = trash_modal {
            root = root.child(modal);
        }
        if let Some(modal) = cookies_modal {
            root = root.child(modal);
        }
        if let Some(modal) = env_batch_modal {
            root = root.child(modal);
        }
        if let Some(modal) = request_preview_modal {
            root = root.child(modal);
        }
        if let Some(modal) = snippets_modal {
            root = root.child(modal);
        }
        if let Some(modal) = charset_modal {
            root = root.child(modal);
        }
        if let Some(modal) = snapshots_modal {
            root = root.child(modal);
        }
        if let Some(modal) = compare_modal {
            root = root.child(modal);
        }
        if let Some(modal) = find_replace_modal {
            root = root.child(modal);
        }
        if let Some(modal) = merge_wizard_modal {
            root = root.child(modal);
        }
        if let Some(modal) = confirm_modal {
            root = root.child(modal);
        }
        if let Some(modal) = onboarding_modal {
            root = root.child(modal);
        }
        if let Some(layer) = toast_layer {
            root = root.child(layer);
        }
        root
    }
}

/// Parse the raw headers editor text: one `Name: value` per line; blank lines
/// and `#` comments are ignored; malformed lines are skipped with a warning.
fn header_exists(headers: &[KeyValue], name: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.name.eq_ignore_ascii_case(name))
}

/// Suggest a request name for an imported cURL command from its URL path / host.
fn curl_name_from_url(url: &str) -> String {
    let trimmed = url.trim();
    let no_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let (host, path) = match no_query.split_once("://") {
        Some((_, rest)) => match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        },
        None => ("", no_query),
    };
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim();
    if !last.is_empty() {
        return last.to_string();
    }
    let host = host.split(':').next().unwrap_or("").trim();
    if !host.is_empty() {
        return host.to_string();
    }
    "cURL 导入".to_string()
}

/// Rebuild the `Headers` textarea contents from a detected pasted request (IO-17).
fn pasted_headers_text(parsed: &PastedRequest) -> String {
    parsed
        .headers
        .iter()
        .filter(|h| h.enabled)
        .map(|h| format!("{}: {}", h.name, h.value))
        .collect::<Vec<_>>()
        .join("\n")
}

fn pasted_auth(parsed: &PastedRequest) -> AuthData {
    match &parsed.basic_auth {
        Some((user, pass)) => AuthData {
            kind: "basic".into(),
            username: user.clone(),
            password: pass.clone(),
            ..AuthData::default()
        },
        None => AuthData::default(),
    }
}

/// Map the parsed body into storage fields: `(body_mode, form_fields,
/// binary_path, body_text)`.
fn pasted_body_fields(parsed: &PastedRequest) -> (String, Vec<FormFieldData>, String, String) {
    match &parsed.body {
        PastedBody::None => ("none".into(), Vec::new(), String::new(), String::new()),
        PastedBody::Raw(text) => ("raw".into(), Vec::new(), String::new(), text.clone()),
        PastedBody::Form(fields) => (
            "form_data".into(),
            fields
                .iter()
                .map(|f| FormFieldData::new(f.name.clone(), f.value.clone(), f.is_file, true))
                .collect(),
            String::new(),
            String::new(),
        ),
        PastedBody::UrlEncoded(fields) => (
            "urlencoded".into(),
            fields
                .iter()
                .map(|f| {
                    FormFieldData::new(f.name.clone(), f.value.clone(), false, f.enabled)
                })
                .collect(),
            String::new(),
            String::new(),
        ),
        PastedBody::Binary(path) => ("binary".into(), Vec::new(), path.clone(), String::new()),
    }
}

/// Build a `RequestData` from a detected cURL / HTTP / URL paste (IO-17).
fn request_data_from_pasted(parsed: &PastedRequest, id: String) -> RequestData {
    let (body_mode, form_fields, binary_path, body_text) = pasted_body_fields(parsed);
    RequestData {
        id,
        name: curl_name_from_url(&parsed.url),
        folder_id: None,
        description: String::new(),
        method: parsed.method.clone(),
        url: parsed.url.clone(),
        path_vars: Vec::new(),
        headers_text: pasted_headers_text(parsed),
        body_text,
        body_mode,
        form_fields,
        binary_path,
        pre_request_script: String::new(),
        test_script: String::new(),
        auth: pasted_auth(parsed),
        timeout_ms: parsed.timeout_ms.unwrap_or(30_000).max(1),
        follow_redirects: parsed.follow_redirects,
        max_redirects: 10,
        verify_tls: true,
        proxy: String::new(),
        http_version: "auto".into(),
        favorite: false,
        examples: Vec::new(),
    }
}

/// Maximum executed jobs per collection run (protects against infinite loops
/// created with `setNextRequest`).
pub const RUNNER_MAX_JOBS: usize = 10_000;

/// Resolve the next runner step after one request completes (SCR-09 / RUN-05).
pub fn resolve_runner_next(
    requests: &[RequestData],
    current_index: usize,
    iteration: usize,
    iterations: usize,
    directive: Option<&apilogue_script::NextRequestDirective>,
) -> RunnerAdvance {
    if requests.is_empty() {
        return RunnerAdvance::Finished;
    }
    match directive {
        Some(apilogue_script::NextRequestDirective::Stop) => RunnerAdvance::StopByScript,
        Some(apilogue_script::NextRequestDirective::Name(target)) => {
            let target = target.trim();
            let by_id = requests.iter().position(|r| r.id == target);
            let by_name = requests.iter().position(|r| r.name.trim() == target);
            match by_id.or(by_name) {
                Some(index) => RunnerAdvance::Next { index, iteration },
                None => RunnerAdvance::UnknownTarget(target.to_string()),
            }
        }
        None => {
            let next_index = current_index + 1;
            if next_index < requests.len() {
                RunnerAdvance::Next {
                    index: next_index,
                    iteration,
                }
            } else if iteration + 1 <= iterations {
                RunnerAdvance::Next {
                    index: 0,
                    iteration: iteration + 1,
                }
            } else {
                RunnerAdvance::Finished
            }
        }
    }
}

/// Whether a failed runner result should be retried (RUN-08). `attempt` is
/// 1-based; `retries` is the configured number of additional attempts.
pub fn runner_should_retry(result: &RunResult, attempt: u32, retries: u32) -> bool {
    !result.passed() && !result.skipped && retries > 0 && attempt <= retries
}

fn runner_script_error(result: &RunResult) -> bool {
    result
        .error
        .as_deref()
        .is_some_and(|e| e.starts_with("Pre-request 脚本执行失败"))
        || result
            .tests
            .iter()
            .any(|t| !t.passed && t.name == "Tests 脚本执行错误")
}

fn runner_body_from_request(request: &RequestData) -> Option<Body> {
    match request.body_mode.as_str() {
        "none" => None,
        "form_data" => {
            let fields: Vec<FormField> = request
                .form_fields
                .iter()
                .map(|f| FormField {
                    name: f.key.clone(),
                    value: f.value.clone(),
                    is_file: f.is_file,
                    enabled: f.enabled,
                })
                .collect();
            if fields
                .iter()
                .any(|f| f.enabled && !f.name.trim().is_empty())
            {
                Some(Body::FormData { fields })
            } else {
                None
            }
        }
        "urlencoded" => {
            let fields: Vec<FormField> = request
                .form_fields
                .iter()
                .map(|f| FormField {
                    name: f.key.clone(),
                    value: f.value.clone(),
                    is_file: false,
                    enabled: f.enabled,
                })
                .collect();
            if fields
                .iter()
                .any(|f| f.enabled && !f.name.trim().is_empty())
            {
                Some(Body::UrlEncoded { fields })
            } else {
                None
            }
        }
        "binary" => Some(Body::Binary {
            content_type: apilogue_core::guess_content_type(&request.binary_path).to_string(),
            path: request.binary_path.clone(),
        }),
        _ => {
            if request.body_text.trim().is_empty() {
                None
            } else {
                let content_type =
                    if serde_json::from_str::<serde_json::Value>(&request.body_text).is_ok() {
                        "application/json".to_string()
                    } else {
                        "text/plain; charset=utf-8".to_string()
                    };
                Some(Body::Raw {
                    content_type,
                    content: request.body_text.clone(),
                })
            }
        }
    }
}

fn apply_mutations_to_maps(
    mutations: &[apilogue_script::VariableMutation],
    vars: &mut BTreeMap<String, String>,
    script_vars: &mut apilogue_script::ScriptVariables,
) {
    for m in mutations {
        let key = m.key.trim().to_string();
        if key.is_empty() {
            continue;
        }
        match m.scope.as_str() {
            "environment" => match &m.value {
                Some(value) => {
                    script_vars.environment.insert(key.clone(), value.clone());
                    if !script_vars.local.contains_key(&key) {
                        vars.insert(key, value.clone());
                    }
                }
                None => {
                    script_vars.environment.remove(&key);
                    if script_vars.local.contains_key(&key) {
                        // Local scope still wins.
                    } else if let Some(value) = script_vars.collection.get(&key) {
                        vars.insert(key, value.clone());
                    } else if let Some(global) = script_vars.globals.get(&key) {
                        vars.insert(key, global.clone());
                    } else if let Some(data) = script_vars.iteration_data.get(&key) {
                        vars.insert(key, data.clone());
                    } else {
                        vars.remove(&key);
                    }
                }
            },
            "collection" => match &m.value {
                Some(value) => {
                    script_vars.collection.insert(key.clone(), value.clone());
                    if !script_vars.environment.contains_key(&key)
                        && !script_vars.local.contains_key(&key)
                    {
                        vars.insert(key, value.clone());
                    }
                }
                None => {
                    script_vars.collection.remove(&key);
                    if !script_vars.environment.contains_key(&key)
                        && !script_vars.local.contains_key(&key)
                    {
                        if let Some(global) = script_vars.globals.get(&key) {
                            vars.insert(key, global.clone());
                        } else if let Some(data) = script_vars.iteration_data.get(&key) {
                            vars.insert(key, data.clone());
                        } else {
                            vars.remove(&key);
                        }
                    }
                }
            },
            "globals" => match &m.value {
                Some(value) => {
                    script_vars.globals.insert(key.clone(), value.clone());
                    if !script_vars.environment.contains_key(&key)
                        && !script_vars.collection.contains_key(&key)
                        && !script_vars.local.contains_key(&key)
                    {
                        vars.insert(key, value.clone());
                    }
                }
                None => {
                    script_vars.globals.remove(&key);
                    if !script_vars.environment.contains_key(&key)
                        && !script_vars.collection.contains_key(&key)
                        && !script_vars.local.contains_key(&key)
                    {
                        vars.remove(&key);
                    }
                }
            },
            // RUN-15: `pm.variables.set` lives only in the local scope for the
            // current request / runner iteration and never pollutes persisted
            // environment / global / collection variables.
            "variables" => match &m.value {
                Some(value) => {
                    script_vars.local.insert(key.clone(), value.clone());
                    vars.insert(key, value.clone());
                }
                None => {
                    script_vars.local.remove(&key);
                    if let Some(fallback) = script_vars
                        .iteration_data
                        .get(&key)
                        .or_else(|| script_vars.environment.get(&key))
                        .or_else(|| script_vars.collection.get(&key))
                        .or_else(|| script_vars.globals.get(&key))
                        .cloned()
                    {
                        vars.insert(key, fallback);
                    } else {
                        vars.remove(&key);
                    }
                }
            },
            _ => {}
        }
    }
}

fn build_runner_report(
    collection_name: &str,
    environment: &str,
    iterations: usize,
    results: &[RunResult],
) -> String {
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed()).count();
    let skipped = results.iter().filter(|r| r.skipped).count();
    let tests_total: usize = results.iter().map(|r| r.tests.len()).sum();
    let tests_passed: usize = results
        .iter()
        .map(|r| r.tests.iter().filter(|t| t.passed && !t.skipped).count())
        .sum();
    let elapsed: Vec<u64> = results.iter().filter_map(|r| r.elapsed_ms).collect();
    let avg_elapsed = if elapsed.is_empty() {
        0
    } else {
        elapsed.iter().sum::<u64>() / elapsed.len() as u64
    };
    let format = time::macros::format_description!(
        "[year]-[month]-[day] [hour]:[minute]:[second] UTC"
    );
    let exported_at = time::OffsetDateTime::now_utc()
        .format(format)
        .unwrap_or_default();
    let result_values: Vec<serde_json::Value> = results
        .iter()
        .rev()
        .map(|r| {
            serde_json::json!({
                "iteration": r.iteration,
                "attempt": r.attempt,
                "request": r.request_name,
                "method": r.method,
                "url": r.url,
                "status": r.status,
                "status_text": r.status_text,
                "elapsed_ms": r.elapsed_ms,
                "passed": r.passed(),
                "skipped": r.skipped,
                "error": r.error,
                "assertions": r.tests.iter().map(|t| serde_json::json!({
                    "name": t.name,
                    "passed": t.passed,
                    "skipped": t.skipped,
                    "line": t.line,
                    "error": t.error,
                })).collect::<Vec<_>>(),
                "logs": r.logs.iter().map(|l| serde_json::json!({
                    "level": l.level,
                    "message": l.message,
                })).collect::<Vec<_>>(),
                "response": r.response.as_ref().map(|resp| serde_json::json!({
                    "status": resp.status,
                    "status_text": resp.status_text,
                    "headers": resp.headers,
                    "body": resp.body,
                    "body_truncated": resp.body_truncated,
                    "elapsed_ms": resp.elapsed_ms,
                })),
            })
        })
        .collect();
    let report = serde_json::json!({
        "app": "Apilogue",
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": exported_at,
        "collection": collection_name,
        "environment": environment,
        "iterations": iterations,
        "summary": {
            "total": total,
            "passed": passed,
            "skipped": skipped,
            "failed": total.saturating_sub(passed + skipped),
            "assertions_total": tests_total,
            "assertions_passed": tests_passed,
            "avg_elapsed_ms": avg_elapsed,
        },
        "results": result_values,
    });
    serde_json::to_string_pretty(&report).unwrap_or_default()
}

/// Build the raw HTTP header block shown in the response "原始" Headers view
/// (status line + headers in received order, CRLF terminated).
pub fn format_raw_headers(
    http_version: &str,
    status: u16,
    status_text: &str,
    headers: &[(String, String)],
) -> String {
    let mut out = String::new();
    let version = if http_version.trim().is_empty() {
        "HTTP/1.1"
    } else {
        http_version.trim()
    };
    out.push_str(version);
    out.push(' ');
    out.push_str(&status.to_string());
    if !status_text.trim().is_empty() {
        out.push(' ');
        out.push_str(status_text.trim());
    }
    out.push_str("\r\n");
    for (name, value) in headers {
        out.push_str(name);
        out.push_str(": ");
        out.push_str(value);
        out.push_str("\r\n");
    }
    out
}

fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let Some(semi) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        if semi > 12 {
            out.push('&');
            rest = &rest[pos + 1..];
            continue;
        }
        let entity = &after[1..semi];
        let decoded: Option<String> = match entity {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" | "#39" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ if entity.starts_with('#') => entity[1..]
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(|c| c.to_string()),
            _ => None,
        };
        if let Some(value) = decoded {
            out.push_str(&value);
            rest = &after[semi + 1..];
        } else {
            out.push('&');
            rest = &rest[pos + 1..];
        }
    }
    out.push_str(rest);
    out
}

fn append_preview_text(segment: &str, out: &mut String) {
    let decoded = decode_html_entities(segment);
    for ch in decoded.chars() {
        if ch.is_whitespace() {
            if !out.is_empty() && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        } else {
            out.push(ch);
        }
    }
}

/// Safe HTML preview text (RES-04): strips tags, skips `script` / `style`
/// contents entirely (never executed or rendered), decodes common entities and
/// keeps block-level line breaks.
pub fn html_preview_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        append_preview_text(&rest[..start], &mut out);
        let Some(end_rel) = rest[start..].find('>') else {
            append_preview_text(&rest[start..], &mut out);
            rest = "";
            break;
        };
        let tag = &rest[start + 1..start + end_rel];
        let lower = tag.trim_start().to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("");
        let after_open = &rest[start + end_rel + 1..];
        if !closing && (name == "script" || name == "style") {
            let lower_after = after_open.to_ascii_lowercase();
            let needle = format!("</{name}");
            if let Some(rel) = lower_after.find(&needle) {
                let close_part = &after_open[rel..];
                rest = match close_part.find('>') {
                    Some(gt) => &close_part[gt + 1..],
                    None => "",
                };
            } else {
                rest = "";
            }
            continue;
        }
        let block = matches!(
            name,
            "p" | "div"
                | "li"
                | "tr"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "ul"
                | "ol"
                | "table"
                | "pre"
                | "blockquote"
                | "section"
                | "article"
                | "header"
                | "footer"
        );
        if name == "br" || name == "hr" {
            out.push('\n');
        } else if !closing && name == "li" {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("• ");
        } else if !closing && matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        } else if !closing && (name == "td" || name == "th") {
            if !out.is_empty() && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        } else if closing && block {
            out.push('\n');
        }
        rest = after_open;
    }
    append_preview_text(rest, &mut out);
    out.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\r' | '\t' => out.push(ch),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

fn html_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn seconds_text(ms: u64) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

fn runner_failure_lines(result: &RunResult) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(err) = &result.error {
        lines.push(err.clone());
    }
    for test in &result.tests {
        if !test.passed {
            lines.push(format!(
                "断言失败「{}」：{}",
                test.name,
                test.error.clone().unwrap_or_else(|| "返回 false".into())
            ));
        }
    }
    if lines.is_empty() && !result.passed() {
        lines.push("请求未通过".into());
    }
    lines
}

/// JUnit XML report (RUN-09): one `<testcase>` per iteration request; failed
/// requests / assertions become `<failure>` elements with readable details.
fn build_runner_junit_report(
    collection_name: &str,
    environment: &str,
    iterations: usize,
    results: &[RunResult],
) -> String {
    let total = results.len();
    let skipped = results.iter().filter(|r| r.skipped).count();
    let failed = results.iter().filter(|r| !r.passed() && !r.skipped).count();
    let total_ms: u64 = results
        .iter()
        .filter_map(|r| r.elapsed_ms)
        .sum();
    let suite_name = if environment.trim().is_empty() {
        format!("{collection_name} · {iterations} 次迭代")
    } else {
        format!("{collection_name} · {environment} · {iterations} 次迭代")
    };
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites name=\"Apilogue Runner\" tests=\"{total}\" failures=\"{failed}\" errors=\"0\" time=\"{}\">\n",
        seconds_text(total_ms)
    ));
    out.push_str(&format!(
        "  <testsuite name=\"{}\" tests=\"{total}\" failures=\"{failed}\" skipped=\"{skipped}\" errors=\"0\" time=\"{}\" package=\"Apilogue\">\n",
        xml_escape(&suite_name),
        seconds_text(total_ms)
    ));
    for result in results.iter().rev() {
        let classname = format!("{collection_name}.{}", result.request_name);
        let name = if result.attempt > 1 {
            format!(
                "{} [迭代 {} · 尝试 {}]",
                result.request_name, result.iteration, result.attempt
            )
        } else {
            format!("{} [迭代 {}]", result.request_name, result.iteration)
        };
        let time = seconds_text(result.elapsed_ms.unwrap_or(0));
        let system_out = result.response.as_ref().map(|resp| {
            format!(
                "      <system-out>{}{}</system-out>\n",
                xml_escape(&resp.body),
                if resp.body_truncated {
                    "\n[响应体已截断至 8000 字符]"
                } else {
                    ""
                }
            )
        });
        if result.skipped {
            out.push_str(&format!(
                "    <testcase classname=\"{}\" name=\"{}\" time=\"{time}\">\n      <skipped message=\"pm.execution.skipRequest\"/>\n",
                xml_escape(&classname),
                xml_escape(&name)
            ));
            if let Some(block) = &system_out {
                out.push_str(block);
            }
            out.push_str("    </testcase>\n");
        } else if result.passed() {
            if let Some(block) = &system_out {
                out.push_str(&format!(
                    "    <testcase classname=\"{}\" name=\"{}\" time=\"{time}\">\n",
                    xml_escape(&classname),
                    xml_escape(&name)
                ));
                out.push_str(block);
                out.push_str("    </testcase>\n");
            } else {
                out.push_str(&format!(
                    "    <testcase classname=\"{}\" name=\"{}\" time=\"{time}\"/>\n",
                    xml_escape(&classname),
                    xml_escape(&name)
                ));
            }
        } else {
            let lines = runner_failure_lines(result);
            let message = lines
                .first()
                .map(|s| s.replace(['\n', '\r'], " "))
                .unwrap_or_default();
            let body = xml_escape(&lines.join("\n"));
            out.push_str(&format!(
                "    <testcase classname=\"{}\" name=\"{}\" time=\"{time}\">\n",
                xml_escape(&classname),
                xml_escape(&name)
            ));
            out.push_str(&format!(
                "      <failure message=\"{}\" type=\"AssertionError\">{body}</failure>\n",
                xml_escape(&message)
            ));
            if let Some(block) = &system_out {
                out.push_str(block);
            }
            out.push_str("    </testcase>\n");
        }
    }
    out.push_str("  </testsuite>\n</testsuites>\n");
    out
}

/// Self-contained HTML report (RUN-09) with summary cards and a chronological
/// result table; all user/response content is HTML-escaped.
fn build_runner_html_report(
    collection_name: &str,
    environment: &str,
    iterations: usize,
    results: &[RunResult],
) -> String {
    let total = results.len();
    let passed = results.iter().filter(|r| r.passed()).count();
    let skipped = results.iter().filter(|r| r.skipped).count();
    let failed = total.saturating_sub(passed + skipped);
    let tests_total: usize = results.iter().map(|r| r.tests.len()).sum();
    let tests_passed: usize = results
        .iter()
        .map(|r| r.tests.iter().filter(|t| t.passed && !t.skipped).count())
        .sum();
    let elapsed_sum: u64 = results.iter().filter_map(|r| r.elapsed_ms).sum();
    let elapsed_count = results.iter().filter(|r| r.elapsed_ms.is_some()).count();
    let avg_elapsed = if elapsed_count == 0 {
        0
    } else {
        elapsed_sum / elapsed_count as u64
    };
    let exported_at = now_display();
    let title = format!("集合运行报告 · {collection_name}");
    let mut html = String::new();
    html.push_str("<!doctype html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str(&format!("<title>{}</title>\n", html_escape(&title)));
    html.push_str(
        r#"<style>
:root { color-scheme: dark; }
* { box-sizing: border-box; }
body { margin: 0; padding: 32px; background: #0b1120; color: #e2e8f0; font-family: "Segoe UI", "Microsoft YaHei UI", system-ui, sans-serif; line-height: 1.5; }
main { max-width: 1180px; margin: 0 auto; }
h1 { margin: 0 0 6px; font-size: 24px; }
.meta { color: #94a3b8; font-size: 13px; margin-bottom: 22px; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px; margin-bottom: 22px; }
.card { background: #131c2e; border: 1px solid #243147; border-radius: 12px; padding: 14px 16px; }
.card .label { color: #94a3b8; font-size: 12px; }
.card .value { font-size: 24px; font-weight: 700; margin-top: 4px; }
.pass { color: #34d399; } .fail { color: #f87171; } .muted { color: #94a3b8; }
table { width: 100%; border-collapse: collapse; background: #131c2e; border: 1px solid #243147; border-radius: 12px; overflow: hidden; }
th, td { padding: 10px 12px; border-bottom: 1px solid #1f2a3d; text-align: left; font-size: 13px; vertical-align: top; }
th { color: #94a3b8; font-weight: 600; background: #162033; }
tr:last-child td { border-bottom: none; }
.method { font-family: Consolas, monospace; font-weight: 700; font-size: 12px; }
.url { font-family: Consolas, monospace; font-size: 12px; color: #cbd5e1; word-break: break-all; }
tr.fail-row td { background: rgba(248, 113, 113, 0.06); }
tr.skip-row td { background: rgba(148, 163, 184, 0.06); color: #94a3b8; }
tr.detail td { background: rgba(248, 113, 113, 0.04); padding-top: 0; }
pre.resp-body { color: #cbd5e1; background: rgba(148, 163, 184, 0.06); padding: 8px 10px; border-radius: 8px; }
.meta-line { color: #94a3b8; font-size: 12px; margin-bottom: 6px; }
pre { margin: 0; white-space: pre-wrap; word-break: break-word; color: #fca5a5; font-family: Consolas, monospace; font-size: 12px; }
footer { color: #64748b; font-size: 12px; margin-top: 18px; }
</style>
</head>
<body>
<main>
"#,
    );
    html.push_str(&format!(
        "<h1>{}</h1>\n<div class=\"meta\">集合：{} · 环境：{} · 迭代：{} · 导出时间：{} UTC</div>\n",
        html_escape(&title),
        html_escape(collection_name),
        html_escape(if environment.trim().is_empty() { "—" } else { environment }),
        iterations,
        html_escape(&exported_at)
    ));
    html.push_str("<section class=\"cards\">\n");
    let card = |label: &str, value: String, class_name: &str| -> String {
        format!(
            "<div class=\"card\"><div class=\"label\">{}</div><div class=\"value {}\">{}</div></div>\n",
            html_escape(label),
            class_name,
            html_escape(&value)
        )
    };
    html.push_str(&card("请求总数", total.to_string(), ""));
    html.push_str(&card("通过", passed.to_string(), "pass"));
    html.push_str(&card("失败", failed.to_string(), "fail"));
    if skipped > 0 {
        html.push_str(&card("跳过", skipped.to_string(), "muted"));
    }
    html.push_str(&card(
        "断言通过 / 总数",
        format!("{tests_passed}/{tests_total}"),
        "",
    ));
    html.push_str(&card("平均耗时", format!("{avg_elapsed} ms"), ""));
    html.push_str("</section>\n");
    html.push_str("<table>\n<thead><tr><th>#</th><th>迭代</th><th>请求</th><th>方法</th><th>URL</th><th>状态</th><th>耗时</th><th>断言</th><th>结果</th></tr></thead>\n<tbody>\n");
    for (idx, result) in results.iter().rev().enumerate() {
        let ok = result.passed();
        let skipped = result.skipped;
        let tests_passed = result.tests.iter().filter(|t| t.passed && !t.skipped).count();
        let status = match (result.status, result.status_text.as_str()) {
            (Some(code), text) if !text.is_empty() => format!("{code} {text}"),
            (Some(code), _) => code.to_string(),
            _ => "—".to_string(),
        };
        let elapsed = result
            .elapsed_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "—".to_string());
        let iteration_label = if result.attempt > 1 {
            format!("{} · 尝试 {}", result.iteration, result.attempt)
        } else {
            result.iteration.to_string()
        };
        let (row_class, verdict_class, verdict_text) = if skipped {
            ("skip-row", "muted", "跳过")
        } else if ok {
            ("pass-row", "pass", "通过")
        } else {
            ("fail-row", "fail", "失败")
        };
        html.push_str(&format!(
            "<tr class=\"{}\"><td>{}</td><td>{}</td><td><strong>{}</strong></td><td><span class=\"method\">{}</span></td><td class=\"url\">{}</td><td>{}</td><td>{}</td><td>{}/{}</td><td class=\"{}\">{}</td></tr>\n",
            row_class,
            idx + 1,
            iteration_label,
            html_escape(&result.request_name),
            html_escape(&result.method),
            html_escape(&result.url),
            html_escape(&status),
            elapsed,
            tests_passed,
            result.tests.len(),
            verdict_class,
            verdict_text
        ));
        if !ok && !skipped {
            let lines = runner_failure_lines(result);
            html.push_str(&format!(
                "<tr class=\"detail\"><td></td><td colspan=\"8\"><pre>{}</pre></td></tr>\n",
                html_escape(&lines.join("\n"))
            ));
        }
        if let Some(resp) = &result.response {
            let body_chars = resp.body.chars().count();
            let preview: String = resp.body.chars().take(4000).collect();
            let truncated = resp.body_truncated || body_chars > 4000;
            let label = format!(
                "已保存响应 · HTTP {} {} · {} 字符{}",
                resp.status,
                resp.status_text.trim(),
                body_chars,
                if resp.body_truncated {
                    "（保存时已截断至 8000 字符）"
                } else {
                    ""
                }
            );
            html.push_str(&format!(
                "<tr class=\"detail\"><td></td><td colspan=\"8\"><div class=\"meta-line\">{}</div><pre class=\"resp-body\">{}{}</pre></td></tr>\n",
                html_escape(&label),
                html_escape(&preview),
                if truncated { "\n…" } else { "" }
            ));
        }
    }
    html.push_str("</tbody>\n</table>\n<footer>由 Apilogue 集合运行器生成</footer>\n</main>\n</body>\n</html>\n");
    html
}

/// Maximum decoded response body characters stored in a snapshot (RES-16).
pub const SNAPSHOT_MAX_BODY_CHARS: usize = 120_000;

/// Build a saved request / response snapshot from the editor snapshot and the
/// current response (RES-16). Large response bodies are clipped to keep
/// `state.json` compact while preserving the full byte-size metadata.
pub fn make_response_snapshot(
    id: impl Into<String>,
    saved_at: impl Into<String>,
    request: RequestData,
    data: &apilogue_http::HttpResponseData,
) -> ResponseSnapshotData {
    let body_chars = data.body_text.chars().count();
    let body_clipped = body_chars > SNAPSHOT_MAX_BODY_CHARS;
    let body_text = if body_clipped {
        data.body_text
            .chars()
            .take(SNAPSHOT_MAX_BODY_CHARS)
            .collect()
    } else {
        data.body_text.clone()
    };
    ResponseSnapshotData {
        id: id.into(),
        name: request.name.clone(),
        saved_at: saved_at.into(),
        saved_at_ms: now_unix_ms() as u64,
        request,
        response: SnapshotResponseData {
            status: data.status,
            status_text: data.status_text.clone(),
            http_version: data.http_version.clone(),
            headers: data.headers.clone(),
            body_text,
            body_clipped,
            body_bytes_len: data.body_bytes_len,
            wire_bytes_len: data.wire_bytes_len,
            encodings: data.encodings.clone(),
            charset: data.charset.clone(),
            decode_error: data.decode_error,
            elapsed_ms: data.elapsed_ms.min(u64::MAX as u128) as u64,
        },
    }
}

/// Right-click field extraction menu for a Pretty JSON response line (RES-21).
#[derive(Clone, Debug, PartialEq)]
pub struct ResponseFieldMenu {
    pub x: f32,
    pub y: f32,
    pub path: String,
    pub value: String,
    pub fragment: String,
}

/// Which piece of a JSON field to copy from the extraction menu (RES-21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseFieldCopy {
    Path,
    Value,
    Fragment,
}

/// Which side of the response comparison is being picked (RES-20).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CompareSide {
    Left,
    Right,
}

/// One field-level difference between two comparison responses (RES-20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
}

/// A single field-level diff entry (RES-20).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffEntry {
    pub path: String,
    pub kind: DiffKind,
    pub left: Option<String>,
    pub right: Option<String>,
}

/// Result of comparing two response bodies (RES-20).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResponseDiff {
    pub entries: Vec<DiffEntry>,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    /// Set when bodies were compared as text lines (non-JSON) or clipped.
    pub note: Option<String>,
}

const MAX_DIFF_BODY_CHARS: usize = 200_000;
const MAX_DIFF_VALUE_CHARS: usize = 320;

fn clip_diff_input(text: &str) -> (String, bool) {
    if text.chars().count() <= MAX_DIFF_BODY_CHARS {
        (text.to_string(), false)
    } else {
        (
            text.chars().take(MAX_DIFF_BODY_CHARS).collect(),
            true,
        )
    }
}

fn truncate_diff_text(text: &str) -> String {
    if text.chars().count() > MAX_DIFF_VALUE_CHARS {
        let mut out: String = text.chars().take(MAX_DIFF_VALUE_CHARS).collect();
        out.push('…');
        out
    } else {
        text.to_string()
    }
}

fn format_diff_value(value: &serde_json::Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
    truncate_diff_text(&text)
}

pub fn json_path_child(base: &str, key: &str) -> String {
    let simple = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if simple {
        format!("{base}.{key}")
    } else {
        format!(
            "{base}[{}]",
            serde_json::to_string(key).unwrap_or_else(|_| format!("\"{key}\""))
        )
    }
}

fn diff_json_values(
    path: &str,
    left: &serde_json::Value,
    right: &serde_json::Value,
    entries: &mut Vec<DiffEntry>,
    depth: usize,
) {
    if left == right {
        return;
    }
    if depth > 64 {
        entries.push(DiffEntry {
            path: path.to_string(),
            kind: DiffKind::Changed,
            left: Some(format_diff_value(left)),
            right: Some(format_diff_value(right)),
        });
        return;
    }
    match (left, right) {
        (serde_json::Value::Object(l), serde_json::Value::Object(r)) => {
            let keys: BTreeSet<&String> = l.keys().chain(r.keys()).collect();
            for key in keys {
                let child = json_path_child(path, key);
                match (l.get(key), r.get(key)) {
                    (Some(lv), Some(rv)) => {
                        diff_json_values(&child, lv, rv, entries, depth + 1)
                    }
                    (Some(lv), None) => entries.push(DiffEntry {
                        path: child,
                        kind: DiffKind::Removed,
                        left: Some(format_diff_value(lv)),
                        right: None,
                    }),
                    (None, Some(rv)) => entries.push(DiffEntry {
                        path: child,
                        kind: DiffKind::Added,
                        left: None,
                        right: Some(format_diff_value(rv)),
                    }),
                    (None, None) => {}
                }
            }
        }
        (serde_json::Value::Array(l), serde_json::Value::Array(r)) => {
            for idx in 0..l.len().max(r.len()) {
                let child = format!("{path}[{idx}]");
                match (l.get(idx), r.get(idx)) {
                    (Some(lv), Some(rv)) => {
                        diff_json_values(&child, lv, rv, entries, depth + 1)
                    }
                    (Some(lv), None) => entries.push(DiffEntry {
                        path: child,
                        kind: DiffKind::Removed,
                        left: Some(format_diff_value(lv)),
                        right: None,
                    }),
                    (None, Some(rv)) => entries.push(DiffEntry {
                        path: child,
                        kind: DiffKind::Added,
                        left: None,
                        right: Some(format_diff_value(rv)),
                    }),
                    (None, None) => {}
                }
            }
        }
        _ => entries.push(DiffEntry {
            path: path.to_string(),
            kind: DiffKind::Changed,
            left: Some(format_diff_value(left)),
            right: Some(format_diff_value(right)),
        }),
    }
}

fn diff_text_lines(left: &str, right: &str) -> Vec<DiffEntry> {
    let left_lines: Vec<&str> = left.lines().take(300).collect();
    let right_lines: Vec<&str> = right.lines().take(300).collect();
    let n = left_lines.len();
    let m = right_lines.len();
    let mut dp = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if left_lines[i] == right_lines[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut entries = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if left_lines[i] == right_lines[j] {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            entries.push(DiffEntry {
                path: format!("第 {} 行（文本）", i + 1),
                kind: DiffKind::Removed,
                left: Some(truncate_diff_text(left_lines[i])),
                right: None,
            });
            i += 1;
        } else {
            entries.push(DiffEntry {
                path: format!("第 {} 行（文本）", j + 1),
                kind: DiffKind::Added,
                left: None,
                right: Some(truncate_diff_text(right_lines[j])),
            });
            j += 1;
        }
    }
    while i < n {
        entries.push(DiffEntry {
            path: format!("第 {} 行（文本）", i + 1),
            kind: DiffKind::Removed,
            left: Some(truncate_diff_text(left_lines[i])),
            right: None,
        });
        i += 1;
    }
    while j < m {
        entries.push(DiffEntry {
            path: format!("第 {} 行（文本）", j + 1),
            kind: DiffKind::Added,
            left: None,
            right: Some(truncate_diff_text(right_lines[j])),
        });
        j += 1;
    }
    entries
}

/// Compare two response bodies field-by-field (JSON), falling back to a text
/// line diff when either body is not valid JSON (RES-20).
pub fn diff_response_bodies(left_body: &str, right_body: &str) -> ResponseDiff {
    let (left, left_clipped) = clip_diff_input(left_body);
    let (right, right_clipped) = clip_diff_input(right_body);
    let mut diff = ResponseDiff::default();
    match (
        serde_json::from_str::<serde_json::Value>(&left),
        serde_json::from_str::<serde_json::Value>(&right),
    ) {
        (Ok(lv), Ok(rv)) => {
            diff_json_values("$", &lv, &rv, &mut diff.entries, 0);
            if left_clipped || right_clipped {
                diff.note = Some(format!(
                    "响应体超过 {MAX_DIFF_BODY_CHARS} 字符，仅对比前 {MAX_DIFF_BODY_CHARS} 字符"
                ));
            }
        }
        _ => {
            diff.entries = diff_text_lines(&left, &right);
            diff.note = Some("响应体不是合法 JSON，已按文本行对比（最多 300 行）".to_string());
        }
    }
    for entry in &diff.entries {
        match entry.kind {
            DiffKind::Added => diff.added += 1,
            DiffKind::Removed => diff.removed += 1,
            DiffKind::Changed => diff.changed += 1,
        }
    }
    diff
}

/// Category of a global find & replace match (COL-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindCategory {
    Name,
    Url,
    Headers,
    Body,
    Script,
    Variable,
}

impl FindCategory {
    pub fn label(self) -> &'static str {
        match self {
            FindCategory::Name => "名称",
            FindCategory::Url => "URL",
            FindCategory::Headers => "Headers",
            FindCategory::Body => "Body",
            FindCategory::Script => "脚本",
            FindCategory::Variable => "变量",
        }
    }
}

/// One preview match for global find & replace (COL-14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FindMatch {
    pub category: FindCategory,
    pub field_label: String,
    pub location: String,
    pub snippet_before: String,
    pub matched_text: String,
    pub snippet_after: String,
}

fn compile_find_regex(
    query: &str,
    case_sensitive: bool,
    regex_mode: bool,
) -> Result<regex::Regex, String> {
    let pattern = if regex_mode {
        query.to_string()
    } else {
        regex::escape(query)
    };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|err| format!("正则表达式无效：{err}"))
}

fn find_snippet_around(text: &str, start: usize, end: usize) -> (String, String) {
    let before_all = &text[..start];
    let after_all = &text[end..];
    let mut before: String = before_all
        .chars()
        .rev()
        .take(28)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    before = before.replace('\n', " ").replace('\r', " ").replace('\t', " ");
    if before_all.chars().count() > 28 {
        before.insert(0, '…');
    }
    let after_total = after_all.chars().count();
    let mut after: String = after_all.chars().take(48).collect();
    after = after.replace('\n', " ").replace('\r', " ").replace('\t', " ");
    if after_total > 48 {
        after.push('…');
    }
    (before, after)
}

fn push_find_matches(
    out: &mut Vec<FindMatch>,
    re: &regex::Regex,
    text: &str,
    category: FindCategory,
    field_label: &str,
    location: &str,
) {
    for m in re.find_iter(text) {
        if m.as_str().is_empty() {
            continue;
        }
        let (before, after) = find_snippet_around(text, m.start(), m.end());
        out.push(FindMatch {
            category,
            field_label: field_label.to_string(),
            location: location.to_string(),
            snippet_before: before,
            matched_text: m.as_str().to_string(),
            snippet_after: after,
        });
    }
}

/// Preview all matches for a cross-collection find & replace query (COL-14):
/// collection / folder / request names, URL, Headers, Body, scripts, collection
/// variables, environment variables and globals. Invalid regular expressions
/// return an error message instead of matches.
pub fn find_replace_matches_checked(
    collections: &[CollectionData],
    environments: &[EnvironmentData],
    globals: &[VariableData],
    query: &str,
    case_sensitive: bool,
    regex_mode: bool,
) -> Result<Vec<FindMatch>, String> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let re = compile_find_regex(query, case_sensitive, regex_mode)?;
    let mut out = Vec::new();
    for col in collections {
        push_find_matches(
            &mut out,
            &re,
            &col.name,
            FindCategory::Name,
            "集合名称",
            &col.name,
        );
        for folder in &col.folders {
            let names = folder_path_names(&col.folders, Some(&folder.id));
            let location = if names.is_empty() {
                col.name.clone()
            } else {
                format!("{} / {}", col.name, names.join(" / "))
            };
            push_find_matches(
                &mut out,
                &re,
                &folder.name,
                FindCategory::Name,
                "文件夹名称",
                &location,
            );
        }
        for req in &col.requests {
            let fnames = folder_path_names(&col.folders, req.folder_id.as_deref());
            let location = if fnames.is_empty() {
                format!("{} / {}", col.name, req.name)
            } else {
                format!("{} / {} / {}", col.name, fnames.join(" / "), req.name)
            };
            for (text, category, label) in [
                (req.name.as_str(), FindCategory::Name, "请求名称"),
                (req.url.as_str(), FindCategory::Url, "URL"),
                (req.headers_text.as_str(), FindCategory::Headers, "Headers"),
                (req.body_text.as_str(), FindCategory::Body, "请求体"),
                (
                    req.pre_request_script.as_str(),
                    FindCategory::Script,
                    "Pre-request 脚本",
                ),
                (
                    req.test_script.as_str(),
                    FindCategory::Script,
                    "Tests 脚本",
                ),
            ] {
                push_find_matches(&mut out, &re, text, category, label, &location);
            }
        }
        for var in &col.variables {
            let location = format!("{} / 集合变量 {}", col.name, var.key);
            push_find_matches(
                &mut out,
                &re,
                &var.key,
                FindCategory::Variable,
                "集合变量名",
                &location,
            );
            if !var.secret {
                push_find_matches(
                    &mut out,
                    &re,
                    &var.value,
                    FindCategory::Variable,
                    "集合变量值",
                    &location,
                );
            }
        }
    }
    for env in environments {
        for var in &env.variables {
            let location = format!("环境 {} / {}", env.name, var.key);
            push_find_matches(
                &mut out,
                &re,
                &var.key,
                FindCategory::Variable,
                "环境变量名",
                &location,
            );
            if !var.secret {
                push_find_matches(
                    &mut out,
                    &re,
                    &var.value,
                    FindCategory::Variable,
                    "环境变量值",
                    &location,
                );
            }
        }
    }
    for var in globals {
        let location = format!("全局变量 / {}", var.key);
        push_find_matches(
            &mut out,
            &re,
            &var.key,
            FindCategory::Variable,
            "全局变量名",
            &location,
        );
        if !var.secret {
            push_find_matches(
                &mut out,
                &re,
                &var.value,
                FindCategory::Variable,
                "全局变量值",
                &location,
            );
        }
    }
    Ok(out)
}

/// Literal-preview wrapper kept for tests that do not use regex mode.
#[cfg(test)]
pub fn find_replace_matches(
    collections: &[CollectionData],
    environments: &[EnvironmentData],
    globals: &[VariableData],
    query: &str,
    case_sensitive: bool,
) -> Vec<FindMatch> {
    find_replace_matches_checked(
        collections,
        environments,
        globals,
        query,
        case_sensitive,
        false,
    )
    .unwrap_or_default()
}

fn replace_all_literal(text: &mut String, re: &regex::Regex, replacement: &str) -> usize {
    let ranges: Vec<(usize, usize)> = re.find_iter(text).map(|m| (m.start(), m.end())).collect();
    if ranges.is_empty() {
        return 0;
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for (start, end) in &ranges {
        if *start < last {
            continue;
        }
        out.push_str(&text[last..*start]);
        out.push_str(replacement);
        last = *end;
    }
    out.push_str(&text[last..]);
    *text = out;
    ranges.len()
}

fn replace_all_regex(text: &mut String, re: &regex::Regex, replacement: &str) -> usize {
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut count = 0usize;
    for caps in re.captures_iter(text) {
        let Some(m) = caps.get(0) else {
            continue;
        };
        if m.start() == m.end() {
            continue;
        }
        if m.start() < last {
            continue;
        }
        out.push_str(&text[last..m.start()]);
        caps.expand(replacement, &mut out);
        last = m.end();
        count += 1;
    }
    if count == 0 {
        return 0;
    }
    out.push_str(&text[last..]);
    *text = out;
    count
}

fn replace_field(
    text: &mut String,
    re: &regex::Regex,
    replacement: &str,
    regex_mode: bool,
) -> usize {
    if regex_mode {
        replace_all_regex(text, re, replacement)
    } else {
        replace_all_literal(text, re, replacement)
    }
}

/// Apply a cross-collection find & replace across all covered fields (COL-14).
/// Literal mode inserts replacement text verbatim; regex mode expands `$1` /
/// `${name}` / `$$` capture references. Secret variable values are untouched.
pub fn apply_find_replace_checked(
    collections: &mut [CollectionData],
    environments: &mut [EnvironmentData],
    globals: &mut [VariableData],
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    regex_mode: bool,
) -> Result<usize, String> {
    if query.is_empty() {
        return Ok(0);
    }
    let re = compile_find_regex(query, case_sensitive, regex_mode)?;
    let mut total = 0usize;
    for col in collections.iter_mut() {
        total += replace_field(&mut col.name, &re, replacement, regex_mode);
        for folder in &mut col.folders {
            total += replace_field(&mut folder.name, &re, replacement, regex_mode);
        }
        for req in &mut col.requests {
            total += replace_field(&mut req.name, &re, replacement, regex_mode);
            total += replace_field(&mut req.url, &re, replacement, regex_mode);
            total += replace_field(&mut req.headers_text, &re, replacement, regex_mode);
            total += replace_field(&mut req.body_text, &re, replacement, regex_mode);
            total += replace_field(&mut req.pre_request_script, &re, replacement, regex_mode);
            total += replace_field(&mut req.test_script, &re, replacement, regex_mode);
        }
        for var in &mut col.variables {
            total += replace_field(&mut var.key, &re, replacement, regex_mode);
            if !var.secret {
                total += replace_field(&mut var.value, &re, replacement, regex_mode);
            }
        }
    }
    for env in environments.iter_mut() {
        for var in &mut env.variables {
            total += replace_field(&mut var.key, &re, replacement, regex_mode);
            if !var.secret {
                total += replace_field(&mut var.value, &re, replacement, regex_mode);
            }
        }
    }
    for var in globals.iter_mut() {
        total += replace_field(&mut var.key, &re, replacement, regex_mode);
        if !var.secret {
            total += replace_field(&mut var.value, &re, replacement, regex_mode);
        }
    }
    Ok(total)
}

/// Literal-mode wrapper kept for tests.
#[cfg(test)]
pub fn apply_find_replace(
    collections: &mut [CollectionData],
    environments: &mut [EnvironmentData],
    globals: &mut [VariableData],
    query: &str,
    replacement: &str,
    case_sensitive: bool,
) -> usize {
    apply_find_replace_checked(
        collections,
        environments,
        globals,
        query,
        replacement,
        case_sensitive,
        false,
    )
    .unwrap_or(0)
}

/// Manual response decoding choices (RES-18). `"auto"` follows Content-Type.
pub const RESPONSE_CHARSET_OPTIONS: [(&str, &str); 7] = [
    ("auto", "自动（Content-Type / BOM / UTF-8）"),
    ("utf-8", "UTF-8"),
    ("gbk", "GBK / GB2312"),
    ("gb18030", "GB18030"),
    ("big5", "Big5"),
    ("shift_jis", "Shift_JIS"),
    ("windows-1252", "Latin-1 / Windows-1252"),
];

/// Short display label for a charset override key (RES-18).
pub fn charset_key_label(key: &str) -> &'static str {
    match key {
        "utf-8" => "UTF-8",
        "gbk" => "GBK",
        "gb18030" => "GB18030",
        "big5" => "Big5",
        "shift_jis" => "Shift_JIS",
        "windows-1252" => "Latin-1",
        _ => "自动",
    }
}

/// Next selected index in the global search results, wrapping at both ends (COL-09).
pub fn move_selection_index(current: usize, total: usize, delta: isize) -> usize {
    if total == 0 {
        return 0;
    }
    let cur = (current % total) as isize;
    (cur + delta).rem_euclid(total as isize) as usize
}

/// Search requests (name / method / URL / collection / folder path), environments,
/// environment/global variable names and built-in commands. Matching is
/// case-insensitive; every whitespace-separated term must appear.
pub fn search_workspace(
    collections: &[CollectionData],
    environments: &[EnvironmentData],
    globals: &[VariableData],
    query: &str,
) -> Vec<SearchHit> {
    let q = query.trim().to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();
    let all_terms = |hay: &str| terms.iter().all(|t| hay.contains(t));
    let mut hits: Vec<SearchHit> = Vec::new();

    let commands: [(&str, &str, SearchAction); 10] = [
        (
            "新建集合",
            "new collection add 集合 新建",
            SearchAction::NewCollection,
        ),
        (
            "导入 cURL",
            "curl import 导入 粘贴",
            SearchAction::OpenCurlImport,
        ),
        (
            "打开集合运行器",
            "runner run 集合运行器 运行 批量",
            SearchAction::OpenRunner,
        ),
        (
            "打开导入与迁移",
            "import export postman bundle 导入 导出 迁移 数据包",
            SearchAction::OpenImport,
        ),
        (
            "打开环境与变量",
            "environment env variables 环境 变量",
            SearchAction::OpenEnvironmentPage,
        ),
        (
            "编辑全局变量",
            "globals global 全局变量 全局",
            SearchAction::OpenGlobals,
        ),
        (
            "打开 WebDAV 同步",
            "webdav sync dav 同步 网盘",
            SearchAction::OpenWebdav,
        ),
        (
            "切换深色 / 浅色主题",
            "theme dark light 主题 深色 浅色 外观",
            SearchAction::ToggleTheme,
        ),
        (
            "跨集合查找与替换",
            "find replace 查找 替换 跨集合 全局 搜索",
            SearchAction::FindReplace,
        ),
        (
            "打开导入历史",
            "history 历史",
            SearchAction::OpenImport,
        ),
    ];
    for (title, keywords, action) in commands {
        let hay = format!("{title} {keywords}").to_lowercase();
        if !q.is_empty() && !all_terms(&hay) {
            continue;
        }
        let score = if q.is_empty() {
            100
        } else if title.to_lowercase().starts_with(&q) {
            108
        } else if title.to_lowercase().contains(&q) {
            96
        } else {
            58
        };
        hits.push(SearchHit {
            kind: SearchKind::Command,
            title: title.to_string(),
            subtitle: "命令".into(),
            method: None,
            action,
            score,
        });
    }

    if !q.is_empty() {
        for collection in collections {
            for req in &collection.requests {
                let folder_path = folder_path_names(&collection.folders, req.folder_id.as_deref());
                let folder_text = folder_path.join(" / ");
                let hay = format!(
                    "{} {} {} {} {}",
                    req.name, req.method, req.url, collection.name, folder_text
                )
                .to_lowercase();
                if !all_terms(&hay) {
                    continue;
                }
                let name_l = req.name.to_lowercase();
                let score = if name_l == q {
                    150
                } else if name_l.starts_with(&q) {
                    130
                } else if name_l.contains(&q) {
                    115
                } else if req.url.to_lowercase().contains(&q) {
                    92
                } else if folder_text.to_lowercase().contains(&q) {
                    80
                } else if collection.name.to_lowercase().contains(&q) {
                    72
                } else {
                    64
                };
                let location = if folder_text.is_empty() {
                    collection.name.clone()
                } else {
                    format!("{} / {}", collection.name, folder_text)
                };
                hits.push(SearchHit {
                    kind: SearchKind::Request,
                    title: req.name.clone(),
                    subtitle: format!("{location} · {}", req.url),
                    method: Some(req.method.clone()),
                    action: SearchAction::OpenRequest(req.id.clone()),
                    score,
                });
            }
        }

        for env in environments {
            let name_l = env.name.to_lowercase();
            if all_terms(&name_l) {
                let score = if name_l == q {
                    140
                } else if name_l.starts_with(&q) {
                    118
                } else {
                    98
                };
                hits.push(SearchHit {
                    kind: SearchKind::Environment,
                    title: env.name.clone(),
                    subtitle: format!("环境 · {} 个变量", env.variables.len()),
                    method: None,
                    action: SearchAction::OpenEnvironment(env.id.clone()),
                    score,
                });
            }
            for var in &env.variables {
                let key = var.key.trim();
                if key.is_empty() {
                    continue;
                }
                let hay = format!("{} {}", key, var.description).to_lowercase();
                if !all_terms(&hay) {
                    continue;
                }
                let key_l = key.to_lowercase();
                let score = if key_l == q {
                    126
                } else if key_l.starts_with(&q) {
                    106
                } else {
                    82
                };
                hits.push(SearchHit {
                    kind: SearchKind::Variable,
                    title: format!("{} · {}", env.name, key),
                    subtitle: format!(
                        "环境变量 · {}{}",
                        if var.secret { "Secret" } else { "默认" },
                        if var.enabled { "" } else { " · 已禁用" }
                    ),
                    method: None,
                    action: SearchAction::OpenEnvironment(env.id.clone()),
                    score,
                });
            }
        }

        for var in globals {
            let key = var.key.trim();
            if key.is_empty() {
                continue;
            }
            let hay = format!("{} {}", key, var.description).to_lowercase();
            if !all_terms(&hay) {
                continue;
            }
            let key_l = key.to_lowercase();
            let score = if key_l == q {
                128
            } else if key_l.starts_with(&q) {
                108
            } else {
                84
            };
            hits.push(SearchHit {
                kind: SearchKind::Variable,
                title: format!("全局变量 · {key}"),
                subtitle: format!(
                    "全局作用域{}{}",
                    if var.secret { " · Secret" } else { "" },
                    if var.enabled { "" } else { " · 已禁用" }
                ),
                method: None,
                action: SearchAction::OpenGlobals,
                score,
            });
        }
    }

    hits.sort_by(|a, b| b.score.cmp(&a.score));
    hits.truncate(50);
    hits
}

/// Whether a request matches the sidebar quick filter (name / method / URL).
pub fn request_matches_filter(req: &RequestData, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    req.name.to_lowercase().contains(&q)
        || req.method.to_lowercase().contains(&q)
        || req.url.to_lowercase().contains(&q)
}

fn folder_matches_filter_depth(
    collection: &CollectionData,
    folder: &FolderData,
    q: &str,
    depth: usize,
) -> bool {
    if depth > 32 {
        return false;
    }
    if folder.name.to_lowercase().contains(q) {
        return true;
    }
    if collection
        .requests
        .iter()
        .any(|r| r.folder_id.as_deref() == Some(folder.id.as_str()) && request_matches_filter(r, q))
    {
        return true;
    }
    collection
        .folders
        .iter()
        .filter(|child| child.parent_id.as_deref() == Some(folder.id.as_str()))
        .any(|child| folder_matches_filter_depth(collection, child, q, depth + 1))
}

/// Whether a folder or any of its descendants matches the quick filter.
pub fn folder_matches_filter(collection: &CollectionData, folder: &FolderData, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || folder_matches_filter_depth(collection, folder, &q, 0)
}

/// Whether a collection name or any of its folders / requests matches.
pub fn collection_matches_filter(collection: &CollectionData, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() || collection.name.to_lowercase().contains(&q) {
        return true;
    }
    collection
        .folders
        .iter()
        .any(|f| folder_matches_filter_depth(collection, f, &q, 0))
        || collection.requests.iter().any(|r| request_matches_filter(r, &q))
}

/// Stable index order with favorite items first (COL-03 收藏置顶). Items
/// within the favorite and non-favorite groups keep their original order.
pub fn favorite_first_order<T>(items: &[T], is_favorite: impl Fn(&T) -> bool) -> Vec<usize> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by_key(|&i| !is_favorite(&items[i]));
    order
}

/// Apply an auto-saved draft to its request in `collections` (COL-08).
/// Keeps the saved request's id/name/folder (structural fields) and returns
/// whether the draft actually differs from the saved request.
fn restore_draft(collections: &mut [CollectionData], draft: &RequestDraftData) -> bool {
    for col in collections.iter_mut() {
        if let Some(req) = col
            .requests
            .iter_mut()
            .find(|r| r.id == draft.request_id)
        {
            let mut next = draft.request.clone();
            next.id = req.id.clone();
            next.name = req.name.clone();
            next.folder_id = req.folder_id.clone();
            if *req != next {
                *req = next;
                return true;
            }
            return false;
        }
    }
    false
}

/// Result of restoring one recycle-bin entry (COL-12).
#[derive(Debug)]
struct TrashRestore {
    message: String,
    collection_id: Option<String>,
    expand_folders: Vec<String>,
}

/// `folder_id` plus all its ancestors (cycle-safe, at most 32 levels).
fn folder_ancestors_with_self(folders: &[FolderData], folder_id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = Some(folder_id.to_string());
    while let Some(id) = current {
        if out.contains(&id) || out.len() >= 32 {
            break;
        }
        let Some(folder) = folders.iter().find(|f| f.id == id) else {
            break;
        };
        out.push(id);
        current = folder.parent_id.clone();
    }
    out
}

/// Restore a trashed request into its original collection (COL-12).
fn restore_trashed_request_into(
    collections: &mut [CollectionData],
    entry: &TrashEntry,
) -> Result<TrashRestore, String> {
    let Some(mut req) = entry.requests.first().cloned() else {
        return Err("回收站条目缺少请求数据".into());
    };
    let Some(collection) = collections
        .iter_mut()
        .find(|c| c.id == entry.collection_id)
    else {
        return Err(format!(
            "无法恢复请求「{}」：所属集合已不存在",
            entry.name
        ));
    };
    if collection.requests.iter().any(|r| r.id == req.id) {
        return Err(format!("无法恢复请求「{}」：同 ID 请求已存在", entry.name));
    }
    let kept_folder = req
        .folder_id
        .clone()
        .filter(|fid| collection.folders.iter().any(|f| &f.id == fid));
    let moved_to_root = req.folder_id.is_some() && kept_folder.is_none();
    req.folder_id = kept_folder.clone();
    collection.requests.push(req);

    let collection_id = collection.id.clone();
    let mut path = collection.name.clone();
    let mut expand_folders = Vec::new();
    if let Some(fid) = kept_folder.as_deref() {
        let names = folder_path_names(&collection.folders, Some(fid));
        if !names.is_empty() {
            path.push_str(" / ");
            path.push_str(&names.join(" / "));
        }
        expand_folders = folder_ancestors_with_self(&collection.folders, fid);
    }
    let suffix = if moved_to_root {
        "（原文件夹已不存在，已恢复到集合根目录）"
    } else {
        ""
    };
    Ok(TrashRestore {
        message: format!("已恢复请求「{}」到 {}{}", entry.name, path, suffix),
        collection_id: Some(collection_id),
        expand_folders,
    })
}

/// Restore a trashed folder subtree (folders + requests) (COL-12).
fn restore_trashed_folder_into(
    collections: &mut [CollectionData],
    entry: &TrashEntry,
) -> Result<TrashRestore, String> {
    let Some(root) = entry.folders.first().cloned() else {
        return Err("回收站条目缺少文件夹数据".into());
    };
    let Some(collection) = collections
        .iter_mut()
        .find(|c| c.id == entry.collection_id)
    else {
        return Err(format!(
            "无法恢复文件夹「{}」：所属集合已不存在",
            entry.name
        ));
    };
    if entry
        .folders
        .iter()
        .any(|f| collection.folders.iter().any(|x| x.id == f.id))
    {
        return Err(format!(
            "无法恢复文件夹「{}」：同 ID 文件夹已存在",
            entry.name
        ));
    }
    // The parent folder may have been deleted afterwards → fall back to collection root.
    let parent_ok = root
        .parent_id
        .as_ref()
        .is_some_and(|pid| collection.folders.iter().any(|f| &f.id == pid));
    let parent_reset = root.parent_id.is_some() && !parent_ok;
    let origin_path = if parent_ok {
        let names = folder_path_names(&collection.folders, root.parent_id.as_deref());
        if names.is_empty() {
            collection.name.clone()
        } else {
            format!("{} / {}", collection.name, names.join(" / "))
        }
    } else {
        collection.name.clone()
    };
    for (i, folder) in entry.folders.iter().enumerate() {
        let mut folder = folder.clone();
        if i == 0 && parent_reset {
            folder.parent_id = None;
        }
        collection.folders.push(folder);
    }
    let restored_folders = entry.folders.len();
    let existing_request_ids: Vec<String> =
        collection.requests.iter().map(|r| r.id.clone()).collect();
    let folder_ids: Vec<String> = collection.folders.iter().map(|f| f.id.clone()).collect();
    let mut restored_requests = 0usize;
    for req in &entry.requests {
        if existing_request_ids.contains(&req.id) {
            continue;
        }
        let mut req = req.clone();
        if req
            .folder_id
            .as_deref()
            .is_some_and(|fid| !folder_ids.iter().any(|id| id == fid))
        {
            req.folder_id = None;
        }
        collection.requests.push(req);
        restored_requests += 1;
    }

    let collection_id = collection.id.clone();
    let mut expand_folders: Vec<String> = entry.folders.iter().map(|f| f.id.clone()).collect();
    let root_parent = collection
        .folders
        .iter()
        .find(|f| f.id == root.id)
        .and_then(|f| f.parent_id.clone());
    if let Some(pid) = &root_parent {
        expand_folders.extend(folder_ancestors_with_self(&collection.folders, pid));
    }
    let suffix = if parent_reset {
        "（原父文件夹已不存在，已恢复到集合根目录）"
    } else {
        ""
    };
    Ok(TrashRestore {
        message: format!(
            "已恢复文件夹「{}」到 {}（{} 个文件夹、{} 个请求）{}",
            entry.name, origin_path, restored_folders, restored_requests, suffix
        ),
        collection_id: Some(collection_id),
        expand_folders,
    })
}

/// Restore a trashed collection snapshot (COL-12).
fn restore_trashed_collection_into(
    collections: &mut Vec<CollectionData>,
    entry: &TrashEntry,
) -> Result<TrashRestore, String> {
    let Some(mut collection) = entry.collection.clone() else {
        return Err("回收站条目缺少集合数据".into());
    };
    let original_name = collection.name.clone();
    let requests = collection.requests.len();
    let folders = collection.folders.len();
    let mut renamed = false;
    if collections.iter().any(|c| c.id == collection.id) {
        collection.id = new_id("col");
        renamed = true;
    }
    let id = collection.id.clone();
    collections.push(collection);
    let suffix = if renamed {
        "（原集合 ID 已被占用，已生成新 ID）"
    } else {
        ""
    };
    Ok(TrashRestore {
        message: format!(
            "已恢复集合「{}」（{} 个请求、{} 个文件夹）{}",
            original_name, requests, folders, suffix
        ),
        collection_id: Some(id),
        expand_folders: Vec::new(),
    })
}

/// Dispatch restore by recycle-bin entry kind (COL-12).
fn restore_trashed_entry_into(
    collections: &mut Vec<CollectionData>,
    entry: &TrashEntry,
) -> Result<TrashRestore, String> {
    match entry.kind {
        TrashKind::Request => restore_trashed_request_into(collections, entry),
        TrashKind::Folder => restore_trashed_folder_into(collections, entry),
        TrashKind::Collection => restore_trashed_collection_into(collections, entry),
    }
}

/// Clamp the sidebar width to the supported layout range (COL-11: 260–420 px).
pub fn normalized_sidebar_width(width: u32) -> u32 {
    width.clamp(260, 420)
}

/// Clamp persisted response viewer settings to supported values (RES-17 / UX-02).
fn normalized_response_view(mut view: ResponseViewData) -> ResponseViewData {
    if !(10..=18).contains(&view.font_size) {
        view.font_size = 12;
    }
    view.indent_width = if view.indent_width >= 4 { 4 } else { 2 };
    view.vertical_split = view.vertical_split.clamp(220, 640);
    view.horizontal_split = view.horizontal_split.clamp(360, 600);
    view
}

/// Compile a response search query (RES-19). Plain queries are regex-escaped;
/// regex mode passes the pattern through. Empty queries return `Ok(None)`.
pub fn build_response_search(
    query: &str,
    case_sensitive: bool,
    regex_mode: bool,
) -> Result<Option<regex::Regex>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let pattern = if regex_mode {
        trimmed.to_string()
    } else {
        regex::escape(trimmed)
    };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map(Some)
        .map_err(|err| err.to_string())
}

/// All non-overlapping, non-empty match byte ranges of `re` inside `line`.
pub fn response_match_ranges(re: &regex::Regex, line: &str) -> Vec<(usize, usize)> {
    re.find_iter(line)
        .filter(|m| !m.as_str().is_empty())
        .map(|m| (m.start(), m.end()))
        .collect()
}

/// Per-line match ranges and total match count for response search (RES-19).
pub fn response_search_analysis(
    query: &str,
    lines: &[String],
    case_sensitive: bool,
    regex_mode: bool,
) -> Result<Option<(Vec<Vec<(usize, usize)>>, usize)>, String> {
    let Some(re) = build_response_search(query, case_sensitive, regex_mode)? else {
        return Ok(None);
    };
    let ranges: Vec<Vec<(usize, usize)>> = lines
        .iter()
        .map(|line| response_match_ranges(&re, line))
        .collect();
    let total = ranges.iter().map(|r| r.len()).sum();
    Ok(Some((ranges, total)))
}

/// Wrap-around navigation between response search matches (RES-19).
pub fn next_response_match(current: usize, total: usize, forward: bool) -> usize {
    if total == 0 {
        return 0;
    }
    let cur = current % total;
    if forward {
        (cur + 1) % total
    } else {
        (cur + total - 1) % total
    }
}

/// Map a global match index to `(line_index, match_index_within_line)`.
pub fn locate_response_match(
    ranges: &[Vec<(usize, usize)>],
    target: usize,
) -> Option<(usize, usize)> {
    let mut seen = 0usize;
    for (line_idx, line_ranges) in ranges.iter().enumerate() {
        if target < seen + line_ranges.len() {
            return Some((line_idx, target - seen));
        }
        seen += line_ranges.len();
    }
    None
}

/// Format bytes as a classic `offset  hex bytes  |ascii|` dump, showing at
/// most `max_bytes` bytes and appending a truncation note when clipped (RES-12).
pub fn hex_dump(bytes: &[u8], max_bytes: usize) -> String {
    let shown = bytes.len().min(max_bytes);
    let mut out = String::new();
    let mut offset = 0usize;
    while offset < shown {
        let end = (offset + 16).min(shown);
        let chunk = &bytes[offset..end];
        let mut hex = String::new();
        for i in 0..16 {
            if i < chunk.len() {
                hex.push_str(&format!("{:02x}", chunk[i]));
            } else {
                hex.push_str("  ");
            }
            hex.push(' ');
            if i == 7 {
                hex.push(' ');
            }
        }
        let ascii: String = chunk
            .iter()
            .map(|&b| {
                if (0x20..=0x7e).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            })
            .collect();
        out.push_str(&format!("{offset:08x}  {hex} |{ascii}|\n"));
        offset += 16;
    }
    if bytes.len() > shown {
        out.push_str(&format!(
            "… 已截断：仅显示前 {shown} / {} 字节\n",
            bytes.len()
        ));
    }
    out
}

/// Folder ancestry for `folder_id` from outermost to innermost (cycle-safe:
/// stops after 32 levels or when a parent is missing).
fn folder_chain_for<'a>(
    collection: &'a CollectionData,
    folder_id: Option<&str>,
) -> Vec<&'a FolderData> {
    let mut chain: Vec<&'a FolderData> = Vec::new();
    let mut current = folder_id;
    let mut guard = 0usize;
    while let Some(id) = current {
        if guard >= 32 || chain.iter().any(|f| f.id == id) {
            break;
        }
        let Some(folder) = collection.folders.iter().find(|f| f.id == id) else {
            break;
        };
        chain.push(folder);
        current = folder.parent_id.as_deref();
        guard += 1;
    }
    chain.reverse();
    chain
}

/// Merge variable scopes in priority order: global < collection < environment.
fn merge_variable_scopes(
    mut globals: BTreeMap<String, String>,
    collection: BTreeMap<String, String>,
    environment: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    globals.extend(collection);
    globals.extend(environment);
    globals
}

/// Enabled / total non-empty variable counts for any variable list (ENV-09 /
/// ENV-13 quick viewer).
pub fn variable_counts(variables: &[VariableData]) -> (usize, usize) {
    let mut total = 0usize;
    let mut enabled = 0usize;
    for v in variables {
        if v.key.trim().is_empty() {
            continue;
        }
        total += 1;
        if v.enabled {
            enabled += 1;
        }
    }
    (enabled, total)
}

/// Enabled / total non-empty variable counts shown in the environment quick
/// switcher (ENV-09).
pub fn environment_variable_counts(env: &EnvironmentData) -> (usize, usize) {
    variable_counts(&env.variables)
}

/// Display value for the environment quick variable viewer: Secret values are
/// masked unless explicitly revealed; empty values get a readable placeholder.
pub fn env_viewer_value(value: &str, secret: bool, reveal: bool) -> String {
    if secret && !reveal {
        "••••••••".to_string()
    } else if value.is_empty() {
        "（未填写）".to_string()
    } else {
        value.to_string()
    }
}

/// Mask used for Secret values inside the text-mode batch variable editor.
pub const ENV_BATCH_SECRET_MASK: &str = "••••••••";

/// Serialize the current scope variables into the text-mode batch editor format
/// (`KEY=VALUE` per line, comments for instructions). Empty-key rows are skipped;
/// non-empty Secret values are masked when `mask_secrets` is true (ENV-03).
pub fn format_env_batch_text(variables: &[VariableData], mask_secrets: bool) -> String {
    let mut out = String::from(
        "# 每行一个变量：KEY=VALUE；以 # 开头的行会被忽略\n# 新增行会创建启用的普通变量，删除行会移除对应变量；说明 / Secret / 启用状态会保留\n",
    );
    for v in variables {
        let key = v.key.trim();
        if key.is_empty() {
            continue;
        }
        let value = if mask_secrets && v.secret && !v.value.is_empty() {
            ENV_BATCH_SECRET_MASK
        } else {
            v.value.as_str()
        };
        out.push_str(key);
        out.push('=');
        out.push_str(value);
        out.push('\n');
    }
    out
}

/// Parse text-mode batch variables: one `KEY=VALUE` per line; blank lines and
/// `#` comment lines are ignored; duplicate keys keep the last value; value
/// surrounding whitespace is trimmed. Errors include the 1-based line number.
pub fn parse_env_batch_text(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut parsed: Vec<(String, String)> = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("第 {} 行缺少等号 `=`：{line}", idx + 1));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(format!("第 {} 行变量名为空", idx + 1));
        }
        let value = value.trim().to_string();
        if let Some(existing) = parsed.iter_mut().find(|(k, _)| k == key) {
            existing.1 = value;
        } else {
            parsed.push((key.to_string(), value));
        }
    }
    Ok(parsed)
}

/// Apply parsed batch text to `existing`: preserve description / Secret /
/// enabled metadata for existing keys, preserve a Secret's real value when the
/// editor still shows the mask placeholder (`mask_secrets`), create new keys as
/// enabled non-Secret variables and remove lines no longer present. Returns
/// `(variables, added, updated, removed)`.
pub fn apply_env_batch_text(
    existing: &[VariableData],
    text: &str,
    mask_secrets: bool,
) -> Result<(Vec<VariableData>, usize, usize, usize), String> {
    let parsed = parse_env_batch_text(text)?;
    let mut used = vec![false; existing.len()];
    let mut out: Vec<VariableData> = Vec::new();
    let mut added = 0usize;
    let mut updated = 0usize;
    for (key, parsed_value) in parsed {
        if let Some((idx, old)) = existing
            .iter()
            .enumerate()
            .find(|(_, v)| v.key.trim() == key)
        {
            used[idx] = true;
            let value = if mask_secrets && old.secret && parsed_value == ENV_BATCH_SECRET_MASK {
                old.value.clone()
            } else {
                parsed_value
            };
            if value != old.value {
                updated += 1;
            }
            out.push(VariableData {
                key: old.key.clone(),
                value,
                description: old.description.clone(),
                secret: old.secret,
                enabled: old.enabled,
            });
        } else {
            added += 1;
            out.push(VariableData {
                key,
                value: parsed_value,
                description: "批量编辑添加".to_string(),
                secret: false,
                enabled: true,
            });
        }
    }
    let removed = existing
        .iter()
        .enumerate()
        .filter(|(idx, v)| !used[*idx] && !v.key.trim().is_empty())
        .count();
    Ok((out, added, updated, removed))
}

/// Detect an open `{{partial` immediately before `cursor` (ENV-06). Returns the
/// byte offset of `{{` and the trimmed query. Closed placeholders later on the
/// line, newlines and very long tails suppress completion.
pub fn detect_variable_completion(value: &str, cursor: usize) -> Option<(usize, String)> {
    if cursor > value.len() || !value.is_char_boundary(cursor) {
        return None;
    }
    let before = &value[..cursor];
    let start = before.rfind("{{")?;
    let tail = &before[start + 2..];
    if tail.contains("}}")
        || tail.contains('\n')
        || tail.contains('\r')
        || tail.chars().count() > 64
    {
        return None;
    }
    let after = &value[cursor..];
    if let Some(close) = after.find("}}") {
        if !after[..close].contains("{{") {
            // Cursor sits inside an already-closed placeholder.
            return None;
        }
    }
    Some((start, tail.trim().to_string()))
}

/// Filter completion candidates case-insensitively; prefix matches come before
/// other substring matches while preserving source order within each group.
pub fn filter_variable_completions(
    items: &[VariableCompletionItem],
    query: &str,
) -> Vec<VariableCompletionItem> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return items.to_vec();
    }
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for item in items {
        let lower = item.name.to_lowercase();
        if lower.starts_with(&q) {
            prefix.push(item.clone());
        } else if lower.contains(&q) {
            contains.push(item.clone());
        }
    }
    prefix.extend(contains);
    prefix
}

fn is_single_newline_insertion(old: &str, new: &str, cursor: usize) -> bool {
    if cursor > old.len() || !old.is_char_boundary(cursor) {
        return false;
    }
    let prefix = &old[..cursor];
    let suffix = &old[cursor..];
    if let Some(rest) = new.strip_prefix(prefix) {
        if let Some(after) = rest.strip_prefix("\r\n") {
            return after == suffix;
        }
        if let Some(after) = rest.strip_prefix('\n') {
            return after == suffix;
        }
    }
    false
}

fn completion_base_value(current: &str, snapshot: &str, cursor: usize) -> Option<String> {
    if current == snapshot {
        return Some(current.to_string());
    }
    if is_single_newline_insertion(snapshot, current, cursor) {
        return Some(snapshot.to_string());
    }
    None
}

fn apply_input_completion(
    entity: &Entity<InputState>,
    start: usize,
    cursor: usize,
    insertion: &str,
    snapshot: &str,
    window: &mut Window,
    cx: &mut Context<ApilogueApp>,
) -> bool {
    let mut applied = false;
    entity.update(cx, |state, cx| {
        let current = state.value().to_string();
        let Some(base) = completion_base_value(&current, snapshot, cursor) else {
            return;
        };
        if start > cursor
            || cursor > base.len()
            || !base.is_char_boundary(start)
            || !base.is_char_boundary(cursor)
        {
            return;
        }
        let mut next = String::with_capacity(base.len() + insertion.len());
        next.push_str(&base[..start]);
        next.push_str(insertion);
        next.push_str(&base[cursor..]);
        let caret = start + insertion.len();
        state.set_value(next, window, cx);
        state.set_selected_range(caret..caret, cx);
        state.focus(window, cx);
        applied = true;
    });
    applied
}

fn apply_textarea_completion(
    entity: &Entity<TextareaState>,
    start: usize,
    cursor: usize,
    insertion: &str,
    snapshot: &str,
    window: &mut Window,
    cx: &mut Context<ApilogueApp>,
) -> bool {
    let mut applied = false;
    entity.update(cx, |state, cx| {
        let current = state.value().to_string();
        let Some(base) = completion_base_value(&current, snapshot, cursor) else {
            return;
        };
        if start > cursor
            || cursor > base.len()
            || !base.is_char_boundary(start)
            || !base.is_char_boundary(cursor)
        {
            return;
        }
        let mut next = String::with_capacity(base.len() + insertion.len());
        next.push_str(&base[..start]);
        next.push_str(insertion);
        next.push_str(&base[cursor..]);
        let caret = start + insertion.len();
        state.set_value(next, window, cx);
        state.set_selected_range(caret..caret, cx);
        state.focus(window, cx);
        applied = true;
    });
    applied
}

fn restore_input_cursor(
    entity: &Entity<InputState>,
    cursor: usize,
    cx: &mut Context<ApilogueApp>,
) {
    entity.update(cx, |state, cx| {
        let value = state.value();
        let mut pos = cursor.min(value.len());
        while pos > 0 && !value.is_char_boundary(pos) {
            pos -= 1;
        }
        state.set_selected_range(pos..pos, cx);
    });
}

fn restore_textarea_cursor(
    entity: &Entity<TextareaState>,
    cursor: usize,
    cx: &mut Context<ApilogueApp>,
) {
    entity.update(cx, |state, cx| {
        let value = state.value();
        let mut pos = cursor.min(value.len());
        while pos > 0 && !value.is_char_boundary(pos) {
            pos -= 1;
        }
        state.set_selected_range(pos..pos, cx);
    });
}

/// Extract unique template variable names from `{{name}}` placeholders in first-
/// appearance order. Dynamic variables (`{{$guid}}` etc.) are ignored because
/// they are not stored environment / global variables (ENV-14).
pub fn template_variable_names(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            break;
        };
        let raw = &after_open[..end];
        let name = raw.trim();
        if !name.is_empty() && !name.starts_with('$') && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
        rest = &after_open[end + 2..];
    }
    names
}

/// Auth fields that actually participate in a request for the given kind.
/// Inactive fields keep default `{{token}}` text and must not count as references.
fn auth_reference_texts(auth: &AuthData) -> Vec<&str> {
    match AuthKind::from_id(&auth.kind) {
        AuthKind::Bearer => vec![auth.token.as_str()],
        AuthKind::Basic => vec![auth.username.as_str(), auth.password.as_str()],
        AuthKind::ApiKey => vec![auth.api_key_name.as_str(), auth.api_key_value.as_str()],
        AuthKind::OAuth2 => vec![
            auth.oauth_token_url.as_str(),
            auth.oauth_client_id.as_str(),
            auth.oauth_client_secret.as_str(),
            auth.oauth_scope.as_str(),
        ],
        AuthKind::None | AuthKind::Inherit => Vec::new(),
    }
}

fn collect_reference_texts<'a>(texts: &[&'a str], out: &mut BTreeSet<String>) {
    for text in texts {
        out.extend(template_variable_names(text));
    }
}

/// Template variables referenced by one request's active fields (URL, path
/// variables, headers, active body mode, scripts and the supplied effective
/// auth), in first-appearance order. Used by the request variable highlight bar
/// (ENV-07 / ENV-16) and by the workspace-wide unused scan (ENV-14).
pub fn request_variable_names(request: &RequestData, auth: &AuthData) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add_text = |text: &str| {
        for name in template_variable_names(text) {
            if !names.iter().any(|n| n == &name) {
                names.push(name);
            }
        }
    };
    add_text(&request.url);
    for pv in &request.path_vars {
        add_text(&pv.value);
    }
    let (headers, _) = parse_headers_text(&request.headers_text);
    for header in headers.iter().filter(|h| h.enabled) {
        add_text(&header.name);
        add_text(&header.value);
    }
    match resolve_body_kind(&request.body_mode, &request.body_text) {
        RequestBodyKind::None => {}
        RequestBodyKind::Raw => add_text(&request.body_text),
        RequestBodyKind::FormData | RequestBodyKind::UrlEncoded => {
            for field in request.form_fields.iter().filter(|f| f.enabled) {
                add_text(&field.key);
                add_text(&field.value);
            }
        }
        RequestBodyKind::Binary => add_text(&request.binary_path),
    }
    add_text(&request.pre_request_script);
    add_text(&request.test_script);
    for text in auth_reference_texts(auth) {
        add_text(text);
    }
    names
}

/// Collect every template variable referenced by a collection's requests,
/// folder / collection scripts and active auth fields (ENV-14). Inactive body
/// modes, disabled form fields, comments and inactive auth fields are skipped.
pub fn collection_variable_references(collection: &CollectionData) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    collect_reference_texts(
        &[
            collection.pre_request_script.as_str(),
            collection.test_script.as_str(),
        ],
        &mut out,
    );
    collect_reference_texts(&auth_reference_texts(&collection.auth), &mut out);
    for folder in &collection.folders {
        collect_reference_texts(
            &[
                folder.pre_request_script.as_str(),
                folder.test_script.as_str(),
            ],
            &mut out,
        );
    }
    for req in &collection.requests {
        // Inherited requests keep `inherit` here; the collection auth was
        // already scanned above and explicit request auth is scanned now.
        out.extend(request_variable_names(req, &req.auth));
    }
    out
}

/// Expand referenced variable names through enabled variable value definitions
/// (so `base_url={{base}}/{{version}}` keeps `base` / `version` used when
/// `base_url` is referenced). Cycles terminate because `used` is checked first.
pub fn expand_variable_references(
    seeds: &BTreeSet<String>,
    definitions: &BTreeMap<String, Vec<String>>,
) -> BTreeSet<String> {
    let mut used = seeds.clone();
    let mut stack: Vec<String> = seeds.iter().cloned().collect();
    while let Some(name) = stack.pop() {
        if let Some(values) = definitions.get(&name) {
            for value in values {
                for dep in template_variable_names(value) {
                    if used.insert(dep.clone()) {
                        stack.push(dep);
                    }
                }
            }
        }
    }
    used
}

/// Collection-level auth treating empty / inherited kinds as "no auth".
fn concrete_auth(auth: &AuthData) -> AuthData {
    if auth.kind.is_empty() || auth.kind == "inherit" {
        AuthData::default()
    } else {
        auth.clone()
    }
}

/// Effective auth of a saved request: requests whose auth kind is `inherit`
/// use their collection's auth; all others use their own config (COL-06).
fn effective_request_auth(collection: &CollectionData, request: &RequestData) -> AuthData {
    if request.auth.kind == "inherit" {
        concrete_auth(&collection.auth)
    } else {
        concrete_auth(&request.auth)
    }
}

/// Human-readable label of an auth config, used by the collection config UI.
pub fn describe_auth(auth: &AuthData) -> String {
    match AuthKind::from_id(&auth.kind) {
        AuthKind::Bearer => "Bearer Token".to_string(),
        AuthKind::Basic => "Basic Auth".to_string(),
        AuthKind::ApiKey => {
            let name = auth.api_key_name.trim();
            if name.is_empty() {
                "API Key".to_string()
            } else {
                format!("API Key（{name}）")
            }
        }
        AuthKind::OAuth2 => {
            if auth.oauth_access_token.trim().is_empty() {
                "OAuth2（未获取令牌）".to_string()
            } else if auth.oauth_expires_at_ms > 0
                && now_unix_ms() as u64 + 30_000 >= auth.oauth_expires_at_ms
            {
                "OAuth2（令牌已过期）".to_string()
            } else {
                "OAuth2（已缓存令牌）".to_string()
            }
        }
        AuthKind::None | AuthKind::Inherit => "无授权".to_string(),
    }
}

/// Scripts inherited by a request from its collection and folder ancestors
/// (collection -> outermost folder -> ... -> innermost folder).
fn inherited_scripts_for_request(
    collection: &CollectionData,
    request: &RequestData,
) -> (String, String) {
    let mut pre_parts: Vec<&str> = vec![collection.pre_request_script.as_str()];
    let mut test_parts: Vec<&str> = vec![collection.test_script.as_str()];
    for folder in folder_chain_for(collection, request.folder_id.as_deref()) {
        pre_parts.push(folder.pre_request_script.as_str());
        test_parts.push(folder.test_script.as_str());
    }
    (compose_script(&pre_parts), compose_script(&test_parts))
}

/// Substitute `:name` path variables for a request before `prepare` (REQ-04).
/// Values resolve `{{variable}}` templates first; missing / empty values keep
/// their placeholder and append a readable warning.
fn substitute_request_path_vars(
    url: &str,
    path_vars: &[PathVarData],
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> String {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for item in path_vars {
        if item.name.trim().is_empty() || item.value.trim().is_empty() {
            continue;
        }
        let resolved = apilogue_core::resolve_template(&item.value, vars);
        if !resolved.missing.is_empty() {
            warnings.push(format!(
                "路径变量 `{}` 中变量未定义：{}",
                item.name,
                resolved.missing.join("、")
            ));
            continue;
        }
        if !resolved.cycles.is_empty() {
            let chains: Vec<String> = resolved
                .cycles
                .iter()
                .map(|cycle| cycle.join(" → "))
                .collect();
            warnings.push(format!(
                "路径变量 `{}` 中变量存在循环引用：{}",
                item.name,
                chains.join("；")
            ));
            continue;
        }
        values.insert(item.name.clone(), resolved.text);
    }
    let (out, missing) = apilogue_core::substitute_path_variables(url, &values);
    for name in missing {
        warnings.push(format!("路径变量 `:{name}` 未填写，已保留占位符"));
    }
    out
}

fn cookie_from_data(data: &CookieData) -> apilogue_core::Cookie {
    apilogue_core::Cookie {
        name: data.name.clone(),
        value: data.value.clone(),
        domain: data.domain.clone(),
        host_only: data.host_only,
        path: data.path.clone(),
        expires_at: data.expires_at,
        secure: data.secure,
        http_only: data.http_only,
        same_site: data.same_site.clone(),
        created_at: data.created_at,
    }
}

fn cookie_to_data(cookie: &apilogue_core::Cookie) -> CookieData {
    CookieData {
        name: cookie.name.clone(),
        value: cookie.value.clone(),
        domain: cookie.domain.clone(),
        host_only: cookie.host_only,
        path: cookie.path.clone(),
        expires_at: cookie.expires_at,
        secure: cookie.secure,
        http_only: cookie.http_only,
        same_site: cookie.same_site.clone(),
        created_at: cookie.created_at,
    }
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn now_unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Append cookies from the local Cookie Jar that match `url` to the prepared
/// request headers (REQ-15). A manual `Cookie` header wins for duplicate names;
/// unmatched jar cookies are appended in path/creation order. Returns how many
/// cookie pairs were added.
fn apply_cookie_jar_to_headers(
    headers: &mut Vec<(String, String)>,
    jar: &[CookieData],
    url: &str,
    now: i64,
) -> usize {
    let core_jar: Vec<apilogue_core::Cookie> = jar.iter().map(cookie_from_data).collect();
    let matched = apilogue_core::cookies_for_url(&core_jar, url, now);
    if matched.is_empty() {
        return 0;
    }
    let mut existing_names: Vec<String> = Vec::new();
    for value in headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        .map(|(_, value)| value)
    {
        for pair in value.split(';') {
            if let Some((cookie_name, _)) = pair.split_once('=') {
                let cookie_name = cookie_name.trim();
                if !cookie_name.is_empty() && !existing_names.iter().any(|n| n == cookie_name) {
                    existing_names.push(cookie_name.to_string());
                }
            }
        }
    }
    let extras: Vec<String> = matched
        .iter()
        .filter(|cookie| !existing_names.iter().any(|name| name == &cookie.name))
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect();
    if extras.is_empty() {
        return 0;
    }
    let joined = extras.join("; ");
    if let Some((_, value)) = headers
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
    {
        if value.trim().is_empty() {
            *value = joined;
        } else {
            value.push_str("; ");
            value.push_str(&joined);
        }
    } else {
        headers.push(("Cookie".to_string(), joined));
    }
    extras.len()
}

/// Apply `(response_url, Set-Cookie value)` records captured from an HTTP
/// response (including redirect hops) to the Cookie Jar (REQ-15). Returns how
/// many store / delete / prune operations changed the jar.
fn absorb_set_cookie_records(
    jar: &mut Vec<CookieData>,
    records: &[(String, String)],
    now: i64,
) -> usize {
    let mut core_jar: Vec<apilogue_core::Cookie> = jar.iter().map(cookie_from_data).collect();
    let mut changed = 0usize;
    for (url, header) in records {
        if let Some(cookie) = apilogue_core::parse_set_cookie(header, url, now) {
            if apilogue_core::store_cookie(&mut core_jar, cookie, now) {
                changed += 1;
            }
        }
    }
    if apilogue_core::prune_expired_cookies(&mut core_jar, now) > 0 {
        changed += 1;
    }
    if changed > 0 {
        core_jar.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        if core_jar.len() > MAX_COOKIES {
            let drop_count = core_jar.len() - MAX_COOKIES;
            core_jar.drain(0..drop_count);
        }
        *jar = core_jar.iter().map(cookie_to_data).collect();
    }
    changed
}

/// Normalise a manually entered cookie domain. A leading dot marks a domain
/// cookie that also matches subdomains; otherwise the cookie is host-only.
fn normalize_cookie_domain_input(raw: &str) -> Option<(String, bool)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let host_only = !trimmed.starts_with('.');
    let domain = trimmed
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if domain.is_empty()
        || domain.len() > 253
        || domain.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '/' | '\\' | '?' | '#' | '@')
        })
    {
        return None;
    }
    // Ports are not part of a cookie domain; bracketed IPv6 literals are valid.
    if domain.contains(':') && !(domain.starts_with('[') && domain.ends_with(']')) {
        return None;
    }
    Some((domain, host_only))
}

/// Manual Cookie Jar entries default to `/` and must start with `/`.
fn normalize_cookie_path_input(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let path = if trimmed.is_empty() { "/" } else { trimmed };
    if !path.starts_with('/') || path.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    Some(path.to_string())
}

/// Resolve `{{variables}}` for snippet generation while collecting readable
/// warnings for undefined variables (REQ-20).
fn resolve_snippet_template(
    text: &str,
    vars: &BTreeMap<String, String>,
    label: &str,
    warnings: &mut Vec<String>,
) -> String {
    let result = apilogue_core::resolve_template(text, vars);
    if !result.missing.is_empty() {
        warnings.push(format!(
            "{label} 中变量未定义：{}",
            result.missing.join("、")
        ));
    }
    for cycle in &result.cycles {
        warnings.push(format!(
            "{label} 中变量存在循环引用：{}",
            cycle.join(" → ")
        ));
    }
    result.text
}

fn snippet_form_fields(
    fields: &[FormFieldData],
    vars: &BTreeMap<String, String>,
    form_data: bool,
    warnings: &mut Vec<String>,
) -> Vec<FormField> {
    let mut out = Vec::new();
    for field in fields {
        if !field.enabled || field.key.trim().is_empty() {
            continue;
        }
        let name = resolve_snippet_template(&field.key, vars, "Body", warnings);
        let value = resolve_snippet_template(&field.value, vars, "Body", warnings);
        if form_data && field.is_file && value.trim().is_empty() {
            warnings.push(format!("表单文件字段 `{name}` 未选择文件，已跳过"));
            continue;
        }
        out.push(FormField {
            name,
            value,
            is_file: form_data && field.is_file,
            enabled: true,
        });
    }
    out
}

/// Build the resolved snippet input from a request snapshot + effective auth
/// (REQ-20): URL templates, path variables, header templates, auth injection
/// and body fields are all resolved using the active variable scope.
fn build_snippet_request(
    req: &RequestData,
    auth: &AuthData,
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> SnippetRequest {
    let with_paths = substitute_request_path_vars(&req.url, &req.path_vars, vars, warnings);
    let url = resolve_snippet_template(&with_paths, vars, "URL", warnings);
    let (parsed_headers, header_notes) = parse_headers_text(&req.headers_text);
    warnings.extend(header_notes);
    let mut spec = RequestSpec::new(
        Method::from_name(&req.method).unwrap_or(Method::Get),
        url,
    );
    spec.headers = parsed_headers;
    for header in &mut spec.headers {
        if header.enabled {
            header.name = resolve_snippet_template(&header.name, vars, "Headers", warnings);
            header.value = resolve_snippet_template(&header.value, vars, "Headers", warnings);
        }
    }
    apply_auth(
        &mut spec,
        AuthKind::from_id(&auth.kind),
        AuthLocation::from_id(&auth.api_key_in),
        auth_applied_token(auth),
        &auth.username,
        &auth.password,
        &auth.api_key_name,
        &auth.api_key_value,
        vars,
        warnings,
    );
    let headers: Vec<(String, String)> = spec
        .headers
        .iter()
        .filter(|header| header.enabled && !header.name.trim().is_empty())
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect();

    let mut body = SnippetBody::None;
    match resolve_body_kind(&req.body_mode, &req.body_text) {
        RequestBodyKind::None => {}
        RequestBodyKind::Raw => {
            if !req.body_text.trim().is_empty() {
                let content = resolve_snippet_template(&req.body_text, vars, "Body", warnings);
                let content_type =
                    if serde_json::from_str::<serde_json::Value>(&content).is_ok() {
                        "application/json".to_string()
                    } else {
                        "text/plain; charset=utf-8".to_string()
                    };
                body = SnippetBody::Raw {
                    content_type,
                    content,
                };
            }
        }
        RequestBodyKind::FormData => {
            let fields = snippet_form_fields(&req.form_fields, vars, true, warnings);
            if !fields.is_empty() {
                body = SnippetBody::FormData { fields };
            }
        }
        RequestBodyKind::UrlEncoded => {
            let fields = snippet_form_fields(&req.form_fields, vars, false, warnings);
            if !fields.is_empty() {
                body = SnippetBody::UrlEncoded { fields };
            }
        }
        RequestBodyKind::Binary => {
            let raw_path = resolve_snippet_template(&req.binary_path, vars, "Body", warnings);
            let path = raw_path.trim().to_string();
            if path.is_empty() {
                warnings.push("二进制请求体未选择文件，代码中不包含 body".to_string());
            } else {
                let content_type = apilogue_core::guess_content_type(&path).to_string();
                body = SnippetBody::Binary { path, content_type };
            }
        }
    }

    SnippetRequest {
        method: req.method.trim().to_ascii_uppercase(),
        url: spec.url,
        headers,
        body,
        timeout_ms: if req.timeout_ms > 0 {
            Some(req.timeout_ms)
        } else {
            None
        },
        follow_redirects: req.follow_redirects,
    }
}

/// Script runtime options with a Cookie Jar snapshot from app state (SCR-19).
fn script_options_for_jar(
    jar: &[CookieData],
    enabled: bool,
    send_request_timeout_ms: u64,
) -> apilogue_script::ScriptOptions {
    apilogue_script::ScriptOptions {
        cookie_jar: if enabled {
            Some(jar.iter().map(cookie_from_data).collect())
        } else {
            None
        },
        send_request_timeout_ms: send_request_timeout_ms.max(50),
        memory_limit_bytes: 0,
    }
}

/// Script runtime options with an already-core Cookie Jar (runner thread).
fn script_options_for_core_jar(
    jar: &[apilogue_core::Cookie],
    enabled: bool,
    send_request_timeout_ms: u64,
) -> apilogue_script::ScriptOptions {
    apilogue_script::ScriptOptions {
        cookie_jar: if enabled {
            Some(jar.to_vec())
        } else {
            None
        },
        send_request_timeout_ms: send_request_timeout_ms.max(50),
        memory_limit_bytes: 0,
    }
}

/// Normalise a Cookie Jar returned by a script: drop expired entries, keep
/// chronological order and enforce `MAX_COOKIES`.
fn jar_from_script(cookies: &[apilogue_core::Cookie], now: i64) -> Vec<CookieData> {
    let mut data: Vec<CookieData> = cookies
        .iter()
        .filter(|cookie| cookie.expires_at.is_none_or(|ts| ts > now))
        .map(cookie_to_data)
        .collect();
    data.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    if data.len() > MAX_COOKIES {
        let drop_count = data.len() - MAX_COOKIES;
        data.drain(0..drop_count);
    }
    data
}

/// Absorb HTTP `Set-Cookie` records into a core Cookie Jar (runner thread,
/// SCR-19); used before running Tests scripts so `pm.sendRequest` sees cookies
/// set by the main response.
fn absorb_core_set_cookies(
    jar: &mut Vec<apilogue_core::Cookie>,
    records: &[apilogue_http::SetCookieRecord],
    now: i64,
) {
    for record in records {
        if let Some(cookie) = apilogue_core::parse_set_cookie(&record.value, &record.url, now) {
            apilogue_core::store_cookie(jar, cookie, now);
        }
    }
    apilogue_core::prune_expired_cookies(jar, now);
    jar.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    if jar.len() > MAX_COOKIES {
        let drop_count = jar.len() - MAX_COOKIES;
        jar.drain(0..drop_count);
    }
}

/// Join collection/folder/request script layers in execution order (SCR-02),
/// skipping layers that are empty or whitespace only.
fn compose_script(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn execute_runner_request(
    request: RequestData,
    collection_pre_script: String,
    collection_test_script: String,
    iteration: usize,
    mut vars: BTreeMap<String, String>,
    mut script_vars: apilogue_script::ScriptVariables,
    jar_cookies: Vec<CookieData>,
    cookie_jar_enabled: bool,
    script_timeout_ms: u64,
    script_memory_limit_bytes: usize,
    scripts_enabled: bool,
    save_responses: bool,
    proxy_bypass: Option<String>,
    ca_cert_path: Option<String>,
    client_cert_path: Option<String>,
    client_cert_password: Option<String>,
) -> RunnerJobOutput {
    let mut mutations: Vec<apilogue_script::VariableMutation> = Vec::new();
    let mut logs: Vec<apilogue_script::ConsoleEntry> = Vec::new();
    let mut tests: Vec<apilogue_script::TestResult> = Vec::new();
    let mut next_request: Option<apilogue_script::NextRequestDirective> = None;
    let mut jar: Vec<apilogue_core::Cookie> = if cookie_jar_enabled {
        jar_cookies.iter().map(cookie_from_data).collect()
    } else {
        Vec::new()
    };
    let send_request_timeout_ms = request.timeout_ms.max(50);
    let (headers, _) = parse_headers_text(&request.headers_text);
    let pre_script = compose_script(&[&collection_pre_script, &request.pre_request_script]);

    if scripts_enabled && !pre_script.trim().is_empty() {
        let pre_req = apilogue_script::ScriptRequest {
            method: request.method.clone(),
            url: request.url.clone(),
            headers: headers
                .iter()
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect(),
            body: if request.body_mode == "raw" || request.body_mode.is_empty() {
                if request.body_text.is_empty() {
                    None
                } else {
                    Some(request.body_text.clone())
                }
            } else {
                None
            },
        };
        let mut script_options =
            script_options_for_core_jar(&jar, cookie_jar_enabled, send_request_timeout_ms);
        script_options.memory_limit_bytes = script_memory_limit_bytes;
        let outcome = apilogue_script::run_script_with_options(
            &pre_script,
            apilogue_script::ScriptPhase::PreRequest,
            &pre_req,
            None,
            &script_vars,
            script_timeout_ms,
            &script_options,
        );
        if cookie_jar_enabled {
            if let Some(updated) = &outcome.cookie_jar {
                jar = updated.clone();
            }
        }
        logs.extend(outcome.logs);
        tests.extend(outcome.tests);
        mutations.extend(outcome.mutations.clone());
        apply_mutations_to_maps(&outcome.mutations, &mut vars, &mut script_vars);
        next_request = outcome.next_request.clone();
        if let Some(err) = outcome.error {
            let first = err.lines().next().unwrap_or(&err).to_string();
            return RunnerJobOutput {
                result: RunResult {
                    iteration,
                    attempt: 1,
                    request_id: request.id.clone(),
                    request_name: request.name.clone(),
                    method: request.method.clone(),
                    url: request.url.clone(),
                    status: None,
                    status_text: String::new(),
                    elapsed_ms: None,
                    ok: false,
                    skipped: false,
                    error: Some(format!("Pre-request 脚本执行失败：{first}")),
                    tests,
                    logs,
                    response: None,
                },
                mutations,
                set_cookies: Vec::new(),
                cookie_jar: if cookie_jar_enabled { Some(jar) } else { None },
                next_request,
            };
        }
        if outcome.skip_request {
            return RunnerJobOutput {
                result: RunResult {
                    iteration,
                    attempt: 1,
                    request_id: request.id.clone(),
                    request_name: request.name.clone(),
                    method: request.method.clone(),
                    url: request.url.clone(),
                    status: None,
                    status_text: "已跳过".to_string(),
                    elapsed_ms: None,
                    ok: true,
                    skipped: true,
                    error: None,
                    tests,
                    logs,
                    response: None,
                },
                mutations,
                set_cookies: Vec::new(),
                cookie_jar: if cookie_jar_enabled { Some(jar) } else { None },
                next_request,
            };
        }
    }

    let method = Method::from_name(&request.method).unwrap_or(Method::Get);
    let mut spec = RequestSpec::new(method, request.url.clone());
    spec.headers = headers;
    spec.body = runner_body_from_request(&request);
    spec.timeout_ms = Some(request.timeout_ms.max(1));
    spec.follow_redirects = request.follow_redirects;
    spec.max_redirects = request.max_redirects.clamp(1, 50) as usize;
    spec.verify_tls = request.verify_tls;
    spec.proxy = {
        let p = request.proxy.trim();
        if p.is_empty() { None } else { Some(p.to_string()) }
    };
    spec.proxy_bypass = proxy_bypass;
    spec.http_version = request.http_version.clone();
    let mut warnings = Vec::new();
    spec.url = substitute_request_path_vars(
        &request.url,
        &request.path_vars,
        &vars,
        &mut warnings,
    );
    let auth = &request.auth;
    apply_auth(
        &mut spec,
        AuthKind::from_id(&auth.kind),
        AuthLocation::from_id(&auth.api_key_in),
        auth_applied_token(auth),
        &auth.username,
        &auth.password,
        &auth.api_key_name,
        &auth.api_key_value,
        &vars,
        &mut warnings,
    );
    let prepared = match apilogue_core::prepare(&spec, &vars) {
        Ok((mut prepared, _)) => {
            prepared.ca_cert_path = ca_cert_path;
            prepared.client_cert_path = client_cert_path;
            prepared.client_cert_password = client_cert_password;
            if cookie_jar_enabled {
                let effective_cookies: Vec<CookieData> = jar.iter().map(cookie_to_data).collect();
                apply_cookie_jar_to_headers(
                    &mut prepared.headers,
                    &effective_cookies,
                    &prepared.url,
                    now_unix(),
                );
            }
            prepared
        }
        Err(err) => {
            return RunnerJobOutput {
                result: RunResult {
                    iteration,
                    attempt: 1,
                    request_id: request.id.clone(),
                    request_name: request.name.clone(),
                    method: request.method.clone(),
                    url: request.url.clone(),
                    status: None,
                    status_text: String::new(),
                    elapsed_ms: None,
                    ok: false,
                    skipped: false,
                    error: Some(err.to_string()),
                    tests,
                    logs,
                    response: None,
                },
                mutations,
                set_cookies: Vec::new(),
                cookie_jar: if cookie_jar_enabled { Some(jar) } else { None },
                next_request,
            }
        }
    };
    let resolved_url = prepared.url.clone();
    let test_request = apilogue_script::ScriptRequest {
        method: prepared.method.as_str().to_string(),
        url: prepared.url.clone(),
        headers: prepared.headers.clone(),
        body: prepared
            .body
            .as_ref()
            .map(|bytes| String::from_utf8_lossy(bytes).to_string()),
    };
    match apilogue_http::send(&prepared) {
        Err(err) => RunnerJobOutput {
            result: RunResult {
                iteration,
                attempt: 1,
                request_id: request.id.clone(),
                request_name: request.name.clone(),
                method: request.method.clone(),
                url: resolved_url,
                status: None,
                status_text: String::new(),
                elapsed_ms: None,
                ok: false,
                skipped: false,
                error: Some(err.to_string()),
                tests,
                logs,
                response: None,
            },
            mutations,
            set_cookies: Vec::new(),
            cookie_jar: if cookie_jar_enabled { Some(jar) } else { None },
            next_request,
        },
        Ok(data) => {
            if cookie_jar_enabled && !data.set_cookies.is_empty() {
                absorb_core_set_cookies(&mut jar, &data.set_cookies, now_unix());
            }
            let mut result = RunResult {
                iteration,
                attempt: 1,
                request_id: request.id.clone(),
                request_name: request.name.clone(),
                method: request.method.clone(),
                url: resolved_url,
                status: Some(data.status),
                status_text: data.status_text.clone(),
                elapsed_ms: Some(data.elapsed_ms as u64),
                ok: true,
                skipped: false,
                error: None,
                tests: Vec::new(),
                logs: Vec::new(),
                response: None,
            };
            let test_script = compose_script(&[&collection_test_script, &request.test_script]);
            if scripts_enabled && !test_script.trim().is_empty() {
                let script_resp = apilogue_script::ScriptResponse {
                    code: data.status,
                    status: data.status_text.clone(),
                    headers: data.headers.clone(),
                    body: data.body_text.clone(),
                    response_time_ms: data.elapsed_ms as u64,
                    response_size: data.body_bytes_len,
                };
                let mut script_options =
                    script_options_for_core_jar(&jar, cookie_jar_enabled, send_request_timeout_ms);
                script_options.memory_limit_bytes = script_memory_limit_bytes;
                let outcome = apilogue_script::run_script_with_options(
                    &test_script,
                    apilogue_script::ScriptPhase::Tests,
                    &test_request,
                    Some(&script_resp),
                    &script_vars,
                    script_timeout_ms,
                    &script_options,
                );
                if cookie_jar_enabled {
                    if let Some(updated) = &outcome.cookie_jar {
                        jar = updated.clone();
                    }
                }
                logs.extend(outcome.logs);
                tests.extend(outcome.tests);
                mutations.extend(outcome.mutations);
                if let Some(directive) = outcome.next_request {
                    next_request = Some(directive);
                }
                if let Some(err) = outcome.error {
                    tests.push(apilogue_script::TestResult {
                        name: "Tests 脚本执行错误".into(),
                        passed: false,
                        error: Some(err.clone()),
                        skipped: false,
                        line: None,
                    });
                    result.error = Some(format!(
                        "Tests 脚本错误：{}",
                        err.lines().next().unwrap_or(&err)
                    ));
                }
            }
            result.tests = tests;
            result.logs = logs;
            if save_responses {
                result.response = Some(saved_response_from_http(&data));
            }
            let set_cookies: Vec<(String, String)> = data
                .set_cookies
                .iter()
                .map(|record| (record.url.clone(), record.value.clone()))
                .collect();
            RunnerJobOutput {
                result,
                mutations,
                set_cookies,
                cookie_jar: if cookie_jar_enabled { Some(jar) } else { None },
                next_request,
            }
        }
    }
}

/// Merge `.env` entries into a variable list: existing keys are updated and
/// re-enabled, new keys are appended. Returns `(added, updated)`.
fn merge_dotenv_vars(vars: &mut Vec<VariableData>, entries: &[(String, String)]) -> (usize, usize) {
    let mut added = 0usize;
    let mut updated = 0usize;
    for (key, value) in entries {
        if let Some(existing) = vars.iter_mut().find(|v| v.key == *key) {
            existing.value = value.clone();
            existing.enabled = true;
            updated += 1;
        } else {
            vars.push(var(key, value, "从 .env 导入", false, true));
            added += 1;
        }
    }
    (added, updated)
}

/// Query parameter names treated as credentials for URL display redaction
/// (SEC-11).
const SENSITIVE_QUERY_KEYS: &[&str] = &[
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "api_key",
    "apikey",
    "key",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "pwd",
    "authorization",
    "auth",
    "session",
    "sid",
    "jwt",
    "signature",
    "sig",
];

fn header_name_is_sensitive(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    matches!(
        n.as_str(),
        "authorization" | "proxy-authorization" | "cookie" | "set-cookie" | "x-api-key" | "api-key"
    ) || n.contains("token")
        || n.contains("secret")
        || n.contains("apikey")
        || n.contains("api-key")
        || n.contains("password")
}

/// SEC-08: when `enabled`, strip request-body content from a history snapshot
/// if the request carries any sensitive header (Authorization, Cookie,
/// X-Api-Key or names containing token / secret / password ...). Returns
/// `true` when body content was actually removed. Only affects new history
/// entries; already stored entries are untouched.
pub fn redact_history_request(request: &mut RequestData, enabled: bool) -> bool {
    if !enabled {
        return false;
    }
    let (headers, _) = parse_headers_text(&request.headers_text);
    let has_sensitive_header = headers
        .iter()
        .any(|header| header_name_is_sensitive(&header.name));
    if !has_sensitive_header {
        return false;
    }
    let had_body = !request.body_text.is_empty()
        || !request.form_fields.is_empty()
        || !request.binary_path.is_empty();
    request.body_text.clear();
    request.form_fields.clear();
    request.binary_path.clear();
    request.body_mode = "none".to_string();
    had_body
}

/// Redact credentials in a URL for logs / history display (SEC-11): masks the
/// password part of `scheme://user:pass@host` and the values of well-known
/// sensitive query parameters (`token`, `api_key`, `password`, ...). The
/// original URL is preserved for editing and re-sending.
pub fn redact_sensitive_url(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let mut out = url.to_string();
    if let Some(scheme_end) = out.find("://") {
        let authority_start = scheme_end + 3;
        let rest = &out[authority_start..];
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            if let Some(colon) = userinfo.find(':') {
                let user = &userinfo[..colon];
                let host = &authority[at + 1..];
                out = format!(
                    "{}://{}:***@{}{}",
                    &out[..scheme_end],
                    user,
                    host,
                    &rest[authority_end..]
                );
            }
        }
    }
    if let Some((before_q, after_q)) = out.split_once('?') {
        let (query, fragment) = match after_q.find('#') {
            Some(i) => (&after_q[..i], &after_q[i..]),
            None => (after_q, ""),
        };
        let mut changed = false;
        let parts: Vec<String> = query
            .split('&')
            .map(|pair| {
                if let Some((key, value)) = pair.split_once('=') {
                    if SENSITIVE_QUERY_KEYS.contains(&key.trim().to_ascii_lowercase().as_str()) {
                        changed = true;
                        if value.is_empty() {
                            return format!("{key}=");
                        }
                        return format!("{key}=***");
                    }
                } else if SENSITIVE_QUERY_KEYS.contains(&pair.trim().to_ascii_lowercase().as_str()) {
                    changed = true;
                    return format!("{pair}=***");
                }
                pair.to_string()
            })
            .collect();
        if changed {
            out = format!("{before_q}?{}{fragment}", parts.join("&"));
        }
    }
    out
}

/// Whether a generated cURL command carries credentials (SEC-11 reminder).
pub fn curl_request_contains_credentials(request: &apilogue_core::CurlRequest) -> bool {
    if request.basic_auth.is_some() {
        return true;
    }
    if redact_sensitive_url(&request.url) != request.url {
        return true;
    }
    request
        .headers
        .iter()
        .any(|h| header_name_is_sensitive(&h.name))
}

fn auth_data_has_literal_credentials(auth: &AuthData) -> bool {
    [
        &auth.token,
        &auth.password,
        &auth.api_key_value,
        &auth.oauth_client_secret,
        &auth.oauth_access_token,
        &auth.oauth_refresh_token,
    ]
        .iter()
        .any(|v| {
            let t = v.trim();
            !t.is_empty() && !(t.starts_with("{{") && t.ends_with("}}"))
        })
}

fn header_value_has_literal_secret(value: &str) -> bool {
    let mut rest = value.trim();
    let lower = rest.to_ascii_lowercase();
    for prefix in ["bearer ", "basic ", "token "] {
        if lower.starts_with(prefix) {
            rest = rest[prefix.len()..].trim();
            break;
        }
    }
    !rest.is_empty() && !(rest.starts_with("{{") && rest.ends_with("}}"))
}

/// Whether exporting a collection to Postman JSON would include literal
/// credentials (auth values, secret variables, sensitive query params/headers).
pub fn collection_contains_credentials(collection: &CollectionData) -> bool {
    if auth_data_has_literal_credentials(&collection.auth) {
        return true;
    }
    if collection
        .variables
        .iter()
        .any(|v| v.secret && !v.value.trim().is_empty())
    {
        return true;
    }
    for req in &collection.requests {
        if auth_data_has_literal_credentials(&req.auth) {
            return true;
        }
        if redact_sensitive_url(&req.url) != req.url {
            return true;
        }
        for line in req.headers_text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((name, value)) = line.split_once(':') {
                if header_name_is_sensitive(name) && header_value_has_literal_secret(value) {
                    return true;
                }
            }
        }
    }
    false
}

/// Placeholder written in place of redacted secret values during export (IO-15).
pub const EXPORT_SECRET_MASK: &str = "***";

/// True when `value` has non-whitespace literal text outside `{{...}}`
/// template placeholders. Pure templates like `{{token}}` return false so they
/// survive redacted exports unchanged.
fn export_text_has_literal(value: &str) -> bool {
    let mut rest = String::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '{' && chars.peek() == Some(&'{') {
            chars.next();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '}' && chars.peek() == Some(&'}') {
                    chars.next();
                    closed = true;
                    break;
                }
            }
            if !closed {
                rest.push_str("{{");
            }
        } else {
            rest.push(ch);
        }
    }
    !rest.trim().is_empty()
}

/// Whether a variable name looks like it carries a token / password / secret.
fn variable_key_is_sensitive(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase();
    if k.is_empty() {
        return false;
    }
    SENSITIVE_QUERY_KEYS.contains(&k.as_str())
        || k.contains("token")
        || k.contains("secret")
        || k.contains("password")
        || k.contains("passwd")
        || k.contains("apikey")
        || k.contains("api_key")
}

/// Whether exporting `v` should mask its value (IO-15): Secret variables and
/// sensitive-named variables whose value contains literal text.
pub fn export_variable_is_masked(v: &VariableData) -> bool {
    let value = v.value.as_str();
    if value.trim().is_empty() {
        return false;
    }
    if !(v.secret || variable_key_is_sensitive(&v.key)) {
        return false;
    }
    export_text_has_literal(value)
}

/// Value of `v` for an export (IO-15): literal secrets become `***` unless
/// `include_secrets` is on; templates, empty values and ordinary variables are
/// exported as-is.
pub fn export_variable_value(v: &VariableData, include_secrets: bool) -> String {
    if include_secrets {
        v.value.clone()
    } else if export_variable_is_masked(v) {
        EXPORT_SECRET_MASK.to_string()
    } else {
        v.value.clone()
    }
}

/// Mask a literal Auth value for export; pure `{{变量}}` templates and
/// `Bearer {{token}}` style template values are kept.
fn redact_secret_text_for_export(value: &str) -> String {
    if !export_text_has_literal(value) {
        return value.to_string();
    }
    let trimmed = value.trim();
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["bearer ", "basic ", "token "] {
        if lower.starts_with(prefix) {
            let rest = &trimmed[prefix.len()..];
            if !rest.trim().is_empty() && !export_text_has_literal(rest) {
                return value.to_string();
            }
            break;
        }
    }
    EXPORT_SECRET_MASK.to_string()
}

fn redact_auth_for_export(auth: &mut AuthData) -> bool {
    let mut changed = false;
    for field in [
        &mut auth.token,
        &mut auth.password,
        &mut auth.api_key_value,
        &mut auth.oauth_client_secret,
        &mut auth.oauth_access_token,
        &mut auth.oauth_refresh_token,
    ] {
        let next = redact_secret_text_for_export(field);
        if next != *field {
            *field = next;
            changed = true;
        }
    }
    changed
}

fn redact_headers_text_for_export(text: &str) -> String {
    text.lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return line.to_string();
            }
            match line.split_once(':') {
                Some((name, value))
                    if header_name_is_sensitive(name) && header_value_has_literal_secret(value) =>
                {
                    format!("{}: {}", name.trim(), EXPORT_SECRET_MASK)
                }
                _ => line.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Mask literal secrets in a URL's sensitive query parameters and userinfo
/// password while leaving `{{变量}}` placeholders intact (IO-15 export).
pub fn redact_sensitive_url_for_export(url: &str) -> String {
    if url.is_empty() {
        return String::new();
    }
    let mut out = url.to_string();
    if let Some(scheme_end) = out.find("://") {
        let authority_start = scheme_end + 3;
        let rest = &out[authority_start..];
        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let authority = &rest[..authority_end];
        if let Some(at) = authority.rfind('@') {
            let userinfo = &authority[..at];
            if let Some(colon) = userinfo.find(':') {
                let password = &userinfo[colon + 1..];
                if export_text_has_literal(password) {
                    let user = &userinfo[..colon];
                    let host = &authority[at + 1..];
                    out = format!(
                        "{}://{}:{}@{}{}",
                        &out[..scheme_end],
                        user,
                        EXPORT_SECRET_MASK,
                        host,
                        &rest[authority_end..]
                    );
                }
            }
        }
    }
    if let Some((before_q, after_q)) = out.split_once('?') {
        let (query, fragment) = match after_q.find('#') {
            Some(i) => (&after_q[..i], &after_q[i..]),
            None => (after_q, ""),
        };
        let mut changed = false;
        let parts: Vec<String> = query
            .split('&')
            .map(|pair| {
                if let Some((key, value)) = pair.split_once('=') {
                    if SENSITIVE_QUERY_KEYS.contains(&key.trim().to_ascii_lowercase().as_str())
                        && export_text_has_literal(value)
                    {
                        changed = true;
                        return format!("{key}={EXPORT_SECRET_MASK}");
                    }
                } else if SENSITIVE_QUERY_KEYS
                    .contains(&pair.trim().to_ascii_lowercase().as_str())
                {
                    changed = true;
                    return format!("{pair}={EXPORT_SECRET_MASK}");
                }
                pair.to_string()
            })
            .collect();
        if changed {
            out = format!("{before_q}?{}{fragment}", parts.join("&"));
        }
    }
    out
}

/// Clone `collection` and mask literal credentials for a default (safe)
/// Postman export (IO-15): Auth values, sensitive headers, sensitive query
/// parameters and Secret / sensitive variables. Returns the redacted copy and
/// whether anything changed.
pub fn redact_collection_for_export(collection: &CollectionData) -> (CollectionData, bool) {
    let mut out = collection.clone();
    let mut changed = false;
    if redact_auth_for_export(&mut out.auth) {
        changed = true;
    }
    for v in &mut out.variables {
        if export_variable_is_masked(v) {
            v.value = EXPORT_SECRET_MASK.to_string();
            changed = true;
        }
    }
    for req in &mut out.requests {
        if redact_auth_for_export(&mut req.auth) {
            changed = true;
        }
        let redacted_url = redact_sensitive_url_for_export(&req.url);
        if redacted_url != req.url {
            req.url = redacted_url;
            changed = true;
        }
        let redacted_headers = redact_headers_text_for_export(&req.headers_text);
        if redacted_headers != req.headers_text {
            req.headers_text = redacted_headers;
            changed = true;
        }
    }
    (out, changed)
}

/// Build a Postman Environment payload for export (IO-04 / IO-15), masking
/// literal secrets unless `include_secrets` is on.
pub fn build_export_postman_environment(
    scope_label: &str,
    is_global: bool,
    vars: &[VariableData],
    include_secrets: bool,
) -> PostmanEnvironment {
    PostmanEnvironment {
        name: scope_label.to_string(),
        scope: if is_global {
            "globals".into()
        } else {
            "environment".into()
        },
        values: vars
            .iter()
            .map(|v| PostmanEnvValue {
                key: v.key.clone(),
                value: export_variable_value(v, include_secrets),
                secret: v.secret,
                enabled: v.enabled,
            })
            .collect(),
        skipped: 0,
    }
}

/// Build `.env` export text for the enabled variables (IO-15). Returns
/// `(text, exported, skipped, masked)`.
pub fn build_export_dotenv_text(
    scope_label: &str,
    vars: &[VariableData],
    include_secrets: bool,
) -> (String, usize, usize, usize) {
    let total = vars.len();
    let masked = if include_secrets {
        0
    } else {
        vars.iter()
            .filter(|v| v.enabled && !v.key.trim().is_empty() && export_variable_is_masked(v))
            .count()
    };
    let entries: Vec<(String, String)> = vars
        .iter()
        .filter(|v| v.enabled && !v.key.trim().is_empty())
        .map(|v| {
            (
                v.key.trim().to_string(),
                export_variable_value(v, include_secrets),
            )
        })
        .collect();
    let exported = entries.len();
    let skipped = total.saturating_sub(exported);
    let mut text = format!("# Apilogue environment export · {scope_label}\n");
    text.push_str(&apilogue_core::format_dotenv(&entries));
    (text, exported, skipped, masked)
}

/// DAV-06: whether a bidirectional sync needs the first-sync merge wizard.
/// Empty remotes upload directly, identical content is up to date, and the
/// wizard is shown only once until reset.
pub fn merge_wizard_required(
    confirmed: bool,
    remote_present: bool,
    same_content: bool,
) -> bool {
    !confirmed && remote_present && !same_content
}

/// Compare open tabs before/after applying a remote collection snapshot
/// (DAV-21). Returns names of non-active tabs whose request content changed
/// or disappeared. The active tab is handled by the unsaved-edit guard.
pub fn changed_open_tabs(
    old: &[CollectionData],
    new: &[CollectionData],
    open_tabs: &[String],
    active: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let mut updated = Vec::new();
    let mut removed = Vec::new();
    for id in open_tabs {
        if active == Some(id.as_str()) {
            continue;
        }
        let before = request_in(old, id);
        let after = request_in(new, id);
        match (before, after) {
            (Some(b), None) => removed.push(b.name.clone()),
            (Some(b), Some(a)) if b != a => updated.push(a.name.clone()),
            (None, Some(a)) => updated.push(a.name.clone()),
            _ => {}
        }
    }
    (updated, removed)
}

/// Join up to four tab names for a sync notice, appending `等` when longer.
pub fn preview_tab_names(names: &[String]) -> String {
    const MAX: usize = 4;
    if names.len() <= MAX {
        names.join("、")
    } else {
        format!("{} 等", names[..MAX].join("、"))
    }
}

pub fn history_matches(entry: &HistoryEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    if entry.method.to_lowercase().contains(&q)
        || entry.url.to_lowercase().contains(&q)
        || entry.time.to_lowercase().contains(&q)
    {
        return true;
    }
    if let Some(code) = entry.status {
        if code.to_string().contains(&q) {
            return true;
        }
    }
    if entry.ok && (q == "成功" || "success".contains(&q)) {
        return true;
    }
    if !entry.ok && (q == "失败" || q == "error" || q == "fail") {
        return true;
    }
    false
}

/// Suggested request name when saving a history entry: `METHOD target` where
/// target is the last URL path segment or the host.
fn history_request_name(method: &str, url: &str) -> String {
    let method = method.trim().to_ascii_uppercase();
    let no_query = url.trim().split(['?', '#']).next().unwrap_or("");
    let without_scheme = no_query
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(no_query);
    let path = without_scheme
        .split_once('/')
        .map(|(_, path)| path)
        .unwrap_or("");
    let last = path.trim_end_matches('/').rsplit('/').next().unwrap_or("").trim();
    let target = if !last.is_empty() {
        last
    } else {
        without_scheme
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
    };
    if target.is_empty() {
        if method.is_empty() {
            "历史请求".to_string()
        } else {
            format!("{method} 请求")
        }
    } else if method.is_empty() {
        target.to_string()
    } else {
        format!("{method} {target}")
    }
}

fn parse_headers_text(text: &str) -> (Vec<KeyValue>, Vec<String>) {
    let mut headers = Vec::new();
    let mut notes = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split_once(':') {
            Some((name, value)) if !name.trim().is_empty() => {
                headers.push(KeyValue::new(name.trim(), value.trim()));
            }
            Some(_) => notes.push(format!("Headers 第 {} 行缺少名称，已忽略", idx + 1)),
            None => notes.push(format!("Headers 第 {} 行缺少冒号，已忽略", idx + 1)),
        }
    }
    (headers, notes)
}

fn now_display() -> String {
    let format = time::macros::format_description!("[month]-[day] [hour]:[minute]");
    time::OffsetDateTime::now_utc().format(format).unwrap_or_default()
}

fn now_hms() -> String {
    let format = time::macros::format_description!("[hour]:[minute]:[second]");
    time::OffsetDateTime::now_utc().format(format).unwrap_or_default()
}

/// Plain-text diagnostics report (DATA-08) including build info and the last
/// crash log, without tokens / passwords / cookie values / request bodies.
pub fn build_diagnostics_report(data_dir: &std::path::Path) -> String {
    let crash_path = apilogue_storage::crash_log_path(data_dir);
    let crash_section = match std::fs::read_to_string(&crash_path) {
        Ok(text) => format!(
            "存在（{} 字节）\n\n--- 崩溃日志 ---\n{}",
            text.len(),
            text
        ),
        Err(_) => "无".to_string(),
    };
    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!(
        "Apilogue 诊断报告\n生成时间（Unix ms）: {timestamp_ms}\n版本: {APP_VERSION}\n构建号: #{APP_BUILD_NUMBER}\nCommit: {APP_COMMIT}\n分支: {APP_BRANCH}\n平台: {} / {} ({} 位)\n数据目录: {}\n崩溃日志路径: {}\n崩溃日志: {crash_section}\n说明: 本报告不包含令牌、密码、Cookie 值或请求体。\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        usize::BITS,
        data_dir.display(),
        crash_path.display()
    )
}

#[cfg(test)]
mod tests {
    // Import explicitly: `use super::*` would pull gpui's `test` macro into scope
    // and shadow the built-in `#[test]` attribute.
    use super::{
        apply_auth, apply_mutations_to_maps, auth_data_to_postman, build_response_search,
        request_data_from_pasted, export_variable_is_masked, export_variable_value,
        redact_collection_for_export, redact_sensitive_url_for_export,
        build_export_postman_environment, build_export_dotenv_text,
        changed_open_tabs, preview_tab_names, merge_wizard_required, MergeWizardChoice,
        build_runner_html_report, build_runner_junit_report, build_runner_report,
        collection_to_postman, compose_script, curl_name_from_url, default_collections,
        default_open_tabs, describe_auth, collection_matches_filter, describe_bundle_summary,
        collection_variable_references, diff_response_bodies, effective_request_auth,
        ensure_import_folder, env_viewer_value, environment_variable_counts,
        execute_runner_request, expand_variable_references, favorite_first_order,
        detect_variable_completion, filter_variable_completions, format_request_preview_text,
        apply_runner_var_baseline, build_diagnostics_report, collection_contains_credentials,
        curl_request_contains_credentials, parse_script_memory_limit_mb, parse_script_timeout_ms,
        postman_script_compat, redact_sensitive_url, request_variable_names, resolve_runner_next,
        resolve_scope_precedence, runner_script_error, saved_runner_response,
        template_variable_names, variable_counts, first_dropped_file, RequestPreview, UpdateChannel, APP_BUILD_NUMBER,
        APP_COMMIT, APP_VERSION,
        RunnerAdvance, RunnerVarBaseline, RUNNER_SAVED_BODY_LIMIT, VariableCompletionItem,
        find_replace_matches, find_replace_matches_checked, apply_find_replace,
        apply_find_replace_checked, FindCategory,
        folder_matches_filter, folder_path_names, format_raw_headers, header_exists, hex_dump,
        history_matches, history_request_name, html_preview_text, inherited_scripts_for_request,
        json_path_child, locate_response_match, make_response_snapshot, merge_dotenv_vars,
        merge_variable_scopes,
        move_selection_index, next_response_match, next_tab_index, normalized_response_view,
        normalized_sidebar_width, parse_headers_text, parse_runner_delay, parse_runner_retries,
        runner_should_retry,
        postman_auth_to_auth_data, postman_collection_file_name, postman_environment_file_name,
        request_in, request_matches_filter, response_match_ranges, response_search_analysis,
        restore_draft, restore_trashed_entry_into, search_workspace,
        build_snippet_request, substitute_request_path_vars, absorb_set_cookie_records,
        apply_env_batch_text, apply_cookie_jar_to_headers, absorb_core_set_cookies, jar_from_script,
        format_env_batch_text, parse_env_batch_text, script_options_for_jar,
        script_options_for_core_jar, ENV_BATCH_SECRET_MASK,
        normalize_cookie_domain_input, normalize_cookie_path_input,
        toast_lifetime_ms, workspace_shortcut, ToastTone,
        WorkspaceShortcut, AuthKind, AuthLocation,
        DiffKind, HistoryEntry, RunResult, SNAPSHOT_MAX_BODY_CHARS, SearchAction, SearchKind,
        SidebarTab, VariableData,
    };
    use apilogue_storage::{BundleApplySummary, EnvironmentData, FolderData};
    use apilogue_core::{
        parse_postman_collection, parse_query, KeyValue, Method, PostmanAuth, PostmanBody,
        PostmanFormField, RequestSpec, SnippetBody, SnippetLanguage,
    };
    use apilogue_storage::{
        AuthData, CollectionData, CookieData, FormFieldData, PathVarData, RequestData,
        RequestDraftData, ResponseLayout, ResponseViewData, TrashEntry, TrashKind,
    };
    use std::collections::{BTreeMap, BTreeSet, HashSet};

    fn vars() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("token".to_string(), "t-123".to_string()),
            ("user".to_string(), "alice".to_string()),
            ("pass".to_string(), "s3cret".to_string()),
            ("tenant".to_string(), "acme".to_string()),
        ])
    }

    fn base_spec() -> RequestSpec {
        RequestSpec::new(Method::Get, "{{base_url}}/users?page=1")
    }

    #[test]
    fn bearer_auth_resolves_variables_and_adds_header() {
        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::Bearer,
            AuthLocation::Header,
            "{{token}}",
            "",
            "",
            "",
            "",
            &vars(),
            &mut warnings,
        );
        assert!(warnings.is_empty());
        assert_eq!(
            spec.headers,
            vec![KeyValue::new("Authorization", "Bearer t-123")]
        );
    }

    #[test]
    fn basic_auth_encodes_credentials_as_base64() {
        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::Basic,
            AuthLocation::Header,
            "",
            "{{user}}",
            "{{pass}}",
            "",
            "",
            &vars(),
            &mut warnings,
        );
        assert!(warnings.is_empty());
        // base64("alice:s3cret") == "YWxpY2U6czNjcmV0"
        assert_eq!(
            spec.headers,
            vec![KeyValue::new("Authorization", "Basic YWxpY2U6czNjcmV0")]
        );
    }

    #[test]
    fn api_key_can_be_added_as_header_or_query() {
        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::ApiKey,
            AuthLocation::Header,
            "",
            "",
            "",
            "X-API-Key",
            "{{token}}",
            &vars(),
            &mut warnings,
        );
        assert!(warnings.is_empty());
        assert_eq!(spec.headers, vec![KeyValue::new("X-API-Key", "t-123")]);

        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::ApiKey,
            AuthLocation::Query,
            "",
            "",
            "",
            "api_key",
            "{{tenant}}",
            &vars(),
            &mut warnings,
        );
        assert!(warnings.is_empty());
        assert!(spec.headers.is_empty());
        assert!(spec.url.contains("page=1"), "url={}", spec.url);
        assert!(spec.url.contains("api_key=acme"), "url={}", spec.url);
        assert_eq!(parse_query(&spec.url).len(), 2);
    }

    #[test]
    fn manual_authorization_header_takes_precedence() {
        let mut spec = base_spec();
        spec.headers
            .push(KeyValue::new("authorization", "Token manual"));
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::Bearer,
            AuthLocation::Header,
            "{{token}}",
            "",
            "",
            "",
            "",
            &vars(),
            &mut warnings,
        );
        assert_eq!(spec.headers.len(), 1);
        assert_eq!(spec.headers[0].value, "Token manual");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Authorization"));
    }

    #[test]
    fn missing_auth_variable_is_reported_and_empty_token_is_skipped() {
        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::Bearer,
            AuthLocation::Header,
            "{{nope}}",
            "",
            "",
            "",
            "",
            &vars(),
            &mut warnings,
        );
        assert!(spec.headers.is_empty());
        assert!(warnings.iter().any(|w| w.contains("nope")));

        let cyclic = BTreeMap::from([
            ("a".to_string(), "{{b}}".to_string()),
            ("b".to_string(), "{{a}}".to_string()),
        ]);
        let mut spec = base_spec();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::Bearer,
            AuthLocation::Header,
            "{{a}}",
            "",
            "",
            "",
            "",
            &cyclic,
            &mut warnings,
        );
        assert!(spec.headers.is_empty());
        assert!(warnings
            .iter()
            .any(|w| w.contains("循环引用：a → b → a")));
    }

    #[test]
    fn default_collections_have_unique_ids_and_open_tabs() {
        let collections = default_collections();
        assert!(collections.len() >= 3);
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for col in &collections {
            assert!(ids.insert(col.id.clone()), "duplicate collection id {}", col.id);
            assert!(!col.requests.is_empty());
            for req in &col.requests {
                assert!(ids.insert(req.id.clone()), "duplicate request id {}", req.id);
                assert!(names.insert(req.name.clone()), "duplicate request name {}", req.name);
                assert!(Method::from_name(&req.method).is_some());
            }
        }
        let active = request_in(&collections, "req-users-create").unwrap();
        assert_eq!(active.method, "POST");
        assert!(serde_json::from_str::<serde_json::Value>(&active.body_text).is_ok());

        // COL-06: sample collections ship collection variables and requests inherit auth.
        let users = collections
            .iter()
            .find(|c| c.id == "col-users")
            .expect("users collection");
        assert!(users.variables.iter().any(|v| v.key == "user_id" && v.enabled));
        assert!(users.requests.iter().all(|r| r.auth.kind == "inherit"));
        let auth_col = collections
            .iter()
            .find(|c| c.id == "col-auth")
            .expect("auth collection");
        assert!(auth_col
            .variables
            .iter()
            .any(|v| v.key == "refresh_token" && v.secret));

        let tabs = default_open_tabs(&collections);
        assert_eq!(tabs.first().map(String::as_str), Some("req-users-create"));
        assert_eq!(tabs.len(), 3);
        assert!(tabs.iter().all(|id| request_in(&collections, id).is_some()));
    }

    #[test]
    fn curl_name_suggestion_uses_last_path_segment_or_host() {
        assert_eq!(
            curl_name_from_url("https://api.example.com/v1/users?page=2"),
            "users"
        );
        assert_eq!(
            curl_name_from_url("https://api.example.com/v1/orders/"),
            "orders"
        );
        assert_eq!(
            curl_name_from_url("https://api.example.com?x=1"),
            "api.example.com"
        );
        assert_eq!(curl_name_from_url("{{base_url}}/v1/users"), "users");
        assert_eq!(curl_name_from_url(""), "cURL 导入");
    }

    #[test]
    fn header_lookup_is_case_insensitive_and_skips_disabled() {
        let headers = vec![
            KeyValue {
                name: "Authorization".into(),
                value: "Bearer a".into(),
                enabled: false,
            },
            KeyValue::new("X-Tenant-Id", "acme"),
        ];
        assert!(!header_exists(&headers, "authorization"));
        assert!(header_exists(&headers, "x-tenant-id"));
        assert!(!header_exists(&headers, "missing"));
    }

    fn history_entry(method: &str, url: &str, status: Option<u16>, ok: bool) -> HistoryEntry {
        HistoryEntry {
            method: method.into(),
            url: url.into(),
            status,
            elapsed_ms: Some(12),
            ok,
            time: "12-26 16:40".into(),
            timestamp_ms: 0,
            request: None,
        }
    }

    #[test]
    fn history_search_matches_method_url_status_and_result() {
        let get = history_entry("GET", "{{base_url}}/v1/users?page=2", Some(200), true);
        let bad = history_entry("POST", "{{base_url}}/v1/orders", None, false);
        assert!(history_matches(&get, ""));
        assert!(history_matches(&get, "get"));
        assert!(history_matches(&get, "USERS"));
        assert!(history_matches(&get, "200"));
        assert!(history_matches(&get, "成功"));
        assert!(!history_matches(&get, "orders"));
        assert!(history_matches(&bad, "post"));
        assert!(history_matches(&bad, "失败"));
        assert!(!history_matches(&bad, "201"));
    }

    #[test]
    fn history_request_name_uses_path_segment_or_host() {
        assert_eq!(
            history_request_name("post", "{{base_url}}/v1/users?page=2"),
            "POST users"
        );
        assert_eq!(
            history_request_name("GET", "https://api.example.com/v1/orders/"),
            "GET orders"
        );
        assert_eq!(
            history_request_name("GET", "https://api.example.com"),
            "GET api.example.com"
        );
        assert_eq!(history_request_name("", ""), "历史请求");
    }

    #[test]
    fn next_tab_index_selects_neighbor_or_previous() {
        assert_eq!(next_tab_index(0, 0), None);
        assert_eq!(next_tab_index(3, 1), Some(1));
        assert_eq!(next_tab_index(2, 5), Some(1));
        assert_eq!(next_tab_index(1, 0), Some(0));
    }

    #[test]
    fn runner_report_json_sums_results_and_keeps_assertions() {
        let ok = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r1".into(),
            request_name: "查询用户".into(),
            method: "GET".into(),
            url: "https://api.example.com/users".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(40),
            ok: true,
            skipped: false,
            error: None,
            tests: vec![apilogue_script::TestResult {
                name: "status 200".into(),
                passed: true,
                error: None,
                skipped: false,
                line: None,
            }],
            logs: vec![apilogue_script::ConsoleEntry {
                level: "log".into(),
                message: "hi".into(),
            }],
            response: None,
        };
        let bad = RunResult {
            iteration: 2,
            attempt: 1,
            request_id: "r2".into(),
            request_name: "创建用户".into(),
            method: "POST".into(),
            url: "https://api.example.com/users".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(80),
            ok: true,
            skipped: false,
            error: None,
            tests: vec![apilogue_script::TestResult {
                name: "status 201".into(),
                passed: false,
                error: Some("期望 200 等于 201".into()),
                skipped: false,
                line: Some(2),
            }],
            logs: vec![],
            response: None,
        };
        // Results are stored newest-first; export should be chronological.
        let report = build_runner_report("用户服务", "开发环境", 2, &[bad, ok]);
        let value: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(value["collection"], "用户服务");
        assert_eq!(value["environment"], "开发环境");
        assert_eq!(value["summary"]["total"], 2);
        assert_eq!(value["summary"]["passed"], 1);
        assert_eq!(value["summary"]["failed"], 1);
        assert_eq!(value["summary"]["assertions_total"], 2);
        assert_eq!(value["summary"]["assertions_passed"], 1);
        assert_eq!(value["summary"]["avg_elapsed_ms"], 60);
        assert_eq!(value["results"][0]["request"], "查询用户");
        assert_eq!(value["results"][0]["passed"], true);
        assert_eq!(value["results"][0]["logs"][0]["message"], "hi");
        assert_eq!(value["results"][1]["request"], "创建用户");
        assert_eq!(value["results"][1]["passed"], false);
        assert_eq!(value["results"][1]["assertions"][0]["passed"], false);
        assert_eq!(value["results"][1]["assertions"][0]["line"], 2);
        assert_eq!(value["results"][1]["assertions"][0]["skipped"], false);
    }

    #[test]
    fn raw_headers_and_html_preview_helpers_are_safe_and_readable() {
        let raw = format_raw_headers(
            "HTTP/2",
            204,
            "",
            &[
                ("Content-Type".into(), "text/plain".into()),
                ("Set-Cookie".into(), "sid=1; Path=/".into()),
            ],
        );
        assert_eq!(
            raw,
            "HTTP/2 204\r\nContent-Type: text/plain\r\nSet-Cookie: sid=1; Path=/\r\n"
        );
        assert_eq!(
            format_raw_headers("", 200, "OK", &[]),
            "HTTP/1.1 200 OK\r\n"
        );

        let html = r#"<html><head><title>页面</title><style>body{color:red}</style>
<script>alert('xss')</script></head><body>
<h1>标题 &amp; 1</h1><p>第一段&nbsp;文本<br>换行</p>
<ul><li>项目 <b>一</b></li><li>项目二</li></ul>
<table><tr><td>A</td><td>B</td></tr></table>
<a href="https://example.com">链接</a><!-- comment -->
</body></html>"#;
        let text = html_preview_text(html);
        assert!(text.contains("标题 & 1"), "{text}");
        assert!(text.contains("第一段 文本\n换行"), "{text}");
        assert!(text.contains("• 项目 一"), "{text}");
        assert!(text.contains("• 项目二"), "{text}");
        assert!(text.contains("A B"), "{text}");
        assert!(text.contains("链接"), "{text}");
        assert!(!text.contains("xss"), "{text}");
        assert!(!text.contains("color:red"), "{text}");
        assert!(!text.contains("comment"), "{text}");
        assert_eq!(
            html_preview_text("<p>&#20320;&#x597D; &lt;x&gt; &#x1F600;</p>"),
            "你好 <x> 😀"
        );
        assert_eq!(html_preview_text("<div>只有标签</div>"), "只有标签");
        assert_eq!(html_preview_text("<script>only()</script>"), "");
    }

    #[test]
    fn runner_delay_input_parses_clamps_and_falls_back_to_zero() {
        assert_eq!(parse_runner_delay("0"), 0);
        assert_eq!(parse_runner_delay(" 250 "), 250);
        assert_eq!(parse_runner_delay("60000"), 60_000);
        assert_eq!(parse_runner_delay("999999"), 60_000);
        assert_eq!(parse_runner_delay("-10"), 0);
        assert_eq!(parse_runner_delay("abc"), 0);
        assert_eq!(parse_runner_delay(""), 0);
    }

    #[test]
    fn runner_html_and_junit_reports_escape_content_and_keep_chronological_order() {
        let ok = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r1".into(),
            request_name: "查询 <用户> & \"全部\"".into(),
            method: "GET".into(),
            url: "https://api.example.com/users?a=1&b=2".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(40),
            ok: true,
            skipped: false,
            error: None,
            tests: vec![apilogue_script::TestResult {
                name: "status".into(),
                passed: true,
                error: None,
                skipped: false,
                line: None,
            }],
            logs: Vec::new(),
            response: None,
        };
        let bad = RunResult {
            iteration: 2,
            attempt: 1,
            request_id: "r2".into(),
            request_name: "创建 <script>".into(),
            method: "POST".into(),
            url: "https://api.example.com/users".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(80),
            ok: true,
            skipped: false,
            error: None,
            tests: vec![apilogue_script::TestResult {
                name: "status 201".into(),
                passed: false,
                error: Some("期望 200 < 201 & 失败".into()),
                skipped: false,
                line: None,
            }],
            logs: Vec::new(),
            response: None,
        };
        let results = vec![bad, ok.clone()];

        let junit = build_runner_junit_report("<集合>", "开发&环境", 2, &results);
        assert!(junit.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(junit.contains(
            "<testsuites name=\"Apilogue Runner\" tests=\"2\" failures=\"1\" errors=\"0\" time=\"0.120\">"
        ));
        assert!(junit.contains("name=\"&lt;集合&gt; · 开发&amp;环境 · 2 次迭代\""));
        assert!(junit.contains("classname=\"&lt;集合&gt;.查询 &lt;用户&gt; &amp; &quot;全部&quot;\""));
        assert!(junit.contains("name=\"创建 &lt;script&gt; [迭代 2]\""));
        assert!(junit.contains("<failure message=\"断言失败「status 201」：期望 200 &lt; 201 &amp; 失败\""));
        assert!(junit.contains("time=\"0.040\""));
        assert!(junit.contains("time=\"0.080\""));
        // Chronological order: iteration 1 before iteration 2 even though stored newest-first.
        let first = junit.find("查询 &lt;用户&gt;").unwrap();
        let second = junit.find("创建 &lt;script&gt;").unwrap();
        assert!(first < second);
        assert_eq!(junit.matches("<testcase ").count(), 2);

        let html = build_runner_html_report("<集合>", "开发&环境", 2, &results);
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<title>集合运行报告 · &lt;集合&gt;</title>"));
        assert!(html.contains("集合：&lt;集合&gt; · 环境：开发&amp;环境 · 迭代：2"));
        assert!(html.contains("查询 &lt;用户&gt; &amp; &quot;全部&quot;"));
        assert!(html.contains("创建 &lt;script&gt;"));
        assert!(html.contains("期望 200 &lt; 201 &amp; 失败"));
        assert!(html.contains("https://api.example.com/users?a=1&amp;b=2"));
        assert!(html.contains("1/2"));
        assert!(html.contains("平均耗时"));
        assert!(html.contains("60 ms"));
        assert!(!html.contains("<script>"));
        assert_eq!(html.matches("class=\"pass-row\"").count(), 1);
        assert_eq!(html.matches("class=\"fail-row\"").count(), 1);
    }

    #[test]
    fn runner_reports_mark_skipped_results() {
        let skipped = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r1".into(),
            request_name: "跳过 <请求>".into(),
            method: "GET".into(),
            url: "https://example.com/skip".into(),
            status: None,
            status_text: "已跳过".into(),
            elapsed_ms: None,
            ok: true,
            skipped: true,
            error: None,
            tests: Vec::new(),
            logs: Vec::new(),
            response: None,
        };
        assert!(!skipped.passed());
        let report = build_runner_report("集合", "环境", 1, std::slice::from_ref(&skipped));
        let value: serde_json::Value = serde_json::from_str(&report).unwrap();
        assert_eq!(value["summary"]["skipped"], 1);
        assert_eq!(value["summary"]["failed"], 0);
        assert_eq!(value["summary"]["passed"], 0);
        assert_eq!(value["results"][0]["skipped"], true);

        let junit = build_runner_junit_report("集合", "环境", 1, std::slice::from_ref(&skipped));
        assert!(junit.contains("failures=\"0\""));
        assert!(junit.contains("skipped=\"1\""));
        assert!(junit.contains("<skipped message=\"pm.execution.skipRequest\"/>"));
        assert!(junit.contains("跳过 &lt;请求&gt; [迭代 1]"));

        let html = build_runner_html_report("集合", "环境", 1, std::slice::from_ref(&skipped));
        assert!(html.contains("class=\"skip-row\""));
        assert!(html.contains(">跳过<"));
        assert!(html.contains("跳过 &lt;请求&gt;"));
    }

    #[test]
    fn postman_script_compat_collects_collection_and_request_scripts() {
        let json = r##"{
          "info": {"name": "兼容测试", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"},
          "event": [
            {"listen": "prerequest", "script": {"exec": ["pm.environment.set('a', '1');"]}},
            {"listen": "test", "script": {"exec": ["pm.test('ok', () => pm.expect(1).to.equal(1));"]}}
          ],
          "item": [
            {"name": "请求一", "request": {"method": "GET", "url": "https://example.com/a"}, "event": [
              {"listen": "prerequest", "script": {"exec": ["const _ = require('lodash/get');", "require('left-pad');"]}},
              {"listen": "test", "script": {"exec": ["const CryptoJS = require('crypto-js');", "CryptoJS.AES.encrypt('x', 'k');"]}}
            ]}
          ]
        }"##;
        let collection = parse_postman_collection(json).expect("parse collection");
        let report = postman_script_compat(&collection);
        assert_eq!(report.scripts_scanned, 4);
        let modules: Vec<(&str, bool)> = report
            .require_modules
            .iter()
            .map(|m| (m.name.as_str(), m.supported))
            .collect();
        assert_eq!(
            modules,
            vec![
                ("lodash/get", true),
                ("left-pad", false),
                ("crypto-js", true)
            ]
        );
        assert_eq!(report.warnings.len(), 2);
        assert!(report.warnings.iter().any(|w| w.contains("请求一 · Pre-request")
            && w.contains("left-pad")));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.contains("请求一 · Tests") && w.contains("CryptoJS.AES")));
        assert_eq!(report.issues_count(), 2);
    }

    #[test]
    fn runner_retries_parse_clamp_and_should_retry_failed_attempts() {
        assert_eq!(parse_runner_retries("0"), 0);
        assert_eq!(parse_runner_retries(" 3 "), 3);
        assert_eq!(parse_runner_retries("99"), 10);
        assert_eq!(parse_runner_retries("-2"), 0);
        assert_eq!(parse_runner_retries("abc"), 0);
        assert_eq!(parse_runner_retries(""), 0);

        let failed = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r".into(),
            request_name: "r".into(),
            method: "GET".into(),
            url: "https://example.com".into(),
            status: Some(500),
            status_text: "Server Error".into(),
            elapsed_ms: Some(1),
            ok: true,
            skipped: false,
            error: Some("server error".into()),
            tests: Vec::new(),
            logs: Vec::new(),
            response: None,
        };
        assert!(runner_should_retry(&failed, 1, 2));
        assert!(runner_should_retry(&failed, 2, 2));
        assert!(!runner_should_retry(&failed, 3, 2));
        assert!(!runner_should_retry(&failed, 1, 0));
        let passed = RunResult {
            error: None,
            ..failed.clone()
        };
        assert!(passed.passed());
        assert!(!runner_should_retry(&passed, 1, 2));
        let skipped = RunResult {
            skipped: true,
            ..failed.clone()
        };
        assert!(!runner_should_retry(&skipped, 1, 2));
    }

    #[test]
    fn update_channel_roundtrips_and_build_info_is_populated() {
        assert_eq!(UpdateChannel::from_id("stable"), UpdateChannel::Stable);
        assert_eq!(UpdateChannel::from_id("beta"), UpdateChannel::Beta);
        assert_eq!(UpdateChannel::from_id(" BETA "), UpdateChannel::Beta);
        assert_eq!(UpdateChannel::from_id("nightly"), UpdateChannel::Nightly);
        assert_eq!(UpdateChannel::from_id("unknown"), UpdateChannel::Stable);
        assert_eq!(UpdateChannel::from_id(""), UpdateChannel::Stable);
        for channel in UpdateChannel::ALL {
            assert_eq!(UpdateChannel::from_id(channel.id()), channel);
            assert!(!channel.label().is_empty());
            assert!(!channel.description().is_empty());
        }
        assert!(!APP_VERSION.is_empty());
        assert!(!APP_COMMIT.is_empty());
        assert!(!APP_BUILD_NUMBER.is_empty());
    }

    #[test]
    fn merge_wizard_is_required_only_for_unconfirmed_divergent_remotes() {
        // Both sides have different data and the wizard was never completed.
        assert!(merge_wizard_required(false, true, false));
        // Confirmed once → later syncs follow the conflict policy directly.
        assert!(!merge_wizard_required(true, true, false));
        // Empty remote initializes via direct upload (MKCOL + upload).
        assert!(!merge_wizard_required(false, false, false));
        // Identical content needs no merge choice.
        assert!(!merge_wizard_required(false, true, true));
        // Distinct wizard choices stay distinct (used for id routing).
        let choices = [
            MergeWizardChoice::Newer,
            MergeWizardChoice::LocalFirst,
            MergeWizardChoice::RemoteFirst,
            MergeWizardChoice::KeepBoth,
        ];
        for (i, a) in choices.iter().enumerate() {
            for (j, b) in choices.iter().enumerate() {
                assert_eq!(i == j, a == b);
            }
        }
    }

    #[test]
    fn changed_open_tabs_detects_remote_edits_and_deletions() {
        let old = default_collections();
        let mut new = old.clone();
        let active_id = new[0].requests[0].id.clone();
        let updated_id = new[0].requests[1].id.clone();
        let removed_id = new[0].requests[2].id.clone();
        let untouched_id = new[0].requests[3].id.clone();
        new[0].requests[1].body_text = "{\"changed\":true}".into();
        new[0].requests.retain(|r| r.id != removed_id);
        let open_tabs = vec![
            active_id.clone(),
            updated_id.clone(),
            removed_id.clone(),
            untouched_id.clone(),
        ];
        let (updated, removed) =
            changed_open_tabs(&old, &new, &open_tabs, Some(&active_id));
        assert_eq!(updated, vec![new[0].requests[1].name.clone()]);
        assert_eq!(removed, vec![old[0].requests[2].name.clone()]);

        // The active tab is reported through the unsaved-edit guard instead.
        let mut new_active = new.clone();
        new_active[0].requests[0].body_text = "{\"active\":true}".into();
        let (updated, removed) =
            changed_open_tabs(&old, &new_active, &open_tabs, Some(&active_id));
        assert!(
            updated.iter().all(|name| name != &new_active[0].requests[0].name),
            "{updated:?}"
        );
        assert_eq!(removed, vec![old[0].requests[2].name.clone()]);

        assert_eq!(preview_tab_names(&["A".into(), "B".into()]), "A、B");
        let many: Vec<String> = (1..=6).map(|i| format!("R{i}")).collect();
        assert_eq!(preview_tab_names(&many), "R1、R2、R3、R4 等");
    }

    #[test]
    fn export_redaction_masks_literal_secrets_and_keeps_templates() {
        let mut collection = default_collections().into_iter().next().unwrap();
        collection.auth = AuthData {
            kind: "bearer".into(),
            token: "literal-collection-token".into(),
            ..AuthData::default()
        };
        collection.variables = vec![
            apilogue_storage::VariableData {
                key: "secret_var".into(),
                value: "top-secret".into(),
                description: String::new(),
                secret: true,
                enabled: true,
            },
            apilogue_storage::VariableData {
                key: "db_password".into(),
                value: "hunter2".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            },
            apilogue_storage::VariableData {
                key: "api_token".into(),
                value: "{{token}}".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            },
            apilogue_storage::VariableData {
                key: "base_url".into(),
                value: "https://api.example.com".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            },
        ];
        let req = collection.requests.first_mut().unwrap();
        req.name = "脱敏测试".into();
        req.method = "POST".into();
        req.url = "https://alice:pw123@api.example.com/v1/users?api_key=lit-key&access_token={{token}}&page=2".into();
        req.headers_text = "Authorization: Bearer header-secret\nX-Api-Key: {{api_key}}\nX-Trace: trace-1\n# Authorization: Bearer comment".into();
        req.auth = AuthData {
            kind: "basic".into(),
            username: "alice".into(),
            password: "request-password".into(),
            ..AuthData::default()
        };

        let (redacted, changed) = redact_collection_for_export(&collection);
        assert!(changed);
        let json = apilogue_core::export_postman_collection(&collection_to_postman(&redacted));
        for secret in [
            "literal-collection-token",
            "top-secret",
            "hunter2",
            "pw123",
            "lit-key",
            "header-secret",
            "request-password",
        ] {
            assert!(!json.contains(secret), "secret leaked: {secret}\n{json}");
        }
        assert!(json.contains("{{token}}"), "{json}");
        assert!(json.contains("{{api_key}}"), "{json}");
        assert!(json.contains("***"), "{json}");
        assert!(json.contains("trace-1"), "{json}");
        assert!(json.contains("https://api.example.com"), "{json}");
        assert!(json.contains("api_key=***"), "{json}");
        assert!(json.contains("access_token={{token}}"), "{json}");

        assert_eq!(
            redact_sensitive_url_for_export("https://u:p@h/x?token=abc&k={{t}}&x=1"),
            "https://u:***@h/x?token=***&k={{t}}&x=1"
        );

        // With the include switch on the original collection exports as-is.
        let full = apilogue_core::export_postman_collection(&collection_to_postman(&collection));
        assert!(full.contains("literal-collection-token"));
        assert!(full.contains("top-secret"));
        assert!(full.contains("hunter2"));
        assert!(full.contains("lit-key"));
        assert!(full.contains("request-password"));
    }

    #[test]
    fn export_variable_redaction_handles_secret_flags_sensitive_keys_and_templates() {
        let mk = |key: &str, value: &str, secret: bool| apilogue_storage::VariableData {
            key: key.into(),
            value: value.into(),
            description: String::new(),
            secret,
            enabled: true,
        };
        let secret = mk("plain", "s3cr3t", true);
        let sensitive_key = mk("db_password", "hunter2", false);
        let template = mk("api_token", "{{token}}", false);
        let normal = mk("base_url", "https://api.example.com", false);
        let empty_secret = mk("empty_secret", "", true);
        assert!(export_variable_is_masked(&secret));
        assert_eq!(export_variable_value(&secret, false), "***");
        assert_eq!(export_variable_value(&secret, true), "s3cr3t");
        assert!(export_variable_is_masked(&sensitive_key));
        assert_eq!(export_variable_value(&sensitive_key, false), "***");
        assert_eq!(export_variable_value(&sensitive_key, true), "hunter2");
        assert!(!export_variable_is_masked(&template));
        assert_eq!(export_variable_value(&template, false), "{{token}}");
        assert!(!export_variable_is_masked(&normal));
        assert_eq!(export_variable_value(&normal, false), "https://api.example.com");
        assert!(!export_variable_is_masked(&empty_secret));
        assert_eq!(export_variable_value(&empty_secret, false), "");
        assert!(export_variable_is_masked(&mk("x_api_key", "abc", false)));
        assert!(export_variable_is_masked(&mk("access_token", "abc", false)));
        assert!(!export_variable_is_masked(&mk("tenant_id", "acme", false)));

        let env = apilogue_core::PostmanEnvironment {
            name: "dev".into(),
            scope: "environment".into(),
            values: vec![
                apilogue_core::PostmanEnvValue {
                    key: "db_password".into(),
                    value: export_variable_value(&sensitive_key, false),
                    secret: false,
                    enabled: true,
                },
                apilogue_core::PostmanEnvValue {
                    key: "base_url".into(),
                    value: export_variable_value(&normal, false),
                    secret: false,
                    enabled: true,
                },
            ],
            skipped: 0,
        };
        let json = apilogue_core::export_postman_environment(&env);
        assert!(json.contains("\"***\""), "{json}");
        assert!(!json.contains("hunter2"), "{json}");
        assert!(json.contains("https://api.example.com"), "{json}");

        let vars = vec![
            mk("base_url", "https://api.example.com", false),
            mk("db_password", "hunter2", false),
            mk("token", "tok-123", true),
            mk("template_var", "{{token}}", true),
            apilogue_storage::VariableData {
                enabled: false,
                ..mk("disabled_secret", "hidden-value", true)
            },
        ];
        let (text, exported, skipped, masked) = build_export_dotenv_text("开发", &vars, false);
        assert_eq!((exported, skipped, masked), (4, 1, 2));
        assert!(text.contains("db_password=***"), "{text}");
        assert!(text.contains("token=***"), "{text}");
        assert!(text.contains("base_url=https://api.example.com"), "{text}");
        assert!(text.contains("template_var={{token}}"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
        assert!(!text.contains("tok-123"), "{text}");
        assert!(!text.contains("hidden-value"), "{text}");
        let (raw_text, _, _, raw_masked) = build_export_dotenv_text("开发", &vars, true);
        assert_eq!(raw_masked, 0);
        assert!(raw_text.contains("db_password=hunter2"), "{raw_text}");
        assert!(raw_text.contains("token=tok-123"), "{raw_text}");

        let built_env = build_export_postman_environment("开发", false, &vars, false);
        let env_json = apilogue_core::export_postman_environment(&built_env);
        assert!(env_json.contains("\"***\""), "{env_json}");
        assert!(!env_json.contains("hunter2"), "{env_json}");
        assert!(!env_json.contains("tok-123"), "{env_json}");
        assert!(!env_json.contains("hidden-value"), "{env_json}");
        assert!(env_json.contains("{{token}}"), "{env_json}");
        let full_env = build_export_postman_environment("开发", false, &vars, true);
        assert!(apilogue_core::export_postman_environment(&full_env).contains("hunter2"));
    }

    #[test]
    fn smart_paste_builds_requests_from_curl_http_and_url() {
        let curl = apilogue_core::detect_pasted_request(
            "curl -X PUT 'https://api.example.com/v1/items/42?x=1' -H 'X-Token: abc' -u ada:secret --data-raw '{\"ok\":true}'",
        )
        .unwrap();
        let req = request_data_from_pasted(&curl, "req-paste".into());
        assert_eq!(req.id, "req-paste");
        assert_eq!(req.name, "42");
        assert_eq!(req.method, "PUT");
        assert_eq!(req.url, "https://api.example.com/v1/items/42?x=1");
        assert_eq!(req.headers_text, "X-Token: abc");
        assert_eq!(req.body_mode, "raw");
        assert_eq!(req.body_text, "{\"ok\":true}");
        assert_eq!(req.auth.kind, "basic");
        assert_eq!(req.auth.username, "ada");
        assert_eq!(req.auth.password, "secret");
        assert_eq!(req.timeout_ms, 30_000);
        assert!(!req.follow_redirects);

        let http = apilogue_core::detect_pasted_request(
            "POST /v1/users HTTP/1.1\r\nHost: api.example.com:8080\r\nContent-Type: application/json\r\nContent-Length: 9\r\nAuthorization: Bearer t\r\n\r\n{\"a\": 1}",
        )
        .unwrap();
        let req = request_data_from_pasted(&http, "req-http".into());
        assert_eq!(req.name, "users");
        assert_eq!(req.method, "POST");
        assert_eq!(req.url, "http://api.example.com:8080/v1/users");
        assert_eq!(
            req.headers_text,
            "Content-Type: application/json\nAuthorization: Bearer t"
        );
        assert_eq!(req.body_mode, "raw");
        assert_eq!(req.body_text, "{\"a\": 1}");
        assert_eq!(req.auth.kind, "none");
        assert!(req.follow_redirects);

        let form = apilogue_core::detect_pasted_request(
            "curl https://api.example.com/upload -F file=@a.png -F note=hi",
        )
        .unwrap();
        let req = request_data_from_pasted(&form, "req-form".into());
        assert_eq!(req.name, "upload");
        assert_eq!(req.body_mode, "form_data");
        assert_eq!(req.form_fields.len(), 2);
        assert!(req.form_fields[0].is_file);
        assert_eq!(req.form_fields[0].key, "file");
        assert_eq!(req.form_fields[0].value, "a.png");
        assert_eq!(req.form_fields[1].key, "note");
        assert!(!req.form_fields[1].is_file);

        let encoded = apilogue_core::detect_pasted_request(
            "curl https://api.example.com/token --data-urlencode grant_type=password --data-urlencode username=ada",
        )
        .unwrap();
        let req = request_data_from_pasted(&encoded, "req-encoded".into());
        assert_eq!(req.body_mode, "urlencoded");
        assert_eq!(req.form_fields.len(), 2);
        assert_eq!(req.form_fields[0].key, "grant_type");

        let binary = apilogue_core::detect_pasted_request(
            "curl -X PUT https://api.example.com/blob --data-binary @payload.bin -L --max-time 45",
        )
        .unwrap();
        let req = request_data_from_pasted(&binary, "req-binary".into());
        assert_eq!(req.body_mode, "binary");
        assert_eq!(req.binary_path, "payload.bin");
        assert!(req.follow_redirects);
        assert_eq!(req.timeout_ms, 45_000);

        let url = apilogue_core::detect_pasted_request("https://api.example.com/v1/orders?page=2")
            .unwrap();
        let req = request_data_from_pasted(&url, "req-url".into());
        assert_eq!(req.method, "GET");
        assert_eq!(req.name, "orders");
        assert_eq!(req.body_mode, "none");
        assert!(req.body_text.is_empty());
        assert!(req.headers_text.is_empty());
        assert_eq!(req.auth.kind, "none");
    }

    #[test]
    fn diagnostics_report_contains_build_info_and_crash_log() {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-diag-report-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty = build_diagnostics_report(&dir);
        assert!(empty.contains(APP_VERSION), "{empty}");
        assert!(empty.contains(APP_COMMIT), "{empty}");
        assert!(empty.contains("崩溃日志: 无"), "{empty}");
        assert!(empty.contains("不包含令牌"), "{empty}");

        apilogue_storage::write_crash_report(
            &dir,
            "boom-report-test",
            "src/lib.rs:1:2",
            "frame 0",
            123,
        )
        .unwrap();
        let report = build_diagnostics_report(&dir);
        assert!(report.contains("boom-report-test"), "{report}");
        assert!(report.contains("src/lib.rs:1:2"), "{report}");
        assert!(report.contains("crash.log"), "{report}");
        assert!(report.contains("--- 崩溃日志 ---"), "{report}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sensitive_url_redaction_and_credential_reminders() {
        assert_eq!(
            redact_sensitive_url(
                "https://user:pass@example.com/a?token=abc&x=1&api_key=xyz#frag"
            ),
            "https://user:***@example.com/a?token=***&x=1&api_key=***#frag"
        );
        assert_eq!(
            redact_sensitive_url("https://example.com/users?id=1&page=2"),
            "https://example.com/users?id=1&page=2"
        );
        assert_eq!(
            redact_sensitive_url(
                "http://example.com/?Access_Token=abc&empty=&flag&password="
            ),
            "http://example.com/?Access_Token=***&empty=&flag&password="
        );
        assert_eq!(redact_sensitive_url("https://example.com/path"), "https://example.com/path");
        assert_eq!(redact_sensitive_url(""), "");

        let mut curl = apilogue_core::CurlRequest::default();
        assert!(!curl_request_contains_credentials(&curl));
        curl.headers.push(KeyValue::new("Accept", "application/json"));
        assert!(!curl_request_contains_credentials(&curl));
        curl.headers.push(KeyValue::new("Authorization", "Bearer secret"));
        assert!(curl_request_contains_credentials(&curl));
        let mut curl_basic = apilogue_core::CurlRequest::default();
        curl_basic.basic_auth = Some(("alice".into(), "s3cret".into()));
        assert!(curl_request_contains_credentials(&curl_basic));
        let mut curl_query = apilogue_core::CurlRequest::default();
        curl_query.url = "https://example.com/?access_token=abc".into();
        assert!(curl_request_contains_credentials(&curl_query));

        let mut collection = CollectionData {
            id: "c".into(),
            name: "col".into(),
            ..Default::default()
        };
        assert!(!collection_contains_credentials(&collection));
        let mut request = RequestData {
            id: "r".into(),
            name: "r".into(),
            method: "GET".into(),
            url: "https://example.com/users?id=1".into(),
            ..Default::default()
        };
        collection.requests.push(request.clone());
        assert!(!collection_contains_credentials(&collection));
        request.auth.token = "literal-token".into();
        collection.requests = vec![request.clone()];
        assert!(collection_contains_credentials(&collection));
        request.auth.token = "{{token}}".into();
        request.headers_text = "Authorization: Bearer {{token}}".into();
        collection.requests = vec![request.clone()];
        assert!(!collection_contains_credentials(&collection));
        request.headers_text = "X-Api-Key: literal-key".into();
        collection.requests = vec![request.clone()];
        assert!(collection_contains_credentials(&collection));
        request.headers_text.clear();
        request.url = "https://example.com/users?api_key=abc".into();
        collection.requests = vec![request];
        assert!(collection_contains_credentials(&collection));
        collection.requests.clear();
        collection.variables.push(VariableData {
            key: "API_SECRET".into(),
            value: "shh".into(),
            description: String::new(),
            secret: true,
            enabled: true,
        });
        assert!(collection_contains_credentials(&collection));
    }

    #[test]
    fn runner_reports_include_saved_response_and_truncate_long_bodies() {
        let long_body = "a".repeat(RUNNER_SAVED_BODY_LIMIT + 5);
        let truncated = saved_runner_response(
            201,
            "Created",
            &[("Content-Type".into(), "text/plain".into())],
            &long_body,
            12,
        );
        assert_eq!(truncated.body.chars().count(), RUNNER_SAVED_BODY_LIMIT);
        assert!(truncated.body_truncated);
        assert_eq!(truncated.status, 201);
        assert_eq!(truncated.headers.len(), 1);

        let short = saved_runner_response(200, "OK", &[], "<ok & done>", 7);
        assert!(!short.body_truncated);
        assert_eq!(short.body, "<ok & done>");

        let result = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r1".into(),
            request_name: "查询".into(),
            method: "GET".into(),
            url: "https://example.com".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(7),
            ok: true,
            skipped: false,
            error: None,
            tests: Vec::new(),
            logs: Vec::new(),
            response: Some(short),
        };
        let json = build_runner_report("集合", "环境", 1, std::slice::from_ref(&result));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["results"][0]["response"]["status"], 200);
        assert_eq!(value["results"][0]["response"]["body"], "<ok & done>");
        assert_eq!(value["results"][0]["response"]["body_truncated"], false);

        let html = build_runner_html_report("集合", "环境", 1, std::slice::from_ref(&result));
        assert!(html.contains("resp-body"));
        assert!(html.contains("&lt;ok &amp; done&gt;"));
        assert!(html.contains("已保存响应 · HTTP 200 OK"));

        let junit = build_runner_junit_report("集合", "环境", 1, std::slice::from_ref(&result));
        assert!(junit.contains("<system-out>&lt;ok &amp; done&gt;</system-out>"));
    }

    #[test]
    fn runner_variable_baseline_restores_env_globals_and_collections() {
        let var = |key: &str, value: &str| VariableData {
            key: key.into(),
            value: value.into(),
            description: String::new(),
            secret: false,
            enabled: true,
        };
        let mut envs = vec![EnvironmentData {
            id: "e1".into(),
            name: "dev".into(),
            variables: vec![var("a", "1")],
        }];
        let mut globals = vec![var("g", "x")];
        let mut cols = vec![CollectionData {
            id: "c1".into(),
            name: "col".into(),
            variables: vec![var("cv", "v")],
            ..Default::default()
        }];
        let baseline = RunnerVarBaseline {
            environments: envs.clone(),
            globals: globals.clone(),
            collections: vec![("c1".into(), vec![var("cv", "v")])],
        };
        assert!(!apply_runner_var_baseline(
            &mut envs,
            &mut globals,
            &mut cols,
            &baseline
        ));
        envs[0].variables[0].value = "2".into();
        globals.push(var("new", "n"));
        cols[0].variables.push(var("added", "z"));
        assert!(apply_runner_var_baseline(
            &mut envs,
            &mut globals,
            &mut cols,
            &baseline
        ));
        assert_eq!(envs[0].variables.len(), 1);
        assert_eq!(envs[0].variables[0].value, "1");
        assert_eq!(globals.len(), 1);
        assert_eq!(globals[0].key, "g");
        assert_eq!(cols[0].variables.len(), 1);
        assert_eq!(cols[0].variables[0].key, "cv");
        assert!(!apply_runner_var_baseline(
            &mut envs,
            &mut globals,
            &mut cols,
            &baseline
        ));
    }

    #[test]
    fn merge_dotenv_vars_updates_existing_appends_new_and_reenables() {
        let existing = |key: &str, value: &str, enabled: bool| VariableData {
            key: key.into(),
            value: value.into(),
            description: "old".into(),
            secret: false,
            enabled,
        };
        let mut vars = vec![
            existing("base_url", "https://old.example.com", true),
            existing("disabled_key", "old", false),
        ];
        let entries = vec![
            ("base_url".to_string(), "https://new.example.com".to_string()),
            ("disabled_key".to_string(), "revived".to_string()),
            ("api_key".to_string(), "secret".to_string()),
        ];
        let (added, updated) = merge_dotenv_vars(&mut vars, &entries);
        assert_eq!((added, updated), (1, 2));
        assert_eq!(vars[0].value, "https://new.example.com");
        assert_eq!(vars[0].description, "old");
        assert_eq!(vars[1].value, "revived");
        assert!(vars[1].enabled);
        assert_eq!(vars[2].key, "api_key");
        assert_eq!(vars[2].value, "secret");
        assert_eq!(vars[2].description, "从 .env 导入");
        assert!(vars[2].enabled);
    }

    #[test]
    fn compose_script_orders_collection_then_request_and_skips_empty_layers() {
        assert_eq!(
            compose_script(&["collection();", "  \n", "request();"]),
            "collection();\n\nrequest();"
        );
        assert_eq!(compose_script(&["", "  ", "\n"]), "");
        assert_eq!(compose_script(&["", "only_request();"]), "only_request();");
    }

    #[test]
    fn collection_export_roundtrips_local_requests_scripts_bodies_and_auth() {
        let collection = CollectionData {
            id: "col-export".into(),
            name: "导出测试".into(),
            description: "导出说明".into(),
            auth: AuthData {
                kind: "bearer".into(),
                token: "{{token}}".into(),
                ..AuthData::default()
            },
            variables: vec![
                VariableData {
                    key: "user_id".into(),
                    value: "42".into(),
                    description: "用户 ID".into(),
                    secret: false,
                    enabled: true,
                },
                VariableData {
                    key: "disabled_var".into(),
                    value: "x".into(),
                    description: String::new(),
                    secret: false,
                    enabled: false,
                },
            ],
            pre_request_script: "console.log('collection pre');".into(),
            test_script: "tests[\"collection ok\"] = true;".into(),
            favorite: false,
            folders: vec![FolderData {
                id: "fld-upload".into(),
                name: "上传".into(),
                description: String::new(),
                parent_id: None,
                pre_request_script: String::new(),
                test_script: String::new(),
                favorite: false,
            }],
            requests: vec![
                RequestData {
                    id: "req-1".into(),
                    name: "创建用户".into(),
                    folder_id: None,
                    description: String::new(),
                    method: "POST".into(),
                    url: "{{base_url}}/users?x=1".into(),
                    path_vars: Vec::new(),
                    headers_text: "Accept: application/json\n# 注释\nX-Tenant: {{tenant}}"
                        .into(),
                    body_text: "{\"name\":\"林知夏\"}".into(),
                    body_mode: "raw".into(),
                    form_fields: Vec::new(),
                    binary_path: String::new(),
                    pre_request_script: "pm.environment.set('a', 1);".into(),
                    test_script: "pm.test('created', () => {});".into(),
                    auth: AuthData {
                        kind: "bearer".into(),
                        token: "{{token}}".into(),
                        ..AuthData::default()
                    },
                    timeout_ms: 12_000,
                    follow_redirects: false,
                    max_redirects: 10,
                    verify_tls: true,
                    proxy: String::new(),
                    http_version: "auto".into(),
                    favorite: false,
                    examples: Vec::new(),
                },
                RequestData {
                    id: "req-2".into(),
                    name: "上传表单".into(),
                    folder_id: Some("fld-upload".into()),
                    description: String::new(),
                    method: "POST".into(),
                    url: "https://upload.example.com/form".into(),
                    path_vars: Vec::new(),
                    headers_text: String::new(),
                    body_text: String::new(),
                    body_mode: "form_data".into(),
                    form_fields: vec![
                        FormFieldData::new("title", "报告", false, true),
                        FormFieldData::new("attachment", "C:\\tmp\\a.pdf", true, false),
                    ],
                    binary_path: String::new(),
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    auth: AuthData {
                        kind: "api_key".into(),
                        api_key_name: "X-API-Key".into(),
                        api_key_value: "{{api_key}}".into(),
                        api_key_in: "query".into(),
                        ..AuthData::default()
                    },
                    timeout_ms: 30_000,
                    follow_redirects: true,
                    max_redirects: 10,
                    verify_tls: true,
                    proxy: String::new(),
                    http_version: "auto".into(),
                    favorite: false,
                    examples: Vec::new(),
                },
            ],
        };

        let exported = apilogue_core::export_postman_collection(&collection_to_postman(&collection));
        let root: serde_json::Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(
            root["info"]["schema"],
            "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        );
        assert_eq!(root["item"].as_array().unwrap().len(), 2);

        let parsed = parse_postman_collection(&exported).unwrap();
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        assert_eq!(parsed.name, "导出测试");
        assert_eq!(parsed.description, "导出说明");
        assert_eq!(
            parsed.auth,
            Some(PostmanAuth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(
            parsed.variables,
            vec![apilogue_core::PostmanVariable {
                key: "user_id".into(),
                value: "42".into(),
            }]
        );
        assert_eq!(parsed.pre_request_script, "console.log('collection pre');");
        assert_eq!(parsed.test_script, "tests[\"collection ok\"] = true;");
        assert_eq!(parsed.requests.len(), 2);

        let first = &parsed.requests[0];
        assert_eq!(first.name, "创建用户");
        assert_eq!(first.method, "POST");
        assert_eq!(first.url, "{{base_url}}/users?x=1");
        assert_eq!(
            first.headers,
            vec![
                ("Accept".to_string(), "application/json".to_string()),
                ("X-Tenant".to_string(), "{{tenant}}".to_string()),
            ]
        );
        assert_eq!(
            first.body,
            PostmanBody::Raw {
                content_type: "application/json".into(),
                content: "{\"name\":\"林知夏\"}".into(),
            }
        );
        assert_eq!(
            first.auth,
            Some(PostmanAuth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(first.timeout_ms, Some(12_000));
        assert!(!first.follow_redirects);
        assert_eq!(first.pre_request_script, "pm.environment.set('a', 1);");
        assert_eq!(first.test_script, "pm.test('created', () => {});");

        let second = &parsed.requests[1];
        assert_eq!(second.name, "上传 / 上传表单");
        assert!(second.folder.is_empty());
        assert_eq!(
            second.body,
            PostmanBody::FormData {
                fields: vec![
                    PostmanFormField {
                        key: "title".into(),
                        value: "报告".into(),
                        is_file: false,
                        enabled: true,
                    },
                    PostmanFormField {
                        key: "attachment".into(),
                        value: "C:\\tmp\\a.pdf".into(),
                        is_file: true,
                        enabled: false,
                    },
                ]
            }
        );
        assert_eq!(
            second.auth,
            Some(PostmanAuth::ApiKey {
                key: "X-API-Key".into(),
                value: "{{api_key}}".into(),
                in_query: true,
            })
        );
        assert!(second.follow_redirects);
    }

    #[test]
    fn inherited_scripts_follow_collection_then_folder_ancestors_and_break_cycles() {
        let folder = |id: &str, name: &str, parent: Option<&str>, pre: &str, test: &str| FolderData {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            parent_id: parent.map(str::to_string),
            pre_request_script: pre.into(),
            test_script: test.into(),
            favorite: false,
        };
        let collection = CollectionData {
            id: "col".into(),
            name: "集合".into(),
            pre_request_script: "col();".into(),
            test_script: "ctest();".into(),
            folders: vec![
                folder("f1", "一级", None, "f1();", "f1t();"),
                folder("f2", "二级", Some("f1"), "f2();", ""),
                folder("f3", "三级", Some("f2"), "f3();", "f3t();"),
            ],
            requests: Vec::new(),
            ..Default::default()
        };
        let at = |folder_id: Option<&str>| RequestData {
            folder_id: folder_id.map(str::to_string),
            ..Default::default()
        };
        let (pre, test) = inherited_scripts_for_request(&collection, &at(None));
        assert_eq!(pre, "col();");
        assert_eq!(test, "ctest();");

        let (pre, test) = inherited_scripts_for_request(&collection, &at(Some("f2")));
        assert_eq!(pre, "col();\n\nf1();\n\nf2();");
        assert_eq!(test, "ctest();\n\nf1t();");

        let (pre, test) = inherited_scripts_for_request(&collection, &at(Some("f3")));
        assert_eq!(pre, "col();\n\nf1();\n\nf2();\n\nf3();");
        assert_eq!(test, "ctest();\n\nf1t();\n\nf3t();");

        // Unknown folder id is ignored (falls back to collection scripts only).
        let (pre, _) = inherited_scripts_for_request(&collection, &at(Some("missing")));
        assert_eq!(pre, "col();");

        // A parent cycle terminates instead of looping forever.
        let mut cyclic = collection.clone();
        cyclic.folders[0].parent_id = Some("f3".into());
        let (pre, test) = inherited_scripts_for_request(&cyclic, &at(Some("f3")));
        assert_eq!(pre, "col();\n\nf1();\n\nf2();\n\nf3();");
        assert_eq!(test, "ctest();\n\nf1t();\n\nf3t();");
    }

    #[test]
    fn import_folder_helper_builds_nested_tree_and_reuses_existing_folders() {
        let mut folders: Vec<FolderData> = Vec::new();
        let mut paths: Vec<(Vec<String>, String)> = Vec::new();
        let p_user = vec!["用户".to_string()];
        let p_admin = vec!["用户".to_string(), "管理".to_string()];
        let p_other = vec!["其他".to_string()];

        let admin = ensure_import_folder(&mut folders, &mut paths, &p_admin).unwrap();
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0].name, "用户");
        assert_eq!(folders[0].parent_id, None);
        assert_eq!(folders[1].name, "管理");
        assert_eq!(folders[1].parent_id.as_deref(), Some(folders[0].id.as_str()));
        let user_id = folders[0].id.clone();
        assert_eq!(Some(admin.clone()), Some(folders[1].id.clone()));

        // Existing path segments are reused rather than duplicated.
        let user = ensure_import_folder(&mut folders, &mut paths, &p_user).unwrap();
        assert_eq!(user, user_id);
        let admin_again = ensure_import_folder(&mut folders, &mut paths, &p_admin).unwrap();
        assert_eq!(admin_again, admin);
        assert_eq!(folders.len(), 2);

        let other = ensure_import_folder(&mut folders, &mut paths, &p_other).unwrap();
        assert_eq!(folders.len(), 3);
        assert_eq!(folders[2].name, "其他");
        assert_ne!(other, admin);
        assert_eq!(ensure_import_folder(&mut folders, &mut paths, &[]), None);

        assert_eq!(folder_path_names(&folders, Some(&admin)), vec!["用户", "管理"]);
        assert_eq!(folder_path_names(&folders, Some(&user_id)), vec!["用户"]);
        assert!(folder_path_names(&folders, None).is_empty());
        // Missing / cyclic references never loop.
        assert!(folder_path_names(&folders, Some("missing")).is_empty());
        let mut cyclic = folders.clone();
        cyclic[0].parent_id = Some(cyclic[1].id.clone());
        assert_eq!(folder_path_names(&cyclic, Some(&cyclic[1].id)), vec!["用户", "管理"]);
    }

    #[test]
    fn global_search_ranks_requests_env_vars_commands_and_never_leaks_secret_values() {
        let collections = vec![CollectionData {
            id: "col-users".into(),
            name: "用户服务".into(),
            pre_request_script: String::new(),
            test_script: String::new(),
            folders: vec![FolderData {
                id: "fld-user".into(),
                name: "用户".into(),
                description: String::new(),
                parent_id: None,
                pre_request_script: String::new(),
                test_script: String::new(),
                favorite: false,
            }],
            requests: vec![
                RequestData {
                    id: "r-get".into(),
                    name: "Get Users".into(),
                    folder_id: Some("fld-user".into()),
                    method: "GET".into(),
                    url: "https://api.example.com/users".into(),
                    ..Default::default()
                },
                RequestData {
                    id: "r-post".into(),
                    name: "Create User".into(),
                    folder_id: None,
                    method: "POST".into(),
                    url: "https://api.example.com/users".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }];
        let environments = vec![EnvironmentData {
            id: "dev".into(),
            name: "开发环境".into(),
            variables: vec![
                VariableData {
                    key: "token".into(),
                    value: "super-secret-value".into(),
                    description: "访问令牌".into(),
                    secret: true,
                    enabled: true,
                },
                VariableData {
                    key: "base_url".into(),
                    value: "https://api.example.com".into(),
                    description: "基础地址".into(),
                    secret: false,
                    enabled: true,
                },
            ],
        }];
        let globals = vec![VariableData {
            key: "global_token".into(),
            value: "global-secret-value".into(),
            description: String::new(),
            secret: true,
            enabled: true,
        }];

        // Empty query shows every built-in command.
        let commands = search_workspace(&collections, &environments, &globals, "   ");
        assert_eq!(commands.len(), 10);
        assert!(commands.iter().all(|h| h.kind == SearchKind::Command));

        // Multi-term query matches request name + folder path, ranked first.
        let hits = search_workspace(&collections, &environments, &globals, "users GET");
        assert_eq!(
            hits[0].action,
            SearchAction::OpenRequest("r-get".into())
        );
        assert_eq!(hits[0].kind, SearchKind::Request);
        assert_eq!(hits[0].method.as_deref(), Some("GET"));
        assert!(hits[0].subtitle.contains("用户服务 / 用户"));
        assert!(hits[0].subtitle.contains("https://api.example.com/users"));
        assert!(!hits
            .iter()
            .any(|h| h.action == SearchAction::OpenRequest("r-post".into())));

        // Method search finds POST requests.
        let hits = search_workspace(&collections, &environments, &globals, "post");
        assert!(hits
            .iter()
            .any(|h| h.action == SearchAction::OpenRequest("r-post".into())));

        // Folder path search finds the nested request.
        let hits = search_workspace(&collections, &environments, &globals, "用户");
        assert!(hits
            .iter()
            .any(|h| h.action == SearchAction::OpenRequest("r-get".into())));

        // Environment + globals variable names are searchable.
        let hits = search_workspace(&collections, &environments, &globals, "token");
        assert!(hits.iter().any(|h| {
            h.kind == SearchKind::Variable
                && h.action == SearchAction::OpenEnvironment("dev".into())
                && h.title == "开发环境 · token"
        }));
        assert!(hits.iter().any(|h| {
            h.kind == SearchKind::Variable && h.action == SearchAction::OpenGlobals
        }));

        // Command search.
        let hits = search_workspace(&collections, &environments, &globals, "运行器");
        assert_eq!(hits[0].action, SearchAction::OpenRunner);
        assert_eq!(hits[0].kind, SearchKind::Command);

        // Secret values are never searched / leaked.
        assert!(search_workspace(&collections, &environments, &globals, "super-secret-value").is_empty());
        assert!(search_workspace(&collections, &environments, &globals, "global-secret-value").is_empty());
        assert!(search_workspace(&collections, &environments, &globals, "no-such-hit-xyz").is_empty());
    }

    #[test]
    fn bundle_summary_messages_describe_each_import_mode() {
        let summary = BundleApplySummary {
            collections_added: 2,
            collections_skipped: 1,
            requests_added: 5,
            environments_added: 1,
            environments_skipped: 2,
            globals_added: 3,
            globals_skipped: 1,
            history_added: 4,
            settings_replaced: true,
            partial_selection: false,
        };
        let merge = describe_bundle_summary(apilogue_storage::BundleImportMode::Merge, &summary);
        assert!(merge.contains("集合 +2（跳过 1）"));
        assert!(merge.contains("请求 +5"));
        assert!(merge.contains("环境 +1（跳过 2）"));
        assert!(merge.contains("全局变量 +3（跳过 1）"));
        assert!(merge.contains("历史 +4 条"));
        let copy = describe_bundle_summary(apilogue_storage::BundleImportMode::Copy, &summary);
        assert!(copy.contains("已另存为副本"));
        assert!(copy.contains("集合 +2（5 个请求）"));
        let replace =
            describe_bundle_summary(apilogue_storage::BundleImportMode::Replace, &summary);
        assert!(replace.contains("覆盖本地配置"));
        assert!(replace.contains("工作区设置已恢复"));
        assert!(replace.contains("历史 4 条"));
        let mut partial = summary.clone();
        partial.partial_selection = true;
        partial.settings_replaced = false;
        let partial_msg =
            describe_bundle_summary(apilogue_storage::BundleImportMode::Replace, &partial);
        assert!(partial_msg.contains("按增量选择"));
        assert!(partial_msg.contains("未选中的本地集合与环境"));
        assert!(!partial_msg.contains("工作区设置已恢复"));
    }

    #[test]
    fn export_dialog_file_names_sanitize_illegal_characters() {
        assert_eq!(
            postman_collection_file_name("用户/服务: v2?"),
            "用户_服务_ v2_.postman_collection.json"
        );
        assert_eq!(
            postman_environment_file_name("  ..  "),
            "apilogue-environment.postman_environment.json"
        );
        assert_eq!(
            postman_environment_file_name("预发布环境"),
            "预发布环境.postman_environment.json"
        );
    }

    #[test]
    fn headers_text_parser_skips_comments_and_reports_malformed_lines() {
        let (headers, notes) =
            parse_headers_text("# comment\nAccept: application/json\nX-Tenant-Id: acme\nBadLine\n: no-name\n");
        assert_eq!(
            headers,
            vec![
                KeyValue::new("Accept", "application/json"),
                KeyValue::new("X-Tenant-Id", "acme"),
            ]
        );
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn effective_auth_inherits_collection_and_explicit_requests_override() {
        let collection = CollectionData {
            id: "c".into(),
            name: "集合".into(),
            auth: AuthData {
                kind: "bearer".into(),
                token: "{{token}}".into(),
                ..AuthData::default()
            },
            ..Default::default()
        };
        let inherit = RequestData {
            auth: AuthData {
                kind: "inherit".into(),
                ..AuthData::default()
            },
            ..Default::default()
        };
        let effective = effective_request_auth(&collection, &inherit);
        assert_eq!(effective.kind, "bearer");
        assert_eq!(effective.token, "{{token}}");

        let explicit = RequestData {
            auth: AuthData {
                kind: "basic".into(),
                username: "alice".into(),
                password: "pw".into(),
                ..AuthData::default()
            },
            ..Default::default()
        };
        let effective = effective_request_auth(&collection, &explicit);
        assert_eq!(effective.kind, "basic");
        assert_eq!(effective.username, "alice");

        // No collection auth / collection set to inherit => resolves to none.
        assert_eq!(effective_request_auth(&CollectionData::default(), &inherit).kind, "none");
        let mut no_auth = collection.clone();
        no_auth.auth = AuthData::default();
        assert_eq!(effective_request_auth(&no_auth, &inherit).kind, "none");
        let mut inherit_collection = collection.clone();
        inherit_collection.auth = AuthData {
            kind: "inherit".into(),
            ..AuthData::default()
        };
        assert_eq!(
            effective_request_auth(&inherit_collection, &inherit).kind,
            "none"
        );

        assert_eq!(describe_auth(&collection.auth), "Bearer Token");
        assert_eq!(
            describe_auth(&AuthData {
                kind: "api_key".into(),
                api_key_name: "X-Key".into(),
                ..AuthData::default()
            }),
            "API Key（X-Key）"
        );
        assert_eq!(describe_auth(&AuthData::default()), "无授权");
        assert_eq!(
            describe_auth(&AuthData {
                kind: "inherit".into(),
                ..AuthData::default()
            }),
            "无授权"
        );
    }

    #[test]
    fn variable_scopes_merge_global_collection_and_environment_in_priority_order() {
        let globals = BTreeMap::from([
            ("a".to_string(), "global-a".to_string()),
            ("b".to_string(), "global-b".to_string()),
            ("c".to_string(), "global-c".to_string()),
        ]);
        let collection = BTreeMap::from([
            ("b".to_string(), "collection-b".to_string()),
            ("c".to_string(), "collection-c".to_string()),
            ("d".to_string(), "collection-d".to_string()),
        ]);
        let environment = BTreeMap::from([
            ("c".to_string(), "env-c".to_string()),
            ("e".to_string(), "env-e".to_string()),
        ]);
        let merged = merge_variable_scopes(globals, collection, environment);
        assert_eq!(merged.get("a").map(String::as_str), Some("global-a"));
        assert_eq!(merged.get("b").map(String::as_str), Some("collection-b"));
        assert_eq!(merged.get("c").map(String::as_str), Some("env-c"));
        assert_eq!(merged.get("d").map(String::as_str), Some("collection-d"));
        assert_eq!(merged.get("e").map(String::as_str), Some("env-e"));
    }

    #[test]
    fn collection_variable_mutations_shadow_and_fall_back_across_scopes() {
        let mut vars = BTreeMap::from([
            ("g".to_string(), "g0".to_string()),
            ("c".to_string(), "col-c".to_string()),
            ("ci".to_string(), "col-i".to_string()),
            ("e".to_string(), "env-e".to_string()),
        ]);
        let mut sv = apilogue_script::ScriptVariables {
            globals: BTreeMap::from([
                ("g".to_string(), "g0".to_string()),
                ("c".to_string(), "global-c".to_string()),
            ]),
            collection: BTreeMap::from([
                ("c".to_string(), "col-c".to_string()),
                ("ci".to_string(), "col-i".to_string()),
            ]),
            environment: BTreeMap::from([("e".to_string(), "env-e".to_string())]),
            ..Default::default()
        };
        let m = |scope: &str, key: &str, value: Option<&str>| {
            apilogue_script::VariableMutation {
                scope: scope.into(),
                key: key.into(),
                value: value.map(str::to_string),
            }
        };
        // Updating a collection variable is visible unless an env var shadows it.
        apply_mutations_to_maps(
            &[
                m("collection", "c", Some("col-c2")),
                m("collection", "e", Some("col-e")),
            ],
            &mut vars,
            &mut sv,
        );
        assert_eq!(sv.collection["c"], "col-c2");
        assert_eq!(vars["c"], "col-c2");
        assert_eq!(sv.collection["e"], "col-e");
        assert_eq!(vars["e"], "env-e");
        // Unsetting a collection variable falls back to globals / env.
        apply_mutations_to_maps(
            &[
                m("collection", "c", None),
                m("collection", "e", None),
            ],
            &mut vars,
            &mut sv,
        );
        assert_eq!(sv.collection.get("c"), None);
        assert_eq!(vars["c"], "global-c");
        assert_eq!(vars["e"], "env-e");
        // Unsetting an env var falls back to the collection variable.
        sv.collection.insert("e".to_string(), "col-e".to_string());
        apply_mutations_to_maps(&[m("environment", "e", None)], &mut vars, &mut sv);
        assert_eq!(sv.environment.get("e"), None);
        assert_eq!(vars["e"], "col-e");
        // Setting a global does not override the collection value.
        apply_mutations_to_maps(&[m("globals", "ci", Some("global-i")), m("globals", "g", Some("g1"))], &mut vars, &mut sv);
        assert_eq!(sv.globals["ci"], "global-i");
        assert_eq!(vars["ci"], "col-i");
        assert_eq!(vars["g"], "g1");
    }

    #[test]
    fn postman_collection_auth_and_inherit_roundtrip_helpers() {
        let bearer = AuthData {
            kind: "bearer".into(),
            token: "{{token}}".into(),
            ..AuthData::default()
        };
        assert_eq!(
            auth_data_to_postman(&bearer, true),
            Some(PostmanAuth::Bearer {
                token: "{{token}}".into()
            })
        );
        let inherit = AuthData {
            kind: "inherit".into(),
            ..AuthData::default()
        };
        assert_eq!(auth_data_to_postman(&inherit, true), None);
        assert_eq!(auth_data_to_postman(&AuthData::default(), false), None);
        assert_eq!(
            auth_data_to_postman(&AuthData::default(), true),
            Some(PostmanAuth::NoAuth)
        );
        assert_eq!(
            postman_auth_to_auth_data(auth_data_to_postman(&bearer, true).as_ref()),
            bearer
        );
        let basic = AuthData {
            kind: "basic".into(),
            username: "alice".into(),
            password: "pw".into(),
            ..AuthData::default()
        };
        assert_eq!(
            postman_auth_to_auth_data(auth_data_to_postman(&basic, true).as_ref()),
            basic
        );
        let api = AuthData {
            kind: "api_key".into(),
            api_key_name: "X-Key".into(),
            api_key_value: "v".into(),
            api_key_in: "query".into(),
            ..AuthData::default()
        };
        assert_eq!(
            postman_auth_to_auth_data(auth_data_to_postman(&api, true).as_ref()),
            api
        );
        assert_eq!(
            postman_auth_to_auth_data(Some(&PostmanAuth::NoAuth)),
            AuthData::default()
        );
        assert_eq!(postman_auth_to_auth_data(None), AuthData::default());
    }

    #[test]
    fn hex_dump_formats_offsets_ascii_and_truncation() {
        let bytes = b"ABC\x00\xff";
        let dump = hex_dump(bytes, 1024);
        assert!(dump.starts_with("00000000  41 42 43 00 ff"), "{dump}");
        assert!(dump.contains("|ABC..|"), "{dump}");
        assert_eq!(dump.lines().count(), 1);
        assert!(!dump.contains("已截断"), "{dump}");

        let many: Vec<u8> = (0u8..40).collect();
        let full = hex_dump(&many, 1024);
        let lines: Vec<&str> = full.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("00000000  00 01 02 03 04 05 06 07  08 09 0a 0b 0c 0d 0e 0f"));
        assert!(lines[1].starts_with("00000010  10 11 12 13 14 15 16 17"), "{}", lines[1]);
        assert!(lines[2].starts_with("00000020  20 21 22 23 24 25 26 27"), "{}", lines[2]);
        assert!(lines[0].ends_with("|................|"), "{}", lines[0]);

        let clipped = hex_dump(&many, 20);
        assert!(clipped.contains("00000010  10 11 12 13"), "{clipped}");
        assert!(clipped.contains("… 已截断：仅显示前 20 / 40 字节"), "{clipped}");
        assert_eq!(hex_dump(&[], 16), "");
    }

    #[test]
    fn response_view_settings_normalize_invalid_values() {
        let valid = ResponseViewData {
            wrap_lines: true,
            font_size: 14,
            indent_width: 4,
            layout: ResponseLayout::Horizontal,
            vertical_split: 420,
            horizontal_split: 580,
        };
        assert_eq!(normalized_response_view(valid.clone()), valid);
        let fixed = normalized_response_view(ResponseViewData {
            wrap_lines: false,
            font_size: 99,
            indent_width: 3,
            layout: ResponseLayout::Vertical,
            vertical_split: 10,
            horizontal_split: 9999,
        });
        assert_eq!(fixed.font_size, 12);
        assert_eq!(fixed.indent_width, 2);
        assert_eq!(fixed.vertical_split, 220);
        assert_eq!(fixed.horizontal_split, 600);
        let low = normalized_response_view(ResponseViewData {
            wrap_lines: false,
            font_size: 4,
            indent_width: 0,
            layout: ResponseLayout::Vertical,
            vertical_split: 640,
            horizontal_split: 560,
        });
        assert_eq!(low.font_size, 12);
        assert_eq!(low.indent_width, 2);
        assert!(!low.wrap_lines);
    }

    #[test]
    fn favorite_first_order_keeps_favorites_first_and_stable() {
        let items = [("a", false), ("b", true), ("c", false), ("d", true)];
        let order = favorite_first_order(&items, |(_, fav)| *fav);
        assert_eq!(order, vec![1, 3, 0, 2]);
        assert_eq!(
            favorite_first_order(&[false, false], |fav| *fav),
            vec![0, 1]
        );
        assert!(favorite_first_order::<bool>(&[], |_| true).is_empty());
    }

    #[test]
    fn collection_tree_filter_matches_collections_folders_and_requests() {
        let mut collections = default_collections();
        let users = &mut collections[0];
        users.folders.push(FolderData {
            id: "fld-admin".into(),
            name: "管理员".into(),
            description: String::new(),
            parent_id: None,
            pre_request_script: String::new(),
            test_script: String::new(),
            favorite: false,
        });
        users.requests.push(RequestData {
            id: "req-inside".into(),
            name: "内部接口".into(),
            folder_id: Some("fld-admin".into()),
            method: "PATCH".into(),
            url: "https://example.com/internal".into(),
            ..Default::default()
        });
        let users = &collections[0];
        let orders = &collections[1];
        assert!(collection_matches_filter(users, "  "));
        assert!(collection_matches_filter(users, "用户服务"));
        assert!(collection_matches_filter(users, "users"));
        assert!(collection_matches_filter(users, "管理员"));
        assert!(collection_matches_filter(users, "patch"));
        assert!(collection_matches_filter(users, "internal"));
        assert!(!collection_matches_filter(users, "订单"));
        assert!(collection_matches_filter(orders, "订单"));
        let folder = users.folders.iter().find(|f| f.id == "fld-admin").unwrap();
        assert!(folder_matches_filter(users, folder, "管理员"));
        assert!(folder_matches_filter(users, folder, "internal"));
        assert!(!folder_matches_filter(users, folder, "users"));
        assert!(request_matches_filter(&users.requests[0], ""));
        assert!(users
            .requests
            .iter()
            .any(|r| r.method == "DELETE" && request_matches_filter(r, "delete")));
        assert!(!request_matches_filter(&users.requests[0], "orders"));
    }

    #[test]
    fn restore_draft_replaces_editor_fields_but_keeps_structure() {
        let mut collections = default_collections();
        let draft = RequestDraftData {
            request_id: "req-users-create".into(),
            request: RequestData {
                id: "stale-id".into(),
                name: "草稿名称不影响".into(),
                folder_id: Some("ignored-folder".into()),
                description: "# 草稿说明\n\n- 保留草稿字段".into(),
                method: "PUT".into(),
                url: "https://draft.example.com/users".into(),
                headers_text: "X-Draft: 1".into(),
                body_text: "{\"draft\":true}".into(),
                body_mode: "raw".into(),
                ..RequestData::default()
            },
        };
        assert!(restore_draft(&mut collections, &draft));
        let req = request_in(&collections, "req-users-create").unwrap();
        assert_eq!(req.id, "req-users-create");
        assert_eq!(req.name, "创建用户");
        assert_eq!(req.folder_id, None);
        assert_eq!(req.description, "# 草稿说明\n\n- 保留草稿字段");
        assert_eq!(req.method, "PUT");
        assert_eq!(req.url, "https://draft.example.com/users");
        assert_eq!(req.headers_text, "X-Draft: 1");

        // Applying the same draft again is a no-op; unknown requests are ignored.
        assert!(!restore_draft(&mut collections, &draft));
        let missing = RequestDraftData {
            request_id: "req-missing".into(),
            request: RequestData::default(),
        };
        assert!(!restore_draft(&mut collections, &missing));
    }

    #[test]
    fn response_search_plain_and_case_sensitive_ranges() {
        let insensitive = build_response_search("alice", false, false)
            .expect("valid plain query")
            .expect("non-empty query");
        let line = "Alice alice ALICE";
        let ranges = response_match_ranges(&insensitive, line);
        assert_eq!(ranges.len(), 3);
        assert_eq!(&line[ranges[0].0..ranges[0].1], "Alice");
        assert_eq!(&line[ranges[1].0..ranges[1].1], "alice");
        assert_eq!(&line[ranges[2].0..ranges[2].1], "ALICE");

        let sensitive = build_response_search("alice", true, false)
            .expect("valid plain query")
            .expect("non-empty query");
        let ranges = response_match_ranges(&sensitive, line);
        assert_eq!(ranges, vec![(6, 11)]);

        // Plain queries treat regex metacharacters literally.
        let literal = build_response_search("a.b(", false, false)
            .expect("escaped query")
            .expect("non-empty query");
        assert_eq!(response_match_ranges(&literal, "xa.b(y"), vec![(1, 5)]);
        assert!(response_match_ranges(&literal, "axb").is_empty());
    }

    #[test]
    fn response_search_regex_mode_and_invalid_pattern() {
        let regex = build_response_search(r"\d{3}", false, true)
            .expect("valid regex")
            .expect("non-empty query");
        assert_eq!(
            response_match_ranges(&regex, "id=123 phone=4567"),
            vec![(3, 6), (13, 16)]
        );
        // Zero-length regex matches are skipped.
        let empty = build_response_search("a*", false, true)
            .expect("valid regex")
            .expect("non-empty query");
        assert!(response_match_ranges(&empty, "bbb").is_empty());
        assert!(build_response_search("(", false, true).is_err());
        assert!(build_response_search("   ", false, true)
            .expect("empty query")
            .is_none());
    }

    #[test]
    fn response_search_navigation_wraps_and_locates_matches() {
        let lines = vec!["foo bar".to_string(), "FOO".to_string(), "none".to_string()];
        let (ranges, total) = response_search_analysis("foo", &lines, false, false)
            .expect("valid query")
            .expect("non-empty query");
        assert_eq!(total, 2);
        assert_eq!(locate_response_match(&ranges, 0), Some((0, 0)));
        assert_eq!(locate_response_match(&ranges, 1), Some((1, 0)));
        assert_eq!(locate_response_match(&ranges, 2), None);

        assert_eq!(next_response_match(0, 2, true), 1);
        assert_eq!(next_response_match(1, 2, true), 0);
        assert_eq!(next_response_match(0, 2, false), 1);
        assert_eq!(next_response_match(1, 2, false), 0);
        assert_eq!(next_response_match(5, 0, true), 0);

        let (_, count) = response_search_analysis("foo", &lines, true, false)
            .expect("valid query")
            .expect("non-empty query");
        assert_eq!(count, 1);
    }

    #[test]
    fn trash_restore_handles_request_folder_and_collection_entries() {
        let mut collections = default_collections();
        // Request restore back into its collection.
        let req = request_in(&collections, "req-users-create")
            .unwrap()
            .clone();
        collections[0].requests.retain(|r| r.id != "req-users-create");
        let req_entry = TrashEntry {
            id: "t-req".into(),
            kind: TrashKind::Request,
            name: req.name.clone(),
            origin: "用户服务".into(),
            collection_id: "col-users".into(),
            requests: vec![req.clone()],
            ..TrashEntry::default()
        };
        let done =
            restore_trashed_entry_into(&mut collections, &req_entry).expect("restore request");
        assert!(done.message.contains("已恢复请求"), "{}", done.message);
        assert_eq!(done.collection_id.as_deref(), Some("col-users"));
        assert!(request_in(&collections, "req-users-create").is_some());

        // Request whose origin collection is gone reports a clear error.
        let mut missing = req_entry.clone();
        missing.collection_id = "col-gone".into();
        let err = restore_trashed_entry_into(&mut collections, &missing).unwrap_err();
        assert!(err.contains("所属集合已不存在"), "{err}");

        // Folder restore brings back the subtree, falling back to root when
        // the original parent folder is gone.
        let root = FolderData {
            id: "fld-trash-root".into(),
            name: "已删文件夹".into(),
            parent_id: Some("fld-missing-parent".into()),
            ..FolderData::default()
        };
        let child = FolderData {
            id: "fld-trash-child".into(),
            name: "子文件夹".into(),
            parent_id: Some("fld-trash-root".into()),
            ..FolderData::default()
        };
        let mut folder_req = req.clone();
        folder_req.id = "req-in-folder".into();
        folder_req.name = "文件夹请求".into();
        folder_req.folder_id = Some("fld-trash-child".into());
        let folder_entry = TrashEntry {
            id: "t-folder".into(),
            kind: TrashKind::Folder,
            name: "已删文件夹".into(),
            origin: "用户服务".into(),
            collection_id: "col-users".into(),
            folders: vec![root, child],
            requests: vec![folder_req],
            ..TrashEntry::default()
        };
        let done =
            restore_trashed_entry_into(&mut collections, &folder_entry).expect("restore folder");
        assert!(done.message.contains("已恢复文件夹"), "{}", done.message);
        let col = collections.iter().find(|c| c.id == "col-users").unwrap();
        let restored_root = col
            .folders
            .iter()
            .find(|f| f.id == "fld-trash-root")
            .unwrap();
        assert_eq!(restored_root.parent_id, None);
        assert!(col
            .folders
            .iter()
            .any(|f| f.id == "fld-trash-child"
                && f.parent_id.as_deref() == Some("fld-trash-root")));
        let restored_req = col
            .requests
            .iter()
            .find(|r| r.id == "req-in-folder")
            .unwrap();
        assert_eq!(restored_req.folder_id.as_deref(), Some("fld-trash-child"));
        assert!(done.expand_folders.contains(&"fld-trash-root".to_string()));
        assert!(done.expand_folders.contains(&"fld-trash-child".to_string()));

        // Collection restore re-adds the snapshot, regenerating an id on collision.
        let snapshot = collections
            .iter()
            .find(|c| c.id == "col-orders")
            .cloned()
            .unwrap();
        collections.retain(|c| c.id != "col-orders");
        let col_entry = TrashEntry {
            id: "t-col".into(),
            kind: TrashKind::Collection,
            name: snapshot.name.clone(),
            collection_id: snapshot.id.clone(),
            collection: Some(snapshot.clone()),
            ..TrashEntry::default()
        };
        let before = collections.len();
        let done =
            restore_trashed_entry_into(&mut collections, &col_entry).expect("restore collection");
        assert!(done.message.contains("已恢复集合"), "{}", done.message);
        assert_eq!(collections.len(), before + 1);
        assert_eq!(done.collection_id.as_deref(), Some("col-orders"));
        assert!(collections.iter().any(|c| c.id == "col-orders"));
        let done = restore_trashed_entry_into(&mut collections, &col_entry).expect("restore copy");
        let new_id = done.collection_id.clone().unwrap();
        assert_ne!(new_id, "col-orders");
        assert!(done.message.contains("新 ID"), "{}", done.message);
        assert_eq!(collections.len(), before + 2);
    }

    #[test]
    fn sidebar_width_clamps_and_sidebar_tab_ids_roundtrip() {
        assert_eq!(normalized_sidebar_width(0), 260);
        assert_eq!(normalized_sidebar_width(100), 260);
        assert_eq!(normalized_sidebar_width(286), 286);
        assert_eq!(normalized_sidebar_width(999), 420);
        assert_eq!(SidebarTab::Collections.id(), "collections");
        assert_eq!(SidebarTab::History.id(), "history");
        assert_eq!(SidebarTab::from_id("history"), SidebarTab::History);
        assert_eq!(SidebarTab::from_id("collections"), SidebarTab::Collections);
        assert_eq!(SidebarTab::from_id("unknown"), SidebarTab::Collections);
    }

    #[test]
    fn search_selection_index_wraps_at_both_ends() {
        assert_eq!(move_selection_index(0, 0, 1), 0);
        assert_eq!(move_selection_index(0, 3, 1), 1);
        assert_eq!(move_selection_index(2, 3, 1), 0);
        assert_eq!(move_selection_index(0, 3, -1), 2);
        assert_eq!(move_selection_index(1, 3, -1), 0);
        assert_eq!(move_selection_index(99, 3, 1), 1);
        assert_eq!(move_selection_index(0, 3, 7), 1);
    }

    #[test]
    fn response_snapshot_captures_request_response_and_clips_large_body() {
        let request = RequestData {
            id: "req-snap".into(),
            name: "快照请求".into(),
            method: "POST".into(),
            url: "https://api.example.com/users".into(),
            headers_text: "Accept: application/json".into(),
            body_text: "{\"a\":1}".into(),
            ..RequestData::default()
        };
        let base = apilogue_http::HttpResponseData {
            status: 201,
            status_text: "Created".into(),
            http_version: "HTTP/1.1".into(),
            elapsed_ms: 128,
            body_bytes_len: 1024,
            wire_bytes_len: 320,
            encodings: vec!["gzip".into()],
            encoding_note: None,
            decode_error: false,
            headers_bytes_len: 120,
            ttfb_ms: 20,
            download_ms: 8,
            redirects: Vec::new(),
            redirect_security_note: None,
            set_cookies: Vec::new(),
            headers: vec![("content-type".into(), "application/json".into())],
            body_text: "ok".into(),
            body_bytes: b"ok".to_vec(),
            body_truncated: false,
            is_binary: false,
            charset: "UTF-8".into(),
        };
        let snap = make_response_snapshot("snap-1", "2026-12-27 10:00", request.clone(), &base);
        assert_eq!(snap.id, "snap-1");
        assert_eq!(snap.name, "快照请求");
        assert_eq!(snap.saved_at, "2026-12-27 10:00");
        assert_eq!(snap.request.url, request.url);
        assert_eq!(snap.request.method, "POST");
        assert_eq!(snap.response.status, 201);
        assert_eq!(snap.response.status_text, "Created");
        assert_eq!(snap.response.body_text, "ok");
        assert!(!snap.response.body_clipped);
        assert_eq!(snap.response.encodings, vec!["gzip".to_string()]);
        assert_eq!(snap.response.wire_bytes_len, 320);
        assert_eq!(snap.response.body_bytes_len, 1024);
        assert_eq!(snap.response.elapsed_ms, 128);

        let mut big = base;
        big.body_text = "x".repeat(SNAPSHOT_MAX_BODY_CHARS + 20);
        let snap = make_response_snapshot("snap-2", "t", request, &big);
        assert!(snap.response.body_clipped);
        assert_eq!(
            snap.response.body_text.chars().count(),
            SNAPSHOT_MAX_BODY_CHARS
        );
    }

    #[test]
    fn response_diff_reports_added_removed_and_changed_json_fields() {
        let left =
            r#"{"user":{"name":"Alice","role":"admin"},"items":[1,2],"old":true,"same":"x"}"#;
        let right = r#"{"user":{"name":"Bob","role":"admin","email":"b@example.com"},"items":[1,2,3],"same":"x"}"#;
        let diff = diff_response_bodies(left, right);
        assert!(diff.note.is_none(), "{:?}", diff.note);
        assert_eq!(diff.added, 2);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.changed, 1);
        assert_eq!(diff.entries.len(), 4);
        let find = |path: &str| diff.entries.iter().find(|e| e.path == path).unwrap();
        let name = find("$.user.name");
        assert_eq!(name.kind, DiffKind::Changed);
        assert_eq!(name.left.as_deref(), Some("\"Alice\""));
        assert_eq!(name.right.as_deref(), Some("\"Bob\""));
        let email = find("$.user.email");
        assert_eq!(email.kind, DiffKind::Added);
        assert_eq!(email.left, None);
        assert_eq!(email.right.as_deref(), Some("\"b@example.com\""));
        let item = find("$.items[2]");
        assert_eq!(item.kind, DiffKind::Added);
        assert_eq!(item.right.as_deref(), Some("3"));
        let old = find("$.old");
        assert_eq!(old.kind, DiffKind::Removed);
        assert_eq!(old.left.as_deref(), Some("true"));
        assert_eq!(old.right, None);
        assert!(diff
            .entries
            .iter()
            .all(|e| e.path != "$.same" && e.path != "$.user.role"));

        assert!(diff_response_bodies(left, left).entries.is_empty());

        // Non-JSON bodies fall back to a text line diff.
        let text_diff = diff_response_bodies("alpha\nbeta", "alpha\ngamma\nbeta");
        assert!(text_diff
            .note
            .as_deref()
            .unwrap_or("")
            .contains("文本行"));
        assert_eq!(text_diff.added, 1);
        assert_eq!(text_diff.removed, 0);
        assert!(text_diff
            .entries
            .iter()
            .any(|e| e.kind == DiffKind::Added && e.right.as_deref() == Some("gamma")));
    }

    #[test]
    fn json_path_child_quotes_non_identifier_keys() {
        assert_eq!(json_path_child("$", "user"), "$.user");
        assert_eq!(json_path_child("$.user", "name"), "$.user.name");
        assert_eq!(json_path_child("$", "a.b"), "$[\"a.b\"]");
        assert_eq!(json_path_child("$", "with space"), "$[\"with space\"]");
        assert_eq!(json_path_child("$", ""), "$[\"\"]");
        assert_eq!(json_path_child("$.items[0]", "id"), "$.items[0].id");
    }

    #[test]
    fn find_replace_previews_every_field_and_respects_case() {
        let mut collection = CollectionData {
            id: "col-find".into(),
            name: "Demo API".into(),
            ..Default::default()
        };
        collection.folders.push(FolderData {
            id: "fld-users".into(),
            name: "Users".into(),
            ..Default::default()
        });
        collection.requests.push(RequestData {
            id: "req-user".into(),
            name: "Get user".into(),
            folder_id: Some("fld-users".into()),
            url: "https://api.example.com/users/alice".into(),
            headers_text: "X-User: alice".into(),
            body_text: "{\"user\":\"alice\"}".into(),
            pre_request_script: "const user = 'alice';".into(),
            test_script: "pm.expect(user).to.eql('alice');".into(),
            ..Default::default()
        });
        collection.variables.push(VariableData {
            key: "user_key".into(),
            value: "alice".into(),
            description: String::new(),
            secret: false,
            enabled: true,
        });
        collection.variables.push(VariableData {
            key: "vault_entry".into(),
            value: "alice".into(),
            description: String::new(),
            secret: true,
            enabled: true,
        });
        let environments = vec![EnvironmentData {
            id: "env-dev".into(),
            name: "开发".into(),
            variables: vec![VariableData {
                key: "user_env".into(),
                value: "alice".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            }],
        }];
        let globals = vec![VariableData {
            key: "user_global".into(),
            value: "alice".into(),
            description: String::new(),
            secret: false,
            enabled: true,
        }];

        let matches = find_replace_matches(
            &[collection.clone()],
            &environments,
            &globals,
            "user",
            false,
        );
        assert!(!matches
            .iter()
            .any(|m| m.category == FindCategory::Name && m.field_label == "集合名称"));
        assert!(matches
            .iter()
            .any(|m| m.category == FindCategory::Name && m.field_label == "文件夹名称"));
        assert!(matches
            .iter()
            .any(|m| m.category == FindCategory::Name && m.field_label == "请求名称"));
        assert!(matches.iter().any(|m| m.category == FindCategory::Url));
        assert!(matches.iter().any(|m| m.category == FindCategory::Headers));
        assert!(matches.iter().any(|m| m.category == FindCategory::Body));
        assert!(matches
            .iter()
            .any(|m| m.category == FindCategory::Script && m.field_label == "Pre-request 脚本"));
        assert!(matches
            .iter()
            .any(|m| m.category == FindCategory::Script && m.field_label == "Tests 脚本"));
        assert_eq!(
            matches
                .iter()
                .filter(|m| m.category == FindCategory::Variable)
                .count(),
            3
        );
        assert!(find_replace_matches(&[collection.clone()], &environments, &globals, "", false)
            .is_empty());
        assert!(find_replace_matches(&[collection.clone()], &environments, &globals, "ALICE", true)
            .is_empty());
        assert!(!find_replace_matches(&[collection.clone()], &environments, &globals, "ALICE", false)
            .is_empty());
        // Secret variable values never participate in search previews (keys still do).
        let alice = find_replace_matches(
            &[collection.clone()],
            &environments,
            &globals,
            "alice",
            false,
        );
        assert_eq!(
            alice
                .iter()
                .filter(|m| m.category == FindCategory::Variable)
                .count(),
            3
        );
        assert!(alice
            .iter()
            .all(|m| m.matched_text != "alice" || m.category != FindCategory::Variable
                || !m.location.contains("vault_entry")));
    }

    #[test]
    fn apply_find_replace_is_literal_and_updates_all_scopes() {
        let mut collection = CollectionData {
            id: "col-replace".into(),
            name: "User Collection".into(),
            ..Default::default()
        };
        collection.folders.push(FolderData {
            id: "fld-user".into(),
            name: "User Folder".into(),
            ..Default::default()
        });
        collection.requests.push(RequestData {
            id: "req-user".into(),
            name: "User Request".into(),
            folder_id: Some("fld-user".into()),
            url: "https://api.example.com/user".into(),
            headers_text: "X-User: user".into(),
            body_text: "{\"user\":\"user\"}".into(),
            pre_request_script: "const user = 1;".into(),
            test_script: "pm.test('User', () => {});".into(),
            ..Default::default()
        });
        collection.variables.push(VariableData {
            key: "user_key".into(),
            value: "user".into(),
            description: String::new(),
            secret: false,
            enabled: true,
        });
        collection.variables.push(VariableData {
            key: "vault_entry".into(),
            value: "user".into(),
            description: String::new(),
            secret: true,
            enabled: true,
        });
        let mut collections = vec![collection];
        let mut environments = vec![EnvironmentData {
            id: "env-replace".into(),
            name: "开发".into(),
            variables: vec![VariableData {
                key: "user_env".into(),
                value: "user".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            }],
        }];
        let mut globals = vec![VariableData {
            key: "user_global".into(),
            value: "user".into(),
            description: String::new(),
            secret: false,
            enabled: true,
        }];

        // Case-sensitive lookup only touches upper-case occurrences (names, header, test name).
        let mut case_collections = collections.clone();
        let mut case_environments = environments.clone();
        let mut case_globals = globals.clone();
        assert_eq!(
            apply_find_replace(
                &mut case_collections,
                &mut case_environments,
                &mut case_globals,
                "User",
                "x",
                true
            ),
            5
        );
        assert_eq!(case_collections[0].name, "x Collection");
        assert_eq!(case_collections[0].requests[0].headers_text, "X-x: user");

        // `$1` and `\\` must be inserted literally (no regex/capture expansion).
        let replacement = "$1\\$path";
        let count = apply_find_replace(
            &mut collections,
            &mut environments,
            &mut globals,
            "user",
            replacement,
            false,
        );
        assert_eq!(count, 16);
        assert_eq!(collections[0].name, "$1\\$path Collection");
        assert_eq!(collections[0].folders[0].name, "$1\\$path Folder");
        let req = &collections[0].requests[0];
        assert_eq!(req.name, "$1\\$path Request");
        assert_eq!(req.url, "https://api.example.com/$1\\$path");
        assert_eq!(req.headers_text, "X-$1\\$path: $1\\$path");
        assert_eq!(req.body_text, "{\"$1\\$path\":\"$1\\$path\"}");
        assert_eq!(req.pre_request_script, "const $1\\$path = 1;");
        assert!(req.test_script.contains("'$1\\$path'"));
        assert_eq!(collections[0].variables[0].key, "$1\\$path_key");
        assert_eq!(collections[0].variables[0].value, "$1\\$path");
        assert_eq!(collections[0].variables[1].value, "user");
        assert_eq!(environments[0].variables[0].key, "$1\\$path_env");
        assert_eq!(environments[0].variables[0].value, "$1\\$path");
        assert_eq!(globals[0].key, "$1\\$path_global");
        assert_eq!(globals[0].value, "$1\\$path");

        assert_eq!(
            apply_find_replace(
                &mut collections,
                &mut environments,
                &mut globals,
                "",
                "x",
                false
            ),
            0
        );
    }

    #[test]
    fn workspace_shortcuts_require_plain_control_and_expected_key() {
        assert_eq!(
            workspace_shortcut("enter", true, false, false),
            Some(WorkspaceShortcut::Send)
        );
        assert_eq!(
            workspace_shortcut("return", true, false, false),
            Some(WorkspaceShortcut::Send)
        );
        assert_eq!(
            workspace_shortcut("s", true, false, false),
            Some(WorkspaceShortcut::Save)
        );
        assert_eq!(
            workspace_shortcut("n", true, false, false),
            Some(WorkspaceShortcut::NewRequest)
        );
        // Missing / extra modifiers or unrelated keys never trigger shortcuts.
        assert_eq!(workspace_shortcut("s", false, false, false), None);
        assert_eq!(workspace_shortcut("s", true, true, false), None);
        assert_eq!(workspace_shortcut("n", true, false, true), None);
        assert_eq!(workspace_shortcut("enter", true, true, false), None);
        assert_eq!(workspace_shortcut("k", true, false, false), None);
    }

    #[test]
    fn regex_find_replace_supports_captures_and_invalid_patterns() {
        let collection = CollectionData {
            id: "col-rx".into(),
            name: "Demo".into(),
            requests: vec![RequestData {
                id: "r1".into(),
                name: "Get user42".into(),
                url: "https://api.example.com/users/user42?u=user42".into(),
                headers_text: "X-User: user7".into(),
                body_text: "{\"user42\":\"user7\"}".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let empty_envs: Vec<EnvironmentData> = Vec::new();
        let globals: Vec<VariableData> = Vec::new();

        // Literal mode treats regex metacharacters literally.
        assert!(find_replace_matches(
            &[collection.clone()],
            &empty_envs,
            &globals,
            "user(\\d+)",
            false
        )
        .is_empty());

        let matches = find_replace_matches_checked(
            &[collection.clone()],
            &empty_envs,
            &globals,
            "user(\\d+)",
            false,
            true,
        )
        .unwrap();
        assert_eq!(matches.len(), 6);
        assert!(matches.iter().any(|m| m.matched_text == "user42"));

        // Invalid patterns return a readable error instead of matching / panicking.
        let err = find_replace_matches_checked(
            &[collection.clone()],
            &empty_envs,
            &globals,
            "user(",
            false,
            true,
        )
        .unwrap_err();
        assert!(err.contains("正则表达式无效"), "{err}");
        let mut no_envs: Vec<EnvironmentData> = Vec::new();
        let mut no_globals: Vec<VariableData> = Vec::new();
        let mut bad_cols = vec![collection.clone()];
        assert!(apply_find_replace_checked(
            &mut bad_cols,
            &mut no_envs,
            &mut no_globals,
            "user(",
            "x",
            false,
            true
        )
        .is_err());
        assert_eq!(bad_cols[0].requests[0].name, "Get user42");

        // Capture groups expand in regex mode; `$$` becomes a literal `$`.
        let mut cols = vec![collection];
        let count = apply_find_replace_checked(
            &mut cols,
            &mut no_envs,
            &mut no_globals,
            "user(\\d+)",
            "member-$1-$$",
            false,
            true,
        )
        .unwrap();
        assert_eq!(count, 6);
        let req = &cols[0].requests[0];
        assert_eq!(req.name, "Get member-42-$");
        assert_eq!(
            req.url,
            "https://api.example.com/users/member-42-$?u=member-42-$"
        );
        assert_eq!(req.headers_text, "X-User: member-7-$");
        assert_eq!(req.body_text, "{\"member-42-$\":\"member-7-$\"}");

        // Zero-length regex matches are ignored (no infinite loop / empty bumps).
        let mut empty_cols: Vec<CollectionData> = Vec::new();
        assert!(find_replace_matches_checked(
            &empty_cols,
            &empty_envs,
            &globals,
            "z*",
            false,
            true
        )
        .unwrap()
        .is_empty());
        assert_eq!(
            apply_find_replace_checked(
                &mut empty_cols,
                &mut no_envs,
                &mut no_globals,
                "z*",
                "x",
                false,
                true
            )
            .unwrap(),
            0
        );
    }

    #[test]
    fn path_variables_resolve_templates_encode_and_warn() {
        let vars = BTreeMap::from([
            ("user_id".to_string(), "林 知/夏".to_string()),
            ("loop_a".to_string(), "{{loop_b}}".to_string()),
            ("loop_b".to_string(), "{{loop_a}}".to_string()),
        ]);
        let path_vars = vec![
            PathVarData::new("id", "{{user_id}}"),
            PathVarData::new("post", "p 1?x"),
            PathVarData::new("missing_tpl", "{{nope}}"),
            PathVarData::new("cyclic", "{{loop_a}}"),
            PathVarData::new("empty", ""),
            PathVarData::new("unused", "ignored"),
        ];
        let mut warnings = Vec::new();
        let out = substitute_request_path_vars(
            "{{base_url}}/users/:id/posts/:post/:missing_tpl/:cyclic/:empty?x=:id#f",
            &path_vars,
            &vars,
            &mut warnings,
        );
        assert_eq!(
            out,
            "{{base_url}}/users/%E6%9E%97%20%E7%9F%A5%2F%E5%A4%8F/posts/p%201%3Fx/:missing_tpl/:cyclic/:empty?x=:id#f"
        );
        assert!(warnings
            .iter()
            .any(|w| w.contains("路径变量 `missing_tpl` 中变量未定义：nope")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("路径变量 `cyclic` 中变量存在循环引用：loop_a → loop_b → loop_a")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("路径变量 `:empty` 未填写")));
    }

    #[test]
    fn snippet_request_resolves_variables_path_vars_auth_and_body() {
        let vars = BTreeMap::from([
            ("base_url".to_string(), "https://api.example.com".to_string()),
            ("token".to_string(), "secret-token".to_string()),
            ("user_id".to_string(), "usr 1".to_string()),
        ]);
        let request = RequestData {
            id: "req-snippet".into(),
            name: "生成代码".into(),
            method: "PATCH".into(),
            url: "{{base_url}}/v1/users/:id?expand=true".into(),
            path_vars: vec![PathVarData::new("id", "{{user_id}}")],
            headers_text: "Accept: application/json\nX-Trace: trace-{{token}}\nAuthorization: Bearer {{token}}\n# comment\nbad-line".into(),
            body_text: "{\"name\": \"{{user_id}}\"}".into(),
            body_mode: "raw".into(),
            timeout_ms: 12_000,
            follow_redirects: false,
            ..RequestData::default()
        };
        let auth = AuthData {
            kind: "api_key".into(),
            api_key_name: "X-Api-Key".into(),
            api_key_value: "{{token}}".into(),
            api_key_in: "header".into(),
            ..AuthData::default()
        };
        let mut warnings = Vec::new();
        let snippet = build_snippet_request(&request, &auth, &vars, &mut warnings);
        assert_eq!(snippet.method, "PATCH");
        assert_eq!(
            snippet.url,
            "https://api.example.com/v1/users/usr%201?expand=true"
        );
        assert!(snippet
            .headers
            .iter()
            .any(|(name, value)| name == "Accept" && value == "application/json"));
        assert!(snippet
            .headers
            .iter()
            .any(|(name, value)| name == "X-Trace" && value == "trace-secret-token"));
        assert!(snippet
            .headers
            .iter()
            .any(|(name, value)| name == "Authorization" && value == "Bearer secret-token"));
        assert!(snippet
            .headers
            .iter()
            .any(|(name, value)| name == "X-Api-Key" && value == "secret-token"));
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("Headers 第 5 行缺少冒号")));
        assert_eq!(snippet.timeout_ms, Some(12_000));
        assert!(!snippet.follow_redirects);
        match &snippet.body {
            SnippetBody::Raw {
                content_type,
                content,
            } => {
                assert_eq!(content_type, "application/json");
                assert_eq!(content, "{\"name\": \"usr 1\"}");
            }
            other => panic!("unexpected snippet body: {other:?}"),
        }
        let code = apilogue_core::generate_snippet(&snippet, SnippetLanguage::PythonRequests);
        assert!(code.contains("https://api.example.com/v1/users/usr%201?expand=true"));
        assert!(code.contains("\"X-Api-Key\": \"secret-token\""));
        assert!(code.contains("timeout=12"));
    }

    #[test]
    fn cookie_jar_matches_merges_manual_header_and_respects_secure_expiry() {
        let now = 1_000;
        let jar = vec![
            CookieData {
                name: "sid".into(),
                value: "abc".into(),
                domain: "api.example.com".into(),
                host_only: false,
                path: "/".into(),
                expires_at: None,
                secure: true,
                created_at: 1,
                ..CookieData::default()
            },
            CookieData {
                name: "pref".into(),
                value: "dark".into(),
                domain: "api.example.com".into(),
                host_only: true,
                path: "/app".into(),
                expires_at: Some(2_000),
                created_at: 2,
                ..CookieData::default()
            },
        ];
        let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
        assert_eq!(
            apply_cookie_jar_to_headers(
                &mut headers,
                &jar,
                "https://api.example.com/app/page",
                now
            ),
            2
        );
        assert_eq!(
            headers
                .iter()
                .find(|(name, _)| name == "Cookie")
                .map(|(_, value)| value.as_str()),
            Some("pref=dark; sid=abc")
        );

        // Manual cookie names win; missing jar cookies are still appended.
        let mut manual = vec![("Cookie".to_string(), "sid=manual; other=1".to_string())];
        assert_eq!(
            apply_cookie_jar_to_headers(
                &mut manual,
                &jar,
                "https://api.example.com/app/page",
                now
            ),
            1
        );
        assert_eq!(manual[0].1, "sid=manual; other=1; pref=dark");

        // Plain HTTP drops Secure cookies; expired cookies are skipped.
        let mut http = Vec::new();
        assert_eq!(
            apply_cookie_jar_to_headers(
                &mut http,
                &jar,
                "http://api.example.com/app/page",
                1_500
            ),
            1
        );
        assert_eq!(
            http,
            vec![("Cookie".to_string(), "pref=dark".to_string())]
        );
        let mut expired = Vec::new();
        assert_eq!(
            apply_cookie_jar_to_headers(
                &mut expired,
                &jar,
                "https://api.example.com/app/page",
                2_000
            ),
            1
        );
        assert_eq!(expired[0].1, "sid=abc");
    }

    #[test]
    fn set_cookie_records_update_jar_delete_and_validate_manual_form() {
        let mut jar = Vec::new();
        let records = vec![
            (
                "https://api.example.com/app/login".to_string(),
                "sid=abc; Path=/; HttpOnly".to_string(),
            ),
            (
                "https://api.example.com/app/login".to_string(),
                "pref=dark; Path=/; Max-Age=3600; Secure".to_string(),
            ),
            (
                "https://api.example.com/app/login".to_string(),
                "bad=1; Domain=evil.com".to_string(),
            ),
        ];
        assert_eq!(absorb_set_cookie_records(&mut jar, &records, 1_000), 2);
        assert_eq!(jar.len(), 2);
        let pref = jar.iter().find(|c| c.name == "pref").expect("pref cookie");
        assert_eq!(pref.expires_at, Some(4_600));
        assert!(pref.secure);
        let sid = jar.iter().find(|c| c.name == "sid").expect("sid cookie");
        assert!(sid.is_session());
        assert!(sid.http_only);
        assert!(jar.iter().all(|c| c.name != "bad"));

        // Max-Age=0 deletes the existing cookie.
        let delete = vec![(
            "https://api.example.com/app/login".to_string(),
            "sid=; Max-Age=0; Path=/".to_string(),
        )];
        assert_eq!(absorb_set_cookie_records(&mut jar, &delete, 1_010), 1);
        assert_eq!(jar.len(), 1);
        assert_eq!(jar[0].name, "pref");

        // Manual form validation helpers.
        assert_eq!(
            normalize_cookie_domain_input(".Example.COM"),
            Some(("example.com".to_string(), false))
        );
        assert_eq!(
            normalize_cookie_domain_input("api.example.com"),
            Some(("api.example.com".to_string(), true))
        );
        assert!(normalize_cookie_domain_input("api.example.com:8080").is_none());
        assert!(normalize_cookie_domain_input("   ").is_none());
        assert_eq!(normalize_cookie_path_input(""), Some("/".to_string()));
        assert_eq!(
            normalize_cookie_path_input("/app"),
            Some("/app".to_string())
        );
        assert!(normalize_cookie_path_input("app").is_none());
    }

    #[test]
    fn runner_requests_use_cookie_jar_and_return_set_cookies() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .ok();
            let mut buf = vec![0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = b"ok";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nSet-Cookie: sid=abc; Path=/; HttpOnly\r\nSet-Cookie: pref=dark; Path=/app; Max-Age=3600\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(body).ok();
            stream.flush().ok();
            request
        });
        let request = RequestData {
            id: "req-cookie".into(),
            name: "登录".into(),
            method: "GET".into(),
            url: format!("http://{addr}/app/login"),
            headers_text: "Cookie: manual=1".into(),
            ..RequestData::default()
        };
        let jar = vec![CookieData {
            name: "sid".into(),
            value: "preloaded".into(),
            domain: "127.0.0.1".into(),
            host_only: true,
            path: "/".into(),
            expires_at: None,
            created_at: 1,
            ..CookieData::default()
        }];
        let script_vars = apilogue_script::ScriptVariables {
            environment: BTreeMap::new(),
            globals: BTreeMap::new(),
            collection: BTreeMap::new(),
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        };
        let output = execute_runner_request(
            request,
            String::new(),
            String::new(),
            1,
            BTreeMap::new(),
            script_vars,
            jar,
            true,
            5_000,
            64 * 1024 * 1024,
            true,
            false,
            None,
            None,
            None,
            None,
        );
        let captured = server.join().expect("mock thread");
        assert!(output.result.ok, "error={:?}", output.result.error);
        let lower = captured.to_ascii_lowercase();
        assert!(
            lower.contains("cookie: manual=1; sid=preloaded"),
            "captured={captured}"
        );
        assert_eq!(output.set_cookies.len(), 2);
        assert_eq!(output.set_cookies[0].1, "sid=abc; Path=/; HttpOnly");
        assert_eq!(
            output.set_cookies[1].1,
            "pref=dark; Path=/app; Max-Age=3600"
        );
        assert!(output.set_cookies[0].0.ends_with("/app/login"));
    }

    #[test]
    fn runner_flow_control_resolves_linear_jumps_and_stops() {
        let requests = vec![
            RequestData {
                id: "r1".into(),
                name: "登录".into(),
                ..RequestData::default()
            },
            RequestData {
                id: "r2".into(),
                name: "查询".into(),
                ..RequestData::default()
            },
        ];
        // Linear order advances within the iteration, then wraps to the next.
        assert_eq!(
            resolve_runner_next(&requests, 0, 1, 2, None),
            RunnerAdvance::Next {
                index: 1,
                iteration: 1
            }
        );
        assert_eq!(
            resolve_runner_next(&requests, 1, 1, 2, None),
            RunnerAdvance::Next {
                index: 0,
                iteration: 2
            }
        );
        assert_eq!(
            resolve_runner_next(&requests, 1, 2, 2, None),
            RunnerAdvance::Finished
        );
        // Jump by request name or id stays in the same iteration.
        assert_eq!(
            resolve_runner_next(
                &requests,
                1,
                2,
                2,
                Some(&apilogue_script::NextRequestDirective::Name("  登录 ".into()))
            ),
            RunnerAdvance::Next {
                index: 0,
                iteration: 2
            }
        );
        assert_eq!(
            resolve_runner_next(
                &requests,
                0,
                1,
                2,
                Some(&apilogue_script::NextRequestDirective::Name("r2".into()))
            ),
            RunnerAdvance::Next {
                index: 1,
                iteration: 1
            }
        );
        // null stops the run; unknown targets stop with a readable error.
        assert_eq!(
            resolve_runner_next(
                &requests,
                0,
                1,
                2,
                Some(&apilogue_script::NextRequestDirective::Stop)
            ),
            RunnerAdvance::StopByScript
        );
        assert_eq!(
            resolve_runner_next(
                &requests,
                0,
                1,
                2,
                Some(&apilogue_script::NextRequestDirective::Name("不存在".into()))
            ),
            RunnerAdvance::UnknownTarget("不存在".into())
        );
        assert_eq!(
            resolve_runner_next(&[], 0, 1, 1, None),
            RunnerAdvance::Finished
        );
    }

    #[test]
    fn runner_flow_control_pre_script_skip_and_next_request() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let script_vars = apilogue_script::ScriptVariables {
            environment: BTreeMap::new(),
            globals: BTreeMap::new(),
            collection: BTreeMap::new(),
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        };
        // skipRequest aborts before the HTTP request (invalid URL never used).
        let skipped_request = RequestData {
            id: "r-skip".into(),
            name: "跳过请求".into(),
            method: "GET".into(),
            url: "http://127.0.0.1:1/never".into(),
            pre_request_script:
                r#"pm.execution.skipRequest(); pm.execution.setNextRequest("下一步");"#.into(),
            ..RequestData::default()
        };
        let output = execute_runner_request(
            skipped_request,
            String::new(),
            String::new(),
            1,
            BTreeMap::new(),
            script_vars.clone(),
            Vec::new(),
            false,
            5_000,
            64 * 1024 * 1024,
            true,
            false,
            None,
            None,
            None,
            None,
        );
        assert!(output.result.skipped, "error={:?}", output.result.error);
        assert!(!output.result.passed());
        assert!(output.result.error.is_none());
        assert_eq!(output.result.status_text, "已跳过");
        assert_eq!(
            output.next_request,
            Some(apilogue_script::NextRequestDirective::Name("下一步".into()))
        );

        // Tests-phase setNextRequest overrides the pre-request directive.
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .ok();
            let mut buf = vec![0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = b"ok";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).ok();
            stream.write_all(body).ok();
            stream.flush().ok();
        });
        let request = RequestData {
            id: "r-tests".into(),
            name: "测试阶段".into(),
            method: "GET".into(),
            url: format!("http://{addr}/flow"),
            pre_request_script: r#"pm.execution.setNextRequest("登录");"#.into(),
            test_script: r#"pm.test("ok", () => pm.expect(pm.response.code).to.equal(200)); pm.execution.setNextRequest("查询");"#.into(),
            ..RequestData::default()
        };
        let output = execute_runner_request(
            request,
            String::new(),
            String::new(),
            2,
            BTreeMap::new(),
            script_vars,
            Vec::new(),
            false,
            5_000,
            64 * 1024 * 1024,
            true,
            true,
            None,
            None,
            None,
            None,
        );
        server.join().expect("mock thread");
        assert!(output.result.ok, "error={:?}", output.result.error);
        assert!(!output.result.skipped);
        assert_eq!(output.result.tests.len(), 1);
        assert!(output.result.tests[0].passed);
        let saved = output
            .result
            .response
            .as_ref()
            .expect("save_responses should store the response");
        assert_eq!(saved.status, 200);
        assert_eq!(saved.body, "ok");
        assert!(!saved.body_truncated);
        assert_eq!(
            output.next_request,
            Some(apilogue_script::NextRequestDirective::Name("查询".into()))
        );
    }

    #[test]
    fn runner_local_variables_flow_into_templates_and_tests_without_persisting() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        // Pure mutation priority / fallback for the local scope.
        let mut vars = BTreeMap::from([("x".to_string(), "env".to_string())]);
        let mut script_vars = apilogue_script::ScriptVariables {
            environment: BTreeMap::from([("x".to_string(), "env".to_string())]),
            ..Default::default()
        };
        apply_mutations_to_maps(
            &[apilogue_script::VariableMutation {
                scope: "variables".into(),
                key: "x".into(),
                value: Some("local".into()),
            }],
            &mut vars,
            &mut script_vars,
        );
        assert_eq!(vars.get("x").map(String::as_str), Some("local"));
        assert_eq!(script_vars.local.get("x").map(String::as_str), Some("local"));
        apply_mutations_to_maps(
            &[apilogue_script::VariableMutation {
                scope: "variables".into(),
                key: "x".into(),
                value: None,
            }],
            &mut vars,
            &mut script_vars,
        );
        assert_eq!(vars.get("x").map(String::as_str), Some("env"));
        assert!(!script_vars.local.contains_key("x"));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .ok();
            let mut buf = vec![0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = b"ok";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
            let _ = stream.flush();
            head
        });
        let request = RequestData {
            id: "r-local".into(),
            name: "本地变量".into(),
            method: "GET".into(),
            url: format!("http://{addr}/items/{{{{local_id}}}}"),
            pre_request_script:
                r#"pm.variables.set("local_id", "42"); pm.environment.set("shared", "kept");"#
                    .into(),
            test_script:
                r#"pm.test("local visible in tests", () => { pm.expect(pm.variables.get("local_id")).to.equal("42"); pm.expect(pm.environment.get("local_id")).to.be.undefined; });"#
                    .into(),
            ..RequestData::default()
        };
        let script_vars = apilogue_script::ScriptVariables {
            environment: BTreeMap::new(),
            globals: BTreeMap::new(),
            collection: BTreeMap::new(),
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        };
        let output = execute_runner_request(
            request,
            String::new(),
            String::new(),
            1,
            BTreeMap::new(),
            script_vars,
            Vec::new(),
            false,
            5_000,
            64 * 1024 * 1024,
            true,
            false,
            None,
            None,
            None,
            None,
        );
        let captured = server.join().expect("mock thread");
        assert!(output.result.ok, "error={:?}", output.result.error);
        assert_eq!(output.result.tests.len(), 1);
        assert!(
            output.result.tests[0].passed,
            "{:?}",
            output.result.tests[0].error
        );
        assert!(
            captured.starts_with("GET /items/42 "),
            "captured={captured}"
        );
        let local_mutation = output
            .mutations
            .iter()
            .find(|m| m.scope == "variables" && m.key == "local_id")
            .expect("local mutation");
        assert_eq!(local_mutation.value.as_deref(), Some("42"));
        assert!(output.mutations.iter().any(|m| {
            m.scope == "environment" && m.key == "shared" && m.value.as_deref() == Some("kept")
        }));
        assert!(!output
            .mutations
            .iter()
            .any(|m| m.scope == "environment" && m.key == "local_id"));
    }

    #[test]
    fn script_options_share_cookie_jar_and_normalise_script_results() {
        let jar = vec![
            CookieData {
                name: "persistent".into(),
                value: "p".into(),
                domain: "a.test".into(),
                expires_at: Some(2_000),
                created_at: 2,
                ..CookieData::default()
            },
            CookieData {
                name: "session".into(),
                value: "s".into(),
                domain: "a.test".into(),
                expires_at: None,
                created_at: 3,
                ..CookieData::default()
            },
        ];
        let enabled = script_options_for_jar(&jar, true, 12_000);
        assert_eq!(enabled.cookie_jar.as_ref().map(|list| list.len()), Some(2));
        assert_eq!(enabled.send_request_timeout_ms, 12_000);
        let disabled = script_options_for_jar(&jar, false, 0);
        assert!(disabled.cookie_jar.is_none());
        assert_eq!(disabled.send_request_timeout_ms, 50);

        let core = [
            apilogue_core::Cookie {
                name: "expired".into(),
                value: "x".into(),
                domain: "a.test".into(),
                host_only: true,
                path: "/".into(),
                expires_at: Some(50),
                secure: false,
                http_only: false,
                same_site: None,
                created_at: 1,
            },
            apilogue_core::Cookie {
                name: "persistent".into(),
                value: "p".into(),
                domain: "a.test".into(),
                host_only: true,
                path: "/".into(),
                expires_at: Some(2_000),
                secure: false,
                http_only: false,
                same_site: None,
                created_at: 2,
            },
            apilogue_core::Cookie {
                name: "session".into(),
                value: "s".into(),
                domain: "a.test".into(),
                host_only: true,
                path: "/".into(),
                expires_at: None,
                secure: false,
                http_only: false,
                same_site: None,
                created_at: 3,
            },
        ];
        let normalised = jar_from_script(&core, 100);
        assert_eq!(
            normalised
                .iter()
                .map(|cookie| cookie.name.as_str())
                .collect::<Vec<_>>(),
            vec!["persistent", "session"]
        );
        assert!(normalised[0].expires_at.is_some());
        assert!(normalised[1].is_session());
        let core_options = script_options_for_core_jar(&core, true, 9_000);
        assert_eq!(core_options.cookie_jar.as_ref().map(|list| list.len()), Some(3));

        let mut runner_jar = Vec::new();
        absorb_core_set_cookies(
            &mut runner_jar,
            &[
                apilogue_http::SetCookieRecord {
                    url: "https://api.example.com/app/login".into(),
                    value: "sid=abc; Path=/".into(),
                },
                apilogue_http::SetCookieRecord {
                    url: "https://api.example.com/app/login".into(),
                    value: "bad=1; Domain=evil.com".into(),
                },
            ],
            100,
        );
        assert_eq!(runner_jar.len(), 1);
        assert_eq!(runner_jar[0].name, "sid");
        assert_eq!(runner_jar[0].path, "/");
    }

    #[test]
    fn runner_pre_script_send_request_cookies_feed_main_request() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            let responses = [
                "HTTP/1.1 200 OK\r\nSet-Cookie: sid=runner; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string(),
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}".to_string(),
            ];
            for response in responses {
                let (mut stream, _) = listener.accept().expect("accept");
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                    .ok();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                seen.push(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
            seen
        });
        let request = RequestData {
            id: "req-pre-cookie".into(),
            name: "预脚本 Cookie".into(),
            method: "GET".into(),
            url: format!("http://{addr}/main"),
            headers_text: "Accept: application/json".into(),
            pre_request_script: format!(
                "const r = await pm.sendRequest(\"http://{addr}/auth\");\npm.test(\"pre cookie\", () => pm.expect(r.code).to.equal(200));"
            ),
            timeout_ms: 5_000,
            ..RequestData::default()
        };
        let jar = vec![CookieData {
            name: "theme".into(),
            value: "light".into(),
            domain: "127.0.0.1".into(),
            host_only: true,
            path: "/".into(),
            expires_at: None,
            created_at: 1,
            ..CookieData::default()
        }];
        let script_vars = apilogue_script::ScriptVariables {
            environment: BTreeMap::new(),
            globals: BTreeMap::new(),
            collection: BTreeMap::new(),
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        };
        let output = execute_runner_request(
            request,
            String::new(),
            String::new(),
            1,
            BTreeMap::new(),
            script_vars,
            jar,
            true,
            5_000,
            64 * 1024 * 1024,
            true,
            false,
            None,
            None,
            None,
            None,
        );
        let seen = server.join().expect("mock server");
        assert!(
            output.result.ok,
            "error={:?} tests={:?}",
            output.result.error, output.result.tests
        );
        assert!(
            output.result.tests.iter().all(|test| test.passed),
            "tests={:?}",
            output.result.tests
        );
        let auth_req = seen[0].to_ascii_lowercase();
        let main_req = seen[1].to_ascii_lowercase();
        assert!(auth_req.contains("get /auth"), "auth={}", seen[0]);
        assert!(
            auth_req.contains("cookie: theme=light"),
            "auth={}",
            seen[0]
        );
        assert!(main_req.contains("get /main"), "main={}", seen[1]);
        assert!(main_req.contains("theme=light"), "main={}", seen[1]);
        assert!(main_req.contains("sid=runner"), "main={}", seen[1]);
        let jar = output.cookie_jar.expect("jar returned");
        assert!(jar
            .iter()
            .any(|cookie| cookie.name == "sid" && cookie.value == "runner"));
        assert!(jar
            .iter()
            .any(|cookie| cookie.name == "theme" && cookie.value == "light"));
        assert!(output.set_cookies.is_empty());
    }

    #[test]
    fn environment_quick_viewer_counts_and_masks_secret_values() {
        let env = EnvironmentData {
            id: "env-dev".into(),
            name: "开发环境".into(),
            variables: vec![
                VariableData {
                    key: "base_url".into(),
                    value: "https://api.example.com".into(),
                    enabled: true,
                    ..Default::default()
                },
                VariableData {
                    key: "token".into(),
                    value: "s3cret".into(),
                    secret: true,
                    enabled: true,
                    ..Default::default()
                },
                VariableData {
                    key: "old".into(),
                    value: "x".into(),
                    enabled: false,
                    ..Default::default()
                },
                VariableData {
                    key: "  ".into(),
                    value: "ignored".into(),
                    enabled: true,
                    ..Default::default()
                },
            ],
        };
        assert_eq!(environment_variable_counts(&env), (2, 3));
        assert_eq!(variable_counts(&env.variables), (2, 3));
        assert_eq!(variable_counts(&[]), (0, 0));
        assert_eq!(env_viewer_value("s3cret", true, false), "••••••••");
        assert_eq!(env_viewer_value("s3cret", true, true), "s3cret");
        assert_eq!(env_viewer_value("", false, false), "（未填写）");
        assert_eq!(env_viewer_value("v1", false, false), "v1");
    }

    #[test]
    fn unused_variable_scan_covers_active_fields_and_dependencies() {
        assert_eq!(
            template_variable_names("{{base}}/{{ api_version }}/{{$guid}}/{{base}}/{{missing}}"),
            vec![
                "base".to_string(),
                "api_version".to_string(),
                "missing".to_string()
            ]
        );
        let collection = CollectionData {
            id: "col".into(),
            name: "测试集合".into(),
            pre_request_script: "pm.environment.set('x', '{{coll_script}}')".into(),
            test_script: String::new(),
            auth: AuthData {
                kind: "bearer".into(),
                token: "{{coll_token}}".into(),
                username: "{{inactive_user}}".into(),
                ..Default::default()
            },
            folders: vec![FolderData {
                id: "folder".into(),
                name: "文件夹".into(),
                test_script: "pm.test('{{folder_var}}', () => {});".into(),
                ..Default::default()
            }],
            requests: vec![
                RequestData {
                    id: "r-raw".into(),
                    name: "raw".into(),
                    url: "https://example.com/{{url_var}}".into(),
                    path_vars: vec![PathVarData::new("id", "{{path_var}}")],
                    headers_text: "# {{comment_var}}\nX-Test: {{header_var}}\nBadLine {{bad_header}}"
                        .into(),
                    body_mode: "raw".into(),
                    body_text: "{\"k\":\"{{body_var}}\"}".into(),
                    form_fields: vec![FormFieldData::new(
                        "ignored",
                        "{{inactive_form}}",
                        false,
                        true,
                    )],
                    pre_request_script: "{{req_pre}}".into(),
                    test_script: "{{req_test}}".into(),
                    auth: AuthData {
                        kind: "none".into(),
                        token: "{{inactive_token}}".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                RequestData {
                    id: "r-form".into(),
                    name: "form".into(),
                    url: "https://example.com/form".into(),
                    body_mode: "form_data".into(),
                    body_text: "{{stale_body}}".into(),
                    form_fields: vec![
                        FormFieldData::new("{{form_key}}", "{{form_value}}", false, true),
                        FormFieldData::new("disabled", "{{disabled_form}}", false, false),
                    ],
                    auth: AuthData {
                        kind: "basic".into(),
                        username: "{{basic_user}}".into(),
                        password: "{{basic_pass}}".into(),
                        token: "{{unused_bearer}}".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let refs = collection_variable_references(&collection);
        for name in [
            "coll_script",
            "coll_token",
            "folder_var",
            "url_var",
            "path_var",
            "header_var",
            "body_var",
            "req_pre",
            "req_test",
            "form_key",
            "form_value",
            "basic_user",
            "basic_pass",
        ] {
            assert!(refs.contains(name), "missing ref {name}: {refs:?}");
        }
        for name in [
            "inactive_user",
            "comment_var",
            "bad_header",
            "inactive_form",
            "inactive_token",
            "stale_body",
            "disabled_form",
            "unused_bearer",
        ] {
            assert!(!refs.contains(name), "unexpected ref {name}: {refs:?}");
        }

        let seeds = BTreeSet::from(["base_url".to_string(), "orphan_ref".to_string()]);
        let defs = BTreeMap::from([
            (
                "base_url".to_string(),
                vec!["{{proto}}://{{host}}/{{missing_dep}}".to_string()],
            ),
            ("proto".to_string(), vec!["https".to_string()]),
            ("host".to_string(), vec!["{{domain}}".to_string()]),
            ("domain".to_string(), vec!["api.example.com".to_string()]),
            ("orphan".to_string(), vec!["{{lonely}}".to_string()]),
        ]);
        let used = expand_variable_references(&seeds, &defs);
        for name in ["base_url", "proto", "host", "domain", "missing_dep", "orphan_ref"] {
            assert!(used.contains(name), "missing used {name}: {used:?}");
        }
        assert!(!used.contains("orphan"));
        assert!(!used.contains("lonely"));

        // ENV-07 / ENV-16 helper: preserve request order and use effective auth.
        let names = request_variable_names(&collection.requests[0], &collection.auth);
        assert_eq!(
            names,
            vec![
                "url_var".to_string(),
                "path_var".to_string(),
                "header_var".to_string(),
                "body_var".to_string(),
                "req_pre".to_string(),
                "req_test".to_string(),
                "coll_token".to_string(),
            ]
        );
    }

    #[test]
    fn env_batch_text_roundtrips_preserves_metadata_and_masks_secrets() {
        let vars = vec![
            VariableData {
                key: "base_url".into(),
                value: "https://api.example.com".into(),
                description: "基础地址".into(),
                secret: false,
                enabled: true,
            },
            VariableData {
                key: "token".into(),
                value: "s3cret".into(),
                description: "访问令牌".into(),
                secret: true,
                enabled: true,
            },
            VariableData {
                key: "old".into(),
                value: "legacy".into(),
                description: "旧变量".into(),
                secret: false,
                enabled: false,
            },
            VariableData {
                key: "   ".into(),
                value: "ignored".into(),
                description: String::new(),
                secret: false,
                enabled: true,
            },
        ];
        let masked = format_env_batch_text(&vars, true);
        assert!(masked.contains(&format!("token={ENV_BATCH_SECRET_MASK}")));
        assert!(!masked.contains("s3cret"));
        assert!(masked.contains("base_url=https://api.example.com"));
        assert!(masked.contains("old=legacy"));
        assert!(!masked.contains("ignored="));
        let plain = format_env_batch_text(&vars, false);
        assert!(plain.contains("token=s3cret"));

        assert_eq!(
            parse_env_batch_text("# comment\n\n a = 1 \nab=2=3\na = last\n")
                .unwrap(),
            vec![
                ("a".to_string(), "last".to_string()),
                ("ab".to_string(), "2=3".to_string())
            ]
        );
        let err = parse_env_batch_text("ok=1\nmissing equals\n").unwrap_err();
        assert!(err.contains("第 2 行") && err.contains("缺少等号"), "{err}");
        assert!(parse_env_batch_text("=value").unwrap_err().contains("变量名为空"));

        let (applied, added, updated, removed) = apply_env_batch_text(
            &vars,
            "# edited\nbase_url=https://new.example.com\ntoken=••••••••\nnew_var=42\n",
            true,
        )
        .unwrap();
        assert_eq!((added, updated, removed), (1, 1, 1));
        assert_eq!(
            applied.iter().map(|v| v.key.as_str()).collect::<Vec<_>>(),
            vec!["base_url", "token", "new_var"]
        );
        assert_eq!(applied[0].value, "https://new.example.com");
        assert_eq!(applied[0].description, "基础地址");
        assert!(applied[0].enabled);
        // Unchanged mask placeholder keeps the original Secret value and metadata.
        assert_eq!(applied[1].value, "s3cret");
        assert!(applied[1].secret);
        assert_eq!(applied[1].description, "访问令牌");
        assert_eq!(applied[2].value, "42");
        assert!(!applied[2].secret);
        assert!(applied[2].enabled);
        assert_eq!(applied[2].description, "批量编辑添加");

        // Revealed mode allows overwriting a Secret and keeps the Secret flag.
        let (rotated, _a, u, _r) =
            apply_env_batch_text(&vars, "token=rotated\ntoken2=plain\n", false).unwrap();
        assert_eq!(u, 1);
        let token = rotated.iter().find(|v| v.key == "token").unwrap();
        assert_eq!(token.value, "rotated");
        assert!(token.secret);
        let token2 = rotated.iter().find(|v| v.key == "token2").unwrap();
        assert_eq!(token2.value, "plain");
        assert!(!token2.secret);
    }

    #[test]
    fn variable_completion_detects_open_placeholder_and_filters_candidates() {
        let s = "https://x/{{ba";
        assert_eq!(
            detect_variable_completion(s, s.len()),
            Some((s.find("{{").unwrap(), "ba".to_string()))
        );
        let spaced = "{{ base";
        assert_eq!(
            detect_variable_completion(spaced, spaced.len()),
            Some((0, "base".to_string()))
        );
        let second = "{{a}}\n{{b";
        assert_eq!(
            detect_variable_completion(second, second.len()),
            Some((second.rfind("{{").unwrap(), "b".to_string()))
        );
        assert!(detect_variable_completion("{{a}}/x", 2).is_none());
        assert!(detect_variable_completion("plain text", 5).is_none());
        assert!(detect_variable_completion("{{line\nbreak", "{{line\n".len()).is_none());

        let items = vec![
            VariableCompletionItem {
                name: "base_url".into(),
                value: "https://example.com".into(),
                source: "环境",
                secret: false,
            },
            VariableCompletionItem {
                name: "api_base".into(),
                value: "https://api.example.com".into(),
                source: "集合",
                secret: false,
            },
            VariableCompletionItem {
                name: "token".into(),
                value: "s3cret".into(),
                source: "环境",
                secret: true,
            },
            VariableCompletionItem {
                name: "$guid".into(),
                value: "发送时自动生成".into(),
                source: "动态",
                secret: false,
            },
        ];
        let all = filter_variable_completions(&items, "");
        assert_eq!(all.len(), 4);
        let base_hits = filter_variable_completions(&items, "BASE");
        let base: Vec<&str> = base_hits.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(base, vec!["base_url", "api_base"]);
        let token_hits = filter_variable_completions(&items, "TO");
        let token: Vec<&str> = token_hits.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(token, vec!["token"]);
        let guid_hits = filter_variable_completions(&items, "$g");
        let guid: Vec<&str> = guid_hits.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(guid, vec!["$guid"]);
        assert!(filter_variable_completions(&items, "zzz").is_empty());
    }

    #[test]
    fn scope_precedence_prefers_environment_then_collection_then_global() {
        let env = Some(("env-value".to_string(), true));
        let coll = Some(("coll-value".to_string(), false));
        let global = Some(("global-value".to_string(), false));
        let (scope, (value, secret), overridden) =
            resolve_scope_precedence(env.clone(), coll.clone(), global.clone()).unwrap();
        assert_eq!(scope, "Environment");
        assert_eq!(value, "env-value");
        assert!(secret);
        assert_eq!(overridden, vec!["Collection", "Global"]);

        let (scope, (value, secret), overridden) =
            resolve_scope_precedence(None, coll.clone(), global.clone()).unwrap();
        assert_eq!(scope, "Collection");
        assert_eq!(value, "coll-value");
        assert!(!secret);
        assert_eq!(overridden, vec!["Global"]);

        let (scope, (value, _), overridden) =
            resolve_scope_precedence(None, None, global).unwrap();
        assert_eq!(scope, "Global");
        assert_eq!(value, "global-value");
        assert!(overridden.is_empty());

        assert!(resolve_scope_precedence(None, None, None).is_none());
    }

    #[test]
    fn request_preview_text_includes_request_line_headers_body_and_warnings() {
        let preview = RequestPreview {
            method: "POST".into(),
            url: "https://api.example.com/v1/users?page=1".into(),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Tenant-Id".into(), "acme".into()),
            ],
            body_display: "{\"name\":\"林知夏\"}".into(),
            body_bytes_len: 24,
            body_is_binary: false,
            body_truncated: false,
            warnings: vec!["Header `X-Test` 中的变量 `nope` 未定义".into()],
            error: None,
        };
        let text = format_request_preview_text(&preview);
        assert!(text.starts_with("POST https://api.example.com/v1/users?page=1\n"));
        assert!(text.contains("Content-Type: application/json\n"));
        assert!(text.contains("X-Tenant-Id: acme\n\n"));
        assert!(text.contains("{\"name\":\"林知夏\"}\n"));
        assert!(text.contains("警告：\n- Header `X-Test` 中的变量 `nope` 未定义\n"));

        let failed = RequestPreview {
            error: Some("URL 缺少协议".into()),
            ..RequestPreview::default()
        };
        assert_eq!(
            format_request_preview_text(&failed),
            "请求无法准备：URL 缺少协议"
        );
    }

    #[test]
    fn script_constraint_parsers_and_runner_error_detection() {
        assert_eq!(parse_script_timeout_ms("5000", 5000), (5000, None));
        assert_eq!(parse_script_timeout_ms("600000", 5000), (600_000, None));
        let (timeout, warning) = parse_script_timeout_ms("10", 5000);
        assert_eq!(timeout, 5000);
        assert!(warning.unwrap().contains("脚本超时时间无效"));
        let (timeout, warning) = parse_script_timeout_ms("abc", 700_000);
        assert_eq!(timeout, 600_000);
        assert!(warning.is_some());

        assert_eq!(parse_script_memory_limit_mb("0", 64), (0, None));
        assert_eq!(parse_script_memory_limit_mb("256", 64), (256, None));
        let (memory, warning) = parse_script_memory_limit_mb("5000", 64);
        assert_eq!(memory, 64);
        assert!(warning.unwrap().contains("脚本内存上限无效"));

        let base = RunResult {
            iteration: 1,
            attempt: 1,
            request_id: "r".into(),
            request_name: "req".into(),
            method: "GET".into(),
            url: "https://example.com".into(),
            status: Some(200),
            status_text: "OK".into(),
            elapsed_ms: Some(1),
            ok: true,
            skipped: false,
            error: None,
            tests: Vec::new(),
            logs: Vec::new(),
            response: None,
        };
        assert!(!runner_script_error(&base));
        let mut pre_error = base.clone();
        pre_error.error = Some("Pre-request 脚本执行失败：boom".into());
        assert!(runner_script_error(&pre_error));
        let mut tests_error = base;
        tests_error.tests.push(apilogue_script::TestResult {
            name: "Tests 脚本执行错误".into(),
            passed: false,
            error: Some("boom".into()),
            skipped: false,
            line: None,
        });
        assert!(runner_script_error(&tests_error));
    }

    #[test]
    fn toast_lifetime_keeps_errors_longer() {
        assert_eq!(toast_lifetime_ms(ToastTone::Success), 2_800);
        assert_eq!(toast_lifetime_ms(ToastTone::Info), 2_800);
        assert_eq!(toast_lifetime_ms(ToastTone::Error), 5_000);
    }

    #[test]
    fn network_proxy_build_resolution_and_bypass_helpers() {
        use super::{
            build_global_proxy_url, effective_proxy_for_request, encode_proxy_userinfo,
            network_proxy_bypass, NetworkProxyMode,
        };
        use apilogue_storage::NetworkSettingsData;

        let system = NetworkSettingsData::default();
        assert!(!system.uses_custom_proxy());
        assert_eq!(build_global_proxy_url(&system), Ok(None));
        assert_eq!(effective_proxy_for_request(&system, "  "), (None, None));
        assert_eq!(network_proxy_bypass(&system), None);
        assert_eq!(
            effective_proxy_for_request(&system, " http://req:8080 "),
            (Some("http://req:8080".to_string()), None)
        );
        assert_eq!(NetworkProxyMode::from_id("system"), NetworkProxyMode::System);
        assert_eq!(NetworkProxyMode::from_id("custom"), NetworkProxyMode::Custom);
        assert_eq!(NetworkProxyMode::from_id("unknown"), NetworkProxyMode::System);

        let custom = NetworkSettingsData {
            proxy_mode: "custom".into(),
            proxy_host: "127.0.0.1".into(),
            proxy_port: "7890".into(),
            proxy_username: "alice".into(),
            proxy_password: "p@ss word:1".into(),
            proxy_bypass: " localhost, .internal ".into(),
            verify_tls: false,
            ca_cert_path: String::new(),
            client_cert_path: String::new(),
            client_cert_password: String::new(),
        };
        assert_eq!(encode_proxy_userinfo("user-._~"), "user-._~");
        assert_eq!(encode_proxy_userinfo("p@ss word:1"), "p%40ss%20word%3A1");
        assert_eq!(
            build_global_proxy_url(&custom).unwrap().as_deref(),
            Some("http://alice:p%40ss%20word%3A1@127.0.0.1:7890")
        );
        // Request-level proxy overrides the global custom proxy.
        assert_eq!(
            effective_proxy_for_request(&custom, "http://127.0.0.1:8888"),
            (Some("http://127.0.0.1:8888".to_string()), None)
        );
        assert_eq!(
            effective_proxy_for_request(&custom, ""),
            (
                Some("http://alice:p%40ss%20word%3A1@127.0.0.1:7890".to_string()),
                None
            )
        );
        assert_eq!(
            network_proxy_bypass(&custom),
            Some("localhost, .internal".to_string())
        );

        let host_only = NetworkSettingsData {
            proxy_username: String::new(),
            proxy_password: String::new(),
            proxy_port: String::new(),
            ..custom.clone()
        };
        assert_eq!(
            build_global_proxy_url(&host_only),
            Ok(Some("http://127.0.0.1".to_string()))
        );
        let ipv6 = NetworkSettingsData {
            proxy_host: "::1".into(),
            proxy_username: String::new(),
            proxy_password: String::new(),
            ..custom.clone()
        };
        assert_eq!(
            build_global_proxy_url(&ipv6),
            Ok(Some("http://[::1]:7890".to_string()))
        );

        let missing = NetworkSettingsData {
            proxy_host: "  ".into(),
            ..custom.clone()
        };
        let (proxy, warning) = effective_proxy_for_request(&missing, "");
        assert_eq!(proxy, None);
        assert!(warning.unwrap().contains("未填写代理主机"));
        let bad_port = NetworkSettingsData {
            proxy_port: "99999".into(),
            ..custom.clone()
        };
        assert!(build_global_proxy_url(&bad_port)
            .unwrap_err()
            .contains("端口"));
        let bad_host = NetworkSettingsData {
            proxy_host: "http://127.0.0.1".into(),
            ..custom.clone()
        };
        assert!(build_global_proxy_url(&bad_host)
            .unwrap_err()
            .contains("主机"));
    }

    #[test]
    fn response_example_clips_long_body_and_keeps_metadata() {
        use super::{make_response_example, RESPONSE_EXAMPLE_BODY_LIMIT};

        let short = make_response_example(
            "ex-1".into(),
            "示例 1 · 200 OK".into(),
            200,
            "OK".into(),
            vec![("Content-Type".into(), "application/json".into())],
            "{\"ok\":true}",
            37,
            "12-28 16:00".into(),
        );
        assert_eq!(short.id, "ex-1");
        assert_eq!(short.name, "示例 1 · 200 OK");
        assert_eq!(short.status, 200);
        assert_eq!(short.status_text, "OK");
        assert_eq!(short.headers, vec![("Content-Type".to_string(), "application/json".to_string())]);
        assert_eq!(short.body_text, "{\"ok\":true}");
        assert!(!short.body_clipped);
        assert_eq!(short.elapsed_ms, 37);
        assert_eq!(short.saved_at, "12-28 16:00");

        let long = "林".repeat(RESPONSE_EXAMPLE_BODY_LIMIT + 100);
        let clipped = make_response_example(
            "ex-2".into(),
            "长响应".into(),
            201,
            "Created".into(),
            Vec::new(),
            &long,
            88,
            "12-28 16:01".into(),
        );
        assert!(clipped.body_clipped);
        assert_eq!(clipped.body_text.chars().count(), RESPONSE_EXAMPLE_BODY_LIMIT);
        assert!(clipped.body_text.chars().all(|c| c == '林'));
        assert!(!clipped.body_text.contains('…'));
    }

    #[test]
    fn auto_backup_writes_scrubbed_bundle_prunes_old_files_and_formats_stamp() {
        use super::{
            auto_backup_directory, format_backup_stamp, list_backup_files, prune_auto_backups,
            write_backup_bundle,
        };
        use apilogue_storage::{
            AppStateData, AuthData, AutoBackupData, CollectionData, EnvironmentData, VariableData,
        };

        let normalized = AutoBackupData {
            enabled: true,
            interval_minutes: 0,
            max_files: 999,
            ..AutoBackupData::default()
        }
        .normalized();
        assert!(normalized.enabled);
        assert_eq!(normalized.interval_minutes, 1);
        assert_eq!(normalized.max_files, 100);
        assert!(normalized.include_history);
        assert!(!normalized.include_credentials);

        assert_eq!(format_backup_stamp(0), "19700101-000000");
        assert_eq!(format_backup_stamp(1_800_000_000_000).len(), 15);

        let dir = std::env::temp_dir().join(format!(
            "apilogue-auto-backup-test-{}-{}",
            std::process::id(),
            1_800_000_000_000u64
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut state = AppStateData::default();
        state.collections = vec![CollectionData {
            id: "col-backup".into(),
            name: "Backup Test".into(),
            auth: AuthData {
                kind: "bearer".into(),
                token: "literal-backup-token".into(),
                ..AuthData::default()
            },
            ..CollectionData::default()
        }];
        state.environments = vec![EnvironmentData {
            id: "dev".into(),
            name: "Dev".into(),
            variables: vec![VariableData {
                key: "secret".into(),
                value: "super-secret-value".into(),
                description: String::new(),
                secret: true,
                enabled: true,
            }],
        }];
        state.auth = AuthData {
            kind: "bearer".into(),
            token: "workspace-token".into(),
            ..AuthData::default()
        };
        state.auto_backup.enabled = true;

        let base = 1_800_000_000_000u64;
        let first = write_backup_bundle(&state, &dir, true, false, base, 2).unwrap();
        assert!(first.exists());
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("apilogue"));
        let content = std::fs::read_to_string(&first).unwrap();
        assert!(content.ends_with('\n'));
        assert!(!content.contains("literal-backup-token"));
        assert!(!content.contains("super-secret-value"));
        assert!(!content.contains("workspace-token"));

        // Same timestamp gets a numeric suffix instead of overwriting.
        let second = write_backup_bundle(&state, &dir, true, true, base, 2).unwrap();
        assert_ne!(first, second);
        assert!(second
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-2.apilogue"));
        let content_credentials = std::fs::read_to_string(&second).unwrap();
        assert!(content_credentials.contains("super-secret-value"));
        assert!(content_credentials.contains("literal-backup-token"));

        // Third backup with max_files=2 removes the oldest file.
        let third = write_backup_bundle(&state, &dir, false, false, base + 1000, 2).unwrap();
        let files = list_backup_files(&auto_backup_directory(&dir));
        assert_eq!(files.len(), 2);
        assert!(!first.exists());
        assert!(second.exists());
        assert!(third.exists());
        let third_content = std::fs::read_to_string(&third).unwrap();
        assert!(third_content.contains("\"format\": \"apilogue-bundle\""));
        assert!(third_content.contains("\"history\": []"));

        let fourth = write_backup_bundle(&state, &dir, false, false, base + 2000, 5).unwrap();
        assert_eq!(
            prune_auto_backups(&auto_backup_directory(&dir), 1).unwrap(),
            2
        );
        let final_files = list_backup_files(&auto_backup_directory(&dir));
        assert_eq!(final_files.len(), 1);
        assert_eq!(final_files[0], fourth);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn oauth2_apply_auth_uses_access_token_and_warns_when_empty() {
        use super::{apply_auth, AuthKind, AuthLocation};
        use apilogue_core::{KeyValue, Method, RequestSpec};
        use std::collections::BTreeMap;

        let vars = BTreeMap::new();
        assert_eq!(AuthKind::from_id("oauth2"), AuthKind::OAuth2);
        assert_eq!(AuthKind::from_id("oauth"), AuthKind::OAuth2);
        assert_eq!(AuthKind::OAuth2.id(), "oauth2");
        assert_eq!(AuthKind::OAuth2.badge(), Some("OAuth2"));

        let mut spec = RequestSpec::new(Method::Get, "https://api.example.com/me");
        spec.headers.clear();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::OAuth2,
            AuthLocation::Header,
            "tok-123",
            "",
            "",
            "",
            "",
            &vars,
            &mut warnings,
        );
        assert!(warnings.is_empty());
        assert_eq!(
            spec.headers,
            vec![KeyValue::new("Authorization", "Bearer tok-123")]
        );

        let mut spec = RequestSpec::new(Method::Get, "https://api.example.com/me");
        spec.headers.clear();
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::OAuth2,
            AuthLocation::Header,
            "",
            "",
            "",
            "",
            "",
            &vars,
            &mut warnings,
        );
        assert!(spec.headers.is_empty());
        assert!(warnings.iter().any(|w| w.contains("OAuth2 访问令牌为空")));

        let mut spec = RequestSpec::new(Method::Get, "https://api.example.com/me");
        spec.headers = vec![KeyValue::new("Authorization", "Token manual")];
        let mut warnings = Vec::new();
        apply_auth(
            &mut spec,
            AuthKind::OAuth2,
            AuthLocation::Header,
            "tok-123",
            "",
            "",
            "",
            "",
            &vars,
            &mut warnings,
        );
        assert_eq!(spec.headers.len(), 1);
        assert_eq!(spec.headers[0].value, "Token manual");
        assert!(warnings.iter().any(|w| w.contains("Authorization")));
    }

    #[test]
    fn network_tls_settings_copy_onto_prepared_request() {
        use super::apply_network_tls;
        use apilogue_storage::NetworkSettingsData;
        use std::collections::BTreeMap;

        let (mut prepared, _) = apilogue_core::prepare(
            &RequestSpec::new(Method::Get, "http://127.0.0.1/tls".to_string()),
            &BTreeMap::new(),
        )
        .unwrap();
        let network = NetworkSettingsData {
            ca_cert_path: "  C:\\certs\\ca.pem  ".into(),
            client_cert_path: " C:\\certs\\client.p12 ".into(),
            client_cert_password: " s3cret ".into(),
            ..NetworkSettingsData::default()
        };
        apply_network_tls(&mut prepared, &network);
        assert_eq!(prepared.ca_cert_path.as_deref(), Some("C:\\certs\\ca.pem"));
        assert_eq!(
            prepared.client_cert_path.as_deref(),
            Some("C:\\certs\\client.p12")
        );
        assert_eq!(prepared.client_cert_password.as_deref(), Some("s3cret"));

        // Password is ignored when no client certificate is configured.
        let only_ca = NetworkSettingsData {
            ca_cert_path: "C:\\certs\\ca.pem".into(),
            client_cert_password: "orphan".into(),
            ..NetworkSettingsData::default()
        };
        apply_network_tls(&mut prepared, &only_ca);
        assert_eq!(prepared.ca_cert_path.as_deref(), Some("C:\\certs\\ca.pem"));
        assert_eq!(prepared.client_cert_path, None);
        assert_eq!(prepared.client_cert_password, None);
    }

    #[test]
    fn dropped_file_picker_prefers_existing_files_and_falls_back() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "apilogue-drop-picker-{}-{stamp}",
            std::process::id()
        ));
        let dir = base.join("folder");
        let file = base.join("openapi.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(
            first_dropped_file(&[dir.clone(), file.clone()]),
            Some(&file)
        );
        assert_eq!(first_dropped_file(&[dir.clone()]), Some(&dir));
        assert_eq!(first_dropped_file(&[]), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn onboarding_shortcuts_cover_core_workspace_actions() {
        use crate::screens::onboarding::onboarding_shortcuts;
        let shortcuts = onboarding_shortcuts();
        assert_eq!(shortcuts.len(), 6);
        for expected in [
            (crate::shortcuts::shortcut_label("K"), "全局搜索与命令面板"),
            (crate::shortcuts::shortcut_label("Enter"), "发送当前请求"),
            (crate::shortcuts::shortcut_label("S"), "保存当前请求"),
            (crate::shortcuts::shortcut_label("N"), "新建请求"),
            (
                crate::shortcuts::shortcut_label("Shift+F"),
                "跨集合查找与替换",
            ),
            ("Esc".to_string(), "关闭弹窗 / 浮层"),
        ] {
            assert!(
                shortcuts
                    .iter()
                    .any(|(key, desc)| *key == expected.0 && *desc == expected.1),
                "missing onboarding shortcut {expected:?}"
            );
        }
    }

    #[test]
    fn mock_route_path_derivation_and_example_lookup_handle_overrides() {
        use super::{derive_mock_path, find_example_for_rule};
        use apilogue_storage::ResponseExampleData;
        use std::collections::BTreeMap;

        let mut vars = BTreeMap::new();
        vars.insert("base_url".into(), "https://api.example.com".into());
        vars.insert("api_version".into(), "v2".into());
        assert_eq!(
            derive_mock_path("{{base_url}}/{{api_version}}/users/:id?active=1", &vars),
            "/v2/users/:id"
        );
        assert_eq!(
            derive_mock_path("https://api.example.com/v2/orders#frag", &vars),
            "/v2/orders"
        );
        assert_eq!(derive_mock_path("{{base_url}}", &vars), "/");
        assert_eq!(derive_mock_path("relative/path", &vars), "/relative/path");
        assert_eq!(
            derive_mock_path("{{base_url}}/v1/{{tenant}}/items", &vars),
            "/v1/:tenant/items"
        );

        let example = |name: &str, status: u16| ResponseExampleData {
            id: name.into(),
            name: name.into(),
            status,
            status_text: "OK".into(),
            headers: Vec::new(),
            body_text: "{}".into(),
            body_clipped: false,
            elapsed_ms: 1,
            saved_at: String::new(),
        };
        let examples = vec![
            example("示例 2 · 200 OK", 200),
            example("示例 1 · 404 Not Found", 404),
        ];
        assert_eq!(
            find_example_for_rule(&examples, "").map(|e| e.status),
            Some(200)
        );
        assert_eq!(
            find_example_for_rule(&examples, "示例 1 · 404 Not Found").map(|e| e.status),
            Some(404)
        );
        assert_eq!(
            find_example_for_rule(&examples, "404").map(|e| e.status),
            Some(404)
        );
        assert!(find_example_for_rule(&examples, "missing").is_none());
        assert!(find_example_for_rule(&[], "").is_none());
    }

    #[test]
    fn data_directory_structure_markdown_lists_files_and_migration_rules() {
        use super::data_directory_structure_markdown;
        let text =
            data_directory_structure_markdown(std::path::Path::new("C:/data/Ap 目录"));
        for key in [
            "C:/data/Ap 目录",
            "state.json",
            "draft.json",
            "layout.json",
            "instance.lock / instance.json",
            "credentials.key",
            "backups/apilogue-backup-YYYYMMDD-HHMMSS[-N].apilogue",
            "git/collections/<sanitized-id>.json",
            "sync-conflict-<unix_ms>.json",
            "原子写入",
            "enc:v1:",
            "DPAPI",
            "docs/DATA_DIRECTORY.md",
        ] {
            assert!(text.contains(key), "missing {key} in structure summary");
        }
    }

    #[test]
    fn history_redaction_strips_body_only_for_sensitive_headers_when_enabled() {
        use super::redact_history_request;
        use apilogue_storage::{FormFieldData, RequestData};

        let mut req = RequestData::default();
        req.headers_text = "Accept: application/json\nAuthorization: Bearer secret".into();
        req.body_text = "{\"password\":\"p@ss\"}".into();
        req.body_mode = "raw".into();
        assert!(redact_history_request(&mut req, true));
        assert!(req.body_text.is_empty());
        assert_eq!(req.body_mode, "none");
        assert!(req.headers_text.contains("Authorization"));

        let mut form = RequestData::default();
        form.headers_text = "X-Api-Key: abc".into();
        form.body_mode = "form_data".into();
        form.form_fields = vec![FormFieldData {
            key: "k".into(),
            value: "v".into(),
            is_file: false,
            enabled: true,
        }];
        assert!(redact_history_request(&mut form, true));
        assert!(form.form_fields.is_empty());

        let mut binary = RequestData::default();
        binary.headers_text = "Cookie: sid=1".into();
        binary.body_mode = "binary".into();
        binary.binary_path = "C:\\tmp\\blob.bin".into();
        assert!(redact_history_request(&mut binary, true));
        assert!(binary.binary_path.is_empty());

        // No sensitive headers: body is kept even when enabled.
        let mut plain = RequestData::default();
        plain.headers_text =
            "Accept: */*\nContent-Type: application/json\n# Authorization: {{token}}".into();
        plain.body_text = "hello".into();
        plain.body_mode = "raw".into();
        assert!(!redact_history_request(&mut plain, true));
        assert_eq!(plain.body_text, "hello");
        assert_eq!(plain.body_mode, "raw");

        // Disabled: sensitive header does not strip the body.
        let mut off = RequestData::default();
        off.headers_text = "Authorization: Bearer x".into();
        off.body_text = "keep".into();
        off.body_mode = "raw".into();
        assert!(!redact_history_request(&mut off, false));
        assert_eq!(off.body_text, "keep");
        assert_eq!(off.body_mode, "raw");

        // Sensitive header but no body content: nothing to remove.
        let mut empty = RequestData::default();
        empty.headers_text = "Authorization: Bearer x".into();
        assert!(!redact_history_request(&mut empty, true));
    }

    #[test]
    fn cleanup_limit_parser_clamps_and_falls_back_with_warnings() {
        use super::parse_cleanup_limit;
        assert_eq!(
            parse_cleanup_limit(" 50 ", 1, 500, 50, "历史记录最大条数"),
            (50, None)
        );
        let (value, warning) = parse_cleanup_limit("999", 1, 500, 50, "历史记录最大条数");
        assert_eq!(value, 500);
        assert!(warning.unwrap().contains("超出有效范围 1–500"));
        let (value, warning) = parse_cleanup_limit("-3", 0, 3650, 0, "保留天数");
        assert_eq!(value, 0);
        assert!(warning.unwrap().contains("不是有效数字"));
        let (value, warning) = parse_cleanup_limit("abc", 20, 2000, 200, "Runner 日志最大条数");
        assert_eq!(value, 200);
        assert!(warning.unwrap().contains("回退为 200"));
        assert_eq!(parse_cleanup_limit("0", 0, 3650, 0, "保留天数"), (0, None));
        let (value, warning) = parse_cleanup_limit("5", 20, 2000, 200, "Runner 日志最大条数");
        assert_eq!(value, 20);
        assert!(warning.unwrap().contains("已按 20 处理"));
    }

    #[test]
    fn import_job_control_tracks_progress_cancel_and_stages() {
        use super::{ImportJobControl, ImportJobStage};
        let control = ImportJobControl::new();
        let snap = control.snapshot();
        assert_eq!(snap.stage, ImportJobStage::Reading);
        assert_eq!(snap.percent, 0);
        assert_eq!((snap.bytes_read, snap.total_bytes), (0, 0));
        assert!(!control.is_canceled());
        assert!(!control.is_finished());

        control.set_total(1_000);
        control.set_read(500);
        let snap = control.snapshot();
        assert_eq!(snap.bytes_read, 500);
        assert_eq!(snap.total_bytes, 1_000);
        assert_eq!(snap.percent, 10);
        control.set_read(2_000);
        assert_eq!(control.snapshot().percent, 20);

        control.set_stage(ImportJobStage::Parsing, 28);
        let snap = control.snapshot();
        assert_eq!(snap.stage, ImportJobStage::Parsing);
        assert_eq!(snap.percent, 28);
        control.set_stage(ImportJobStage::Building, 88);
        assert_eq!(control.snapshot().stage, ImportJobStage::Building);
        assert_eq!(control.snapshot().percent, 88);

        control.finish();
        assert!(control.is_finished());
        assert_eq!(control.snapshot().percent, 100);
        control.cancel();
        assert!(control.is_canceled());

        assert_eq!(ImportJobStage::Reading.label(), "读取文件");
        assert_eq!(ImportJobStage::Parsing.label(), "解析文档");
        assert_eq!(ImportJobStage::Building.label(), "生成预览");
    }
}

/// Lazily create nested folders for an imported Postman folder path and return
/// the innermost folder id (`None` for requests at the collection root).
fn ensure_import_folder(
    folders: &mut Vec<FolderData>,
    folder_paths: &mut Vec<(Vec<String>, String)>,
    path: &[String],
) -> Option<String> {
    let mut parent: Option<String> = None;
    for depth in 0..path.len() {
        let prefix = &path[..=depth];
        if let Some((_, id)) = folder_paths.iter().find(|(p, _)| p.as_slice() == prefix) {
            parent = Some(id.clone());
        } else {
            let id = new_id("fld");
            folders.push(FolderData {
                id: id.clone(),
                name: path[depth].clone(),
                description: String::new(),
                parent_id: parent.clone(),
                pre_request_script: String::new(),
                test_script: String::new(),
                favorite: false,
            });
            folder_paths.push((prefix.to_vec(), id.clone()));
            parent = Some(id);
        }
    }
    parent
}

/// Folder names from the outermost ancestor to `folder_id`.
fn folder_path_names(folders: &[FolderData], folder_id: Option<&str>) -> Vec<String> {
    let mut names = Vec::new();
    let mut visited: Vec<&str> = Vec::new();
    let mut current = folder_id;
    while let Some(id) = current {
        if visited.contains(&id) || visited.len() >= 32 {
            break;
        }
        let Some(folder) = folders.iter().find(|f| f.id == id) else {
            break;
        };
        visited.push(id);
        names.push(folder.name.clone());
        current = folder.parent_id.as_deref();
    }
    names.reverse();
    names
}

/// Convert an effective Postman auth block into the local storage model.
fn postman_auth_to_auth_data(auth: Option<&PostmanAuth>) -> AuthData {
    match auth {
        Some(PostmanAuth::Bearer { token }) => AuthData {
            kind: "bearer".into(),
            token: token.clone(),
            ..AuthData::default()
        },
        Some(PostmanAuth::Basic { username, password }) => AuthData {
            kind: "basic".into(),
            username: username.clone(),
            password: password.clone(),
            ..AuthData::default()
        },
        Some(PostmanAuth::ApiKey {
            key,
            value,
            in_query,
        }) => AuthData {
            kind: "api_key".into(),
            api_key_name: key.clone(),
            api_key_value: value.clone(),
            api_key_in: if *in_query { "query".into() } else { "header".into() },
            ..AuthData::default()
        },
        _ => AuthData::default(),
    }
}

/// Convert a local auth config into a Postman auth block. `inherit` returns
/// `None` (so requests omit `auth` and inherit collection auth in Postman).
fn auth_data_to_postman(auth: &AuthData, explicit_none: bool) -> Option<PostmanAuth> {
    match auth.kind.as_str() {
        "bearer" => Some(PostmanAuth::Bearer {
            token: auth.token.clone(),
        }),
        "basic" => Some(PostmanAuth::Basic {
            username: auth.username.clone(),
            password: auth.password.clone(),
        }),
        "api_key" => Some(PostmanAuth::ApiKey {
            key: auth.api_key_name.clone(),
            value: auth.api_key_value.clone(),
            in_query: auth.api_key_in == "query",
        }),
        "none" | "" if explicit_none => Some(PostmanAuth::NoAuth),
        _ => None,
    }
}

/// Map a locally stored collection into the core Postman model for export (IO-03).
fn collection_to_postman(collection: &CollectionData) -> PostmanCollection {
    PostmanCollection {
        name: collection.name.clone(),
        description: collection.description.clone(),
        schema: String::new(),
        folders: collection.folders.len(),
        pre_request_script: collection.pre_request_script.clone(),
        test_script: collection.test_script.clone(),
        requests: collection
            .requests
            .iter()
            .map(|r| request_to_postman(r, &collection.folders))
            .collect(),
        variables: collection
            .variables
            .iter()
            .filter(|v| v.enabled && !v.key.trim().is_empty())
            .map(|v| PostmanVariable {
                key: v.key.trim().to_string(),
                value: v.value.clone(),
            })
            .collect(),
        auth: auth_data_to_postman(&collection.auth, false),
        warnings: Vec::new(),
    }
}

fn request_to_postman(req: &RequestData, folders: &[FolderData]) -> PostmanRequest {
    let (headers, _) = parse_headers_text(&req.headers_text);
    let body = match resolve_body_kind(&req.body_mode, &req.body_text) {
        RequestBodyKind::None => PostmanBody::None,
        RequestBodyKind::Raw => {
            let content_type = if serde_json::from_str::<serde_json::Value>(&req.body_text).is_ok()
            {
                "application/json".to_string()
            } else {
                "text/plain; charset=utf-8".to_string()
            };
            PostmanBody::Raw {
                content_type,
                content: req.body_text.clone(),
            }
        }
        RequestBodyKind::FormData => PostmanBody::FormData {
            fields: req
                .form_fields
                .iter()
                .map(|f| PostmanFormField {
                    key: f.key.clone(),
                    value: f.value.clone(),
                    is_file: f.is_file,
                    enabled: f.enabled,
                })
                .collect(),
        },
        RequestBodyKind::UrlEncoded => PostmanBody::UrlEncoded {
            fields: req
                .form_fields
                .iter()
                .map(|f| PostmanFormField {
                    key: f.key.clone(),
                    value: f.value.clone(),
                    is_file: false,
                    enabled: f.enabled,
                })
                .collect(),
        },
        RequestBodyKind::Binary => PostmanBody::File {
            path: req.binary_path.clone(),
        },
    };
    PostmanRequest {
        name: req.name.clone(),
        folder: folder_path_names(folders, req.folder_id.as_deref()),
        method: req.method.clone(),
        url: req.url.clone(),
        headers: headers
            .into_iter()
            .map(|h| (h.name, h.value))
            .collect(),
        body,
        // Requests with `inherit` omit `auth` and inherit the collection auth.
        auth: auth_data_to_postman(&req.auth, true),
        timeout_ms: Some(req.timeout_ms.max(1)),
        follow_redirects: req.follow_redirects,
        pre_request_script: req.pre_request_script.clone(),
        test_script: req.test_script.clone(),
    }
}

fn sanitize_file_stem(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = cleaned.trim().trim_matches('.').trim();
    if stem.is_empty() {
        fallback.to_string()
    } else {
        stem.to_string()
    }
}

/// Collect scripts from a parsed Postman collection and run the sandbox
/// compatibility scan (SCR-21 / IO-14).
pub fn postman_script_compat(
    collection: &PostmanCollection,
) -> apilogue_script::ScriptCompatibilityReport {
    let mut scripts: Vec<(String, String)> = Vec::new();
    if !collection.pre_request_script.trim().is_empty() {
        scripts.push((
            "集合 Pre-request".to_string(),
            collection.pre_request_script.clone(),
        ));
    }
    if !collection.test_script.trim().is_empty() {
        scripts.push((
            "集合 Tests".to_string(),
            collection.test_script.clone(),
        ));
    }
    for request in &collection.requests {
        let name = if request.name.trim().is_empty() {
            "(未命名请求)".to_string()
        } else {
            request.name.trim().to_string()
        };
        if !request.pre_request_script.trim().is_empty() {
            scripts.push((
                format!("{name} · Pre-request"),
                request.pre_request_script.clone(),
            ));
        }
        if !request.test_script.trim().is_empty() {
            scripts.push((format!("{name} · Tests"), request.test_script.clone()));
        }
    }
    let pairs: Vec<(&str, &str)> = scripts
        .iter()
        .map(|(location, source)| (location.as_str(), source.as_str()))
        .collect();
    apilogue_script::analyze_script_compatibility(&pairs)
}

fn postman_collection_file_name(name: &str) -> String {
    format!(
        "{}.postman_collection.json",
        sanitize_file_stem(name, "apilogue-collection")
    )
}

fn postman_environment_file_name(name: &str) -> String {
    format!(
        "{}.postman_environment.json",
        sanitize_file_stem(name, "apilogue-environment")
    )
}

/// Parse the runner request delay input (milliseconds, clamped to 0–60000;
/// invalid or negative values fall back to 0).
fn parse_runner_delay(text: &str) -> u64 {
    text.trim()
        .parse::<i64>()
        .ok()
        .map(|n| n.clamp(0, 60_000) as u64)
        .unwrap_or(0)
}

/// Parse the runner retry count input (0–10; invalid falls back to 0, RUN-08).
pub fn parse_runner_retries(text: &str) -> u32 {
    text.trim()
        .parse::<i64>()
        .ok()
        .map(|n| n.clamp(0, 10) as u32)
        .unwrap_or(0)
}

fn looks_like_openapi(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("\"openapi\"")
        || lower.contains("openapi:")
        || lower.contains("\"swagger\"")
        || lower.contains("swagger:")
}

fn looks_like_postman_collection(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("schema.getpostman.com") || lower.contains("\"item\"")
}

enum ImportJobOutcome {
    Success {
        source_name: String,
        source_path: String,
        collection: PostmanCollection,
    },
    Error(String),
    Canceled,
}

fn parse_import_document_text(
    source: ImportSource,
    text: &str,
) -> Result<PostmanCollection, String> {
    match source {
        ImportSource::Postman => apilogue_core::parse_postman_collection(text).map_err(|err| {
            if looks_like_openapi(text) {
                format!("{err}（检测到 OpenAPI / Swagger 文档，请切换到「OpenAPI」标签后再读取）")
            } else {
                err
            }
        }),
        ImportSource::OpenApi => apilogue_core::parse_openapi_document(text).map_err(|err| {
            if looks_like_postman_collection(text) {
                format!("{err}（检测到 Postman Collection，请切换到「Postman Collection」标签后再读取）")
            } else {
                err
            }
        }),
    }
}

/// Read a text file in chunks so large collections report byte progress and
/// can be cancelled while reading. `None` means the job was cancelled.
fn read_import_file_cancellable(
    path: &str,
    control: &ImportJobControl,
) -> Option<Result<String, String>> {
    use std::io::Read;
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) => return Some(Err(format!("无法读取文件 `{path}`：{err}"))),
    };
    let total = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    control.set_total(total);
    let mut bytes = Vec::with_capacity(total.min(8 * 1024 * 1024) as usize);
    let mut buf = [0u8; 64 * 1024];
    let mut read_total: u64 = 0;
    loop {
        if control.is_canceled() {
            return None;
        }
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&buf[..n]);
                read_total = read_total.saturating_add(n as u64);
                control.set_read(read_total);
            }
            Err(err) => return Some(Err(format!("无法读取文件 `{path}`：{err}"))),
        }
    }
    if control.is_canceled() {
        return None;
    }
    match String::from_utf8(bytes) {
        Ok(text) => Some(Ok(text)),
        Err(_) => Some(Err(format!("无法读取文件 `{path}`：文件不是有效的 UTF-8 文本"))),
    }
}

/// Percent-encode userinfo for a proxy URL (keeps RFC 3986 unreserved chars).
pub fn encode_proxy_userinfo(raw: &str) -> String {
    let mut out = String::new();
    for byte in raw.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Build the global custom proxy URL from structured settings (SEC-02).
/// `Ok(None)` means system proxy mode; `Err` reports an invalid custom
/// configuration so callers can fall back to system / env proxy with a warning.
pub fn build_global_proxy_url(network: &NetworkSettingsData) -> Result<Option<String>, String> {
    if !network.uses_custom_proxy() {
        return Ok(None);
    }
    let host = network.proxy_host.trim();
    if host.is_empty() {
        return Err("已启用全局自定义代理但未填写代理主机，本次按系统 / 环境代理处理".into());
    }
    if host.contains("://")
        || host.contains('/')
        || host.contains('?')
        || host.contains('#')
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(format!(
            "全局代理主机 `{host}` 无效：请只填写主机名或 IP（不要包含协议 / 路径 / 空格），本次按系统 / 环境代理处理"
        ));
    }
    let host_part = if host.contains(':') && !host.starts_with('[') && !host.ends_with(']') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let port = network.proxy_port.trim();
    let port_part = if port.is_empty() {
        String::new()
    } else {
        match port.parse::<u16>() {
            Ok(p) if p > 0 => format!(":{p}"),
            _ => {
                return Err(format!(
                    "全局代理端口 `{port}` 无效（应为 1–65535），本次按系统 / 环境代理处理"
                ))
            }
        }
    };
    let username = network.proxy_username.trim();
    let auth = if username.is_empty() {
        String::new()
    } else {
        let mut value = encode_proxy_userinfo(username);
        if !network.proxy_password.is_empty() {
            value.push(':');
            value.push_str(&encode_proxy_userinfo(&network.proxy_password));
        }
        value.push('@');
        value
    };
    Ok(Some(format!("http://{auth}{host_part}{port_part}")))
}

/// Resolve the effective proxy for one request: a literal request-level proxy
/// always wins; otherwise global custom proxy applies (with validation).
pub fn effective_proxy_for_request(
    network: &NetworkSettingsData,
    request_proxy: &str,
) -> (Option<String>, Option<String>) {
    let trimmed = request_proxy.trim();
    if !trimmed.is_empty() {
        return (Some(trimmed.to_string()), None);
    }
    match build_global_proxy_url(network) {
        Ok(url) => (url, None),
        Err(err) => (None, Some(err)),
    }
}

/// Global bypass list to append to `NO_PROXY` (SEC-02); empty means none.
/// SEC-04: copy the global custom CA / client certificate settings onto a
/// prepared request so the transport uses them when building its TLS client.
pub fn apply_network_tls(
    prepared: &mut apilogue_core::PreparedRequest,
    network: &NetworkSettingsData,
) {
    let clean = |value: &str| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    };
    prepared.ca_cert_path = clean(&network.ca_cert_path);
    prepared.client_cert_path = clean(&network.client_cert_path);
    prepared.client_cert_password = if prepared.client_cert_path.is_some() {
        clean(&network.client_cert_password)
    } else {
        None
    };
}

pub fn network_proxy_bypass(network: &NetworkSettingsData) -> Option<String> {
    let bypass = network.proxy_bypass.trim();
    if bypass.is_empty() {
        None
    } else {
        Some(bypass.to_string())
    }
}

/// Parse a DATA-12 cleanup numeric input, clamping to `[min, max]` and
/// falling back to `fallback` when not a valid unsigned integer. Returns the
/// effective value plus an optional Chinese warning when normalization changed
/// the input.
pub fn parse_cleanup_limit(
    text: &str,
    min: u32,
    max: u32,
    fallback: u32,
    label: &str,
) -> (u32, Option<String>) {
    let raw = text.trim();
    match raw.parse::<u64>() {
        Ok(value) => {
            let clamped = value.clamp(min as u64, max as u64) as u32;
            let warning = if clamped as u64 != value {
                Some(format!("{label} `{raw}` 超出有效范围 {min}–{max}，已按 {clamped} 处理"))
            } else {
                None
            };
            (clamped, warning)
        }
        Err(_) => {
            let shown = if raw.is_empty() { "空值" } else { raw };
            (
                fallback,
                Some(format!("{label} `{shown}` 不是有效数字，已回退为 {fallback}")),
            )
        }
    }
}

/// Maximum response-body characters stored in one saved example (MOCK-01).
pub const RESPONSE_EXAMPLE_BODY_LIMIT: usize = 20_000;

/// MOCK-02/03: derive a Mock route path pattern from a request URL template.
/// Variables are resolved when possible, scheme + host stripped, query/fragment
/// dropped, and still-unresolved `{{name}}` segments become `:name` params.
pub fn derive_mock_path(url: &str, vars: &BTreeMap<String, String>) -> String {
    let resolved = apilogue_core::resolve_template(url.trim(), vars).text;
    let mut text = resolved.trim();
    if let Some(scheme_pos) = text.find("://") {
        let after = &text[scheme_pos + 3..];
        if let Some(slash) = after.find(['/', '?', '#']) {
            text = &after[slash..];
        } else {
            return "/".to_string();
        }
    }
    let end = text.find(['?', '#']).unwrap_or(text.len());
    let mut path = text[..end].trim().to_string();
    if path.is_empty() {
        return "/".to_string();
    }
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    while let Some(start) = path.find("{{") {
        let Some(end_rel) = path[start..].find("}}") else {
            break;
        };
        let name = path[start + 2..start + end_rel].trim().to_string();
        let placeholder = if name.is_empty() {
            "*".to_string()
        } else {
            format!(":{}", name.trim_start_matches('$'))
        };
        path.replace_range(start..start + end_rel + 2, &placeholder);
    }
    path
}

/// MOCK-02/03: pick the example a rule refers to. Empty name = newest example;
/// otherwise exact name match first, then case-insensitive substring match.
pub fn find_example_for_rule<'a>(
    examples: &'a [ResponseExampleData],
    example_name: &str,
) -> Option<&'a ResponseExampleData> {
    let name = example_name.trim();
    if name.is_empty() {
        return examples.first();
    }
    if let Some(exact) = examples.iter().find(|example| example.name == name) {
        return Some(exact);
    }
    let lower = name.to_ascii_lowercase();
    examples
        .iter()
        .find(|example| example.name.to_ascii_lowercase().contains(&lower))
}

/// DATA-13: Markdown summary of the data directory layout, naming and backup
/// rules (mirrors `docs/DATA_DIRECTORY.md`, copied from the Data & Backup page).
pub fn data_directory_structure_markdown(data_dir: &Path) -> String {
    format!(
        "# Apilogue 数据目录结构\n\n\
当前数据目录：`{}`\n\n\
```text\n\
state.json                              主状态（集合/请求/环境/历史/快照/回收站/Cookie/设置）\n\
draft.json                              未保存请求草稿（保存后删除，Auth 加密）\n\
layout.json                             侧栏宽度/折叠状态/页签（布局独立落盘）\n\
instance.lock / instance.json           单实例独占写锁与持有者 PID 元数据\n\
crash.log / crash.pending               最近崩溃报告与待提示标记\n\
credentials.key                         仅非 Windows：AES-256-GCM 凭据密钥\n\
response-preview.<ext>                  图片响应临时预览（png/jpg/gif/webp）\n\
sync-conflict-<unix_ms>.json            WebDAV 冲突保留副本\n\
backups/apilogue-backup-YYYYMMDD-HHMMSS[-N].apilogue   自动/手动配置备份（UTC 时间戳，同秒追加 -2/-3，按保留数清理最旧）\n\
git/collections/<sanitized-id>.json     集合镜像（脱敏，id 小写白名单 [a-z0-9._-]）\n\
git/environments/<sanitized-id>.json    环境镜像（Secret 值清空）\n\
git/globals.json / manifest.json / README.md              全局变量、无时间戳清单与说明\n\
```\n\n\
写入约定：UTF-8、`\\n` 换行、2 空格缩进 + 单个结尾换行；所有 JSON 通过同目录 `.临时文件` + fsync + rename 原子写入；凭据加密为 `enc:v1:<base64>`。\n\n\
备份方式：配置数据包 `.apilogue`（默认剔除凭据）、自动备份 `backups/`（默认含历史、不含凭据，可切换）、Git 友好镜像（单向脱敏）、关闭应用后整目录复制。\n\n\
整目录迁移：退出应用后复制整个数据目录到新机器；Windows DPAPI 加密的凭据跨系统无法解密需重新填写；非 Windows 需同时复制 `credentials.key`；可通过「更改数据目录…」、平台默认目录、便携模式（`apilogue.portable` + `data/`）或 `APILOGUE_DATA_DIR` 指向复制目录。\n\n\
完整说明见仓库文档 `docs/DATA_DIRECTORY.md`。\n",
        data_dir.display()
    )
}

/// Local directory holding automatic / manual `.apilogue` backups (DATA-05).
pub fn auto_backup_directory(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// UTC timestamp used in backup file names (`YYYYMMDD-HHMMSS`).
pub fn format_backup_stamp(now_ms: u64) -> String {
    let seconds = (now_ms / 1000) as i64;
    let dt = time::OffsetDateTime::from_unix_timestamp(seconds)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        .to_offset(time::UtcOffset::UTC);
    let format = time::macros::format_description!(
        "[year][month][day]-[hour][minute][second]"
    );
    dt.format(&format)
        .unwrap_or_else(|_| "00000000-000000".to_string())
}

/// Sortable backup file names (oldest first) inside `dir`.
pub fn list_backup_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .map(|name| {
                        let name = name.to_string_lossy();
                        name.starts_with("apilogue-backup-") && name.ends_with(".apilogue")
                    })
                    .unwrap_or(false)
        })
        .collect();
    files.sort_by_key(|path| backup_file_sort_key(path));
    files
}

fn backup_file_sort_key(path: &Path) -> (String, u32) {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = name
        .strip_prefix("apilogue-backup-")
        .unwrap_or(&name)
        .strip_suffix(".apilogue")
        .unwrap_or(&name);
    // Stamp is `YYYYMMDD-HHMMSS` (15 chars); an optional `-N` suffix breaks
    // same-second ties and sorts after the unsuffixed file.
    if stem.len() >= 15 && stem.is_char_boundary(15) && stem.as_bytes()[8] == b'-' {
        let stamp = &stem[..15];
        let rest = &stem[15..];
        let suffix = rest
            .strip_prefix('-')
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        return (stamp.to_string(), suffix.saturating_sub(1));
    }
    (stem.to_string(), 0)
}

/// Delete oldest backups beyond `max_files` (DATA-05 retention). Returns the
/// number of files removed.
pub fn prune_auto_backups(dir: &Path, max_files: usize) -> std::io::Result<usize> {
    let max_files = max_files.max(1);
    let files = list_backup_files(dir);
    if files.len() <= max_files {
        return Ok(0);
    }
    let mut removed = 0;
    for path in files.iter().take(files.len() - max_files) {
        match std::fs::remove_file(path) {
            Ok(_) => removed += 1,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(err),
        }
    }
    Ok(removed)
}

/// Write one `.apilogue` backup snapshot into `<data_dir>/backups/` and prune
/// old files. `include_credentials = false` uses the same credential scrubbing
/// as normal `.apilogue` export.
pub fn write_backup_bundle(
    state: &AppStateData,
    data_dir: &Path,
    include_history: bool,
    include_credentials: bool,
    now_ms: u64,
    max_files: u32,
) -> Result<PathBuf, String> {
    let mut bundle = bundle_from_state(
        state,
        BundleExportOptions {
            include_history,
            include_credentials,
        },
    );
    bundle.app_version = APP_VERSION.to_string();
    let json = bundle_to_json(&bundle)?;
    let dir = auto_backup_directory(data_dir);
    std::fs::create_dir_all(&dir)
        .map_err(|err| format!("无法创建备份目录 {}：{err}", dir.display()))?;
    let stamp = format_backup_stamp(now_ms);
    let mut name = format!("apilogue-backup-{stamp}.apilogue");
    let mut suffix = 2;
    while dir.join(&name).exists() {
        name = format!("apilogue-backup-{stamp}-{suffix}.apilogue");
        suffix += 1;
    }
    let path = dir.join(&name);
    apilogue_storage::atomic_write(&path, json.as_bytes())
        .map_err(|err| format!("无法写入备份文件 {}：{err}", path.display()))?;
    prune_auto_backups(&dir, max_files.max(1) as usize)
        .map_err(|err| format!("无法清理过期备份：{err}"))?;
    Ok(path)
}

/// Build a stored response example, clipping the body to
/// `RESPONSE_EXAMPLE_BODY_LIMIT` characters and marking `body_clipped`.
pub fn make_response_example(
    id: String,
    name: String,
    status: u16,
    status_text: String,
    headers: Vec<(String, String)>,
    body_text: &str,
    elapsed_ms: u64,
    saved_at: String,
) -> ResponseExampleData {
    let clipped = body_text.chars().count() > RESPONSE_EXAMPLE_BODY_LIMIT;
    let body = if clipped {
        body_text.chars().take(RESPONSE_EXAMPLE_BODY_LIMIT).collect()
    } else {
        body_text.to_string()
    };
    ResponseExampleData {
        id,
        name,
        status,
        status_text,
        headers,
        body_text: body,
        body_clipped: clipped,
        elapsed_ms,
        saved_at,
    }
}

fn describe_bundle_summary(mode: BundleImportMode, summary: &BundleApplySummary) -> String {
    match mode {
        BundleImportMode::Merge => {
            let mut msg = format!(
                "已合并配置数据包：集合 +{}（跳过 {}），请求 +{}，环境 +{}（跳过 {}），全局变量 +{}（跳过 {}）",
                summary.collections_added,
                summary.collections_skipped,
                summary.requests_added,
                summary.environments_added,
                summary.environments_skipped,
                summary.globals_added,
                summary.globals_skipped
            );
            if summary.history_added > 0 {
                msg.push_str(&format!("，历史 +{} 条", summary.history_added));
            }
            msg
        }
        BundleImportMode::Copy => format!(
            "已另存为副本：集合 +{}（{} 个请求），环境 +{}，全局变量 +{}",
            summary.collections_added,
            summary.requests_added,
            summary.environments_added,
            summary.globals_added
        ),
        BundleImportMode::Replace => {
            if summary.partial_selection {
                return format!(
                    "已按增量选择覆盖本地配置：集合 {}（{} 个请求），环境 {}；未选中的本地集合与环境、全局变量、历史与设置保持不变",
                    summary.collections_added,
                    summary.requests_added,
                    summary.environments_added
                );
            }
            let mut msg = format!(
                "已用配置数据包覆盖本地配置：集合 {}（{} 个请求），环境 {}，全局变量 {}",
                summary.collections_added,
                summary.requests_added,
                summary.environments_added,
                summary.globals_added
            );
            if summary.settings_replaced {
                msg.push_str("，工作区设置已恢复");
            }
            if summary.history_added > 0 {
                msg.push_str(&format!("，历史 {} 条", summary.history_added));
            }
            msg
        }
    }
}

fn has_header(headers: &[KeyValue], name: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.name.trim().eq_ignore_ascii_case(name))
}

/// Resolve variables in an auth field; returns `(text, all_variables_defined)`.
fn resolve_field(
    raw: &str,
    label: &str,
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> (String, bool) {
    let resolved = apilogue_core::resolve_template(raw, vars);
    let complete = resolved.missing.is_empty() && resolved.cycles.is_empty();
    for missing in resolved.missing {
        warnings.push(format!("{label} 中的变量 `{missing}` 未定义"));
    }
    for cycle in resolved.cycles {
        warnings.push(format!(
            "{label} 中的变量存在循环引用：{}",
            cycle.join(" → ")
        ));
    }
    (resolved.text, complete)
}

/// Token value used when applying `auth` onto a request (SEC-06): OAuth2 uses
/// the cached access token while other kinds use the standard token field.
fn auth_applied_token(auth: &AuthData) -> &str {
    if AuthKind::from_id(&auth.kind) == AuthKind::OAuth2 {
        &auth.oauth_access_token
    } else {
        &auth.token
    }
}

/// Human-readable cache state for the OAuth2 token panel.
pub fn oauth_token_status_text(access_token: &str, expires_at_ms: u64) -> String {
    if access_token.trim().is_empty() {
        return "OAuth2 尚未获取访问令牌；发送前或点击「获取 Token」会自动获取".into();
    }
    if expires_at_ms == 0 {
        return "已缓存访问令牌（服务端未返回有效期）".into();
    }
    let now_ms = now_unix_ms() as u64;
    if now_ms.saturating_add(30_000) >= expires_at_ms {
        format!(
            "访问令牌已过期（有效期至 {} UTC），发送请求时会自动刷新",
            format_backup_stamp(expires_at_ms)
        )
    } else {
        format!(
            "已缓存访问令牌 · 有效期至 {} UTC",
            format_backup_stamp(expires_at_ms)
        )
    }
}

/// SEC-06: request a new OAuth2 access token (client_credentials or
/// refresh_token grant) using the blocking HTTP transport and update `auth`.
fn fetch_oauth_token_for(
    auth: &mut AuthData,
    vars: &BTreeMap<String, String>,
    now_ms: u64,
) -> Result<(), String> {
    let token_url = apilogue_core::resolve_template(auth.oauth_token_url.trim(), vars).text;
    let client_id =
        apilogue_core::resolve_template(auth.oauth_client_id.trim(), vars).text;
    let client_secret =
        apilogue_core::resolve_template(auth.oauth_client_secret.trim(), vars).text;
    let scope = apilogue_core::resolve_template(auth.oauth_scope.trim(), vars).text;
    let request = apilogue_core::build_oauth_token_request(
        &token_url,
        &client_id,
        &client_secret,
        &scope,
        &auth.oauth_refresh_token,
        &auth.oauth_access_token,
        auth.oauth_expires_at_ms,
        now_ms,
    )?;
    let mut spec = RequestSpec::new(Method::Post, request.url.clone());
    spec.headers = vec![
        KeyValue::new("Accept", "application/json"),
        KeyValue::new("Content-Type", "application/x-www-form-urlencoded"),
    ];
    spec.body = Some(apilogue_core::Body::Raw {
        content_type: "application/x-www-form-urlencoded".into(),
        content: request.body.clone(),
    });
    spec.timeout_ms = Some(15_000);
    spec.follow_redirects = true;
    let (prepared, _) = apilogue_core::prepare(&spec, &BTreeMap::new())
        .map_err(|err| format!("构造 Token 请求失败：{err}"))?;
    let response = apilogue_http::send(&prepared)
        .map_err(|err| format!("请求 Token 端点失败：{err}"))?;
    let data = apilogue_core::parse_oauth_token_response(
        response.status,
        &response.body_text,
        now_ms,
    )?;
    auth.oauth_access_token = data.access_token;
    if let Some(refresh_token) = data.refresh_token {
        auth.oauth_refresh_token = refresh_token;
    }
    auth.oauth_expires_at_ms = data.expires_at_ms.unwrap_or(0);
    Ok(())
}

/// Apply the Authorization tab configuration onto the request spec.
/// Existing manual `Authorization` headers take precedence (with a warning).
#[allow(clippy::too_many_arguments)]
fn apply_auth(
    spec: &mut RequestSpec,
    kind: AuthKind,
    location: AuthLocation,
    token: &str,
    username: &str,
    password: &str,
    key_name: &str,
    key_value: &str,
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) {
    match kind {
        AuthKind::None | AuthKind::Inherit => {}
        AuthKind::Bearer => {
            let (token, complete) = resolve_field(token, "Bearer Token", vars, warnings);
            if !complete {
                warnings.push("Bearer Token 存在未定义变量，未添加 Authorization".into());
                return;
            }
            let token = token.trim();
            if token.is_empty() {
                warnings.push("Bearer Token 为空，未添加 Authorization".into());
            } else if has_header(&spec.headers, "authorization") {
                warnings.push("Headers 中已存在 Authorization，本次未应用授权配置".into());
            } else {
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Bearer {token}")));
            }
        }
        AuthKind::Basic => {
            let (user, user_ok) = resolve_field(username, "Basic 用户名", vars, warnings);
            let (pass, pass_ok) = resolve_field(password, "Basic 密码", vars, warnings);
            if !user_ok || !pass_ok {
                warnings.push("Basic Auth 凭据存在未定义变量，未添加 Authorization".into());
                return;
            }
            let encoded = base64::engine::general_purpose::STANDARD
                .encode(format!("{user}:{pass}").as_bytes());
            if has_header(&spec.headers, "authorization") {
                warnings.push("Headers 中已存在 Authorization，本次未应用授权配置".into());
            } else {
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Basic {encoded}")));
            }
        }
        AuthKind::OAuth2 => {
            let (token, complete) =
                resolve_field(token, "OAuth2 访问令牌", vars, warnings);
            if !complete {
                warnings.push("OAuth2 访问令牌存在未定义变量，未添加 Authorization".into());
                return;
            }
            let token = token.trim();
            if token.is_empty() {
                warnings.push("OAuth2 访问令牌为空，请先在「授权」标签获取 Token".into());
            } else if has_header(&spec.headers, "authorization") {
                warnings.push("Headers 中已存在 Authorization，本次未应用授权配置".into());
            } else {
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Bearer {token}")));
            }
        }
        AuthKind::ApiKey => {
            let (name, name_ok) = resolve_field(key_name, "API Key 名称", vars, warnings);
            let (value, value_ok) = resolve_field(key_value, "API Key 值", vars, warnings);
            if !name_ok || !value_ok {
                warnings.push("API Key 存在未定义变量，未添加授权".into());
                return;
            }
            let name = name.trim().to_string();
            if name.is_empty() {
                warnings.push("API Key 名称为空，未添加授权".into());
                return;
            }
            match location {
                AuthLocation::Header => {
                    if has_header(&spec.headers, &name) {
                        warnings.push(format!("Headers 中已存在 `{name}`，本次未应用 API Key"));
                    } else {
                        spec.headers.push(KeyValue::new(name, value));
                    }
                }
                AuthLocation::Query => {
                    let mut params = parse_query(&spec.url);
                    params.push(KeyValue::new(name, value));
                    spec.url = build_url_with_query(&spec.url, &params);
                }
            }
        }
    }
}
