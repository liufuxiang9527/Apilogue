//! 本地 Mock Server 核心（MOCK-02 / MOCK-03 / MOCK-07 / MOCK-08 服务端部分）。
//!
//! 仅监听 `127.0.0.1`，使用最小 HTTP/1.1 解析：每个连接处理一个请求后以
//! `Connection: close` 关闭。支持路由匹配（`:param` 单段捕获、末尾 `*` 通配）、
//! 模板渲染（`{{变量}}` 与 `{{$guid}}` 等动态变量）、延迟响应、CORS 预检、
//! 请求日志与可选 HTTPS（PKCS#12）。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 单条 Mock 路由配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockRoute {
    pub id: String,
    pub name: String,
    /// 如 `GET` / `POST`；空串或 `*` 匹配任意方法。
    pub method: String,
    /// 如 `/v1/users/:id`；支持 `:param` 单段捕获、末尾 `*` 通配剩余路径；空串等价 `/`。
    pub path: String,
    /// 响应状态码；小于 100 时按 200 处理。
    pub status: u16,
    /// 响应头（值支持 `{{变量}}` / 动态变量模板）。
    pub headers: Vec<(String, String)>,
    /// 响应体模板（支持 `{{变量}}` 与 `{{$guid}}` 等动态变量）。
    pub body: String,
    pub delay_ms: u64,
    /// 模板基础变量。
    pub variables: BTreeMap<String, String>,
}

/// HTTPS 服务器身份配置。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MockTlsConfig {
    /// PKCS#12 服务器身份文件路径。
    pub p12_path: String,
    pub password: String,
}

/// Mock Server 启动配置。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockServerConfig {
    /// 0 表示系统分配端口。
    pub port: u16,
    /// 端口占用时自动尝试后续端口（最多 +20）。
    pub auto_port: bool,
    pub cors_enabled: bool,
    pub routes: Vec<MockRoute>,
    pub tls: Option<MockTlsConfig>,
}

/// 单条请求日志。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MockRequestLog {
    pub id: u64,
    pub timestamp_ms: u64,
    pub method: String,
    pub path: String,
    pub status: u16,
    pub elapsed_ms: u64,
    pub matched: bool,
    pub route_name: String,
    pub note: String,
}

const LOOPBACK: &str = "127.0.0.1";
/// 日志最多保留条数。
const MAX_LOGS: usize = 200;
/// 请求头最大字节数。
const MAX_HEADER_BYTES: usize = 64 * 1024;
/// 请求体丢弃上限（2 MiB）。
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// 读写超时。
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// 运行中的 Mock Server 句柄；`Drop` 时自动关闭。
pub struct MockServer {
    addr: SocketAddr,
    tls: bool,
    shutdown: Arc<AtomicBool>,
    logs: Arc<Mutex<Vec<MockRequestLog>>>,
    next_id: Arc<AtomicU64>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl MockServer {
    /// 启动本地 Mock Server（仅监听 `127.0.0.1`）。
    pub fn start(config: MockServerConfig) -> Result<MockServer, String> {
        // HTTPS：先加载身份文件，失败立即返回中文错误。
        let acceptor = match &config.tls {
            Some(cfg) => Some(build_tls_acceptor(cfg)?),
            None => None,
        };

        let listener = bind_listener(config.port, config.auto_port)?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("读取 Mock Server 监听地址失败：{e}"))?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let logs: Arc<Mutex<Vec<MockRequestLog>>> = Arc::new(Mutex::new(Vec::new()));
        let next_id = Arc::new(AtomicU64::new(1));

        let ctx = WorkerContext {
            routes: Arc::new(config.routes),
            cors_enabled: config.cors_enabled,
            logs: Arc::clone(&logs),
            next_id: Arc::clone(&next_id),
            shutdown: Arc::clone(&shutdown),
            acceptor,
        };

        let handle = thread::Builder::new()
            .name("apilogue-mock-server".to_string())
            .spawn(move || accept_loop(listener, ctx))
            .map_err(|e| format!("无法启动 Mock Server 后台线程：{e}"))?;

        Ok(MockServer {
            addr,
            tls: config.tls.is_some(),
            shutdown,
            logs,
            next_id,
            thread: Mutex::new(Some(handle)),
        })
    }

    /// 实际监听地址。
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// 服务基础地址：`http://127.0.0.1:端口` 或 `https://127.0.0.1:端口`。
    pub fn base_url(&self) -> String {
        let scheme = if self.tls { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.addr.ip(), self.addr.port())
    }

    /// 关闭服务（幂等）：置停止标志、连接自身唤醒 accept、等待后台线程退出。
    pub fn shutdown(&self) {
        // 标记停止并唤醒阻塞在 accept 上的后台线程。
        self.shutdown.store(true, Ordering::SeqCst);
        let thread = match self.thread.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        let Some(handle) = thread else {
            // 已关闭或正在由其他调用者关闭。
            return;
        };
        // 向自身地址发起一次连接唤醒阻塞在 accept 上的后台线程。
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
        let _ = handle.join();
    }

    /// 请求日志，最新在前，最多 200 条。
    pub fn logs(&self) -> Vec<MockRequestLog> {
        match self.logs.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// 清空日志（id 继续递增，不重置）。
    pub fn clear_logs(&self) {
        match self.logs.lock() {
            Ok(mut guard) => guard.clear(),
            Err(poisoned) => poisoned.into_inner().clear(),
        }
        // id 计数保持不变，避免清空后与旧日志重复。
        let _ = &self.next_id;
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// 加载 PKCS#12 并把 `TlsAcceptor` 包进 `Arc`（可跨连接共享）。
fn build_tls_acceptor(cfg: &MockTlsConfig) -> Result<Arc<native_tls::TlsAcceptor>, String> {
    let path = cfg.p12_path.trim();
    if path.is_empty() {
        return Err("未配置 Mock HTTPS 身份文件（.p12）路径".to_string());
    }
    let bytes = std::fs::read(path)
        .map_err(|e| format!("读取 Mock HTTPS 身份文件失败（{path}）：{e}"))?;
    if bytes.is_empty() {
        return Err(format!("Mock HTTPS 身份文件为空（.p12）：{path}"));
    }
    let identity = native_tls::Identity::from_pkcs12(&bytes, &cfg.password)
        .map_err(|e| format!("Mock HTTPS 身份文件加载失败（.p12）：{e}"))?;
    let acceptor = native_tls::TlsAcceptor::new(identity)
        .map_err(|e| format!("初始化 Mock HTTPS 服务失败：{e}"))?;
    Ok(Arc::new(acceptor))
}

/// 绑定 `127.0.0.1`：`port=0` 由系统分配；端口占用且 `auto_port` 时尝试后续端口（最多 +20）。
fn bind_listener(port: u16, auto_port: bool) -> Result<TcpListener, String> {
    if port == 0 {
        return TcpListener::bind((LOOPBACK, 0))
            .map_err(|e| format!("无法绑定 {LOOPBACK}:0：{e}"));
    }
    let max_offset: u16 = if auto_port { 20 } else { 0 };
    let mut last_error: Option<std::io::Error> = None;
    let mut tried_end = port;
    for offset in 0..=max_offset {
        let candidate = match port.checked_add(offset) {
            Some(p) => p,
            None => break,
        };
        tried_end = candidate;
        match TcpListener::bind((LOOPBACK, candidate)) {
            Ok(listener) => return Ok(listener),
            Err(error) => {
                // 端口被占用才尝试后续端口；其他错误（如权限）直接返回。
                if error.kind() != std::io::ErrorKind::AddrInUse {
                    return Err(format!("无法绑定 {LOOPBACK}:{candidate}：{error}"));
                }
                last_error = Some(error);
            }
        }
    }
    let detail = match last_error {
        Some(e) => e.to_string(),
        None => "端口已被占用".to_string(),
    };
    if auto_port && tried_end > port {
        Err(format!(
            "无法绑定 {LOOPBACK}:{port}–{tried_end}：端口均已被占用（{detail}）"
        ))
    } else {
        Err(format!("无法绑定 {LOOPBACK}:{port}：端口已被占用（{detail}）"))
    }
}

struct WorkerContext {
    routes: Arc<Vec<MockRoute>>,
    cors_enabled: bool,
    logs: Arc<Mutex<Vec<MockRequestLog>>>,
    next_id: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
    acceptor: Option<Arc<native_tls::TlsAcceptor>>,
}

fn accept_loop(listener: TcpListener, ctx: WorkerContext) {
    loop {
        match listener.accept() {
            Ok((stream, _peer)) => {
                if ctx.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                handle_connection_real(stream, &ctx);
            }
            Err(_) => {
                if ctx.shutdown.load(Ordering::SeqCst) {
                    break;
                }
                // 避免极端情况下空转占满 CPU。
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

struct ParsedRequest {
    method: String,
    target: String,
}

/// 在缓冲区中查找头部结束位置，返回 `(header_end_including_sep, body_start)`。
fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(pos) = find_subslice(buf, b"\r\n\r\n") {
        return Some((pos + 4, pos + 4));
    }
    if let Some(pos) = find_subslice(buf, b"\n\n") {
        return Some((pos + 2, pos + 2));
    }
    None
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// 从流中读取一个完整请求（头部 + 按 Content-Length 丢弃有限请求体）。
fn read_request<S: Read>(stream: &mut S) -> Option<ParsedRequest> {
    let mut buf: Vec<u8> = Vec::with_capacity(1024);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        if let Some(found) = find_header_end(&buf) {
            break found;
        }
        if buf.len() >= MAX_HEADER_BYTES {
            return None;
        }
        match stream.read(&mut tmp) {
            Ok(0) => {
                // 连接在头部完成前关闭。
                return None;
            }
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => return None,
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end.0]).into_owned();
    let mut lines = head
        .split('\n')
        .map(|line| line.trim_end_matches('\r').trim())
        .filter(|line| !line.is_empty());
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_ascii_uppercase();
    let target = parts.next()?.to_string();

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_string(), value.trim().to_string()));
        }
    }
    let content_length = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let body_start = header_end.1;
    let leftover = buf[body_start..].to_vec();

    // 按 Content-Length 读取并丢弃请求体，上限 2 MiB，避免阻塞与内存滥用。
    let to_discard = content_length.min(MAX_BODY_BYTES);
    let mut remaining = to_discard.saturating_sub(leftover.len());
    while remaining > 0 {
        let want = remaining.min(tmp.len());
        match stream.read(&mut tmp[..want]) {
            Ok(0) => break,
            Ok(n) => remaining -= n,
            Err(_) => break,
        }
    }

    Some(ParsedRequest { method, target })
}

fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hi = hex_value(bytes[i + 1]);
                let lo = hex_value(bytes[i + 2]);
                if let (Some(hi), Some(lo)) = (hi, lo) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// 把 target 拆为 `(path, query)`：去掉 fragment 与 query，path 为空时按 `/`。
fn split_target(target: &str) -> (&str, &str) {
    let without_fragment = target.split('#').next().unwrap_or(target);
    // 容错绝对形式 `http://host/path`。
    let normalized = if let Some(rest) = without_fragment
        .strip_prefix("http://")
        .or_else(|| without_fragment.strip_prefix("https://"))
    {
        match rest.find('/') {
            Some(idx) => &rest[idx..],
            None => "/",
        }
    } else {
        without_fragment
    };
    match normalized.split_once('?') {
        Some((path, query)) => (if path.is_empty() { "/" } else { path }, query),
        None => (if normalized.is_empty() { "/" } else { normalized }, ""),
    }
}

/// 解析 query 参数（percent 解码，`+` 视为空格），后者覆盖前者。
fn parse_query_params(query: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode(raw_key, true);
        if key.is_empty() {
            continue;
        }
        out.push((key, percent_decode(raw_value, true)));
    }
    out
}

/// 将路径拆为解码后的非空分段（末尾斜杠宽松）。
fn path_segments(path: &str, plus_as_space: bool) -> Vec<String> {
    path.split('/')
        .filter(|seg| !seg.is_empty())
        .map(|seg| percent_decode(seg, plus_as_space))
        .collect()
}

fn method_matches(route_method: &str, request_method: &str) -> bool {
    let route_method = route_method.trim();
    if route_method.is_empty() || route_method == "*" {
        return true;
    }
    if route_method.eq_ignore_ascii_case(request_method) {
        return true;
    }
    // HEAD 可命中 GET 路由（仅不输出响应体，保留 Content-Length）。
    request_method.eq_ignore_ascii_case("HEAD") && route_method.eq_ignore_ascii_case("GET")
}

/// 路径模式匹配：返回捕获的 `:param` 列表；不匹配返回 `None`。
fn match_path(pattern: &str, segments: &[String]) -> Option<Vec<(String, String)>> {
    let normalized = if pattern.trim().is_empty() {
        "/"
    } else {
        pattern.trim()
    };
    let raw_segments: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    let has_wildcard = raw_segments.last().map(|s| *s == "*").unwrap_or(false);
    let fixed_len = if has_wildcard {
        raw_segments.len() - 1
    } else {
        raw_segments.len()
    };
    if has_wildcard {
        if segments.len() < fixed_len {
            return None;
        }
    } else if segments.len() != fixed_len {
        return None;
    }

    let mut captures = Vec::new();
    for (index, raw_pat) in raw_segments.iter().take(fixed_len).enumerate() {
        let pat = percent_decode(raw_pat, false);
        let seg = &segments[index];
        if let Some(name) = pat.strip_prefix(':') {
            if name.is_empty() || seg.is_empty() {
                return None;
            }
            captures.push((name.to_string(), seg.clone()));
        } else if pat != *seg {
            return None;
        }
    }
    Some(captures)
}

/// 命中路由的渲染结果。
struct MatchedResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    route_name: String,
    delay_ms: u64,
}

/// 为未匹配请求生成 404 JSON 响应。
fn not_found_response(method: &str, path: &str) -> MatchedResponse {
    let body = format!(
        "{{\"error\":\"no mock route\",\"method\":{},\"path\":{}}}",
        json_escape(method),
        json_escape(path)
    );
    MatchedResponse {
        status: 404,
        headers: Vec::new(),
        body: body.into_bytes(),
        route_name: String::new(),
        delay_ms: 0,
    }
}

/// 为 OPTIONS 预检生成 204 响应。
fn preflight_response() -> MatchedResponse {
    MatchedResponse {
        status: 204,
        headers: vec![
            (
                "Access-Control-Allow-Origin".to_string(),
                "*".to_string(),
            ),
            (
                "Access-Control-Allow-Methods".to_string(),
                "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS".to_string(),
            ),
            (
                "Access-Control-Allow-Headers".to_string(),
                "*".to_string(),
            ),
            ("Access-Control-Max-Age".to_string(), "600".to_string()),
        ],
        body: Vec::new(),
        route_name: String::new(),
        delay_ms: 0,
    }
}

fn render_route(route: &MockRoute, path_params: &[(String, String)], query: &[(String, String)]) -> MatchedResponse {
    // 变量优先级：基础变量 < 路径参数 < query 参数。
    let mut vars = route.variables.clone();
    for (name, value) in path_params {
        vars.insert(name.clone(), value.clone());
    }
    for (name, value) in query {
        vars.insert(name.clone(), value.clone());
    }

    let body_text = apilogue_core::resolve_template(&route.body, &vars).text;
    let headers = route
        .headers
        .iter()
        .map(|(name, value)| {
            (
                name.clone(),
                apilogue_core::resolve_template(value, &vars).text,
            )
        })
        .collect::<Vec<_>>();
    let status = if route.status < 100 { 200 } else { route.status };

    MatchedResponse {
        status,
        headers,
        body: body_text.into_bytes(),
        route_name: route.name.clone(),
        delay_ms: route.delay_ms,
    }
}

fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "OK",
    }
}

/// 把响应序列化为 HTTP/1.1 报文并写回客户端；同时记录日志并返回日志条目。
fn write_response<S: Write>(
    stream: &mut S,
    request: &ParsedRequest,
    path: &str,
    mut response: MatchedResponse,
    cors_enabled: bool,
    matched: bool,
    note: &str,
) -> Option<MockRequestLog> {
    // 延迟在连接线程内阻塞睡眠，不阻塞 accept。
    if response.delay_ms > 0 && matched {
        thread::sleep(Duration::from_millis(response.delay_ms));
    }

    let is_head = request.method.eq_ignore_ascii_case("HEAD");
    let suppress_body = is_head || response.status == 204 || response.status == 304;
    let content_length = response.body.len();

    let mut headers: Vec<(String, String)> = Vec::new();
    let has_header = |headers: &[(String, String)], name: &str| {
        headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name))
    };

    // 过滤路由自带的 Content-Length / Connection，由服务端统一补充。
    for (name, value) in response.headers.drain(..) {
        if name.eq_ignore_ascii_case("content-length")
            || name.eq_ignore_ascii_case("connection")
        {
            continue;
        }
        headers.push((name, value));
    }

    // 预检响应与 204/304 不补默认 Content-Type。
    let needs_content_type = response.status != 204 && response.status != 304;
    if needs_content_type && !has_header(&headers, "content-type") {
        headers.push((
            "Content-Type".to_string(),
            "application/json; charset=utf-8".to_string(),
        ));
    }
    if cors_enabled && !has_header(&headers, "access-control-allow-origin") {
        headers.push(("Access-Control-Allow-Origin".to_string(), "*".to_string()));
    }
    headers.push(("Content-Length".to_string(), content_length.to_string()));
    headers.push(("Connection".to_string(), "close".to_string()));

    let mut head = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        status_reason(response.status)
    );
    for (name, value) in &headers {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");

    let mut wire = head.into_bytes();
    if !suppress_body {
        wire.extend_from_slice(&response.body);
    }
    let _ = stream.write_all(&wire);
    let _ = stream.flush();

    Some(MockRequestLog {
        id: 0, // 由调用方填充真实递增 id
        timestamp_ms: now_unix_ms(),
        method: request.method.clone(),
        path: path.to_string(),
        status: response.status,
        elapsed_ms: 0,
        matched,
        route_name: response.route_name,
        note: note.to_string(),
    })
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn handle_stream<S: Read + Write>(mut stream: S, ctx: &WorkerContext) {
    let started = Instant::now();
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    let (path_only, query_str) = split_target(&request.target);
    let request_path = path_only.to_string();
    let segments = path_segments(path_only, false);
    let query_params = parse_query_params(query_str);

    // 1. 先尝试显式路由（含显式 OPTIONS 路由）。
    let mut matched_route: Option<(&MockRoute, Vec<(String, String)>)> = None;
    for route in ctx.routes.iter() {
        if !method_matches(&route.method, &request.method) {
            continue;
        }
        if let Some(captures) = match_path(&route.path, &segments) {
            matched_route = Some((route, captures));
            break;
        }
    }

    let (response, matched, note) = if let Some((route, captures)) = matched_route {
        (
            render_route(route, &captures, &query_params),
            true,
            "命中路由",
        )
    } else if ctx.cors_enabled && request.method.eq_ignore_ascii_case("OPTIONS") {
        (preflight_response(), false, "OPTIONS 预检")
    } else {
        (not_found_response(&request.method, &request_path), false, "未匹配路由")
    };

    let log = write_response(
        &mut stream,
        &request,
        &request.target,
        response,
        ctx.cors_enabled,
        matched,
        note,
    );
    if let Some(mut entry) = log {
        entry.id = ctx.next_id.fetch_add(1, Ordering::SeqCst);
        entry.elapsed_ms = started.elapsed().as_millis() as u64;
        if let Ok(mut guard) = ctx.logs.lock() {
            guard.insert(0, entry);
            guard.truncate(MAX_LOGS);
        }
    }
}

fn handle_connection_real(stream: TcpStream, ctx: &WorkerContext) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_nodelay(true);

    match &ctx.acceptor {
        Some(acceptor) => match acceptor.accept(stream) {
            Ok(tls_stream) => handle_stream(tls_stream, ctx),
            Err(error) => {
                // 握手失败忽略，避免服务线程退出。
                eprintln!("Mock HTTPS 握手失败：{error}");
            }
        },
        None => handle_stream(stream, ctx),
    }
}
