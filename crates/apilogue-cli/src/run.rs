//! `run` 命令：加载本地状态、顺序执行集合请求并输出进度与结果。
//!
//! 语义尽量贴近桌面端集合运行器：
//! - 变量优先级：全局 < 集合 < 环境 < 数据文件当前行 < local（脚本 `pm.variables`）< `APILOGUE_BASE_URL`。
//! - 脚本继承顺序：集合 → 文件夹祖先链（由外到内）→ 请求；Pre-request 与 Tests 各自的脚本按 `\n\n` 拼接。
//! - 每个请求、每次尝试都重新执行 Pre-request；重试使用同一迭代数据与当前变量（脚本变更会保留）。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use apilogue_core::{Body, FormField, KeyValue, Method, RequestSpec};
use base64::Engine as _;
use apilogue_script::{
    ScriptOptions, ScriptPhase, ScriptRequest, ScriptResponse, ScriptVariables, VariableMutation,
    run_script_with_options,
};
use apilogue_storage::{
    AppStateData, AuthData, CollectionData, EnvironmentData, FolderData, PathVarData, RequestData,
    VariableData, load_state, state_path,
};

use crate::report::{
    AssertionResult, RequestResult, build_json_report, build_junit_report, summarize,
};

/// CLI 脚本单脚本超时（与桌面端默认值一致）。
const SCRIPT_TIMEOUT_MS: u64 = 5_000;
/// 重试前的固定等待时间。
const RETRY_DELAY_MS: u64 = 100;
/// 文件夹祖先链的最大深度（防止环路）。
const MAX_FOLDER_DEPTH: usize = 32;

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    pub data_dir: Option<PathBuf>,
    pub collection: String,
    pub environment: Option<String>,
    pub iterations: Option<usize>,
    pub data_file: Option<PathBuf>,
    pub delay_ms: u64,
    pub retries: u32,
    pub stop_on_error: bool,
    pub report_json: Option<PathBuf>,
    pub report_junit: Option<PathBuf>,
}

/// 执行 `run` 命令。`Err` 表示用法 / 配置错误（退出码 2）；
/// `Ok(0)` 表示全部通过，`Ok(1)` 表示存在失败结果。
pub fn run_command(options: RunOptions) -> Result<u8, String> {
    let data_dir = options
        .data_dir
        .clone()
        .unwrap_or_else(apilogue_storage::default_data_dir);
    let state = load_state(&data_dir).ok_or_else(|| {
        format!(
            "无法读取状态文件：{}（文件不存在或已损坏）",
            state_path(&data_dir).display()
        )
    })?;

    let collection = resolve_collection(&state, &options.collection)?;
    let environment = resolve_environment(&state, options.environment.as_deref())?;
    let environment_name = environment
        .map(|env| env.name.clone())
        .unwrap_or_else(|| "无环境".to_string());

    let iteration_rows = match &options.data_file {
        Some(path) => load_data_rows(path)?,
        None => Vec::new(),
    };
    let iterations = match (&options.data_file, options.iterations) {
        (Some(_), Some(requested)) => {
            if requested > iteration_rows.len() {
                eprintln!(
                    "提示：数据文件仅有 {} 行，迭代次数按 {} 执行（忽略 --iterations {}）",
                    iteration_rows.len(),
                    iteration_rows.len(),
                    requested
                );
            }
            requested.min(iteration_rows.len())
        }
        (Some(_), None) => iteration_rows.len(),
        (None, Some(requested)) => requested,
        (None, None) => 1,
    };

    let mut store = VarStore::new(&state, collection, environment);

    let mut results: Vec<RequestResult> = Vec::new();
    let mut executed_any = false;
    'run: for iteration in 1..=iterations {
        let iteration_data: BTreeMap<String, String> = if options.data_file.is_some() {
            iteration_rows.get(iteration - 1).cloned().unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        // 每轮迭代重置脚本局部变量（RUN-15）。
        store.local.clear();
        for request in &collection.requests {
            if executed_any && options.delay_ms > 0 {
                thread::sleep(Duration::from_millis(options.delay_ms));
            }
            executed_any = true;

            let scripts = inherited_scripts(collection, request);
            let mut attempt: u32 = 1;
            loop {
                let result = run_attempt(
                    request,
                    collection,
                    &scripts,
                    iteration,
                    attempt,
                    &iteration_data,
                    &mut store,
                );
                let passed = result.passed();
                if !passed && attempt <= options.retries {
                    println!(
                        "[迭代 {iteration}] {} {} · 第 {attempt} 次尝试失败（{}），{} ms 后重试",
                        result.method,
                        result.request,
                        result.failure_reason(),
                        RETRY_DELAY_MS
                    );
                    attempt += 1;
                    thread::sleep(Duration::from_millis(RETRY_DELAY_MS));
                    continue;
                }
                println!("{}", format_result_line(&result));
                results.push(result);
                if !passed && options.stop_on_error {
                    println!("检测到失败，已按 --stop-on-error 停止运行");
                    break 'run;
                }
                break;
            }
        }
    }

    let summary = summarize(&results);
    if let Some(path) = &options.report_json {
        let report = build_json_report(&collection.name, &environment_name, iterations, &results);
        let text = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("无法生成 JSON 报告：{e}"))?;
        write_report(path, &format!("{text}\n"))?;
    }
    if let Some(path) = &options.report_junit {
        let xml = build_junit_report(&collection.name, &environment_name, &results);
        write_report(path, &xml)?;
    }

    println!(
        "总计 {} · 通过 {} · 失败 {} · 断言 {}/{} · 平均 {} ms",
        summary.total,
        summary.passed,
        summary.failed,
        summary.assertions_passed,
        summary.assertions_total,
        summary.avg_elapsed_ms
    );
    Ok(if summary.failed == 0 { 0 } else { 1 })
}

fn write_report(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text.as_bytes())
        .map_err(|e| format!("无法写入报告文件 {}：{e}", path.display()))
}

fn format_result_line(result: &RequestResult) -> String {
    let status = match result.status {
        Some(code) => code.to_string(),
        None => "无响应".to_string(),
    };
    let outcome = if result.passed() {
        "通过".to_string()
    } else {
        format!("失败：{}", result.failure_reason())
    };
    let mut line = format!(
        "[迭代 {}] {} {} → {} · {} ms · {}",
        result.iteration, result.method, result.request, status, result.elapsed_ms, outcome
    );
    if result.attempt > 1 {
        line.push_str(&format!(" · 尝试 {}", result.attempt));
    }
    line
}

fn resolve_collection<'a>(state: &'a AppStateData, query: &str) -> Result<&'a CollectionData, String> {
    if let Some(collection) = state.collections.iter().find(|c| c.id == query) {
        return Ok(collection);
    }
    if let Some(collection) = state.collections.iter().find(|c| c.name == query) {
        return Ok(collection);
    }
    let available: Vec<String> = state
        .collections
        .iter()
        .map(|c| format!("{}（{}）", c.name, c.id))
        .collect();
    let available = if available.is_empty() {
        "（无可用集合）".to_string()
    } else {
        available.join("、")
    };
    Err(format!("找不到集合「{query}」。可用集合：{available}"))
}

fn find_environment<'a>(state: &'a AppStateData, query: &str) -> Option<&'a EnvironmentData> {
    state
        .environments
        .iter()
        .find(|e| e.id == query)
        .or_else(|| state.environments.iter().find(|e| e.name == query))
}

fn resolve_environment<'a>(
    state: &'a AppStateData,
    query: Option<&str>,
) -> Result<Option<&'a EnvironmentData>, String> {
    match query {
        Some(query) => match find_environment(state, query) {
            Some(environment) => Ok(Some(environment)),
            None => {
                let available: Vec<String> = state
                    .environments
                    .iter()
                    .map(|e| format!("{}（{}）", e.name, e.id))
                    .collect();
                let available = if available.is_empty() {
                    "（无可用环境）".to_string()
                } else {
                    available.join("、")
                };
                Err(format!("找不到环境「{query}」。可用环境：{available}"))
            }
        },
        None => {
            let active = state.active_environment.trim();
            if active.is_empty() {
                Ok(None)
            } else {
                Ok(find_environment(state, active))
            }
        }
    }
}

fn load_data_rows(path: &Path) -> Result<Vec<BTreeMap<String, String>>, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("无法读取数据文件 {}：{e}", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.to_string())
        .unwrap_or_else(|| path.display().to_string());
    let data = apilogue_core::parse_runner_data(&file_name, &bytes)
        .map_err(|e| format!("数据文件解析失败：{e}"))?;
    if data.rows.is_empty() {
        return Err(format!("数据文件 {} 没有任何数据行", path.display()));
    }
    Ok(data.rows)
}

/// 启用的非空变量快照（键去首尾空白）。
fn enabled_variables(variables: &[VariableData]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for variable in variables {
        let key = variable.key.trim();
        if variable.enabled && !key.is_empty() {
            map.insert(key.to_string(), variable.value.clone());
        }
    }
    map
}

/// 本地内存变量表：脚本变更只影响本次 CLI 运行（不写回 `state.json`）。
struct VarStore {
    globals: BTreeMap<String, String>,
    collection: BTreeMap<String, String>,
    environment: BTreeMap<String, String>,
    local: BTreeMap<String, String>,
}

impl VarStore {
    fn new(
        state: &AppStateData,
        collection: &CollectionData,
        environment: Option<&EnvironmentData>,
    ) -> Self {
        Self {
            globals: enabled_variables(&state.globals),
            collection: enabled_variables(&collection.variables),
            environment: environment
                .map(|env| enabled_variables(&env.variables))
                .unwrap_or_default(),
            local: BTreeMap::new(),
        }
    }

    /// 当前生效模板变量表（`globals < collection < environment < iteration_data < local`，
    /// 最后叠加 `APILOGUE_BASE_URL` 覆盖 `base_url`）。
    fn effective(&self, iteration_data: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut vars = self.globals.clone();
        vars.extend(self.collection.clone());
        vars.extend(self.environment.clone());
        vars.extend(iteration_data.clone());
        vars.extend(self.local.clone());
        if let Ok(base) = std::env::var("APILOGUE_BASE_URL") {
            let base = base.trim();
            if !base.is_empty() {
                vars.insert("base_url".to_string(), base.to_string());
            }
        }
        vars
    }

    fn script_variables(&self, iteration_data: &BTreeMap<String, String>) -> ScriptVariables {
        ScriptVariables {
            environment: self.environment.clone(),
            globals: self.globals.clone(),
            collection: self.collection.clone(),
            iteration_data: iteration_data.clone(),
            local: self.local.clone(),
        }
    }

    /// 应用脚本变量变更：`Some` 设置、`None` 删除；`variables` 作用域写入 local。
    /// 删除 local 后无需特殊处理，`effective` 会自然回退到
    /// `iteration_data → environment → collection → globals` 的当前值。
    fn apply_mutations(&mut self, mutations: &[VariableMutation]) {
        for mutation in mutations {
            let key = mutation.key.trim().to_string();
            if key.is_empty() {
                continue;
            }
            let target = match mutation.scope.as_str() {
                "environment" => &mut self.environment,
                "globals" => &mut self.globals,
                "collection" => &mut self.collection,
                "variables" => &mut self.local,
                _ => continue,
            };
            match &mutation.value {
                Some(value) => {
                    target.insert(key, value.clone());
                }
                None => {
                    target.remove(&key);
                }
            }
        }
    }
}

/// 按 `folder_id` 向上收集文件夹祖先链，返回由外到内的顺序（最多 32 层、防循环）。
fn folder_chain<'a>(
    collection: &'a CollectionData,
    folder_id: Option<&str>,
) -> Vec<&'a FolderData> {
    let mut chain: Vec<&'a FolderData> = Vec::new();
    let mut current: Option<String> = folder_id.map(|id| id.to_string());
    let mut seen: HashSet<String> = HashSet::new();
    while let Some(id) = current {
        if chain.len() >= MAX_FOLDER_DEPTH || !seen.insert(id.clone()) {
            break;
        }
        let Some(folder) = collection.folders.iter().find(|f| f.id == id) else {
            break;
        };
        chain.push(folder);
        current = folder.parent_id.clone();
    }
    chain.reverse();
    chain
}

struct InheritedScripts {
    pre: String,
    test: String,
}

fn compose_script(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|part| !part.trim().is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// 组合集合 → 文件夹祖先链（由外到内）→ 请求的 Pre-request / Tests 脚本。
fn inherited_scripts(collection: &CollectionData, request: &RequestData) -> InheritedScripts {
    let mut pre_parts: Vec<&str> = vec![collection.pre_request_script.as_str()];
    let mut test_parts: Vec<&str> = vec![collection.test_script.as_str()];
    for folder in folder_chain(collection, request.folder_id.as_deref()) {
        pre_parts.push(folder.pre_request_script.as_str());
        test_parts.push(folder.test_script.as_str());
    }
    pre_parts.push(request.pre_request_script.as_str());
    test_parts.push(request.test_script.as_str());
    InheritedScripts {
        pre: compose_script(&pre_parts),
        test: compose_script(&test_parts),
    }
}

/// 逐行解析 Headers 文本：忽略空行、`#` 注释与缺少冒号 / 名称的行。
fn parse_headers_text(text: &str) -> Vec<KeyValue> {
    let mut headers = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            headers.push(KeyValue::new(name, value.trim()));
        }
    }
    headers
}

fn raw_content_type(body_text: &str) -> &'static str {
    let trimmed = body_text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        "application/json"
    } else {
        "text/plain; charset=utf-8"
    }
}

/// 按 `body_mode` 构造请求体（空模式按 `body_text` 是否非空视为 raw）。
fn runner_body_from_request(
    request: &RequestData,
    vars: &BTreeMap<String, String>,
) -> Option<Body> {
    match request.body_mode.as_str() {
        "none" => None,
        "form_data" => {
            let fields: Vec<FormField> = request
                .form_fields
                .iter()
                .filter(|f| f.enabled && !f.key.trim().is_empty())
                .map(|f| FormField {
                    name: f.key.clone(),
                    value: apilogue_core::resolve_template(&f.value, vars).text,
                    is_file: f.is_file,
                    enabled: f.enabled,
                })
                .collect();
            if fields.is_empty() {
                None
            } else {
                Some(Body::FormData { fields })
            }
        }
        "urlencoded" => {
            let fields: Vec<FormField> = request
                .form_fields
                .iter()
                .filter(|f| f.enabled && !f.key.trim().is_empty())
                .map(|f| FormField {
                    name: f.key.clone(),
                    value: apilogue_core::resolve_template(&f.value, vars).text,
                    is_file: false,
                    enabled: f.enabled,
                })
                .collect();
            if fields.is_empty() {
                None
            } else {
                Some(Body::UrlEncoded { fields })
            }
        }
        "binary" => {
            let path = apilogue_core::resolve_template(&request.binary_path, vars).text;
            if path.trim().is_empty() {
                None
            } else {
                Some(Body::Binary {
                    path,
                    content_type: String::new(),
                })
            }
        }
        _ => {
            if request.body_text.trim().is_empty() {
                None
            } else {
                Some(Body::Raw {
                    content_type: raw_content_type(&request.body_text).to_string(),
                    content: request.body_text.clone(),
                })
            }
        }
    }
}

/// 解析继承：`kind == "inherit"`（或空）时使用集合授权。
fn effective_auth<'a>(collection: &'a CollectionData, request: &'a RequestData) -> &'a AuthData {
    let kind = request.auth.kind.as_str();
    if kind == "inherit" || kind.is_empty() {
        &collection.auth
    } else {
        &request.auth
    }
}

fn has_header(headers: &[KeyValue], name: &str) -> bool {
    headers
        .iter()
        .any(|h| h.enabled && h.name.trim().eq_ignore_ascii_case(name))
}

/// 注入授权（请求 Headers 已有同名 Authorization 时不覆盖；未定义变量按模板原样保留）。
fn apply_auth(spec: &mut RequestSpec, auth: &AuthData, vars: &BTreeMap<String, String>) {
    match auth.kind.as_str() {
        "bearer" => {
            let token = apilogue_core::resolve_template(&auth.token, vars).text;
            let token = token.trim();
            if !token.is_empty() && !has_header(&spec.headers, "authorization") {
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Bearer {token}")));
            }
        }
        "basic" => {
            let username = apilogue_core::resolve_template(&auth.username, vars).text;
            let password = apilogue_core::resolve_template(&auth.password, vars).text;
            if !has_header(&spec.headers, "authorization") {
                let encoded = base64::engine::general_purpose::STANDARD
                    .encode(format!("{username}:{password}").as_bytes());
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Basic {encoded}")));
            }
        }
        "api_key" => {
            let name = apilogue_core::resolve_template(&auth.api_key_name, vars)
                .text
                .trim()
                .to_string();
            let value = apilogue_core::resolve_template(&auth.api_key_value, vars).text;
            if name.is_empty() {
                return;
            }
            if auth.api_key_in == "query" {
                let mut params = apilogue_core::parse_query(&spec.url);
                params.push(KeyValue::new(name, value));
                spec.url = apilogue_core::build_url_with_query(&spec.url, &params);
            } else if !has_header(&spec.headers, &name) {
                spec.headers.push(KeyValue::new(name, value));
            }
        }
        "oauth2" | "oauth_2" | "oauth" => {
            // 只使用已缓存的访问令牌，不在运行中刷新。
            let token = apilogue_core::resolve_template(&auth.oauth_access_token, vars).text;
            let token = token.trim();
            if !token.is_empty() && !has_header(&spec.headers, "authorization") {
                spec.headers
                    .push(KeyValue::new("Authorization", format!("Bearer {token}")));
            }
        }
        _ => {}
    }
}

/// 替换 URL 路径变量 `:name`（值先做模板解析；缺失 / 空值保留占位符）。
fn substitute_path_vars(
    url: &str,
    path_vars: &[PathVarData],
    vars: &BTreeMap<String, String>,
) -> String {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    for item in path_vars {
        if item.name.trim().is_empty() || item.value.trim().is_empty() {
            continue;
        }
        let resolved = apilogue_core::resolve_template(&item.value, vars);
        values.insert(item.name.clone(), resolved.text);
    }
    let (out, _missing) = apilogue_core::substitute_path_variables(url, &values);
    out
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or(text).trim().to_string()
}

/// 执行一次请求尝试（Pre-request 脚本 → 发送 HTTP → Tests 脚本）。
fn run_attempt(
    request: &RequestData,
    collection: &CollectionData,
    scripts: &InheritedScripts,
    iteration: usize,
    attempt: u32,
    iteration_data: &BTreeMap<String, String>,
    store: &mut VarStore,
) -> RequestResult {
    let started = Instant::now();
    let method_upper = request.method.trim().to_ascii_uppercase();
    let method_label = if method_upper.is_empty() {
        "GET".to_string()
    } else {
        method_upper
    };
    let method = Method::from_name(&request.method).unwrap_or(Method::Get);

    // 1. Pre-request 脚本（集合 → 文件夹祖先链 → 请求）。
    if !scripts.pre.trim().is_empty() {
        let pre_request = ScriptRequest {
            method: method_label.clone(),
            url: request.url.clone(),
            headers: parse_headers_text(&request.headers_text)
                .into_iter()
                .map(|h| (h.name, h.value))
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
        let script_vars = store.script_variables(iteration_data);
        let outcome = run_script_with_options(
            &scripts.pre,
            ScriptPhase::PreRequest,
            &pre_request,
            None,
            &script_vars,
            SCRIPT_TIMEOUT_MS,
            &ScriptOptions::default(),
        );
        store.apply_mutations(&outcome.mutations);
        if let Some(error) = outcome.error {
            return RequestResult {
                iteration,
                attempt,
                request: request.name.clone(),
                method: method_label,
                url: request.url.clone(),
                status: None,
                elapsed_ms: started.elapsed().as_millis() as u64,
                error: Some(format!(
                    "Pre-request 脚本执行失败：{}",
                    first_line(&error)
                )),
                assertions: Vec::new(),
            };
        }
    }

    // 2. 构造请求（使用 Pre-request 应用变更后的变量表）。
    let vars = store.effective(iteration_data);
    let mut spec = RequestSpec::new(method, request.url.clone());
    spec.headers = parse_headers_text(&request.headers_text);
    spec.body = runner_body_from_request(request, &vars);
    spec.timeout_ms = Some(request.timeout_ms.max(1));
    spec.follow_redirects = request.follow_redirects;
    spec.max_redirects = request.max_redirects.clamp(1, 50) as usize;
    spec.verify_tls = request.verify_tls;
    spec.proxy = {
        let proxy = request.proxy.trim();
        if proxy.is_empty() {
            None
        } else {
            Some(proxy.to_string())
        }
    };
    spec.http_version = request.http_version.clone();
    spec.url = substitute_path_vars(&request.url, &request.path_vars, &vars);
    apply_auth(&mut spec, effective_auth(collection, request), &vars);

    let prepared = match apilogue_core::prepare(&spec, &vars) {
        Ok((prepared, _warnings)) => prepared,
        Err(error) => {
            return RequestResult {
                iteration,
                attempt,
                request: request.name.clone(),
                method: method_label,
                url: spec.url.clone(),
                status: None,
                elapsed_ms: started.elapsed().as_millis() as u64,
                error: Some(error.to_string()),
                assertions: Vec::new(),
            };
        }
    };
    let resolved_url = prepared.url.clone();
    let test_request = ScriptRequest {
        method: prepared.method.as_str().to_string(),
        url: prepared.url.clone(),
        headers: prepared.headers.clone(),
        body: prepared
            .body
            .as_ref()
            .map(|bytes| String::from_utf8_lossy(bytes).to_string()),
    };

    // 3. 发送 HTTP 请求（失败时不执行 Tests 脚本）。
    let data = match apilogue_http::send(&prepared) {
        Ok(data) => data,
        Err(error) => {
            return RequestResult {
                iteration,
                attempt,
                request: request.name.clone(),
                method: prepared.method.as_str().to_string(),
                url: resolved_url,
                status: None,
                elapsed_ms: started.elapsed().as_millis() as u64,
                error: Some(error.to_string()),
                assertions: Vec::new(),
            };
        }
    };

    // 4. Tests 脚本（集合 → 文件夹祖先链 → 请求），变量变更对后续请求生效。
    let mut assertions: Vec<AssertionResult> = Vec::new();
    let mut error: Option<String> = None;
    if !scripts.test.trim().is_empty() {
        let script_response = ScriptResponse {
            code: data.status,
            status: data.status_text.clone(),
            headers: data.headers.clone(),
            body: data.body_text.clone(),
            response_time_ms: data.elapsed_ms as u64,
            response_size: data.body_bytes_len,
        };
        let script_vars = store.script_variables(iteration_data);
        let outcome = run_script_with_options(
            &scripts.test,
            ScriptPhase::Tests,
            &test_request,
            Some(&script_response),
            &script_vars,
            SCRIPT_TIMEOUT_MS,
            &ScriptOptions::default(),
        );
        store.apply_mutations(&outcome.mutations);
        assertions.extend(outcome.tests.into_iter().map(|test| AssertionResult {
            name: test.name,
            passed: test.passed,
            skipped: test.skipped,
            error: test.error,
        }));
        if let Some(script_error) = outcome.error {
            let first = first_line(&script_error);
            assertions.push(AssertionResult {
                name: "Tests 脚本执行错误".to_string(),
                passed: false,
                skipped: false,
                error: Some(script_error),
            });
            error = Some(format!("Tests 脚本执行失败：{first}"));
        }
    }

    RequestResult {
        iteration,
        attempt,
        request: request.name.clone(),
        method: prepared.method.as_str().to_string(),
        url: resolved_url,
        status: Some(data.status),
        elapsed_ms: data.elapsed_ms as u64,
        error,
        assertions,
    }
}
