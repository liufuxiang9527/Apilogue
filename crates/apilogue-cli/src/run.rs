//! `run` 命令：加载本地状态、顺序执行集合请求并输出进度与结果。
//!
//! 语义尽量贴近桌面端集合运行器：
//! - 变量优先级：全局 < 集合 < 环境 < 数据文件当前行 < local（脚本 `pm.variables`）< `APILOGUE_BASE_URL`。
//! - 脚本继承顺序：集合 → 文件夹祖先链（由外到内）→ 请求；Pre-request 与 Tests 各自的脚本按 `\n\n` 拼接。
//! - 每个请求、每次尝试都重新执行 Pre-request；重试使用同一迭代数据与当前变量（脚本变更会保留）。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use apilogue_core::{Body, FormField, KeyValue, Method, RequestSpec};
use base64::Engine as _;
use apilogue_script::{
    NextRequestDirective, ScriptOptions, ScriptPhase, ScriptRequest, ScriptResponse,
    ScriptVariables, VariableMutation, run_script_with_options,
};
use apilogue_storage::{
    AppStateData, AuthData, CollectionData, EnvironmentData, FolderData, NetworkSettingsData,
    PathVarData, RequestData, VariableData, load_state, state_path,
};

use crate::lang::CliLang;
use crate::report::{
    AssertionResult, RequestResult, build_json_report, build_junit_report, summarize,
};

/// CLI 脚本单脚本超时（与桌面端默认值一致）。
const SCRIPT_TIMEOUT_MS: u64 = 5_000;
const SCRIPT_TIMEOUT_MIN_MS: u64 = 50;
const SCRIPT_TIMEOUT_MAX_MS: u64 = 600_000;
/// 重试前的固定等待时间。
const RETRY_DELAY_MS: u64 = 100;
/// 文件夹祖先链的最大深度（防止环路）。
const MAX_FOLDER_DEPTH: usize = 32;
/// `setNextRequest` 流程控制的最大执行步数（防止无限跳转循环）。
const MAX_RUNNER_STEPS: usize = 10_000;
/// 本次 CLI 运行内存 Cookie Jar 上限。
const MAX_JAR_COOKIES: usize = 300;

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
    /// 0 = use [`SCRIPT_TIMEOUT_MS`]; otherwise 50–600000 ms.
    pub script_timeout_ms: u64,
    /// Human-readable output language selected via `--lang` / `APILOGUE_LANG`.
    pub lang: CliLang,
}

/// 执行 `run` 命令。`Err` 表示用法 / 配置错误（退出码 2）；
/// `Ok(0)` 表示全部通过，`Ok(1)` 表示存在失败结果。
pub fn run_command(options: RunOptions) -> Result<u8, String> {
    let lang = options.lang;
    let data_dir = options
        .data_dir
        .clone()
        .unwrap_or_else(apilogue_storage::default_data_dir);
    let state = load_state(&data_dir).ok_or_else(|| {
        let path = state_path(&data_dir);
        lang.m(
            format!(
                "无法读取状态文件：{}（文件不存在或已损坏）",
                path.display()
            ),
            format!(
                "Unable to read state file: {} (missing or corrupted)",
                path.display()
            ),
        )
    })?;

    let collection = resolve_collection(&state, &options.collection, lang)?;
    let environment = resolve_environment(&state, options.environment.as_deref(), lang)?;
    let environment_name = environment
        .map(|env| env.name.clone())
        .unwrap_or_else(|| lang.m("无环境", "no environment"));

    let iteration_rows = match &options.data_file {
        Some(path) => load_data_rows(path, lang)?,
        None => Vec::new(),
    };
    let iterations = match (&options.data_file, options.iterations) {
        (Some(_), Some(requested)) => {
            if requested > iteration_rows.len() {
                eprintln!(
                    "{}",
                    lang.m(
                        format!(
                            "提示：数据文件仅有 {} 行，迭代次数按 {} 执行（忽略 --iterations {}）",
                            iteration_rows.len(),
                            iteration_rows.len(),
                            requested
                        ),
                        format!(
                            "Note: data file has only {} row(s); running {} iteration(s) (ignoring --iterations {})",
                            iteration_rows.len(),
                            iteration_rows.len(),
                            requested
                        ),
                    )
                );
            }
            requested.min(iteration_rows.len())
        }
        (Some(_), None) => iteration_rows.len(),
        (None, Some(requested)) => requested,
        (None, None) => 1,
    };

    let script_timeout_ms = if options.script_timeout_ms == 0 {
        SCRIPT_TIMEOUT_MS
    } else {
        options
            .script_timeout_ms
            .clamp(SCRIPT_TIMEOUT_MIN_MS, SCRIPT_TIMEOUT_MAX_MS)
    };
    let network = CliNetwork::from_settings(&state.network, lang);
    let mut store = VarStore::new(&state, collection, environment);
    let mut cookie_jar: Vec<apilogue_core::Cookie> = Vec::new();
    let mut oauth_tokens: BTreeMap<String, apilogue_core::OAuthTokenData> = BTreeMap::new();

    let mut results: Vec<RequestResult> = Vec::new();
    let mut executed_any = false;
    let requests = &collection.requests;
    let mut iteration = 1usize;
    let mut index = 0usize;
    let mut current_iteration = 0usize;
    let mut steps = 0usize;
    'run: while iteration <= iterations && !requests.is_empty() {
        if current_iteration != iteration {
            // 每轮迭代重置脚本局部变量（RUN-15）。
            store.local.clear();
            current_iteration = iteration;
        }
        let iteration_data: BTreeMap<String, String> = if options.data_file.is_some() {
            iteration_rows.get(iteration - 1).cloned().unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        while index < requests.len() {
            steps += 1;
            if steps > MAX_RUNNER_STEPS {
                println!(
                    "{}",
                    lang.m(
                        format!(
                            "已达到最大执行步数（{MAX_RUNNER_STEPS}），停止运行（可能存在 setNextRequest 循环）"
                        ),
                        format!(
                            "Reached maximum execution steps ({MAX_RUNNER_STEPS}); stopping (possible setNextRequest loop)"
                        ),
                    )
                );
                break 'run;
            }
            if executed_any && options.delay_ms > 0 {
                thread::sleep(Duration::from_millis(options.delay_ms));
            }
            executed_any = true;
            let request = &requests[index];
            let scripts = inherited_scripts(collection, request);
            let mut attempt: u32 = 1;
            let outcome = loop {
                let outcome = run_attempt(
                    request,
                    collection,
                    &scripts,
                    iteration,
                    attempt,
                    &iteration_data,
                    &mut store,
                    &mut cookie_jar,
                    &network,
                    &mut oauth_tokens,
                    script_timeout_ms,
                );
                let passed = outcome.result.passed();
                if !passed && !outcome.result.skipped && attempt <= options.retries {
                    println!(
                        "{}",
                        lang.m(
                            format!(
                                "[迭代 {iteration}] {} {} · 第 {attempt} 次尝试失败（{}），{} ms 后重试",
                                outcome.result.method,
                                outcome.result.request,
                                outcome.result.failure_reason(lang),
                                RETRY_DELAY_MS
                            ),
                            format!(
                                "[iteration {iteration}] {} {} · attempt {attempt} failed ({}); retrying in {RETRY_DELAY_MS} ms",
                                outcome.result.method,
                                outcome.result.request,
                                outcome.result.failure_reason(lang),
                            ),
                        )
                    );
                    attempt += 1;
                    thread::sleep(Duration::from_millis(RETRY_DELAY_MS));
                    continue;
                }
                println!("{}", format_result_line(&outcome.result, lang));
                break outcome;
            };
            let passed = outcome.result.passed();
            results.push(outcome.result);
            if !passed && options.stop_on_error {
                println!(
                    "{}",
                    lang.m(
                        "检测到失败，已按 --stop-on-error 停止运行",
                        "Failure detected; stopping due to --stop-on-error"
                    )
                );
                break 'run;
            }
            match outcome.next_request {
                Some(NextRequestDirective::Stop) => {
                    println!(
                        "{}",
                        lang.m(
                            format!("[迭代 {iteration}] 脚本请求停止运行（setNextRequest(null)）"),
                            format!(
                                "[iteration {iteration}] Script requested stop (setNextRequest(null))"
                            ),
                        )
                    );
                    break 'run;
                }
                Some(NextRequestDirective::Name(target)) => {
                    let target = target.trim();
                    let by_id = requests.iter().position(|r| r.id == target);
                    let by_name = requests.iter().position(|r| r.name.trim() == target);
                    if let Some(next_index) = by_id.or(by_name) {
                        index = next_index;
                    } else {
                        println!(
                            "{}",
                            lang.m(
                                format!(
                                    "[迭代 {iteration}] setNextRequest 未找到请求「{target}」，已停止运行"
                                ),
                                format!(
                                    "[iteration {iteration}] setNextRequest target \"{target}\" not found; stopping"
                                ),
                            )
                        );
                        break 'run;
                    }
                }
                None => {
                    index += 1;
                    if index >= requests.len() {
                        index = 0;
                        iteration += 1;
                        break;
                    }
                }
            }
        }
    }

    let summary = summarize(&results);
    if let Some(path) = &options.report_json {
        let report = build_json_report(&collection.name, &environment_name, iterations, &results);
        let text = serde_json::to_string_pretty(&report).map_err(|e| {
            lang.m(
                format!("无法生成 JSON 报告：{e}"),
                format!("Unable to generate JSON report: {e}"),
            )
        })?;
        write_report(path, &format!("{text}\n"), lang)?;
    }
    if let Some(path) = &options.report_junit {
        let xml = build_junit_report(&collection.name, &environment_name, &results, lang);
        write_report(path, &xml, lang)?;
    }

    println!(
        "{}",
        lang.m(
            format!(
                "总计 {} · 通过 {} · 失败 {} · 断言 {}/{} · 平均 {} ms",
                summary.total,
                summary.passed,
                summary.failed,
                summary.assertions_passed,
                summary.assertions_total,
                summary.avg_elapsed_ms
            ),
            format!(
                "Total {} · Passed {} · Failed {} · Assertions {}/{} · Avg {} ms",
                summary.total,
                summary.passed,
                summary.failed,
                summary.assertions_passed,
                summary.assertions_total,
                summary.avg_elapsed_ms
            ),
        )
    );
    Ok(if summary.failed == 0 { 0 } else { 1 })
}

fn write_report(path: &Path, text: &str, lang: CliLang) -> Result<(), String> {
    std::fs::write(path, text.as_bytes()).map_err(|e| {
        lang.m(
            format!("无法写入报告文件 {}：{e}", path.display()),
            format!("Unable to write report file {}: {e}", path.display()),
        )
    })
}

fn format_result_line(result: &RequestResult, lang: CliLang) -> String {
    let status = if result.skipped {
        lang.m("已跳过", "Skipped")
    } else {
        match result.status {
            Some(code) => code.to_string(),
            None => lang.m("无响应", "No response"),
        }
    };
    let outcome = if result.passed() {
        lang.m("通过", "Pass")
    } else {
        lang.m(
            format!("失败：{}", result.failure_reason(lang)),
            format!("Fail: {}", result.failure_reason(lang)),
        )
    };
    let mut line = lang.m(
        format!(
            "[迭代 {}] {} {} → {} · {} ms · {}",
            result.iteration, result.method, result.request, status, result.elapsed_ms, outcome
        ),
        format!(
            "[iteration {}] {} {} → {} · {} ms · {}",
            result.iteration, result.method, result.request, status, result.elapsed_ms, outcome
        ),
    );
    if result.attempt > 1 {
        line.push_str(&lang.m(
            format!(" · 尝试 {}", result.attempt),
            format!(" · attempt {}", result.attempt),
        ));
    }
    line
}

fn resolve_collection<'a>(
    state: &'a AppStateData,
    query: &str,
    lang: CliLang,
) -> Result<&'a CollectionData, String> {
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
        lang.m("（无可用集合）", "(no collections available)")
    } else {
        available.join(if lang.is_en() { ", " } else { "、" })
    };
    Err(lang.m(
        format!("找不到集合「{query}」。可用集合：{available}"),
        format!("Collection \"{query}\" not found. Available collections: {available}"),
    ))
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
    lang: CliLang,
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
                    lang.m("（无可用环境）", "(no environments available)")
                } else {
                    available.join(if lang.is_en() { ", " } else { "、" })
                };
                Err(lang.m(
                    format!("找不到环境「{query}」。可用环境：{available}"),
                    format!("Environment \"{query}\" not found. Available environments: {available}"),
                ))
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

fn load_data_rows(path: &Path, lang: CliLang) -> Result<Vec<BTreeMap<String, String>>, String> {
    let bytes = std::fs::read(path).map_err(|e| {
        lang.m(
            format!("无法读取数据文件 {}：{e}", path.display()),
            format!("Unable to read data file {}: {e}", path.display()),
        )
    })?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.to_string())
        .unwrap_or_else(|| path.display().to_string());
    let data = apilogue_core::parse_runner_data(&file_name, &bytes).map_err(|e| {
        lang.m(
            format!("数据文件解析失败：{e}"),
            format!("Failed to parse data file: {e}"),
        )
    })?;
    if data.rows.is_empty() {
        return Err(lang.m(
            format!("数据文件 {} 没有任何数据行", path.display()),
            format!("Data file {} contains no data rows", path.display()),
        ));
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

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Global proxy / TLS / PAC settings resolved once for a CLI run.
struct CliNetwork {
    settings: NetworkSettingsData,
    global_proxy: Option<String>,
    bypass: Option<String>,
    pac_script: Option<String>,
    lang: CliLang,
}

impl CliNetwork {
    fn from_settings(settings: &NetworkSettingsData, lang: CliLang) -> Self {
        let global_proxy = match build_global_proxy_url(settings, lang) {
            Ok(proxy) => proxy,
            Err(warning) => {
                eprintln!("{}", lang.m(format!("提示：{warning}"), format!("Note: {warning}")));
                None
            }
        };
        let bypass = {
            let value = settings.proxy_bypass.trim();
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        };
        let pac_source = settings.pac_url.trim();
        let pac_script = if pac_source.is_empty() {
            None
        } else {
            match apilogue_http::fetch_pac_script(pac_source) {
                Ok(script) => Some(script),
                Err(err) => {
                    eprintln!(
                        "{}",
                        lang.m(
                            format!("提示：PAC 加载失败：{err}；本次回退系统 / 环境代理"),
                            format!(
                                "Note: failed to load PAC script: {err}; falling back to system / environment proxy"
                            ),
                        )
                    );
                    None
                }
            }
        };
        Self {
            settings: settings.clone(),
            global_proxy,
            bypass,
            pac_script,
            lang,
        }
    }

    fn effective_proxy(&self, request_proxy: &str) -> Option<String> {
        let trimmed = request_proxy.trim();
        if !trimmed.is_empty() {
            Some(trimmed.to_string())
        } else {
            self.global_proxy.clone()
        }
    }

    fn apply_to_prepared(&self, prepared: &mut apilogue_core::PreparedRequest) {
        let clean = |value: &str| {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        };
        prepared.ca_cert_path = clean(&self.settings.ca_cert_path);
        prepared.client_cert_path = clean(&self.settings.client_cert_path);
        prepared.client_cert_password = if prepared.client_cert_path.is_some() {
            clean(&self.settings.client_cert_password)
        } else {
            None
        };
        let Some(script) = &self.pac_script else {
            return;
        };
        let has_proxy = prepared
            .proxy
            .as_deref()
            .map(str::trim)
            .is_some_and(|value| !value.is_empty());
        if has_proxy
            || apilogue_http::url_bypasses_proxy(&prepared.url, prepared.proxy_bypass.as_deref())
        {
            return;
        }
        let raw = match apilogue_script::evaluate_pac_script(script, &prepared.url) {
            Ok(raw) => raw,
            Err(err) => {
                eprintln!(
                    "{}",
                    self.lang.m(
                        format!("提示：PAC 执行失败：{err}；本次回退系统 / 环境代理"),
                        format!(
                            "Note: PAC script failed: {err}; falling back to system / environment proxy"
                        ),
                    )
                );
                return;
            }
        };
        match apilogue_http::parse_pac_result(&raw) {
            Ok(apilogue_http::PacDecision::Direct) => {
                prepared.proxy_bypass = Some(match prepared.proxy_bypass.take() {
                    Some(existing) if !existing.trim().is_empty() => {
                        format!("{},*", existing.trim())
                    }
                    _ => "*".to_string(),
                });
            }
            Ok(apilogue_http::PacDecision::Proxy(url)) => {
                prepared.proxy = Some(url);
            }
            Err(err) => {
                eprintln!(
                    "{}",
                    self.lang.m(
                        format!("提示：PAC 返回无法使用的代理（{err}）；本次回退系统 / 环境代理"),
                        format!(
                            "Note: PAC script returned an unusable proxy ({err}); falling back to system / environment proxy"
                        ),
                    )
                );
            }
        }
    }
}

fn encode_proxy_userinfo(raw: &str) -> String {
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

/// Build the global custom proxy URL; `Ok(None)` means system / environment proxy.
fn build_global_proxy_url(
    network: &NetworkSettingsData,
    lang: CliLang,
) -> Result<Option<String>, String> {
    if !network.uses_custom_proxy() {
        return Ok(None);
    }
    let host = network.proxy_host.trim();
    if host.is_empty() {
        return Err(lang.m(
            "已启用全局自定义代理但未填写代理主机，本次按系统 / 环境代理处理",
            "Global custom proxy is enabled but the proxy host is empty; falling back to system / environment proxy",
        ));
    }
    if host.contains("://")
        || host.contains('/')
        || host.contains('?')
        || host.contains('#')
        || host
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(lang.m(
            format!(
                "全局代理主机 `{host}` 无效：请只填写主机名或 IP（不要包含协议 / 路径 / 空格），本次按系统 / 环境代理处理"
            ),
            format!(
                "Invalid global proxy host `{host}`: provide only a hostname or IP (no scheme / path / spaces); falling back to system / environment proxy"
            ),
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
            Ok(value) if value > 0 => format!(":{value}"),
            _ => {
                return Err(lang.m(
                    format!("全局代理端口 `{port}` 无效（应为 1–65535），本次按系统 / 环境代理处理"),
                    format!(
                        "Invalid global proxy port `{port}` (expected 1–65535); falling back to system / environment proxy"
                    ),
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

fn oauth_cache_key(auth: &AuthData, vars: &BTreeMap<String, String>) -> String {
    let resolve = |raw: &str| apilogue_core::resolve_template(raw.trim(), vars).text;
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        resolve(&auth.oauth_token_url),
        resolve(&auth.oauth_client_id),
        resolve(&auth.oauth_client_secret),
        resolve(&auth.oauth_scope),
        auth.oauth_refresh_token.trim()
    )
}

fn apply_oauth_token(auth: &mut AuthData, token: &apilogue_core::OAuthTokenData) {
    auth.oauth_access_token = token.access_token.clone();
    if let Some(refresh_token) = &token.refresh_token {
        auth.oauth_refresh_token = refresh_token.clone();
    }
    auth.oauth_expires_at_ms = token.expires_at_ms.unwrap_or(0);
}

fn fetch_oauth_token(
    auth: &AuthData,
    vars: &BTreeMap<String, String>,
    network: &CliNetwork,
    now_ms: u64,
) -> Result<apilogue_core::OAuthTokenData, String> {
    let token_url = apilogue_core::resolve_template(auth.oauth_token_url.trim(), vars).text;
    let client_id = apilogue_core::resolve_template(auth.oauth_client_id.trim(), vars).text;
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
    let (status, body) = post_oauth_form(&request, network)?;
    apilogue_core::parse_oauth_token_response(status, &body, now_ms)
}

fn post_oauth_form(
    request: &apilogue_core::OAuthTokenRequest,
    network: &CliNetwork,
) -> Result<(u16, String), String> {
    let mut spec = RequestSpec::new(Method::Post, request.url.clone());
    spec.headers = vec![
        KeyValue::new("Accept", "application/json"),
        KeyValue::new("Content-Type", "application/x-www-form-urlencoded"),
    ];
    spec.body = Some(Body::Raw {
        content_type: "application/x-www-form-urlencoded".into(),
        content: request.body.clone(),
    });
    spec.timeout_ms = Some(15_000);
    spec.follow_redirects = true;
    spec.verify_tls = network.settings.verify_tls;
    spec.proxy = network.effective_proxy("");
    spec.proxy_bypass = network.bypass.clone();
    spec.allow_dangerous_protocols = network.settings.allow_dangerous_protocols;
    let (mut prepared, _) = apilogue_core::prepare(&spec, &BTreeMap::new())
        .map_err(|err| format!("构造 Token 请求失败：{err}"))?;
    network.apply_to_prepared(&mut prepared);
    let response = apilogue_http::send(&prepared)
        .map_err(|err| format!("请求 Token 端点失败：{err}"))?;
    Ok((response.status, response.body_text))
}

/// Refresh an expired / missing OAuth2 access token before applying auth.
fn refresh_oauth_if_needed(
    auth: &mut AuthData,
    vars: &BTreeMap<String, String>,
    network: &CliNetwork,
    cache: &mut BTreeMap<String, apilogue_core::OAuthTokenData>,
) -> Result<(), String> {
    if !matches!(auth.kind.as_str(), "oauth2" | "oauth_2" | "oauth") {
        return Ok(());
    }
    let now_ms = now_unix_ms();
    let key = oauth_cache_key(auth, vars);
    if let Some(cached) = cache.get(&key) {
        apply_oauth_token(auth, cached);
    }
    if !apilogue_core::oauth_token_needs_refresh(
        &auth.oauth_access_token,
        auth.oauth_expires_at_ms,
        now_ms,
    ) {
        return Ok(());
    }
    let used_refresh = !auth.oauth_refresh_token.trim().is_empty();
    let token = fetch_oauth_token(auth, vars, network, now_ms).map_err(|err| {
        if used_refresh {
            format!(
                "OAuth2 Token 刷新失败：{err}。刷新令牌可能已过期或被撤销，请重新授权（授权码 / 设备码流程）或更新配置"
            )
        } else {
            format!("OAuth2 Token 获取失败：{err}")
        }
    })?;
    apply_oauth_token(auth, &token);
    cache.insert(key, token);
    Ok(())
}

fn cli_script_options(
    cookies: &[apilogue_core::Cookie],
    send_request_timeout_ms: u64,
) -> ScriptOptions {
    ScriptOptions {
        cookie_jar: Some(cookies.to_vec()),
        send_request_timeout_ms: send_request_timeout_ms.max(50),
        memory_limit_bytes: 0,
    }
}

/// Append matching jar cookies to prepared request headers. A manual `Cookie`
/// header wins for duplicate names; unmatched jar cookies are appended in
/// path/creation order.
fn apply_jar_to_prepared_headers(
    headers: &mut Vec<(String, String)>,
    jar: &[apilogue_core::Cookie],
    url: &str,
    now: i64,
) {
    let applicable = apilogue_core::cookies_for_url(jar, url, now);
    if applicable.is_empty() {
        return;
    }
    let mut existing_names: Vec<String> = Vec::new();
    for (_, value) in headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
    {
        for part in value.split(';') {
            let Some((name, _)) = part.split_once('=') else {
                continue;
            };
            let name = name.trim();
            if !name.is_empty() && !existing_names.iter().any(|n| n == name) {
                existing_names.push(name.to_string());
            }
        }
    }
    let extras: Vec<String> = applicable
        .iter()
        .filter(|cookie| !existing_names.iter().any(|name| name == &cookie.name))
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect();
    if extras.is_empty() {
        return;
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
}

fn absorb_response_cookies(
    jar: &mut Vec<apilogue_core::Cookie>,
    data: &apilogue_http::HttpResponseData,
) {
    let now = now_unix();
    for record in &data.set_cookies {
        if let Some(cookie) = apilogue_core::parse_set_cookie(&record.value, &record.url, now) {
            let _ = apilogue_core::store_cookie(jar, cookie, now);
        }
    }
    let _ = apilogue_core::prune_expired_cookies(jar, now);
    jar.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    if jar.len() > MAX_JAR_COOKIES {
        let excess = jar.len() - MAX_JAR_COOKIES;
        jar.drain(0..excess);
    }
}

struct AttemptOutcome {
    result: RequestResult,
    next_request: Option<NextRequestDirective>,
}

/// 执行一次请求尝试（Pre-request 脚本 → 发送 HTTP → Tests 脚本）。
#[allow(clippy::too_many_arguments)]
fn run_attempt(
    request: &RequestData,
    collection: &CollectionData,
    scripts: &InheritedScripts,
    iteration: usize,
    attempt: u32,
    iteration_data: &BTreeMap<String, String>,
    store: &mut VarStore,
    cookies: &mut Vec<apilogue_core::Cookie>,
    network: &CliNetwork,
    oauth_tokens: &mut BTreeMap<String, apilogue_core::OAuthTokenData>,
    script_timeout_ms: u64,
) -> AttemptOutcome {
    let started = Instant::now();
    let method_upper = request.method.trim().to_ascii_uppercase();
    let method_label = if method_upper.is_empty() {
        "GET".to_string()
    } else {
        method_upper
    };
    let method = Method::from_name(&request.method).unwrap_or(Method::Get);

    let mut next_request: Option<NextRequestDirective> = None;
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
        let script_options = cli_script_options(cookies, request.timeout_ms);
        let outcome = run_script_with_options(
            &scripts.pre,
            ScriptPhase::PreRequest,
            &pre_request,
            None,
            &script_vars,
            script_timeout_ms,
            &script_options,
        );
        store.apply_mutations(&outcome.mutations);
        if let Some(updated) = outcome.cookie_jar {
            *cookies = updated;
        }
        next_request = outcome.next_request.clone();
        if let Some(error) = outcome.error {
            return AttemptOutcome {
                result: RequestResult {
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
                    skipped: false,
                },
                next_request,
            };
        }
        if outcome.skip_request {
            return AttemptOutcome {
                result: RequestResult {
                    iteration,
                    attempt,
                    request: request.name.clone(),
                    method: method_label,
                    url: request.url.clone(),
                    status: None,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    error: None,
                    assertions: Vec::new(),
                    skipped: true,
                },
                next_request,
            };
        }
    }

    // 2. 构造请求（使用 Pre-request 应用变更后的变量表）。
    let vars = store.effective(iteration_data);
    let mut auth = effective_auth(collection, request).clone();
    if let Err(error) = refresh_oauth_if_needed(&mut auth, &vars, network, oauth_tokens) {
        return AttemptOutcome {
            result: RequestResult {
                iteration,
                attempt,
                request: request.name.clone(),
                method: method_label,
                url: request.url.clone(),
                status: None,
                elapsed_ms: started.elapsed().as_millis() as u64,
                error: Some(error),
                assertions: Vec::new(),
                skipped: false,
            },
            next_request,
        };
    }
    let mut spec = RequestSpec::new(method, request.url.clone());
    spec.headers = parse_headers_text(&request.headers_text);
    spec.body = runner_body_from_request(request, &vars);
    spec.timeout_ms = Some(request.timeout_ms.max(1));
    spec.follow_redirects = request.follow_redirects;
    spec.max_redirects = request.max_redirects.clamp(1, 50) as usize;
    spec.verify_tls = request.verify_tls && network.settings.verify_tls;
    spec.proxy = network.effective_proxy(&request.proxy);
    spec.proxy_bypass = network.bypass.clone();
    spec.allow_dangerous_protocols = network.settings.allow_dangerous_protocols;
    spec.http_version = request.http_version.clone();
    spec.url = substitute_path_vars(&request.url, &request.path_vars, &vars);
    apply_auth(&mut spec, &auth, &vars);

    let mut prepared = match apilogue_core::prepare(&spec, &vars) {
        Ok((prepared, _warnings)) => prepared,
        Err(error) => {
            return AttemptOutcome {
                result: RequestResult {
                    iteration,
                    attempt,
                    request: request.name.clone(),
                    method: method_label,
                    url: spec.url.clone(),
                    status: None,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    error: Some(error.to_string()),
                    assertions: Vec::new(),
                    skipped: false,
                },
                next_request,
            };
        }
    };
    network.apply_to_prepared(&mut prepared);
    apply_jar_to_prepared_headers(
        &mut prepared.headers,
        cookies,
        &prepared.url,
        now_unix(),
    );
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
            return AttemptOutcome {
                result: RequestResult {
                    iteration,
                    attempt,
                    request: request.name.clone(),
                    method: prepared.method.as_str().to_string(),
                    url: resolved_url,
                    status: None,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    error: Some(error.to_string()),
                    assertions: Vec::new(),
                    skipped: false,
                },
                next_request,
            };
        }
    };
    absorb_response_cookies(cookies, &data);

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
        let script_options = cli_script_options(cookies, request.timeout_ms);
        let outcome = run_script_with_options(
            &scripts.test,
            ScriptPhase::Tests,
            &test_request,
            Some(&script_response),
            &script_vars,
            script_timeout_ms,
            &script_options,
        );
        store.apply_mutations(&outcome.mutations);
        if let Some(updated) = outcome.cookie_jar {
            *cookies = updated;
        }
        if outcome.next_request.is_some() {
            next_request = outcome.next_request.clone();
        }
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

    AttemptOutcome {
        result: RequestResult {
            iteration,
            attempt,
            request: request.name.clone(),
            method: prepared.method.as_str().to_string(),
            url: resolved_url,
            status: Some(data.status),
            elapsed_ms: data.elapsed_ms as u64,
            error,
            assertions,
            skipped: false,
        },
        next_request,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepared(url: &str) -> apilogue_core::PreparedRequest {
        let spec = RequestSpec::new(Method::Get, url);
        apilogue_core::prepare(&spec, &BTreeMap::new())
            .expect("prepare")
            .0
    }

    #[test]
    fn cli_network_builds_proxy_and_applies_tls_and_pac() {
        let settings = NetworkSettingsData {
            proxy_mode: "custom".into(),
            proxy_host: "127.0.0.1".into(),
            proxy_port: "7890".into(),
            proxy_username: "user name".into(),
            proxy_password: "p@ss".into(),
            proxy_bypass: " .internal ".into(),
            verify_tls: false,
            ca_cert_path: " ca.pem ".into(),
            client_cert_path: " client.pem ".into(),
            client_cert_password: "secret".into(),
            ..Default::default()
        };
        assert_eq!(
            build_global_proxy_url(&settings, CliLang::ZhCn)
                .unwrap()
                .as_deref(),
            Some("http://user%20name:p%40ss@127.0.0.1:7890")
        );
        let mut invalid = settings.clone();
        invalid.proxy_port = "99999".into();
        assert!(build_global_proxy_url(&invalid, CliLang::ZhCn).is_err());
        invalid.proxy_port = "7890".into();
        invalid.proxy_host = "http://host".into();
        assert!(build_global_proxy_url(&invalid, CliLang::ZhCn).is_err());
        assert!(
            build_global_proxy_url(&invalid, CliLang::EnUs)
                .unwrap_err()
                .contains("Invalid global proxy host")
        );

        let script = r#"
            function FindProxyForURL(url, host) {
              if (host === "proxied.test") return "PROXY 127.0.0.1:7890";
              return "DIRECT";
            }
        "#;
        let network = CliNetwork {
            settings: settings.clone(),
            global_proxy: None,
            bypass: Some(".internal".into()),
            pac_script: Some(script.to_string()),
            lang: CliLang::ZhCn,
        };
        let mut proxied = prepared("http://proxied.test/a");
        proxied.proxy_bypass = network.bypass.clone();
        network.apply_to_prepared(&mut proxied);
        assert_eq!(proxied.proxy.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(proxied.ca_cert_path.as_deref(), Some("ca.pem"));
        assert_eq!(proxied.client_cert_path.as_deref(), Some("client.pem"));
        assert_eq!(proxied.client_cert_password.as_deref(), Some("secret"));
        assert_eq!(proxied.proxy_bypass.as_deref(), Some(".internal"));

        let mut direct = prepared("http://direct.test/a");
        direct.proxy_bypass = network.bypass.clone();
        network.apply_to_prepared(&mut direct);
        assert_eq!(direct.proxy.as_deref(), None);
        assert_eq!(direct.proxy_bypass.as_deref(), Some(".internal,*"));

        let no_cert = CliNetwork {
            settings: NetworkSettingsData {
                client_cert_path: String::new(),
                ..settings
            },
            global_proxy: None,
            bypass: None,
            pac_script: None,
            lang: CliLang::ZhCn,
        };
        let mut plain = prepared("http://plain.test/a");
        no_cert.apply_to_prepared(&mut plain);
        assert_eq!(plain.client_cert_path.as_deref(), None);
        assert_eq!(plain.client_cert_password.as_deref(), None);
        assert_eq!(plain.ca_cert_path.as_deref(), Some("ca.pem"));
    }
}
