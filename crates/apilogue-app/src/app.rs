//! Application state + shared chrome (titlebar, status bar, overlay host).

use crate::icons::{icon, Ic};
use crate::screens;
use crate::theme::{tokens, ThemeMode, Tokens};
use crate::ui::*;
use apilogue_core::{Body, KeyValue, Method, RequestSpec, parse_query, build_url_with_query};
use apilogue_storage::{
    AppStateData, AuthData, EnvironmentData, HistoryEntry, VariableData, WebDavData, MAX_HISTORY,
};
use base64::Engine as _;
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::PathBuf;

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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RequestTab {
    Params,
    Auth,
    Headers,
    Body,
    Script,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResponseTab {
    Body,
    Headers,
    Cookies,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyMode {
    Pretty,
    Raw,
}

pub const DEFAULT_HEADERS_TEXT: &str = "Accept: application/json\nX-Tenant-Id: {{tenant_id}}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthKind {
    None,
    Bearer,
    Basic,
    ApiKey,
}

impl AuthKind {
    pub fn id(self) -> &'static str {
        match self {
            AuthKind::None => "none",
            AuthKind::Bearer => "bearer",
            AuthKind::Basic => "basic",
            AuthKind::ApiKey => "api_key",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "bearer" => AuthKind::Bearer,
            "basic" => AuthKind::Basic,
            "api_key" => AuthKind::ApiKey,
            _ => AuthKind::None,
        }
    }

    pub fn badge(self) -> Option<&'static str> {
        match self {
            AuthKind::None => None,
            AuthKind::Bearer => Some("Bearer"),
            AuthKind::Basic => Some("Basic"),
            AuthKind::ApiKey => Some("API Key"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SyncDirection {
    Both,
    Upload,
    Download,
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

/// Editable row of the Query Params table (mirrors the URL query string).
pub struct ParamRow {
    pub enabled: bool,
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
pub fn default_globals() -> Vec<VariableData> {
    vec![
        var("user_agent", "Apilogue/0.6", "全局 User-Agent", false, true),
        var("accept_language", "zh-CN", "全局语言偏好", false, true),
        var("default_currency", "CNY", "默认货币", false, true),
    ]
}

pub struct ApilogueApp {
    pub view: View,
    pub theme: ThemeMode,
    pub show_update: bool,
    /// Editable request URL (defaults to `{{base_url}}/{{api_version}}/users`).
    pub url_input: Entity<InputState>,
    /// Editable raw request headers (`Name: value` per line).
    pub headers_input: Entity<TextareaState>,
    /// Editable raw request body (JSON / text).
    pub body_input: Entity<TextareaState>,
    /// Request method, cycled by clicking the method selector.
    pub method: Method,
    pub request_tab: RequestTab,
    pub response_tab: ResponseTab,
    pub body_mode: BodyMode,
    pub sidebar_tab: SidebarTab,
    pub response: ResponseState,
    /// Warnings from the last request preparation (undefined variables etc).
    pub warnings: Vec<String>,
    /// Recent requests (newest first), persisted to the local data dir.
    pub history: Vec<HistoryEntry>,
    pub data_dir: PathBuf,
    /// Whether the response body was copied since the last send.
    pub copied: bool,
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
    /// Request settings tab state.
    pub timeout_input: Entity<InputState>,
    pub timeout_ms: u64,
    pub follow_redirects: bool,
    /// WebDAV sync configuration inputs + UI state.
    pub webdav_url_input: Entity<InputState>,
    pub webdav_dir_input: Entity<InputState>,
    pub webdav_user_input: Entity<InputState>,
    pub webdav_pass_input: Entity<InputState>,
    pub sync_direction: SyncDirection,
    pub sync_status: SyncStatus,
    pub sync_logs: Vec<SyncLogEntry>,
    _subscriptions: Vec<Subscription>,
    _env_subscriptions: Vec<Subscription>,
    _param_subscriptions: Vec<Subscription>,
}

impl ApilogueApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Optional developer switches for previewing a specific screen while the
        // prototype is still static (ignored when unset).
        let start = std::env::var("APILOGUE_START").unwrap_or_default();
        let view = match start.as_str() {
            "env" => View::Main(MainScreen::Environment),
            "runner" => View::Main(MainScreen::Runner),
            "import" => View::Main(MainScreen::Import),
            "webdav" => View::Settings(SettingsTab::WebDav),
            "appearance" => View::Settings(SettingsTab::Appearance),
            _ => View::Main(MainScreen::Workspace),
        };
        let data_dir = apilogue_storage::default_data_dir();
        let saved = apilogue_storage::load_state(&data_dir).unwrap_or_default();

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
        let method = Method::from_name(&saved.method).unwrap_or(Method::Post);
        let default_url = apilogue_core::default_request().url;
        let saved_url = if saved.url.trim().is_empty() {
            default_url
        } else {
            saved.url.clone()
        };
        let saved_headers = if saved.headers_text.trim().is_empty() {
            DEFAULT_HEADERS_TEXT.to_string()
        } else {
            saved.headers_text.clone()
        };
        let saved_body = if saved.body_text.trim().is_empty() {
            apilogue_core::DEFAULT_BODY_JSON.to_string()
        } else {
            saved.body_text.clone()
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

        let url_sub = cx.subscribe_in(
            &url_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { secondary, shift } if !*secondary && !*shift => {
                    this.send_request(cx)
                }
                InputEvent::Change => this.on_url_changed(window, cx),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let headers_sub = cx.subscribe_in(
            &headers_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        let body_sub = cx.subscribe_in(
            &body_input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );

        // Authorization + request settings inputs.
        let saved_auth = saved.auth.clone();
        let saved_timeout = saved.timeout_ms.max(1);
        let saved_follow = saved.follow_redirects;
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
        let timeout_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_timeout.to_string())
                .placeholder("30000")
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

        let mut form_subs = Vec::new();
        for input in [
            &auth_token_input,
            &auth_user_input,
            &auth_pass_input,
            &auth_key_name_input,
            &auth_key_value_input,
            &timeout_input,
            &webdav_url_input,
            &webdav_dir_input,
            &webdav_user_input,
            &webdav_pass_input,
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
        let mut subscriptions = vec![url_sub, headers_sub, body_sub];
        subscriptions.extend(form_subs);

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

        let mut app = Self {
            view,
            theme,
            show_update: start == "update",
            url_input,
            headers_input,
            body_input,
            method,
            request_tab: RequestTab::Body,
            response_tab: ResponseTab::Body,
            body_mode: BodyMode::Pretty,
            sidebar_tab: SidebarTab::Collections,
            response: ResponseState::Sample,
            warnings: Vec::new(),
            history: saved.history,
            data_dir,
            copied: false,
            environments,
            globals,
            active_environment,
            env_rows: Vec::new(),
            reveal_secrets: false,
            viewing_global: false,
            param_rows: Vec::new(),
            auth_kind,
            auth_location,
            auth_token_input,
            auth_user_input,
            auth_pass_input,
            auth_key_name_input,
            auth_key_value_input,
            timeout_input,
            timeout_ms: saved_timeout,
            follow_redirects: saved_follow,
            webdav_url_input,
            webdav_dir_input,
            webdav_user_input,
            webdav_pass_input,
            sync_direction: SyncDirection::Both,
            sync_status: SyncStatus::Idle,
            sync_logs: Vec::new(),
            _subscriptions: subscriptions,
            _env_subscriptions: Vec::new(),
            _param_subscriptions: Vec::new(),
        };
        app.rebuild_env_rows(window, cx);
        app.rebuild_param_rows_from_url(window, cx);
        app
    }

    /* ----------------------------- auth / request settings ----------------------------- */

    pub fn set_auth_kind(&mut self, kind: AuthKind, cx: &mut Context<Self>) {
        self.auth_kind = kind;
        self.persist(cx);
        cx.notify();
    }

    pub fn set_auth_location(&mut self, location: AuthLocation, cx: &mut Context<Self>) {
        self.auth_location = location;
        self.persist(cx);
        cx.notify();
    }

    pub fn toggle_follow_redirects(&mut self, cx: &mut Context<Self>) {
        self.follow_redirects = !self.follow_redirects;
        self.persist(cx);
        cx.notify();
    }

    /* ----------------------------- webdav sync ----------------------------- */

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
        }
    }

    pub fn set_sync_direction(&mut self, direction: SyncDirection, cx: &mut Context<Self>) {
        self.sync_direction = direction;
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
        self.sync_logs.truncate(50);
    }

    fn build_sync_snapshot(&self, cx: &App) -> apilogue_sync::SyncSnapshot {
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
            auth: AuthData {
                kind: self.auth_kind.id().to_string(),
                token: self.auth_token_input.read(cx).value().to_string(),
                username: self.auth_user_input.read(cx).value().to_string(),
                password: self.auth_pass_input.read(cx).value().to_string(),
                api_key_name: self.auth_key_name_input.read(cx).value().to_string(),
                api_key_value: self.auth_key_value_input.read(cx).value().to_string(),
                api_key_in: self.auth_location.id().to_string(),
            },
            timeout_ms,
            follow_redirects: self.follow_redirects,
            active_environment: self.active_environment.clone(),
            environments,
            globals,
        }
    }

    fn apply_sync_snapshot(
        &mut self,
        snapshot: apilogue_sync::SyncSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(method) = Method::from_name(&snapshot.method) {
            self.method = method;
        }
        self.url_input
            .update(cx, |s, cx| s.set_value(snapshot.url, window, cx));
        self.headers_input
            .update(cx, |s, cx| s.set_value(snapshot.headers_text, window, cx));
        self.body_input
            .update(cx, |s, cx| s.set_value(snapshot.body_text, window, cx));
        self.auth_kind = AuthKind::from_id(&snapshot.auth.kind);
        self.auth_location = AuthLocation::from_id(&snapshot.auth.api_key_in);
        let auth = snapshot.auth;
        self.auth_token_input
            .update(cx, |s, cx| s.set_value(auth.token, window, cx));
        self.auth_user_input
            .update(cx, |s, cx| s.set_value(auth.username, window, cx));
        self.auth_pass_input
            .update(cx, |s, cx| s.set_value(auth.password, window, cx));
        self.auth_key_name_input
            .update(cx, |s, cx| s.set_value(auth.api_key_name, window, cx));
        self.auth_key_value_input
            .update(cx, |s, cx| s.set_value(auth.api_key_value, window, cx));
        self.timeout_ms = snapshot.timeout_ms.max(1);
        let timeout_text = self.timeout_ms.to_string();
        self.timeout_input
            .update(cx, |s, cx| s.set_value(timeout_text, window, cx));
        self.follow_redirects = snapshot.follow_redirects;
        self.environments = if snapshot.environments.is_empty() {
            default_environments()
        } else {
            snapshot.environments
        };
        self.globals = if snapshot.globals.is_empty() {
            default_globals()
        } else {
            snapshot.globals
        };
        self.active_environment = if self
            .environments
            .iter()
            .any(|e| e.id == snapshot.active_environment)
        {
            snapshot.active_environment
        } else {
            self.environments[0].id.clone()
        };
        self.viewing_global = false;
        self.rebuild_env_rows(window, cx);
        self.rebuild_param_rows_from_url(window, cx);
        self.warnings.clear();
        self.persist(cx);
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
                        let msg = if info.exists {
                            format!("连接成功 · 远端目录已存在（HTTP {}）", info.status)
                        } else {
                            format!(
                                "连接成功 · 远端目录尚未创建（HTTP {}），上传时自动创建",
                                info.status
                            )
                        };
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

    pub fn webdav_upload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cfg = self.webdav_config(cx);
        let snapshot = self.build_sync_snapshot(cx);
        self.sync_status = SyncStatus::Busy("正在上传到远端…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            apilogue_sync::upload(&client, &snapshot)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, _window, cx| {
                match result {
                    Ok(manifest) => {
                        let hash: String = manifest.sha256.chars().take(10).collect();
                        this.push_sync_log(
                            SyncLogLevel::Up,
                            format!(
                                "上传成功 · {} B · SHA-256 {hash}… · 设备 {}",
                                manifest.size, manifest.device
                            ),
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
        let cfg = self.webdav_config(cx);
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
                        this.apply_sync_snapshot(snapshot, window, cx);
                        this.push_sync_log(
                            SyncLogLevel::Down,
                            "下载成功 · 已应用远端配置（工作区 / 环境 / 全局变量）",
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
        let cfg = self.webdav_config(cx);
        let snapshot = self.build_sync_snapshot(cx);
        let local_mtime =
            apilogue_sync::file_modified_millis(&apilogue_storage::state_path(&self.data_dir));
        self.sync_status = SyncStatus::Busy("正在双向同步…".into());
        cx.notify();
        let task = cx.background_spawn(async move {
            let client = apilogue_sync::WebDavClient::new(&cfg)?;
            apilogue_sync::sync_auto(&client, &snapshot, local_mtime)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(apilogue_sync::SyncOutcome::UpToDate(_)) => {
                        this.push_sync_log(SyncLogLevel::Info, "本地与远端一致，无需同步");
                        this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                    }
                    Ok(apilogue_sync::SyncOutcome::Uploaded(manifest)) => {
                        this.push_sync_log(
                            SyncLogLevel::Up,
                            format!("双向同步：本地较新，已上传（{} B）", manifest.size),
                        );
                        this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                    }
                    Ok(apilogue_sync::SyncOutcome::Downloaded(remote)) => {
                        this.apply_sync_snapshot(remote, window, cx);
                        this.push_sync_log(
                            SyncLogLevel::Down,
                            "双向同步：远端较新，已下载并应用",
                        );
                        this.sync_status = SyncStatus::Ok("已同步 · 刚刚".into());
                    }
                    Err(err) => {
                        let msg = err.to_string();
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sub = cx.subscribe_in(
            input,
            window,
            |this: &mut ApilogueApp, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.sync_url_from_params(window, cx);
                    cx.notify();
                }
                InputEvent::Blur => this.persist(cx),
                _ => {}
            },
        );
        self._param_subscriptions.push(sub);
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
            self.subscribe_param_input(&key, window, cx);
            self.subscribe_param_input(&value, window, cx);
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
        self.subscribe_param_input(&key, window, cx);
        self.subscribe_param_input(&value, window, cx);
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
        self.persist(cx);
        cx.notify();
    }

    pub fn delete_param_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index < self.param_rows.len() {
            self.param_rows.remove(index);
        }
        self.sync_url_from_params(window, cx);
        self.persist(cx);
        cx.notify();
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

    /// Resolve variables in scope order: global < active environment (enabled only).
    pub fn active_variable_map(&self, cx: &App) -> BTreeMap<String, String> {
        let mut vars = BTreeMap::new();
        if self.viewing_global {
            // globals currently live in `env_rows`; the active env lives in `environments`.
            for row in &self.env_rows {
                let key = row.key.read(cx).value().to_string();
                let key = key.trim();
                if row.enabled && !key.is_empty() {
                    vars.insert(key.to_string(), row.value.read(cx).value().to_string());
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
                        vars.insert(key.to_string(), v.value.clone());
                    }
                }
            }
        } else {
            for g in &self.globals {
                let key = g.key.trim();
                if g.enabled && !key.is_empty() {
                    vars.insert(key.to_string(), g.value.clone());
                }
            }
            for row in &self.env_rows {
                let key = row.key.read(cx).value().to_string();
                let key = key.trim();
                if row.enabled && !key.is_empty() {
                    vars.insert(key.to_string(), row.value.read(cx).value().to_string());
                }
            }
        }
        vars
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
        self.rebuild_env_rows(window, cx);
        self.persist(cx);
        cx.notify();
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
    pub fn persist(&self, cx: &App) {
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
        let state = AppStateData {
            schema_version: apilogue_storage::STATE_SCHEMA_VERSION,
            theme: match self.theme {
                ThemeMode::Dark => "midnight".to_string(),
                ThemeMode::Light => "daylight".to_string(),
            },
            method: self.method.as_str().to_string(),
            url: self.url_input.read(cx).value().to_string(),
            headers_text: self.headers_input.read(cx).value().to_string(),
            body_text: self.body_input.read(cx).value().to_string(),
            history: self.history.clone(),
            active_environment: self.active_environment.clone(),
            environments,
            globals,
            auth: AuthData {
                kind: self.auth_kind.id().to_string(),
                token: self.auth_token_input.read(cx).value().to_string(),
                username: self.auth_user_input.read(cx).value().to_string(),
                password: self.auth_pass_input.read(cx).value().to_string(),
                api_key_name: self.auth_key_name_input.read(cx).value().to_string(),
                api_key_value: self.auth_key_value_input.read(cx).value().to_string(),
                api_key_in: self.auth_location.id().to_string(),
            },
            timeout_ms: self.timeout_setting(cx).0,
            follow_redirects: self.follow_redirects,
            webdav: self.webdav_config(cx),
        };
        if let Err(err) = apilogue_storage::save_state(&self.data_dir, &state) {
            eprintln!("apilogue: failed to save local state: {err}");
        }
    }

    fn push_history(
        &mut self,
        method: String,
        url: String,
        status: Option<u16>,
        elapsed_ms: Option<u64>,
        ok: bool,
    ) {
        self.history.insert(
            0,
            HistoryEntry {
                method,
                url,
                status,
                elapsed_ms,
                ok,
                time: now_display(),
            },
        );
        self.history.truncate(MAX_HISTORY);
    }

    /// Restore a history entry into the request editor.
    pub fn restore_history(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.history.get(index).cloned() else {
            return;
        };
        if let Some(method) = Method::from_name(&entry.method) {
            self.method = method;
        }
        let url = entry.url.clone();
        self.url_input
            .update(cx, |state, cx| state.set_value(url, window, cx));
        self.rebuild_param_rows_from_url(window, cx);
        self.warnings.clear();
        self.persist(cx);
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
        cx.notify();
    }

    /// Prepare and execute the current request on GPUI's background executor.
    pub fn send_request(&mut self, cx: &mut Context<Self>) {
        if matches!(self.response, ResponseState::Loading) {
            return;
        }
        self.copied = false;

        let raw_url = self.url_input.read(cx).value().to_string();
        let headers_text = self.headers_input.read(cx).value().to_string();
        let body_text = self.body_input.read(cx).value().to_string();
        let (headers, header_notes) = parse_headers_text(&headers_text);

        let mut spec = RequestSpec::new(self.method, raw_url.clone());
        spec.headers = headers;
        if !body_text.trim().is_empty() {
            let content_type = if serde_json::from_str::<serde_json::Value>(&body_text).is_ok() {
                "application/json".to_string()
            } else {
                "text/plain; charset=utf-8".to_string()
            };
            spec.body = Some(Body::Raw {
                content_type,
                content: body_text,
            });
        }
        let (timeout_ms, timeout_warning) = self.timeout_setting(cx);
        spec.timeout_ms = Some(timeout_ms);
        spec.follow_redirects = self.follow_redirects;

        let mut vars = self.active_variable_map(cx);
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
        apply_auth(
            &mut spec,
            self.auth_kind,
            self.auth_location,
            &self.auth_token_input.read(cx).value(),
            &self.auth_user_input.read(cx).value(),
            &self.auth_pass_input.read(cx).value(),
            &self.auth_key_name_input.read(cx).value(),
            &self.auth_key_value_input.read(cx).value(),
            &vars,
            &mut pre_warnings,
        );

        match apilogue_core::prepare(&spec, &vars) {
            Ok((prepared, mut warnings)) => {
                warnings.extend(pre_warnings);
                self.warnings = warnings;
                self.response = ResponseState::Loading;
                self.persist(cx);
                cx.notify();

                let method_str = self.method.as_str().to_string();
                let background = cx.background_spawn(async move { apilogue_http::send(&prepared) });
                cx.spawn(async move |this, cx| {
                    let result = background.await;
                    let _ = this.update(cx, |this, cx| {
                        let (status, elapsed, ok) = match &result {
                            Ok(data) => (Some(data.status), Some(data.elapsed_ms as u64), true),
                            Err(_) => (None, None, false),
                        };
                        this.push_history(method_str, raw_url, status, elapsed, ok);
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
                self.push_history(method_str, raw_url, None, None, false);
                self.response = ResponseState::Error(err.to_string());
                self.persist(cx);
                cx.notify();
            }
        }
    }

    pub fn t(&self) -> Tokens {
        tokens(self.theme)
    }

    pub fn go(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    pub fn set_theme(&mut self, mode: ThemeMode, cx: &mut Context<Self>) {
        self.theme = mode;
        self.persist(cx);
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
            .child(kbd(&t, "Ctrl"))
            .child(kbd(&t, "K"));

        let settings_active = self.is_settings();
        let mut right = row().flex_1().justify_end().h_full().gap(px(6.));
        right = right
            .child(
                row()
                    .gap(px(6.))
                    .px(px(6.))
                    .child(dot(7., t.ok))
                    .child(normal("已同步 · 14:32", 11.5, t.text_muted)),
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
                left = left
                    .child(icon(Ic::Play, muted, 11.))
                    .child(normal("运行中 · 迭代 3 / 5", 11., muted));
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

        let mut right = row().gap(px(14.));
        match self.view {
            View::Main(MainScreen::Workspace) | View::Main(MainScreen::Environment) => {
                right = right
                    .child(self.status_item(Some(Ic::Braces), "UTF-8 · JSON", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Main(MainScreen::Runner) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Main(MainScreen::Import) | View::Settings(SettingsTab::WebDav) => {
                right = right
                    .child(self.status_item(Some(Ic::Globe), "简体中文", faint))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
            }
            View::Settings(SettingsTab::Appearance) => {
                right = right
                    .child(self.status_item(
                        Some(Ic::Sun),
                        format!("主题：{}", self.theme.name()),
                        faint,
                    ))
                    .child(
                        row()
                            .gap(px(5.))
                            .child(dot(6., t.ok))
                            .child(normal("WebDAV 已同步", 11., faint)),
                    );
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
            .child(normal("v0.6.2", 11., faint));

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
            View::Settings(SettingsTab::Appearance) => screens::appearance::render(self, &t, cx),
        }
    }
}

impl Render for ApilogueApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.t();
        let content = self.content(&t, cx);
        let titlebar = self.titlebar(&t, cx);
        let statusbar = self.statusbar(&t, cx);
        let update = if self.show_update {
            Some(screens::update::render(&t, cx))
        } else {
            None
        };

        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.bg)
            .text_color(t.text)
            .font_family(UI_FONT)
            .child(titlebar)
            .child(div().flex_1().min_h_0().w_full().flex().flex_col().child(content))
            .child(statusbar);

        if let Some(update) = update {
            root = root.child(update);
        }
        root
    }
}

/// Parse the raw headers editor text: one `Name: value` per line; blank lines
/// and `#` comments are ignored; malformed lines are skipped with a warning.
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

#[cfg(test)]
mod tests {
    // Import explicitly: `use super::*` would pull gpui's `test` macro into scope
    // and shadow the built-in `#[test]` attribute.
    use super::{apply_auth, parse_headers_text, AuthKind, AuthLocation};
    use apilogue_core::{parse_query, KeyValue, Method, RequestSpec};
    use std::collections::BTreeMap;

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
    let complete = resolved.missing.is_empty();
    for missing in resolved.missing {
        warnings.push(format!("{label} 中的变量 `{missing}` 未定义"));
    }
    (resolved.text, complete)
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
        AuthKind::None => {}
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
