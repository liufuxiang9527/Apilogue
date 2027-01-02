//! HTTP transport for Apilogue: execute a prepared request and return a decoded response.
//!
//! Uses `reqwest` blocking client internally so it can run on GPUI's background
//! executor without needing a Tokio reactor on the UI thread.

use apilogue_core::{PreparedRequest, StreamBody, StreamPart};
use base64::Engine as _;
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use std::fmt;

mod http3;
use std::fs::File;
use std::io::{self, Cursor, Read};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Upper bound for the decompressed response body kept in memory (RES-11 /
/// RES-18). Prevents gzip/deflate/brotli/zstd bombs and unbounded downloads from
/// exhausting memory; bodies are streamed only up to this many bytes.
pub const MAX_RESPONSE_BYTES: usize = 20 * 1024 * 1024;

/// One hop of a followed redirect chain (RES-14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedirectHop {
    pub status: u16,
    pub status_text: String,
    /// Raw `Location` header value returned by this hop.
    pub location: String,
    /// Absolute URL requested for this hop.
    pub url: String,
    /// Resolved absolute target URL for the next hop.
    pub target_url: String,
    pub elapsed_ms: u64,
}

/// RES-13: segmented network timing for the final request. DNS / TCP / TLS
/// phases come from a best-effort connection probe (skipped through explicit
/// proxies); `wait_ms` is the remainder of the real time-to-first-byte after
/// the connect phases, and `download_ms` is the body read time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkTimeline {
    pub dns_ms: Option<u64>,
    pub tcp_ms: Option<u64>,
    pub tls_ms: Option<u64>,
    /// Time from request sent (or connection established when probed) until
    /// response headers arrived, excluding the connect phases above.
    pub wait_ms: u64,
    pub ttfb_ms: u64,
    pub download_ms: u64,
    pub total_ms: u64,
    /// Explains why connect phases were not probed (proxy, failure, redirect).
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct ConnectProbe {
    dns_ms: Option<u64>,
    tcp_ms: Option<u64>,
    tls_ms: Option<u64>,
    note: Option<String>,
}

impl ConnectProbe {
    fn skipped(note: &str) -> Self {
        Self {
            note: Some(note.to_string()),
            ..Self::default()
        }
    }

    fn into_timeline(
        self,
        ttfb_ms: u64,
        download_ms: u64,
        total_ms: u64,
        had_redirects: bool,
    ) -> NetworkTimeline {
        let connect = self.dns_ms.unwrap_or(0)
            + self.tcp_ms.unwrap_or(0)
            + self.tls_ms.unwrap_or(0);
        let mut note = self.note;
        if had_redirects {
            let extra = "已跟随重定向：网络分段为初始 URL 的探测结果";
            note = Some(match note {
                Some(existing) => format!("{existing}；{extra}"),
                None => extra.to_string(),
            });
        }
        NetworkTimeline {
            dns_ms: self.dns_ms,
            tcp_ms: self.tcp_ms,
            tls_ms: self.tls_ms,
            wait_ms: ttfb_ms.saturating_sub(connect),
            ttfb_ms,
            download_ms,
            total_ms,
            note,
        }
    }
}

fn elapsed_ms_u64(duration: Duration) -> u64 {
    duration.as_millis() as u64
}

fn pem_certificate_blocks(pem: &str) -> Vec<String> {
    let start_marker = "-----BEGIN CERTIFICATE-----";
    let end_marker = "-----END CERTIFICATE-----";
    let mut blocks = Vec::new();
    let mut rest = pem;
    while let Some(start) = rest.find(start_marker) {
        let after = &rest[start..];
        let Some(end_rel) = after.find(end_marker) else {
            break;
        };
        blocks.push(after[..end_rel + end_marker.len()].to_string());
        rest = &after[end_rel + end_marker.len()..];
    }
    blocks
}

/// Best-effort DNS / TCP / TLS timing probe for RES-13. Never fails the
/// request: errors are recorded in `note` and the remaining phases stay empty.
fn probe_connection(
    url: &str,
    timeout: Duration,
    verify_tls: bool,
    ca_cert_path: Option<&str>,
) -> ConnectProbe {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return ConnectProbe::skipped("URL 无法解析，未探测网络分段");
    };
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return ConnectProbe::skipped("仅 http / https 支持网络时间线探测");
    }
    let Some(host) = parsed.host_str() else {
        return ConnectProbe::skipped("URL 缺少主机名，未探测网络分段");
    };
    let default_port = if scheme == "https" { 443 } else { 80 };
    let port = parsed.port_or_known_default().unwrap_or(default_port);
    let budget = timeout.min(Duration::from_secs(3));
    let deadline = Instant::now() + budget;

    let dns_start = Instant::now();
    let addrs: Vec<SocketAddr> = if let Ok(ip) = host.parse::<IpAddr>() {
        vec![SocketAddr::new(ip, port)]
    } else {
        match (host, port).to_socket_addrs() {
            Ok(iter) => iter.collect(),
            Err(err) => {
                return ConnectProbe {
                    dns_ms: Some(elapsed_ms_u64(dns_start.elapsed())),
                    note: Some(format!("DNS 解析探测失败：{err}")),
                    ..ConnectProbe::default()
                };
            }
        }
    };
    let dns_ms = elapsed_ms_u64(dns_start.elapsed());
    let Some(addr) = addrs.into_iter().next() else {
        return ConnectProbe {
            dns_ms: Some(dns_ms),
            note: Some("DNS 解析未返回地址".to_string()),
            ..ConnectProbe::default()
        };
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return ConnectProbe {
            dns_ms: Some(dns_ms),
            note: Some("探测预算已用完，未完成 TCP / TLS".to_string()),
            ..ConnectProbe::default()
        };
    }
    let tcp_start = Instant::now();
    let stream = match TcpStream::connect_timeout(&addr, remaining) {
        Ok(stream) => stream,
        Err(err) => {
            return ConnectProbe {
                dns_ms: Some(dns_ms),
                note: Some(format!("TCP 连接探测失败：{err}")),
                ..ConnectProbe::default()
            };
        }
    };
    let tcp_ms = elapsed_ms_u64(tcp_start.elapsed());
    if scheme != "https" {
        return ConnectProbe {
            dns_ms: Some(dns_ms),
            tcp_ms: Some(tcp_ms),
            tls_ms: None,
            note: None,
        };
    }

    let mut builder = native_tls::TlsConnector::builder();
    if !verify_tls {
        builder.danger_accept_invalid_certs(true);
    }
    let mut tls_note: Option<String> = None;
    if let Some(path) = ca_cert_path.map(str::trim).filter(|p| !p.is_empty()) {
        match std::fs::read_to_string(path) {
            Ok(pem) => {
                for block in pem_certificate_blocks(&pem) {
                    if let Ok(cert) = native_tls::Certificate::from_pem(block.as_bytes()) {
                        builder.add_root_certificate(cert);
                    }
                }
            }
            Err(err) => {
                tls_note = Some(format!("无法读取自定义 CA 用于 TLS 探测：{err}"));
            }
        }
    }
    let connector = match builder.build() {
        Ok(connector) => connector,
        Err(err) => {
            return ConnectProbe {
                dns_ms: Some(dns_ms),
                tcp_ms: Some(tcp_ms),
                tls_ms: None,
                note: Some(match tls_note {
                    Some(existing) => format!("{existing}；无法构建 TLS 探测器：{err}"),
                    None => format!("无法构建 TLS 探测器：{err}"),
                }),
            };
        }
    };
    let tls_start = Instant::now();
    match connector.connect(host, stream) {
        Ok(_) => ConnectProbe {
            dns_ms: Some(dns_ms),
            tcp_ms: Some(tcp_ms),
            tls_ms: Some(elapsed_ms_u64(tls_start.elapsed())),
            note: tls_note,
        },
        Err(err) => {
            let message = match tls_note {
                Some(existing) => format!("{existing}；TLS 握手探测失败：{err}"),
                None => format!("TLS 握手探测失败：{err}"),
            };
            ConnectProbe {
                dns_ms: Some(dns_ms),
                tcp_ms: Some(tcp_ms),
                tls_ms: Some(elapsed_ms_u64(tls_start.elapsed())),
                note: Some(message),
            }
        }
    }
}

/// One `Set-Cookie` header and the URL of the response that set it, captured
/// for both redirect hops and the final response so the local Cookie Jar can
/// store them under the right origin (REQ-15).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetCookieRecord {
    pub url: String,
    pub value: String,
}

#[derive(Clone, Debug)]
pub struct HttpResponseData {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub elapsed_ms: u128,
    /// Size of the (decompressed) body in bytes.
    pub body_bytes_len: usize,
    /// Size of the encoded payload read from the wire before decompression
    /// (RES-18; equals `body_bytes_len` when no Content-Encoding was used).
    pub wire_bytes_len: usize,
    /// Content-Encoding tokens actually decoded, in the order they were
    /// applied by the server (e.g. `["gzip"]`); empty when identity.
    pub encodings: Vec<String>,
    /// Set when decompression failed / is unsupported and the raw payload was
    /// kept as a fallback (RES-18).
    pub encoding_note: Option<String>,
    /// True when charset decoding produced replacement characters (invalid
    /// byte sequences for the selected encoding; RES-18).
    pub decode_error: bool,
    /// Estimated size of the final response status line + headers in bytes.
    pub headers_bytes_len: usize,
    /// Time from sending the final hop until response headers arrived.
    pub ttfb_ms: u64,
    /// Time spent reading the final response body after headers arrived.
    pub download_ms: u64,
    /// RES-13: segmented DNS / TCP / TLS / wait / download timings when the
    /// caller asked for timeline collection via `PreparedRequest.collect_timeline`.
    pub timeline: Option<NetworkTimeline>,
    /// Every redirect hop that was followed (empty when disabled or none).
    pub redirects: Vec<RedirectHop>,
    /// Security warning emitted when a followed redirect targets a local /
    /// private / link-local address or `.local` / `.internal` hostname
    /// (SEC-09). `None` when no such redirect happened.
    pub redirect_security_note: Option<String>,
    /// Every `Set-Cookie` observed on redirect hops and the final response,
    /// tagged with the response URL that produced it (REQ-15).
    pub set_cookies: Vec<SetCookieRecord>,
    pub headers: Vec<(String, String)>,
    pub body_text: String,
    /// Raw (decompressed) response body bytes, kept for binary previews (RES-04).
    pub body_bytes: Vec<u8>,
    /// True when the decompressed body exceeded [`MAX_RESPONSE_BYTES`] and was
    /// truncated to protect memory (RES-11 / RES-18).
    pub body_truncated: bool,
    /// Heuristic binary-content detection based on magic bytes / Content-Type /
    /// control characters (RES-11).
    pub is_binary: bool,
    /// Charset actually used to decode `body_text`, e.g. `UTF-8` or `GBK`.
    pub charset: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    RequestBuild(String),
    InvalidHeader { name: String, reason: String },
    Timeout(String),
    Connect(String),
    Tls(String),
    Redirect(String),
    Body(String),
    Request(String),
    /// REQ-26: the caller cancelled an in-flight streaming upload.
    Cancelled,
    Other(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::RequestBuild(d) => write!(f, "无法构造请求：{d}"),
            HttpError::InvalidHeader { name, reason } => {
                write!(f, "Header `{name}` 无效：{reason}")
            }
            HttpError::Timeout(d) => write!(f, "请求超时：{d}"),
            HttpError::Connect(d) => write!(f, "无法连接到服务器：{d}"),
            HttpError::Tls(d) => write!(f, "TLS / 证书校验失败：{d}"),
            HttpError::Redirect(d) => write!(f, "重定向次数过多或重定向失败：{d}"),
            HttpError::Body(d) => write!(f, "读取响应内容失败：{d}"),
            HttpError::Request(d) => write!(f, "请求发送失败：{d}"),
            HttpError::Cancelled => write!(f, "上传已取消"),
            HttpError::Other(d) => write!(f, "请求失败：{d}"),
        }
    }
}

/// REQ-26: shared upload progress / cancellation handle for a streamed request
/// body. The HTTP transport bumps `uploaded` as it reads chunks; the UI can
/// poll progress and call [`cancel`](Self::cancel) to abort the upload.
#[derive(Clone, Debug)]
pub struct UploadControl {
    total: Arc<AtomicU64>,
    uploaded: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

impl UploadControl {
    pub fn new(total: u64) -> Self {
        Self {
            total: Arc::new(AtomicU64::new(total)),
            uploaded: Arc::new(AtomicU64::new(0)),
            cancel: Arc::new(AtomicBool::new(false)),
            finished: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }

    pub fn uploaded(&self) -> u64 {
        self.uploaded.load(Ordering::Relaxed).min(self.total())
    }

    pub fn percent(&self) -> u8 {
        let total = self.total();
        if total == 0 {
            100
        } else {
            ((self.uploaded() as u128 * 100 / total as u128).min(100)) as u8
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::SeqCst)
    }

    pub fn finish(&self) {
        self.finished.store(true, Ordering::SeqCst);
    }

    fn reset(&self) {
        self.uploaded.store(0, Ordering::Relaxed);
    }

    fn add(&self, n: usize) {
        self.uploaded.fetch_add(n as u64, Ordering::Relaxed);
    }
}

/// REQ-26: lazily reads a [`StreamBody`] from memory / disk in chunks so large
/// uploads never load the whole file into RAM. Reports bytes to the optional
/// [`UploadControl`] and aborts promptly when cancelled.
struct UploadReader {
    body: StreamBody,
    part_index: usize,
    offset: usize,
    current_file: Option<File>,
    control: Option<UploadControl>,
}

impl UploadReader {
    fn new(body: StreamBody, control: Option<UploadControl>) -> Self {
        Self {
            body,
            part_index: 0,
            offset: 0,
            current_file: None,
            control,
        }
    }

    fn cancelled(&self) -> bool {
        self.control
            .as_ref()
            .map(|control| control.is_cancelled())
            .unwrap_or(false)
    }
}

impl Read for UploadReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.cancelled() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "upload cancelled"));
            }
            if self.part_index >= self.body.parts.len() {
                return Ok(0);
            }
            let is_bytes = matches!(&self.body.parts[self.part_index], StreamPart::Bytes(_));
            if is_bytes {
                let bytes = match &self.body.parts[self.part_index] {
                    StreamPart::Bytes(bytes) => bytes,
                    StreamPart::File { .. } => unreachable!(),
                };
                if self.offset >= bytes.len() {
                    self.part_index += 1;
                    self.offset = 0;
                    continue;
                }
                let n = (bytes.len() - self.offset).min(buf.len());
                buf[..n].copy_from_slice(&bytes[self.offset..self.offset + n]);
                self.offset += n;
                if let Some(control) = &self.control {
                    control.add(n);
                }
                return Ok(n);
            }
            let path = match &self.body.parts[self.part_index] {
                StreamPart::File { path, .. } => path.clone(),
                StreamPart::Bytes(_) => unreachable!(),
            };
            if self.current_file.is_none() {
                match File::open(&path) {
                    Ok(file) => self.current_file = Some(file),
                    Err(err) => {
                        return Err(io::Error::new(
                            io::ErrorKind::Other,
                            format!("无法打开文件 `{path}`：{err}"),
                        ));
                    }
                }
            }
            let mut file = self
                .current_file
                .take()
                .expect("current_file was just opened");
            let result = file.read(buf);
            self.current_file = Some(file);
            let n = result?;
            if n == 0 {
                self.part_index += 1;
                self.offset = 0;
                self.current_file = None;
                continue;
            }
            if let Some(control) = &self.control {
                control.add(n);
            }
            return Ok(n);
        }
    }
}

impl std::error::Error for HttpError {}

/// Single shared default client with automatic redirects disabled: redirects
/// are followed manually so every hop can be recorded (RES-14) and timed.
fn client() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .redirect(Policy::none())
            // RES-18: decompress manually so the wire size is measured and
            // gzip/deflate/br/zstd bombs stay capped by `max_body_bytes`.
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("failed to build HTTP client")
    })
}

/// Build a client honoring per-request TLS / proxy / HTTP version settings
/// (REQ-16). Falls back to the shared default client when all are defaults.
/// Resolved proxy mode for one request (SEC-10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProxyChoice {
    /// Connect directly (NO_PROXY matched the target).
    Direct,
    /// Use an explicit proxy URL (custom request proxy or env proxy; may embed
    /// `user:pass@` credentials).
    Proxy(String),
    /// No explicit proxy; let reqwest use OS / system proxy settings.
    System,
}

/// Proxy-related environment variables (SEC-10).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProxyEnvironment {
    pub http: Option<String>,
    pub https: Option<String>,
    pub all: Option<String>,
    pub no_proxy: Option<String>,
}

impl ProxyEnvironment {
    pub fn from_process() -> Self {
        fn env_any(names: &[&str]) -> Option<String> {
            names.iter().find_map(|name| {
                std::env::var(name)
                    .ok()
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            })
        }
        Self {
            http: env_any(&["HTTP_PROXY", "http_proxy"]),
            https: env_any(&["HTTPS_PROXY", "https_proxy"]),
            all: env_any(&["ALL_PROXY", "all_proxy"]),
            no_proxy: env_any(&["NO_PROXY", "no_proxy"]),
        }
    }
}

fn parse_host_port(url: &str) -> Option<(String, Option<u16>, String)> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let host = parsed.host_str()?.to_string();
    Some((
        host,
        parsed.port_or_known_default(),
        parsed.scheme().to_ascii_lowercase(),
    ))
}

fn host_without_brackets(host: &str) -> String {
    host.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase()
}

fn no_proxy_matches(host: &str, port: Option<u16>, no_proxy: &str) -> bool {
    let host = host_without_brackets(host);
    for raw in no_proxy.split(',') {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        if entry == "*" {
            return true;
        }
        let entry = entry
            .strip_prefix("http://")
            .or_else(|| entry.strip_prefix("https://"))
            .unwrap_or(entry);
        let entry = entry.trim_end_matches('/');
        let (entry_host, entry_port) = if entry.starts_with('[') {
            match entry.find(']') {
                Some(end) => {
                    let bracket_host = &entry[..=end];
                    let rest = &entry[end + 1..];
                    let p = rest.strip_prefix(':').and_then(|p| p.parse::<u16>().ok());
                    (bracket_host, p)
                }
                None => (entry, None),
            }
        } else {
            match entry.rsplit_once(':') {
                Some((h, p)) if !h.contains(':') && p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => {
                    (h, p.parse::<u16>().ok())
                }
                _ => (entry, None),
            }
        };
        if let Some(want_port) = entry_port {
            if port != Some(want_port) {
                continue;
            }
        }
        let domain = entry_host
            .trim_start_matches("*.")
            .trim_start_matches('.')
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if domain.is_empty() {
            continue;
        }
        let domain = host_without_brackets(&domain);
        if host == domain || host.ends_with(&format!(".{domain}")) {
            return true;
        }
    }
    false
}

/// Resolve which proxy mode to use for `url` (SEC-10). A non-empty custom
/// request proxy wins over `HTTPS_PROXY` / `HTTP_PROXY` / `ALL_PROXY`; NO_PROXY
/// bypasses both when the target host (and optional port) matches. Empty
/// values are treated as unset.
pub fn resolve_proxy(
    url: &str,
    custom_proxy: Option<&str>,
    env: &ProxyEnvironment,
) -> ProxyChoice {
    let parsed = parse_host_port(url);
    let custom = custom_proxy.map(str::trim).filter(|p| !p.is_empty());
    let no_proxy = env.no_proxy.as_deref().map(str::trim).filter(|p| !p.is_empty());
    if let (Some(no_proxy), Some((host, port, _))) = (no_proxy, parsed.as_ref()) {
        if no_proxy_matches(host, *port, no_proxy) {
            return ProxyChoice::Direct;
        }
    }
    if let Some(proxy) = custom {
        return ProxyChoice::Proxy(proxy.to_string());
    }
    if let Some((_, _, scheme)) = parsed.as_ref() {
        let env_proxy = match scheme.as_str() {
            "https" => env
                .https
                .as_deref()
                .or(env.all.as_deref())
                .or(env.http.as_deref()),
            "http" => env.http.as_deref().or(env.all.as_deref()),
            _ => None,
        };
        if let Some(proxy) = env_proxy.map(str::trim).filter(|p| !p.is_empty()) {
            return ProxyChoice::Proxy(proxy.to_string());
        }
    }
    ProxyChoice::System
}

/// SEC-10: PAC `FindProxyForURL` result decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PacDecision {
    Direct,
    /// Explicit proxy URL (`http://host:port` / `https://host:port`).
    Proxy(String),
}

/// Parse the raw result of `FindProxyForURL` (`"PROXY host:port; DIRECT"`).
/// Returns the first supported directive; `SOCKS*` and unknown directives are
/// skipped with a readable error when nothing supported remains.
pub fn parse_pac_result(result: &str) -> Result<PacDecision, String> {
    let mut skipped: Vec<String> = Vec::new();
    for raw in result.split(';') {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let mut parts = raw.split_whitespace();
        let kind = parts.next().unwrap_or("").to_ascii_uppercase();
        let addr = parts.next().unwrap_or("").trim();
        match kind.as_str() {
            "DIRECT" => return Ok(PacDecision::Direct),
            "PROXY" | "HTTP" => {
                if addr.is_empty() {
                    skipped.push("PROXY 缺少 host:port".to_string());
                } else {
                    return Ok(PacDecision::Proxy(format!("http://{addr}")));
                }
            }
            "HTTPS" => {
                if addr.is_empty() {
                    skipped.push("HTTPS 缺少 host:port".to_string());
                } else {
                    return Ok(PacDecision::Proxy(format!("https://{addr}")));
                }
            }
            "SOCKS" | "SOCKS4" | "SOCKS5" => {
                skipped.push("PAC 返回 SOCKS 代理（当前不支持）".to_string());
            }
            other => skipped.push(format!("未知 PAC 指令 `{other}`")),
        }
    }
    if skipped.is_empty() {
        Err("PAC 返回空结果".to_string())
    } else {
        Err(skipped.join("；"))
    }
}

/// SEC-10: true when `url` matches `NO_PROXY` / extra bypass rules and should
/// connect directly (used by WebDAV to reuse the global bypass list / PAC).
pub fn url_bypasses_proxy(url: &str, extra_bypass: Option<&str>) -> bool {
    let mut env = ProxyEnvironment::from_process();
    apply_proxy_bypass(&mut env, extra_bypass);
    let Some(no_proxy) = env.no_proxy.as_deref() else {
        return false;
    };
    let Some((host, port, _)) = parse_host_port(url) else {
        return false;
    };
    no_proxy_matches(&host, port, no_proxy)
}

/// SEC-10: load a PAC script from a local file path, `file://` URL or
/// `http(s)://` URL (5 second timeout for remote scripts).
pub fn fetch_pac_script(source: &str) -> Result<String, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("PAC 地址为空".to_string());
    }
    let lower = source.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .redirect(Policy::limited(5))
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("无法初始化 PAC 下载客户端：{e}"))?;
        let response = client
            .get(source)
            .send()
            .map_err(|e| format!("无法获取 PAC 脚本 `{source}`：{e}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "获取 PAC 脚本失败：HTTP {}（`{source}`）",
                response.status().as_u16()
            ));
        }
        return response
            .text()
            .map_err(|e| format!("读取 PAC 脚本内容失败：{e}"));
    }
    let path = source
        .strip_prefix("file://")
        .or_else(|| source.strip_prefix("FILE://"))
        .unwrap_or(source);
    std::fs::read_to_string(path).map_err(|e| format!("无法读取 PAC 脚本 `{path}`：{e}"))
}

/// SEC-10: build a reqwest proxy (with optional Basic auth from `user:pass@`)
/// for reuse outside the main HTTP client (e.g. WebDAV sync).
pub fn reqwest_proxy_from_url(raw: &str) -> Result<reqwest::Proxy, String> {
    proxy_with_auth(raw).map_err(|e| e.to_string())
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &input[i + 1..i + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn proxy_with_auth(raw: &str) -> Result<reqwest::Proxy, HttpError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(HttpError::RequestBuild("代理地址为空".to_string()));
    }
    let normalized = if raw.contains("://") {
        raw.to_string()
    } else {
        format!("http://{raw}")
    };
    let parsed = reqwest::Url::parse(&normalized).map_err(|e| {
        HttpError::RequestBuild(format!("代理地址 `{raw}` 无效：{e}"))
    })?;
    let username = parsed.username().to_string();
    let password = parsed.password().map(str::to_string);
    let mut clean = parsed.clone();
    if !username.is_empty() || password.is_some() {
        let _ = clean.set_username("");
        let _ = clean.set_password(None);
    }
    let proxy = reqwest::Proxy::all(clean.as_str()).map_err(|e| {
        HttpError::RequestBuild(format!("代理地址 `{raw}` 无效：{e}"))
    })?;
    if !username.is_empty() {
        let user = percent_decode(&username);
        let pass = percent_decode(password.as_deref().unwrap_or(""));
        Ok(proxy.basic_auth(&user, &pass))
    } else {
        Ok(proxy)
    }
}

/// Append an extra comma-separated bypass list (global network settings,
/// SEC-02) to the process `NO_PROXY` rules without discarding them.
fn apply_proxy_bypass(env: &mut ProxyEnvironment, extra: Option<&str>) {
    let Some(extra) = extra.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    env.no_proxy = Some(match env.no_proxy.take() {
        Some(existing) if !existing.trim().is_empty() => {
            format!("{},{}", existing.trim(), extra)
        }
        _ => extra.to_string(),
    });
}

fn non_empty_trimmed(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// Whether custom TLS certificate material (SEC-04) is configured.
fn has_custom_tls(req: &PreparedRequest) -> bool {
    non_empty_trimmed(&req.ca_cert_path).is_some()
        || non_empty_trimmed(&req.client_cert_path).is_some()
}

/// Load one or more root CA certificates from a PEM file (SEC-04). Every
/// `CERTIFICATE` block is validated individually.
fn load_ca_certificates(path: &str) -> Result<Vec<reqwest::Certificate>, HttpError> {
    let text = std::fs::read_to_string(path).map_err(|err| {
        HttpError::RequestBuild(format!("无法读取自定义 CA 证书文件 `{path}`：{err}"))
    })?;
    let start_marker = "-----BEGIN CERTIFICATE-----";
    let end_marker = "-----END CERTIFICATE-----";
    let mut certs = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find(start_marker) {
        let after = &rest[start..];
        let Some(end_rel) = after.find(end_marker) else {
            return Err(HttpError::RequestBuild(format!(
                "自定义 CA 证书文件 `{path}` 中的 CERTIFICATE 块未闭合"
            )));
        };
        let block = &after[..end_rel + end_marker.len()];
        let cert = reqwest::Certificate::from_pem(block.as_bytes()).map_err(|err| {
            HttpError::RequestBuild(format!("自定义 CA 证书解析失败（`{path}`）：{err}"))
        })?;
        certs.push(cert);
        rest = &after[end_rel + end_marker.len()..];
    }
    if certs.is_empty() {
        return Err(HttpError::RequestBuild(format!(
            "自定义 CA 证书文件 `{path}` 中未找到 CERTIFICATE PEM 块"
        )));
    }
    Ok(certs)
}

/// Split a combined PEM client bundle into certificate blocks and one PKCS#8
/// private key block (SEC-04). Other private key formats are rejected with a
/// helpful message because the TLS backend requires PKCS#8 here.
fn split_client_pem(text: &str) -> Result<(String, String), String> {
    let cert_start = "-----BEGIN CERTIFICATE-----";
    let cert_end = "-----END CERTIFICATE-----";
    let mut certs = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(cert_start) {
        let after = &rest[start..];
        let Some(end_rel) = after.find(cert_end) else {
            return Err("客户端 PEM 中 CERTIFICATE 块未闭合".into());
        };
        certs.push_str(&after[..end_rel + cert_end.len()]);
        certs.push('\n');
        rest = &after[end_rel + cert_end.len()..];
    }
    if certs.is_empty() {
        return Err("客户端 PEM 中未找到 CERTIFICATE 块".into());
    }
    let key_start = "-----BEGIN PRIVATE KEY-----";
    let key_end = "-----END PRIVATE KEY-----";
    let Some(start) = text.find(key_start) else {
        if text.contains("-----BEGIN RSA PRIVATE KEY-----")
            || text.contains("-----BEGIN EC PRIVATE KEY-----")
        {
            return Err(
                "客户端 PEM 私钥需为 PKCS#8 格式（-----BEGIN PRIVATE KEY-----），请先转换密钥格式".into(),
            );
        }
        return Err("客户端 PEM 中未找到 PKCS#8 私钥块（-----BEGIN PRIVATE KEY-----）".into());
    };
    let after = &text[start..];
    let Some(end_rel) = after.find(key_end) else {
        return Err("客户端 PEM 中 PRIVATE KEY 块未闭合".into());
    };
    Ok((certs, format!("{}\n", &after[..end_rel + key_end.len()])))
}

/// Load a client certificate: PKCS#12 (`.p12` / `.pfx`) with password, or a
/// single PEM file combining certificate blocks + a PKCS#8 private key.
fn load_client_identity(path: &str, password: &str) -> Result<reqwest::Identity, HttpError> {
    let bytes = std::fs::read(path).map_err(|err| {
        HttpError::RequestBuild(format!("无法读取客户端证书文件 `{path}`：{err}"))
    })?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "p12" || ext == "pfx" {
        return reqwest::Identity::from_pkcs12_der(&bytes, password).map_err(|err| {
            HttpError::RequestBuild(format!(
                "客户端 PKCS#12 证书加载失败（`{path}`）：{err}（请检查文件与密码）"
            ))
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        HttpError::RequestBuild(format!("客户端 PEM 证书文件 `{path}` 不是有效 UTF-8 文本"))
    })?;
    let (cert_pem, key_pem) = split_client_pem(&text)
        .map_err(|err| HttpError::RequestBuild(format!("客户端 PEM 证书无效（`{path}`）：{err}")))?;
    reqwest::Identity::from_pkcs8_pem(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|err| {
        HttpError::RequestBuild(format!("客户端 PEM 证书加载失败（`{path}`）：{err}"))
    })
}

fn client_for(req: &PreparedRequest) -> Result<Client, HttpError> {
    let mut env = ProxyEnvironment::from_process();
    apply_proxy_bypass(&mut env, req.proxy_bypass.as_deref());
    let choice = resolve_proxy(&req.url, req.proxy.as_deref(), &env);
    let custom_http = req.http_version == "http1" || req.http_version == "http2";
    let custom_tls = has_custom_tls(req);
    if req.verify_tls
        && !custom_http
        && !custom_tls
        && matches!(choice, ProxyChoice::System)
    {
        return Ok(client().clone());
    }
    let mut builder = Client::builder()
        .redirect(Policy::none())
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")));
    if !req.verify_tls {
        builder = builder.danger_accept_invalid_certs(true);
    }
    // SEC-04: custom root CA bundle and client certificate (PKCS#12 / PEM).
    if let Some(path) = non_empty_trimmed(&req.ca_cert_path) {
        for cert in load_ca_certificates(path)? {
            builder = builder.add_root_certificate(cert);
        }
    }
    if let Some(path) = non_empty_trimmed(&req.client_cert_path) {
        let password = req.client_cert_password.as_deref().unwrap_or("");
        let identity = load_client_identity(path, password)?;
        builder = builder.identity(identity);
    }
    match choice {
        ProxyChoice::Direct => {
            builder = builder.no_proxy();
        }
        ProxyChoice::Proxy(proxy) => {
            let parsed = proxy_with_auth(&proxy)?;
            builder = builder.no_proxy().proxy(parsed);
        }
        ProxyChoice::System => {}
    }
    match req.http_version.as_str() {
        "http1" => builder = builder.http1_only(),
        "http2" => builder = builder.http2_prior_knowledge(),
        _ => {}
    }
    builder
        .build()
        .map_err(|e| HttpError::RequestBuild(format!("无法初始化 HTTP 客户端：{e}")))
}

fn header_map(headers: &[(String, String)]) -> Result<HeaderMap, HttpError> {
    let mut map = HeaderMap::new();
    for (name, value) in headers {
        let header_name =
            HeaderName::from_bytes(name.as_bytes()).map_err(|e| HttpError::InvalidHeader {
                name: name.clone(),
                reason: e.to_string(),
            })?;
        let header_value =
            HeaderValue::from_bytes(value.as_bytes()).map_err(|e| HttpError::InvalidHeader {
                name: name.clone(),
                reason: e.to_string(),
            })?;
        map.append(header_name, header_value);
    }
    Ok(map)
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// Method used for the next hop after a redirect (matches browser/reqwest rules).
fn redirect_method(method: &reqwest::Method, status: u16) -> reqwest::Method {
    if status == 303 {
        if method == reqwest::Method::HEAD {
            reqwest::Method::HEAD
        } else {
            reqwest::Method::GET
        }
    } else if (status == 301 || status == 302) && method == reqwest::Method::POST {
        reqwest::Method::GET
    } else {
        method.clone()
    }
}

fn same_origin(a: &reqwest::Url, b: &reqwest::Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Whether `url` points at localhost, a private / loopback / link-local IP or a
/// `.local` / `.internal` hostname (SEC-09 redirect SSRF hint).
fn is_local_or_private_host(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return true;
    }
    host.parse::<std::net::IpAddr>()
        .map(is_local_or_private_ip)
        .unwrap_or(false)
}

fn is_local_or_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || (o[0] == 100 && (64..=127).contains(&o[1]))
        }
        std::net::IpAddr::V6(v6) => {
            if v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
            {
                return true;
            }
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local_or_private_ip(std::net::IpAddr::V4(v4));
            }
            false
        }
    }
}

fn header_size(
    http_version: &str,
    status: u16,
    status_text: &str,
    headers: &[(String, String)],
) -> usize {
    let mut total = format!("{http_version} {status} {status_text}\r\n").len();
    for (name, value) in headers {
        total += name.len() + 2 + value.len() + 2;
    }
    total + 2
}

/// Execute the request and decode the response body using the charset from
/// `Content-Type` (falling back to UTF-8 / BOM sniffing). Redirects are
/// followed manually up to [`MAX_REDIRECTS`] so every hop is captured.
pub fn send(req: &PreparedRequest) -> Result<HttpResponseData, HttpError> {
    send_internal(req, MAX_RESPONSE_BYTES, None)
}

/// REQ-26: like [`send`], but streams a file / multipart body while reporting
/// upload progress and honoring cancellation through `control`.
pub fn send_with_upload_control(
    req: &PreparedRequest,
    control: UploadControl,
) -> Result<HttpResponseData, HttpError> {
    send_internal(req, MAX_RESPONSE_BYTES, Some(control))
}

/// Like [`send`], but truncates the decompressed body after `max_body_bytes`
/// (exposed for tests and callers that need a tighter cap).
pub fn send_with_limit(
    req: &PreparedRequest,
    max_body_bytes: usize,
) -> Result<HttpResponseData, HttpError> {
    send_internal(req, max_body_bytes, None)
}

fn send_internal(
    req: &PreparedRequest,
    max_body_bytes: usize,
    control: Option<UploadControl>,
) -> Result<HttpResponseData, HttpError> {
    // SEC-09: the HTTP transport only speaks http / https. This is the final
    // guard after the explicit "allow dangerous protocols" opt-in in prepare.
    if let Some(scheme) = apilogue_core::restricted_url_scheme(&req.url) {
        return Err(HttpError::RequestBuild(format!(
            "无法发送 `{scheme}://` 请求：底层 HTTP 客户端仅支持 http / https（SEC-09 危险协议防护）"
        )));
    }
    let max_body_bytes = max_body_bytes.max(1);
    if req.http_version == "http3" {
        return http3::send_http3(req, max_body_bytes, control);
    }
    let mut method = reqwest::Method::from_bytes(req.method.as_str().as_bytes())
        .map_err(|e| HttpError::RequestBuild(e.to_string()))?;
    let mut headers = header_map(&req.headers)?;
    // Ask for compressed responses unless the caller set Accept-Encoding.
    if !headers.contains_key(reqwest::header::ACCEPT_ENCODING) {
        headers.insert(
            reqwest::header::ACCEPT_ENCODING,
            HeaderValue::from_static("gzip, deflate, br, zstd"),
        );
    }
    let mut current_url = req.url.clone();
    let mut body = req.body.clone();
    let mut stream_body = req.stream_body.clone();
    let mut redirects: Vec<RedirectHop> = Vec::new();
    let mut redirect_security_note: Option<String> = None;
    let mut set_cookies: Vec<SetCookieRecord> = Vec::new();
    // SEC/RFC 6265: cookies set on a redirect hop apply to the next hop
    // immediately (kept only for this request chain; not persisted here).
    let mut hop_cookies: Vec<apilogue_core::Cookie> = Vec::new();
    let manual_auth_header = headers.contains_key(reqwest::header::AUTHORIZATION);
    let http_client = client_for(req)?;
    let max_redirects = req.max_redirects.max(1);
    // RES-13: probe DNS / TCP / TLS phases once before the timed request. The
    // probe is optional and never affects request success or timing.
    let connect_probe = if req.collect_timeline {
        let env = ProxyEnvironment::from_process();
        match resolve_proxy(&req.url, req.proxy.as_deref(), &env) {
            ProxyChoice::Proxy(_) => {
                ConnectProbe::skipped("经代理连接：未单独探测 DNS / TCP / TLS 分段")
            }
            _ => probe_connection(
                &req.url,
                req.timeout,
                req.verify_tls,
                req.ca_cert_path.as_deref(),
            ),
        }
    } else {
        ConnectProbe::default()
    };
    let started = Instant::now();

    loop {
        let elapsed = started.elapsed();
        if elapsed >= req.timeout {
            return Err(HttpError::Timeout(format!(
                "在 {} ms 内未完成请求",
                req.timeout.as_millis()
            )));
        }
        let hop_start = Instant::now();
        // REQ-13: send the request; on a `401 Digest` challenge retry with a
        // freshly computed `Authorization: Digest ...` header (up to 2 retries).
        let mut digest_attempts: u32 = 0;
        let mut digest_nc: u32 = 0;
        let mut ntlm_attempts: u32 = 0;
        let mut ntlm_stage: u8 = 0; // 0 = initial, 1 = Type1 sent, 2 = Type3 sent
        let response = loop {
            let elapsed = started.elapsed();
            if elapsed >= req.timeout {
                return Err(HttpError::Timeout(format!(
                    "在 {} ms 内未完成请求",
                    req.timeout.as_millis()
                )));
            }
            let remaining = req.timeout.saturating_sub(elapsed);
            let mut builder = http_client
                .request(method.clone(), &current_url)
                .headers(headers.clone())
                .timeout(remaining);
            if let Some(bytes) = &body {
                builder = builder.body(bytes.clone());
            } else if let Some(stream) = &stream_body {
                if let Some(control) = &control {
                    if control.is_cancelled() {
                        return Err(HttpError::Cancelled);
                    }
                    control.reset();
                }
                let reader = UploadReader::new(stream.clone(), control.clone());
                builder =
                    builder.body(reqwest::blocking::Body::sized(reader, stream.total_len));
            }
            let mut response = builder.send().map_err(|e| {
                if control
                    .as_ref()
                    .map(|control| control.is_cancelled())
                    .unwrap_or(false)
                {
                    HttpError::Cancelled
                } else {
                    map_reqwest_error(e)
                }
            })?;
            // REQ-13: NTLMv2 handshake (Type 1 → Type 2 challenge → Type 3).
            if response.status().as_u16() == 401
                && ntlm_attempts < 3
                && !manual_auth_header
                && stream_body.is_none()
                && req.ntlm_auth.is_some()
            {
                let ntlm_token = response
                    .headers()
                    .get_all(reqwest::header::WWW_AUTHENTICATE)
                    .iter()
                    .filter_map(|value| value.to_str().ok())
                    .find_map(|value| {
                        let trimmed = value.trim();
                        let lower = trimmed.to_ascii_lowercase();
                        if lower == "ntlm" {
                            Some(String::new())
                        } else if lower.starts_with("ntlm ") {
                            Some(trimmed[5..].trim().to_string())
                        } else {
                            None
                        }
                    });
                if let Some(token) = ntlm_token {
                    let mut next_authorization: Option<String> = None;
                    if token.is_empty() {
                        if ntlm_stage == 0 {
                            let type1 = apilogue_core::ntlm_type1_message();
                            next_authorization = Some(format!(
                                "NTLM {}",
                                base64::engine::general_purpose::STANDARD.encode(type1)
                            ));
                            ntlm_stage = 1;
                        }
                    } else if let Ok(bytes) =
                        base64::engine::general_purpose::STANDARD.decode(token.as_bytes())
                    {
                        if let Ok(challenge) = apilogue_core::parse_ntlm_type2(&bytes) {
                            if let Some(credentials) = &req.ntlm_auth {
                                if let Ok(type3) = apilogue_core::ntlm_type3_message(
                                    &challenge,
                                    &credentials.username,
                                    &credentials.password,
                                ) {
                                    next_authorization = Some(format!(
                                        "NTLM {}",
                                        base64::engine::general_purpose::STANDARD
                                            .encode(type3)
                                    ));
                                    ntlm_stage = 2;
                                }
                            }
                        }
                    }
                    if let Some(authorization) = next_authorization {
                        let value = HeaderValue::from_str(&authorization).map_err(|err| {
                            HttpError::RequestBuild(format!("NTLM Authorization 头无效：{err}"))
                        })?;
                        headers.insert(reqwest::header::AUTHORIZATION, value);
                        ntlm_attempts += 1;
                        // Drain the small 401 body so the connection can be reused.
                        let _ = std::io::copy(&mut response, &mut std::io::sink());
                        continue;
                    }
                }
            }
            if response.status().as_u16() == 401
                && digest_attempts < 2
                && !manual_auth_header
                && stream_body.is_none()
                && req.digest_auth.is_some()
            {
                let challenge_header = response
                    .headers()
                    .get_all(reqwest::header::WWW_AUTHENTICATE)
                    .iter()
                    .filter_map(|value| value.to_str().ok())
                    .find(|value| {
                        value
                            .trim_start()
                            .to_ascii_lowercase()
                            .starts_with("digest")
                    })
                    .map(str::to_string);
                if let Some(header_text) = challenge_header {
                    if let Ok(challenge) =
                        apilogue_core::parse_digest_challenge(&header_text)
                    {
                        if let Some(credentials) = &req.digest_auth {
                            digest_nc = digest_nc.saturating_add(1);
                            let cnonce = apilogue_core::digest_cnonce();
                            let authorization = apilogue_core::build_digest_authorization(
                                method.as_str(),
                                &current_url,
                                body.as_deref().unwrap_or(&[]),
                                &challenge,
                                credentials,
                                &cnonce,
                                digest_nc,
                            )
                            .map_err(|err| {
                                HttpError::RequestBuild(format!(
                                    "Digest 认证失败：{err}"
                                ))
                            })?;
                            let value =
                                HeaderValue::from_str(&authorization).map_err(|err| {
                                    HttpError::RequestBuild(format!(
                                        "Digest Authorization 头无效：{err}"
                                    ))
                                })?;
                            headers.insert(reqwest::header::AUTHORIZATION, value);
                            digest_attempts += 1;
                            let _ = std::io::copy(&mut response, &mut std::io::sink());
                            drop(response);
                            continue;
                        }
                    }
                }
            }
            break response;
        };
        let status = response.status();
        let status_code = status.as_u16();
        let status_text = status.canonical_reason().unwrap_or("").to_string();
        let http_version = version_str(response.version());
        let response_headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_string(),
                    v.to_str().unwrap_or("<binary>").to_string(),
                )
            })
            .collect();
        for (name, value) in &response_headers {
            if name.eq_ignore_ascii_case("set-cookie") {
                set_cookies.push(SetCookieRecord {
                    url: current_url.clone(),
                    value: value.clone(),
                });
            }
        }
        let location = response_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("location"))
            .map(|(_, v)| v.clone());
        absorb_hop_cookies(&mut hop_cookies, &current_url, &response_headers);

        if req.follow_redirects && is_redirect_status(status_code) {
            if let Some(location) = location {
                if redirects.len() >= max_redirects {
                    return Err(HttpError::Redirect(format!(
                        "超过最大重定向次数（{max_redirects}）"
                    )));
                }
                let base = reqwest::Url::parse(&current_url).map_err(|e| {
                    HttpError::Redirect(format!("当前 URL 无法解析：{e}"))
                })?;
                let target = base.join(&location).map_err(|e| {
                    HttpError::Redirect(format!("无效的 Location `{location}`：{e}"))
                })?;
                if !matches!(target.scheme(), "http" | "https") {
                    return Err(HttpError::Redirect(format!(
                        "拒绝重定向到不支持的协议 `{}`（仅允许 http / https）",
                        target.scheme()
                    )));
                }
                let target_url = target.to_string();
                if redirect_security_note.is_none() && is_local_or_private_host(&target) {
                    redirect_security_note = Some(format!(
                        "重定向目标为本地 / 内网地址：{target_url}（请注意 SSRF 风险）"
                    ));
                }
                let hop_ms = hop_start.elapsed().as_millis() as u64;
                redirects.push(RedirectHop {
                    status: status_code,
                    status_text: status_text.clone(),
                    location,
                    url: current_url.clone(),
                    target_url: target_url.clone(),
                    elapsed_ms: hop_ms,
                });

                let next_method = redirect_method(&method, status_code);
                let switched_to_bodyless =
                    matches!(next_method, reqwest::Method::GET | reqwest::Method::HEAD)
                        && !matches!(method, reqwest::Method::GET | reqwest::Method::HEAD);
                if !same_origin(&base, &target) {
                    // Never leak credentials to another origin on redirect.
                    for name in ["authorization", "cookie", "proxy-authorization", "host"] {
                        headers.remove(name);
                    }
                }
                if switched_to_bodyless || next_method == reqwest::Method::GET && status_code == 303
                {
                    body = None;
                    stream_body = None;
                    for name in ["content-length", "content-type", "content-encoding"] {
                        headers.remove(name);
                    }
                }
                method = next_method;
                apply_hop_cookies(&mut headers, &hop_cookies, &target_url);
                current_url = target_url;
                continue;
            }
        }

        let ttfb = hop_start.elapsed();
        let content_type = response_headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let charset_label = parse_charset(&content_type);
        // RES-18: read the encoded payload first (bounded), then decompress
        // gzip / deflate / brotli / zstd manually with the same hard output cap
        // so decompression bombs cannot allocate unbounded memory.
        let mut reader = response.take(max_body_bytes as u64 + 1);
        let mut wire_bytes = Vec::new();
        reader.read_to_end(&mut wire_bytes).map_err(map_io_body_error)?;
        let mut body_truncated = wire_bytes.len() > max_body_bytes;
        if body_truncated {
            wire_bytes.truncate(max_body_bytes);
        }
        let wire_bytes_len = wire_bytes.len();
        let encodings: Vec<String> = response_headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
            .flat_map(|(_, v)| v.split(','))
            .map(|token| token.trim().to_ascii_lowercase())
            .filter(|token| !token.is_empty() && token != "identity")
            .collect();
        let mut encoding_note: Option<String> = None;
        let mut bytes = if encodings.is_empty() {
            wire_bytes
        } else {
            let original = wire_bytes;
            let mut current = original.clone();
            if body_truncated {
                encoding_note =
                    Some("传输内容超过上限，未解压并保留原始字节".to_string());
                original
            } else {
                let mut failed = false;
                for encoding in encodings.iter().rev() {
                    match decompress_bytes(encoding, &current, max_body_bytes) {
                        Ok((decoded, truncated)) => {
                            current = decoded;
                            if truncated {
                                body_truncated = true;
                            }
                        }
                        Err(err) => {
                            encoding_note = Some(format!(
                                "{} 解压失败：{}；已回退原始字节",
                                encoding.to_ascii_uppercase(),
                                err
                            ));
                            failed = true;
                            break;
                        }
                    }
                }
                if failed {
                    original
                } else {
                    current
                }
            }
        };
        let hop_total = hop_start.elapsed();
        let elapsed_ms = started.elapsed().as_millis();
        let ttfb_ms = ttfb.as_millis() as u64;
        let download_ms = hop_total.saturating_sub(ttfb).as_millis() as u64;
        let timeline = if req.collect_timeline {
            Some(connect_probe.into_timeline(
                ttfb_ms,
                download_ms,
                elapsed_ms as u64,
                !redirects.is_empty(),
            ))
        } else {
            None
        };
        let is_binary = looks_binary(&bytes, &content_type);
        let (body_text, charset, decode_error) = decode_body(&bytes, charset_label.as_deref());
        let headers_bytes_len =
            header_size(&http_version, status_code, &status_text, &response_headers);
        bytes.shrink_to_fit();
        return Ok(HttpResponseData {
            status: status_code,
            status_text,
            http_version,
            elapsed_ms,
            body_bytes_len: bytes.len(),
            wire_bytes_len,
            encodings,
            encoding_note,
            decode_error,
            headers_bytes_len,
            ttfb_ms,
            download_ms,
            timeline,
            redirects,
            redirect_security_note,
            set_cookies,
            headers: response_headers,
            body_text,
            body_bytes: bytes,
            body_truncated,
            is_binary,
            charset,
        });
    }
}

/// Current Unix time in seconds (for temporary per-request redirect cookies).
fn hop_now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Absorb `Set-Cookie` headers from one redirect hop into the temporary hop
/// jar so the next request in the same chain can carry them immediately.
fn absorb_hop_cookies(
    jar: &mut Vec<apilogue_core::Cookie>,
    current_url: &str,
    response_headers: &[(String, String)],
) {
    let now = hop_now_unix();
    for (name, value) in response_headers {
        if !name.eq_ignore_ascii_case("set-cookie") {
            continue;
        }
        if let Some(cookie) = apilogue_core::parse_set_cookie(value, current_url, now) {
            let _ = apilogue_core::store_cookie(jar, cookie, now);
        }
    }
    let _ = apilogue_core::prune_expired_cookies(jar, now);
}

/// Merge cookies applicable to `url` into a request's `Cookie` header(s) for
/// the next redirect hop. Existing same-name values are replaced by the hop
/// jar (server Set-Cookie wins); other manual cookies are preserved.
fn apply_hop_cookies(
    headers: &mut HeaderMap,
    jar: &[apilogue_core::Cookie],
    url: &str,
) {
    let now = hop_now_unix();
    let applicable = apilogue_core::cookies_for_url(jar, url, now);
    if applicable.is_empty() {
        return;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for value in headers
        .get_all(reqwest::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        for part in value.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            match part.split_once('=') {
                Some((name, val)) => {
                    pairs.push((name.trim().to_string(), val.trim().to_string()))
                }
                None => pairs.push((part.to_string(), String::new())),
            }
        }
    }
    for cookie in &applicable {
        if let Some(existing) = pairs.iter_mut().find(|(name, _)| name == &cookie.name) {
            existing.1 = cookie.value.clone();
        } else {
            pairs.push((cookie.name.clone(), cookie.value.clone()));
        }
    }
    let joined = pairs
        .into_iter()
        .map(|(name, val)| format!("{name}={val}"))
        .collect::<Vec<_>>()
        .join("; ");
    if let Ok(value) = HeaderValue::from_str(&joined) {
        headers.remove(reqwest::header::COOKIE);
        headers.insert(reqwest::header::COOKIE, value);
    }
}

fn version_str(v: http::Version) -> String {
    match v {
        http::Version::HTTP_09 => "HTTP/0.9",
        http::Version::HTTP_10 => "HTTP/1.0",
        http::Version::HTTP_11 => "HTTP/1.1",
        http::Version::HTTP_2 => "HTTP/2",
        http::Version::HTTP_3 => "HTTP/3",
        _ => "HTTP",
    }
    .to_string()
}

fn map_reqwest_error(e: reqwest::Error) -> HttpError {
    let detail = e.to_string();
    if e.is_timeout() {
        HttpError::Timeout(detail)
    } else if e.is_redirect() {
        HttpError::Redirect(detail)
    } else if e.is_connect() {
        let lower = detail.to_ascii_lowercase();
        if lower.contains("certificate") || lower.contains("tls") || lower.contains("ssl") {
            HttpError::Tls(detail)
        } else {
            HttpError::Connect(detail)
        }
    } else if e.is_body() || e.is_decode() {
        HttpError::Body(detail)
    } else if e.is_request() {
        HttpError::Request(detail)
    } else {
        HttpError::Other(detail)
    }
}

fn map_io_body_error(e: std::io::Error) -> HttpError {
    if e.kind() == std::io::ErrorKind::TimedOut {
        HttpError::Timeout(e.to_string())
    } else {
        HttpError::Body(e.to_string())
    }
}

/// Heuristic binary detection (RES-11): Content-Type families, common magic
/// bytes and control characters in the first 4 KiB.
fn looks_binary(bytes: &[u8], content_type: &str) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let ct = content_type.trim().to_ascii_lowercase();
    if ct.starts_with("text/")
        || ct.contains("json")
        || ct.contains("xml")
        || ct.contains("javascript")
        || ct.contains("ecmascript")
        || ct.contains("x-www-form-urlencoded")
        || ct.contains("graphql")
        || ct.contains("yaml")
        || ct.contains("csv")
    {
        return false;
    }
    if ct.starts_with("image/")
        || ct.starts_with("audio/")
        || ct.starts_with("video/")
        || ct.starts_with("font/")
        || ct.contains("octet-stream")
        || ct.contains("pdf")
        || ct.contains("zip")
        || ct.contains("gzip")
        || ct.contains("protobuf")
    {
        return true;
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"GIF8")
        || bytes.starts_with(b"%PDF-")
        || bytes.starts_with(b"PK\x03\x04")
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        return true;
    }
    let sample = &bytes[..bytes.len().min(4096)];
    sample
        .iter()
        .any(|&b| b == 0 || b < 0x09 || (b > 0x0d && b < 0x20 && b != 0x1b))
}

/// Extract the charset label from a `Content-Type` header value.
fn parse_charset(content_type: &str) -> Option<String> {
    content_type.split(';').skip(1).find_map(|part| {
        let part = part.trim();
        let (key, value) = part.split_once('=')?;
        if key.trim().eq_ignore_ascii_case("charset") {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        } else {
            None
        }
    })
}

fn decode_body(bytes: &[u8], charset_label: Option<&str>) -> (String, String, bool) {
    if let Some(label) = charset_label {
        if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
            let (decoded, used, had_errors) = encoding.decode(bytes);
            return (decoded.into_owned(), used.name().to_string(), had_errors);
        }
    }
    if let Some((encoding, _)) = encoding_rs::Encoding::for_bom(bytes) {
        let (decoded, used, had_errors) = encoding.decode(bytes);
        return (decoded.into_owned(), used.name().to_string(), had_errors);
    }
    let (decoded, used, had_errors) = encoding_rs::UTF_8.decode(bytes);
    (decoded.into_owned(), used.name().to_string(), had_errors)
}

/// Decode response bytes with an optional charset override (RES-18).
///
/// `override_label = None` follows the `Content-Type` charset, then BOM
/// sniffing / UTF-8. Returns `(text, charset_used, had_errors)`; when the
/// bytes are invalid for the chosen encoding, replacement characters are used
/// (`had_errors = true`) while the raw bytes remain available in Hex.
pub fn decode_text(
    bytes: &[u8],
    content_type: &str,
    override_label: Option<&str>,
) -> (String, String, bool) {
    let label = override_label
        .map(str::to_string)
        .or_else(|| parse_charset(content_type));
    decode_body(bytes, label.as_deref())
}

/// Read a decompression stream up to `limit + 1` bytes; returns the capped
/// bytes and whether the stream exceeded the limit (RES-18).
fn read_limited<R: Read>(reader: R, limit: usize) -> Result<(Vec<u8>, bool), String> {
    let mut reader = reader.take(limit as u64 + 1);
    let mut out = Vec::new();
    reader.read_to_end(&mut out).map_err(|e| e.to_string())?;
    let truncated = out.len() > limit;
    if truncated {
        out.truncate(limit);
    }
    Ok((out, truncated))
}

/// Decompress a single `Content-Encoding` layer with a hard output cap.
fn decompress_bytes(
    encoding: &str,
    input: &[u8],
    limit: usize,
) -> Result<(Vec<u8>, bool), String> {
    match encoding {
        "gzip" | "x-gzip" => {
            let decoder = flate2::read::GzDecoder::new(Cursor::new(input));
            read_limited(decoder, limit)
        }
        "deflate" => {
            let zlib = flate2::read::ZlibDecoder::new(Cursor::new(input));
            match read_limited(zlib, limit) {
                Ok(out) => Ok(out),
                Err(_) => {
                    let raw = flate2::read::DeflateDecoder::new(Cursor::new(input));
                    read_limited(raw, limit)
                }
            }
        }
        "br" => {
            let decoder = brotli::Decompressor::new(Cursor::new(input), 4096);
            read_limited(decoder, limit)
        }
        "zstd" => {
            let decoder = zstd::stream::read::Decoder::new(Cursor::new(input))
                .map_err(|err| format!("ZSTD 解码器初始化失败：{err}"))?;
            read_limited(decoder, limit)
        }
        other => Err(format!("不支持的 Content-Encoding `{other}`")),
    }
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use apilogue_core::{Body, FormField, Method, RequestSpec};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn dangerous_url_schemes_are_rejected_by_http_transport() {
        for url in [
            "file:///C:/Windows/win.ini",
            "data:text/plain,hello",
            "ftp://example.com/x",
        ] {
            let mut spec = apilogue_core::RequestSpec::new(apilogue_core::Method::Get, url);
            spec.allow_dangerous_protocols = true;
            let (prepared, warnings) =
                apilogue_core::prepare(&spec, &std::collections::BTreeMap::new()).unwrap();
            assert!(warnings.iter().any(|w| w.contains("SEC-09")), "{warnings:?}");
            let err = send(&prepared).unwrap_err();
            let message = err.to_string();
            assert!(
                message.contains("仅支持 http / https"),
                "message={message}"
            );
            assert!(message.contains("SEC-09"), "message={message}");
        }
    }

    #[test]
    fn header_map_preserves_duplicate_headers_and_custom_content_type() {
        let map = header_map(&[
            ("X-Tag".into(), "alpha".into()),
            ("X-Tag".into(), "beta".into()),
            ("Content-Type".into(), "application/x-custom".into()),
        ])
        .unwrap();
        let tags: Vec<&str> = map
            .get_all("x-tag")
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert_eq!(tags, vec!["alpha", "beta"]);
        let content_types: Vec<&str> = map
            .get_all("content-type")
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert_eq!(content_types, vec!["application/x-custom"]);
    }

    #[derive(Debug)]
    struct Captured {
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl Captured {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }
    }

    fn read_request(stream: &mut TcpStream) -> Captured {
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 1024];
        let header_end;
        loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                header_end = buf.len();
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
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
        Captured {
            method,
            target,
            headers,
            body,
        }
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    /// Start a one-shot local HTTP server, returning its base URL and a receiver
    /// with the captured request.
    fn one_shot_server(
        response: Vec<u8>,
    ) -> (String, mpsc::Receiver<Captured>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let captured = read_request(&mut stream);
                let _ = tx.send(captured);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), rx, handle)
    }

    fn raw_response(status_line: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("{status_line}\r\n");
        for (k, v) in headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn base_request(method: Method, url: String) -> PreparedRequest {
        PreparedRequest {
            method,
            url,
            headers: vec![("Accept".into(), "application/json".into())],
            body: None,
            stream_body: None,
            collect_timeline: false,
            timeout: Duration::from_secs(5),
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: None,
            proxy_bypass: None,
            http_version: "auto".into(),
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            digest_auth: None,
            ntlm_auth: None,
        }
    }

    #[test]
    fn redirects_are_followed_by_default() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut targets = Vec::new();
            for response in [
                raw_response("HTTP/1.1 302 Found", &[("Location", "/final")], b""),
                raw_response(
                    "HTTP/1.1 200 OK",
                    &[("Content-Type", "text/plain")],
                    b"done",
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let captured = read_request(&mut stream);
                targets.push(captured.target);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            targets
        });

        let res = send(&base_request(Method::Get, format!("http://{addr}/start"))).unwrap();
        let targets = handle.join().unwrap();
        assert_eq!(targets, vec!["/start".to_string(), "/final".to_string()]);
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "done");
        assert_eq!(res.redirects.len(), 1);
        let hop = &res.redirects[0];
        assert_eq!(hop.status, 302);
        assert_eq!(hop.status_text, "Found");
        assert_eq!(hop.location, "/final");
        assert!(hop.url.ends_with("/start"), "url={}", hop.url);
        assert!(hop.target_url.ends_with("/final"), "target={}", hop.target_url);
        assert!(res.set_cookies.is_empty());
        assert!(res.headers_bytes_len > 0);
        assert!(res.ttfb_ms + res.download_ms <= res.elapsed_ms as u64 + 1);
    }

    #[test]
    fn digest_challenge_retries_once_with_valid_authorization() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut captured = Vec::new();
            {
                let (mut stream, _) = listener.accept().unwrap();
                captured.push(read_request(&mut stream));
                let response = raw_response(
                    "HTTP/1.1 401 Unauthorized",
                    &[(
                        "WWW-Authenticate",
                        "Digest realm=\"apilogue\", qop=\"auth\", nonce=\"nonce-1\", algorithm=SHA-256, opaque=\"op-1\"",
                    )],
                    b"auth required",
                );
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                let authorized = request
                    .header("authorization")
                    .map(|value| value.starts_with("Digest "))
                    .unwrap_or(false);
                captured.push(request);
                let response = raw_response(
                    "HTTP/1.1 200 OK",
                    &[("Content-Type", "text/plain")],
                    if authorized { b"digest-ok" } else { b"missing" },
                );
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            captured
        });

        let mut req = base_request(Method::Get, format!("http://{addr}/secret?a=1"));
        req.digest_auth = Some(apilogue_core::DigestCredentials {
            username: "alice".into(),
            password: "s3cret".into(),
        });
        let res = send(&req).unwrap();
        let captured = handle.join().unwrap();
        assert_eq!(captured.len(), 2);
        assert!(captured[0].header("authorization").is_none());
        let auth = captured[1].header("authorization").expect("digest Authorization");
        assert!(auth.starts_with("Digest username=\"alice\""), "{auth}");
        assert!(auth.contains("realm=\"apilogue\""), "{auth}");
        assert!(auth.contains("nonce=\"nonce-1\""), "{auth}");
        assert!(auth.contains("uri=\"/secret?a=1\""), "{auth}");
        assert!(auth.contains("algorithm=SHA-256"), "{auth}");
        assert!(auth.contains("qop=auth"), "{auth}");
        assert!(auth.contains("nc=00000001"), "{auth}");
        assert!(auth.contains("cnonce=\""), "{auth}");
        assert!(auth.contains("opaque=\"op-1\""), "{auth}");
        assert!(auth.contains("response=\""), "{auth}");
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "digest-ok");
    }

    #[test]
    fn ntlm_handshake_sends_type1_then_type3_after_challenge() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut captured = Vec::new();
            // 1. Initial request -> 401 NTLM (no token).
            {
                let (mut stream, _) = listener.accept().unwrap();
                captured.push(read_request(&mut stream));
                let response = raw_response(
                    "HTTP/1.1 401 Unauthorized",
                    &[("WWW-Authenticate", "NTLM")],
                    b"auth required",
                );
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            // 2. Type 1 -> 401 with Type 2 challenge.
            let type2 = {
                let mut msg = Vec::new();
                msg.extend_from_slice(b"NTLMSSP\0");
                msg.extend_from_slice(&2u32.to_le_bytes());
                msg.extend_from_slice(&0u16.to_le_bytes());
                msg.extend_from_slice(&0u16.to_le_bytes());
                msg.extend_from_slice(&48u32.to_le_bytes());
                msg.extend_from_slice(&0x0088_8205u32.to_le_bytes());
                msg.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
                msg.extend_from_slice(&[0u8; 8]);
                msg.extend_from_slice(&0u16.to_le_bytes());
                msg.extend_from_slice(&0u16.to_le_bytes());
                msg.extend_from_slice(&48u32.to_le_bytes());
                msg
            };
            {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                let auth = request.header("authorization").unwrap_or("").to_string();
                assert!(auth.starts_with("NTLM "), "{auth}");
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(auth[5..].trim())
                    .unwrap();
                assert_eq!(&decoded[..8], b"NTLMSSP\0");
                assert_eq!(u32::from_le_bytes([decoded[8], decoded[9], decoded[10], decoded[11]]), 1);
                captured.push(request);
                let challenge = format!(
                    "NTLM {}",
                    base64::engine::general_purpose::STANDARD.encode(&type2)
                );
                let response = raw_response(
                    "HTTP/1.1 401 Unauthorized",
                    &[("WWW-Authenticate", challenge.as_str())],
                    b"challenge",
                );
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            // 3. Type 3 -> 200.
            {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                let auth = request.header("authorization").unwrap_or("").to_string();
                assert!(auth.starts_with("NTLM "), "{auth}");
                let decoded = base64::engine::general_purpose::STANDARD
                    .decode(auth[5..].trim())
                    .unwrap();
                assert_eq!(&decoded[..8], b"NTLMSSP\0");
                assert_eq!(u32::from_le_bytes([decoded[8], decoded[9], decoded[10], decoded[11]]), 3);
                captured.push(request);
                let response = raw_response(
                    "HTTP/1.1 200 OK",
                    &[("Content-Type", "text/plain")],
                    b"ntlm-ok",
                );
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            captured
        });

        let mut req = base_request(Method::Get, format!("http://{addr}/ntlm"));
        req.ntlm_auth = Some(apilogue_core::NtlmCredentials {
            username: "DOMAIN\\alice".into(),
            password: "Password123".into(),
        });
        let res = send(&req).unwrap();
        let captured = handle.join().unwrap();
        assert_eq!(captured.len(), 3);
        assert!(captured[0].header("authorization").is_none());
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "ntlm-ok");
    }

    #[test]
    fn redirect_and_final_set_cookie_headers_keep_their_response_urls() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for response in [
                raw_response(
                    "HTTP/1.1 302 Found",
                    &[("Location", "/final"), ("Set-Cookie", "sid=abc; Path=/")],
                    b"",
                ),
                raw_response(
                    "HTTP/1.1 200 OK",
                    &[
                        ("Content-Type", "text/plain"),
                        ("Set-Cookie", "pref=dark; Path=/app; Max-Age=60"),
                        ("Set-Cookie", "theme=light"),
                    ],
                    b"ok",
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = read_request(&mut stream);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
        });

        let res = send(&base_request(Method::Get, format!("http://{addr}/start"))).unwrap();
        handle.join().unwrap();
        assert_eq!(res.set_cookies.len(), 3);
        assert!(res.set_cookies[0].url.ends_with("/start"));
        assert_eq!(res.set_cookies[0].value, "sid=abc; Path=/");
        assert!(res.set_cookies[1].url.ends_with("/final"));
        assert_eq!(res.set_cookies[1].value, "pref=dark; Path=/app; Max-Age=60");
        assert_eq!(res.set_cookies[2].value, "theme=light");
        // The final response headers still list both final cookies.
        assert_eq!(
            res.headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
                .count(),
            2
        );
    }

    #[test]
    fn redirect_302_post_becomes_get_without_body_or_entity_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut captured = Vec::new();
            for response in [
                raw_response("HTTP/1.1 302 Found", &[("Location", "/next")], b""),
                raw_response(
                    "HTTP/1.1 200 OK",
                    &[("Content-Type", "text/plain")],
                    b"ok",
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                captured.push(read_request(&mut stream));
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            captured
        });
        let mut req = base_request(Method::Post, format!("http://{addr}/start"));
        req.headers
            .push(("Content-Type".into(), "application/json".into()));
        req.body = Some(b"{\"a\":1}".to_vec());
        let res = send(&req).unwrap();
        let captured = handle.join().unwrap();
        assert_eq!(captured.len(), 2);
        assert_eq!(captured[0].method, "POST");
        assert_eq!(captured[0].body, b"{\"a\":1}");
        assert_eq!(captured[1].method, "GET");
        assert_eq!(captured[1].target, "/next");
        assert!(captured[1].body.is_empty());
        assert_eq!(captured[1].header("content-type"), None);
        assert_eq!(res.status, 200);
        assert_eq!(res.redirects.len(), 1);
        assert_eq!(res.redirects[0].status, 302);
        assert_eq!(res.redirects[0].target_url, format!("http://{addr}/next"));
    }

    #[test]
    fn redirect_307_preserves_post_method_body_and_cross_origin_strips_auth() {
        // First origin answers 307 to the second origin.
        let listener_a = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr_a = listener_a.local_addr().unwrap();
        let listener_b = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr_b = listener_b.local_addr().unwrap();
        let handle_a = thread::spawn(move || {
            let (mut stream, _) = listener_a.accept().unwrap();
            let captured = read_request(&mut stream);
            let response = raw_response(
                "HTTP/1.1 307 Temporary Redirect",
                &[("Location", &format!("http://{addr_b}/keep"))],
                b"",
            );
            let _ = stream.write_all(&response);
            let _ = stream.flush();
            captured
        });
        let handle_b = thread::spawn(move || {
            let (mut stream, _) = listener_b.accept().unwrap();
            let captured = read_request(&mut stream);
            let response = raw_response(
                "HTTP/1.1 200 OK",
                &[("Content-Type", "text/plain")],
                b"kept",
            );
            let _ = stream.write_all(&response);
            let _ = stream.flush();
            captured
        });
        let mut req = base_request(Method::Post, format!("http://{addr_a}/start"));
        req.headers
            .push(("Content-Type".into(), "application/json".into()));
        req.headers
            .push(("Authorization".into(), "Bearer secret".into()));
        req.headers.push(("Cookie".into(), "sid=1".into()));
        req.body = Some(b"{\"keep\":true}".to_vec());
        let res = send(&req).unwrap();
        let captured_a = handle_a.join().unwrap();
        let captured_b = handle_b.join().unwrap();
        assert_eq!(captured_a.method, "POST");
        assert_eq!(captured_a.header("authorization"), Some("Bearer secret"));
        assert_eq!(captured_b.method, "POST");
        assert_eq!(captured_b.target, "/keep");
        assert_eq!(captured_b.body, b"{\"keep\":true}");
        assert_eq!(captured_b.header("content-type"), Some("application/json"));
        assert_eq!(captured_b.header("authorization"), None);
        assert_eq!(captured_b.header("cookie"), None);
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "kept");
        assert_eq!(res.redirects.len(), 1);
        assert_eq!(res.redirects[0].status, 307);
    }

    #[test]
    fn redirects_can_be_disabled() {
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 302 Found",
            &[("Location", "/final")],
            b"",
        ));
        let mut req = base_request(Method::Get, format!("{base}/start"));
        req.follow_redirects = false;
        let res = send(&req).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.status, 302);
        assert_eq!(res.status_text, "Found");
        assert!(res
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("location") && v == "/final"));
    }

    #[test]
    fn max_redirects_limit_is_respected() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = read_request(&mut stream);
                let _ = stream.write_all(&raw_response(
                    "HTTP/1.1 302 Found",
                    &[("Location", "/loop")],
                    b"",
                ));
                let _ = stream.flush();
            }
        });
        let mut req = base_request(Method::Get, format!("http://{addr}/start"));
        req.max_redirects = 1;
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Redirect(_)), "{err:?}");
        assert!(err.to_string().contains("超过最大重定向次数（1）"), "{err}");
        handle.join().unwrap();
    }

    #[test]
    fn proxy_resolution_prefers_custom_env_and_respects_no_proxy() {
        let env = ProxyEnvironment {
            http: Some("http://127.0.0.1:8888".into()),
            https: Some("http://127.0.0.1:9443".into()),
            all: Some("socks5://127.0.0.1:1080".into()),
            no_proxy: Some(
                "localhost, .internal.example, api.example.com:8443, 10.0.0.1, [::1]".into(),
            ),
        };
        assert_eq!(
            resolve_proxy("https://example.org/a", None, &env),
            ProxyChoice::Proxy("http://127.0.0.1:9443".into())
        );
        assert_eq!(
            resolve_proxy("http://example.org/a", None, &env),
            ProxyChoice::Proxy("http://127.0.0.1:8888".into())
        );
        assert_eq!(
            resolve_proxy("ftp://example.org/a", None, &env),
            ProxyChoice::System
        );
        let empty = ProxyEnvironment::default();
        assert_eq!(
            resolve_proxy("https://example.org/a", None, &empty),
            ProxyChoice::System
        );
        // Custom request proxy wins over env proxies.
        assert_eq!(
            resolve_proxy(
                "https://example.org/a",
                Some(" http://127.0.0.1:7890 "),
                &env
            ),
            ProxyChoice::Proxy("http://127.0.0.1:7890".into())
        );
        // Blank custom proxy falls back to env.
        assert_eq!(
            resolve_proxy("https://example.org/a", Some("   "), &env),
            ProxyChoice::Proxy("http://127.0.0.1:9443".into())
        );
        // NO_PROXY bypasses both custom and env proxies.
        assert_eq!(
            resolve_proxy("http://svc.internal.example/a", Some("http://127.0.0.1:7890"), &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("http://localhost:3000/a", Some("http://127.0.0.1:7890"), &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("https://api.example.com:8443/a", None, &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("https://api.example.com/a", None, &env),
            ProxyChoice::Proxy("http://127.0.0.1:9443".into())
        );
        assert_eq!(
            resolve_proxy("https://api.example.com:9443/a", None, &env),
            ProxyChoice::Proxy("http://127.0.0.1:9443".into())
        );
        assert_eq!(
            resolve_proxy("http://10.0.0.1/a", Some("http://127.0.0.1:7890"), &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("http://[::1]:8080/a", None, &env),
            ProxyChoice::Direct
        );
        // ALL_PROXY fallback + wildcard NO_PROXY.
        let all_only = ProxyEnvironment {
            http: None,
            https: None,
            all: Some("socks5://127.0.0.1:1080".into()),
            no_proxy: Some("*".into()),
        };
        assert_eq!(
            resolve_proxy("https://example.org/a", None, &all_only),
            ProxyChoice::Direct
        );
        let all_env = ProxyEnvironment {
            http: None,
            https: None,
            all: Some("socks5://127.0.0.1:1080".into()),
            no_proxy: None,
        };
        assert_eq!(
            resolve_proxy("https://example.org/a", None, &all_env),
            ProxyChoice::Proxy("socks5://127.0.0.1:1080".into())
        );
        // Proxy auth / percent decoding helpers.
        assert_eq!(percent_decode("p%40ss%3A1"), "p@ss:1");
        assert!(proxy_with_auth("http://user:p%40ss@127.0.0.1:7890").is_ok());
        assert!(proxy_with_auth("http://127.0.0.1:7890").is_ok());
        assert!(proxy_with_auth("http://[bad").is_err());
    }

    #[test]
    fn proxy_bypass_merges_with_env_and_forces_direct_connections() {
        let mut env = ProxyEnvironment {
            no_proxy: Some("existing.local".into()),
            ..Default::default()
        };
        apply_proxy_bypass(&mut env, Some(" localhost, .corp.internal "));
        assert_eq!(
            env.no_proxy.as_deref(),
            Some("existing.local,localhost, .corp.internal")
        );
        assert_eq!(
            resolve_proxy("http://api.corp.internal/v1", None, &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("http://localhost:8080/", Some("http://proxy:7890"), &env),
            ProxyChoice::Direct
        );
        assert_eq!(
            resolve_proxy("https://public.example.com/", Some("http://proxy:7890"), &env),
            ProxyChoice::Proxy("http://proxy:7890".into())
        );

        let mut no_env = ProxyEnvironment::default();
        apply_proxy_bypass(&mut no_env, Some(".internal"));
        assert_eq!(no_env.no_proxy.as_deref(), Some(".internal"));
        apply_proxy_bypass(&mut no_env, Some("   "));
        assert_eq!(no_env.no_proxy.as_deref(), Some(".internal"));
        apply_proxy_bypass(&mut no_env, None);
        assert_eq!(no_env.no_proxy.as_deref(), Some(".internal"));
    }

    #[test]
    fn pac_directives_parse_fetch_and_bypass_matching() {
        assert_eq!(
            parse_pac_result("PROXY 127.0.0.1:7890; DIRECT"),
            Ok(PacDecision::Proxy("http://127.0.0.1:7890".into()))
        );
        assert_eq!(
            parse_pac_result("  DIRECT  "),
            Ok(PacDecision::Direct)
        );
        assert_eq!(
            parse_pac_result("HTTP proxy.local:8080"),
            Ok(PacDecision::Proxy("http://proxy.local:8080".into()))
        );
        assert_eq!(
            parse_pac_result("HTTPS secure.local:8443"),
            Ok(PacDecision::Proxy("https://secure.local:8443".into()))
        );
        // Unsupported SOCKS is skipped when a supported fallback follows.
        assert_eq!(
            parse_pac_result("SOCKS5 127.0.0.1:1080; PROXY 127.0.0.1:7890"),
            Ok(PacDecision::Proxy("http://127.0.0.1:7890".into()))
        );
        let socks_only = parse_pac_result("SOCKS5 127.0.0.1:1080").unwrap_err();
        assert!(socks_only.contains("SOCKS"), "{socks_only}");
        assert!(parse_pac_result("").is_err());
        assert!(parse_pac_result("PROXY").is_err());

        // Load PAC from a local file and report readable errors.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-pac-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pac = dir.join("proxy.pac");
        let script = "function FindProxyForURL(url, host) { return 'DIRECT'; }";
        std::fs::write(&pac, script).unwrap();
        assert_eq!(
            fetch_pac_script(pac.to_str().unwrap()).unwrap(),
            script
        );
        let missing = fetch_pac_script(dir.join("missing.pac").to_str().unwrap()).unwrap_err();
        assert!(missing.contains("无法读取 PAC 脚本"), "{missing}");
        assert!(fetch_pac_script("   ").is_err());
        let _ = std::fs::remove_dir_all(&dir);

        // Bypass matching respects extra rules and ignores public hosts.
        assert!(url_bypasses_proxy(
            "http://localhost:8080/api",
            Some("localhost")
        ));
        assert!(url_bypasses_proxy(
            "https://api.corp.internal/v1",
            Some(".internal")
        ));
        assert!(!url_bypasses_proxy(
            "https://public.example.invalid/v1",
            Some("localhost, .internal")
        ));
    }

    #[test]
    fn private_redirects_emit_security_note_and_unsafe_redirect_schemes_are_rejected() {
        // Redirect to another loopback port → response carries a SEC-09 note.
        let final_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let final_addr = final_listener.local_addr().unwrap();
        let final_handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = final_listener.accept() {
                let _ = read_request(&mut stream);
                let _ = stream.write_all(&raw_response("HTTP/1.1 200 OK", &[], b"ok"));
                let _ = stream.flush();
            }
        });
        let redirect_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let redirect_addr = redirect_listener.local_addr().unwrap();
        let location = format!("http://{final_addr}/private-target");
        let redirect_handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = redirect_listener.accept() {
                let _ = read_request(&mut stream);
                let _ = stream.write_all(&raw_response(
                    "HTTP/1.1 302 Found",
                    &[("Location", location.as_str())],
                    b"",
                ));
                let _ = stream.flush();
            }
        });
        let req = base_request(Method::Get, format!("http://{redirect_addr}/start"));
        let data = send(&req).unwrap();
        assert_eq!(data.status, 200);
        assert_eq!(data.redirects.len(), 1);
        let note = data
            .redirect_security_note
            .as_deref()
            .expect("private redirect note");
        assert!(note.contains("重定向目标为本地 / 内网地址"), "{note}");
        assert!(note.contains("/private-target"), "{note}");
        redirect_handle.join().unwrap();
        final_handle.join().unwrap();

        // Redirect response with a dangerous scheme is blocked explicitly.
        let unsafe_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let unsafe_addr = unsafe_listener.local_addr().unwrap();
        let unsafe_handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = unsafe_listener.accept() {
                let _ = read_request(&mut stream);
                let _ = stream.write_all(&raw_response(
                    "HTTP/1.1 302 Found",
                    &[("Location", "file:///etc/passwd")],
                    b"",
                ));
                let _ = stream.flush();
            }
        });
        let req = base_request(Method::Get, format!("http://{unsafe_addr}/start"));
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Redirect(_)), "{err:?}");
        let msg = err.to_string();
        assert!(msg.contains("拒绝重定向到不支持的协议"), "{msg}");
        assert!(msg.contains("file"), "{msg}");
        unsafe_handle.join().unwrap();

        // Host/address classification helpers.
        for url in [
            "http://localhost/a",
            "http://foo.localhost/a",
            "http://10.0.0.8/a",
            "http://192.168.1.20/a",
            "http://172.16.5.4/a",
            "http://[::1]/a",
            "http://169.254.169.254/latest",
            "http://100.64.1.2/a",
            "http://service.internal/a",
        ] {
            let parsed = reqwest::Url::parse(url).unwrap();
            assert!(is_local_or_private_host(&parsed), "{url}");
        }
        for url in [
            "https://example.com/a",
            "http://8.8.8.8/a",
            "http://172.32.0.1/a",
            "http://[2001:4860:4860::8888]/",
        ] {
            let parsed = reqwest::Url::parse(url).unwrap();
            assert!(!is_local_or_private_host(&parsed), "{url}");
        }
    }

    #[test]
    fn get_json_success_returns_decoded_response() {
        let body = br#"{"ok":true,"name":"Apilogue"}"#;
        let (base, rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[
                ("Content-Type", "application/json; charset=utf-8"),
                ("X-Test", "hello"),
                ("Set-Cookie", "sid=abc; Path=/"),
            ],
            body,
        ));

        let req = base_request(Method::Get, format!("{base}/v1/users?page=2"));
        let res = send(&req).expect("request should succeed");
        let captured = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        handle.join().unwrap();

        assert_eq!(captured.method, "GET");
        assert_eq!(captured.target, "/v1/users?page=2");
        assert_eq!(captured.header("accept"), Some("application/json"));
        assert_eq!(
            captured.header("accept-encoding"),
            Some("gzip, deflate, br, zstd"),
            "transport should request compressed responses by default"
        );
        assert_eq!(res.status, 200);
        assert_eq!(res.status_text, "OK");
        assert_eq!(res.http_version, "HTTP/1.1");
        assert_eq!(res.body_text, r#"{"ok":true,"name":"Apilogue"}"#);
        assert_eq!(res.body_bytes_len, body.len());
        assert!(res.charset.eq_ignore_ascii_case("utf-8"));
        assert!(res.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-test") && v == "hello"));
        assert!(res.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("set-cookie") && v == "sid=abc; Path=/"));
        assert!(res.elapsed_ms < 5_000);
    }

    #[test]
    fn post_sends_headers_and_json_body_and_decodes_gbk() {
        let (gbk, _, _) = encoding_rs::GBK.encode("创建成功");
        let response = raw_response(
            "HTTP/1.1 201 Created",
            &[("Content-Type", "text/plain; charset=gbk")],
            &gbk,
        );
        let (base, rx, handle) = one_shot_server(response);

        let mut req = base_request(Method::Post, format!("{base}/v1/users"));
        req.headers.push(("Content-Type".into(), "application/json".into()));
        req.headers.push(("X-Tenant-Id".into(), "acme-labs".into()));
        req.body = Some(r#"{"name":"林知夏"}"#.as_bytes().to_vec());

        let res = send(&req).expect("request should succeed");
        let captured = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        handle.join().unwrap();

        assert_eq!(captured.method, "POST");
        assert_eq!(captured.header("content-type"), Some("application/json"));
        assert_eq!(captured.header("x-tenant-id"), Some("acme-labs"));
        assert_eq!(String::from_utf8(captured.body).unwrap(), r#"{"name":"林知夏"}"#);

        assert_eq!(res.status, 201);
        assert_eq!(res.status_text, "Created");
        assert_eq!(res.body_text, "创建成功");
        assert!(res.charset.eq_ignore_ascii_case("gbk"), "charset={}", res.charset);
    }

    #[test]
    fn non_2xx_status_is_still_a_successful_http_exchange() {
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 404 Not Found",
            &[("Content-Type", "text/plain")],
            b"missing",
        ));
        let res = send(&base_request(Method::Get, format!("{base}/nope"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.status, 404);
        assert_eq!(res.status_text, "Not Found");
        assert_eq!(res.body_text, "missing");
    }

    #[test]
    fn timeout_is_reported() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            if let Ok((_stream, _)) = listener.accept() {
                thread::sleep(Duration::from_millis(700));
            }
        });

        let mut req = base_request(Method::Get, format!("http://{addr}/slow"));
        req.timeout = Duration::from_millis(150);
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Timeout(_)), "got {err:?}");
        assert!(err.to_string().contains("超时"));
        handle.join().unwrap();
    }

    #[test]
    fn connection_refused_is_connect_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let req = base_request(Method::Get, format!("http://{addr}/"));
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Connect(_)), "got {err:?}");
    }

    #[test]
    fn charset_parser_handles_quotes_and_case() {
        assert_eq!(parse_charset("text/html; Charset=\"GBK\""), Some("GBK".into()));
        assert_eq!(parse_charset("application/json"), None);
        assert_eq!(parse_charset("text/plain; charset="), None);
    }

    #[test]
    fn invalid_header_value_is_rejected() {
        let mut req = base_request(Method::Get, "http://127.0.0.1:1/".into());
        req.headers.push(("X-Bad".into(), "line\nbreak".into()));
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::InvalidHeader { .. }), "got {err:?}");
    }

    #[test]
    fn oversized_body_is_truncated_and_binary_is_detected() {
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[("Content-Type", "application/octet-stream")],
            &vec![b'A'; 200],
        ));
        let res = send_with_limit(&base_request(Method::Get, format!("{base}/big")), 100).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        let _ = handle.join();
        assert!(res.body_truncated);
        assert!(res.is_binary);
        assert_eq!(res.body_bytes_len, 100);
        assert_eq!(res.body_bytes.len(), 100);
        assert!(res.body_bytes.iter().all(|&b| b == b'A'));

        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[("Content-Type", "text/plain; charset=utf-8")],
            b"hello world",
        ));
        let res = send_with_limit(&base_request(Method::Get, format!("{base}/small")), 100).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        let _ = handle.join();
        assert!(!res.body_truncated);
        assert!(!res.is_binary);
        assert_eq!(res.body_text, "hello world");
        assert_eq!(res.body_bytes_len, 11);
    }

    #[test]
    fn gzip_response_is_decompressed_and_capped_against_bombs() {
        use flate2::write::GzEncoder;
        use flate2::Compression;
        use std::io::Write as _;

        let plain = vec![b'a'; 50_000];
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&plain).unwrap();
        let gz = encoder.finish().unwrap();
        assert!(gz.len() < 2_000, "gzip should compress very well");
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[
                ("Content-Type", "text/plain; charset=utf-8"),
                ("Content-Encoding", "gzip"),
            ],
            &gz,
        ));
        let res = send_with_limit(&base_request(Method::Get, format!("{base}/bomb")), 1024).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        let _ = handle.join();
        assert!(res.body_truncated);
        assert_eq!(res.body_bytes_len, 1024);
        assert_eq!(res.wire_bytes_len, gz.len());
        assert_eq!(res.encodings, vec!["gzip".to_string()]);
        assert!(res.encoding_note.is_none());
        assert!(res
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("content-encoding") && v == "gzip"));
        assert_eq!(res.body_text, "a".repeat(1024));
        assert!(!res.is_binary);
    }

    #[test]
    fn deflate_brotli_zstd_and_unknown_encodings_are_handled_with_fallback() {
        use flate2::write::{DeflateEncoder, ZlibEncoder};
        use flate2::Compression;
        use std::io::Write as _;

        let plain = b"compressed payload from server";
        let ct = ("Content-Type", "text/plain; charset=utf-8");

        // zlib-wrapped deflate.
        let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
        z.write_all(plain).unwrap();
        let zlib = z.finish().unwrap();
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "deflate")],
            &zlib,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/zlib"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_text, "compressed payload from server");
        assert_eq!(res.wire_bytes_len, zlib.len());
        assert_eq!(res.body_bytes_len, plain.len());
        assert_eq!(res.encodings, vec!["deflate".to_string()]);
        assert!(res.encoding_note.is_none());

        // Raw deflate (no zlib header) fallback.
        let mut d = DeflateEncoder::new(Vec::new(), Compression::default());
        d.write_all(plain).unwrap();
        let raw = d.finish().unwrap();
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "deflate")],
            &raw,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/raw"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_text, "compressed payload from server");
        assert_eq!(res.wire_bytes_len, raw.len());

        // Brotli.
        let mut br = Vec::new();
        {
            let mut writer = brotli::CompressorWriter::new(&mut br, 4096, 5, 22);
            writer.write_all(plain).unwrap();
        }
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "br")],
            &br,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/br"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_text, "compressed payload from server");
        assert_eq!(res.wire_bytes_len, br.len());
        assert_eq!(res.encodings, vec!["br".to_string()]);

        // Zstandard (single frame).
        let zstd_bytes = zstd::stream::encode_all(&plain[..], 3).unwrap();
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "zstd")],
            &zstd_bytes,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/zstd"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_text, "compressed payload from server");
        assert_eq!(res.wire_bytes_len, zstd_bytes.len());
        assert_eq!(res.body_bytes_len, plain.len());
        assert_eq!(res.encodings, vec!["zstd".to_string()]);
        assert!(res.encoding_note.is_none());

        // Zstandard output is capped just like gzip / brotli (decompression bomb guard).
        let big = vec![b'a'; 4096];
        let big_zstd = zstd::stream::encode_all(&big[..], 3).unwrap();
        let (capped, truncated) = decompress_bytes("zstd", &big_zstd, 512).unwrap();
        assert_eq!(capped.len(), 512);
        assert!(truncated);

        // Unknown encoding (compress) keeps raw bytes and reports a readable note.
        let unsupported = b"compress-not-supported";
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "compress")],
            unsupported,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/compress"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_text, "compress-not-supported");
        assert_eq!(res.body_bytes, unsupported.to_vec());
        assert_eq!(res.encodings, vec!["compress".to_string()]);
        assert_eq!(res.wire_bytes_len, unsupported.len());
        let note = res.encoding_note.expect("fallback note");
        assert!(
            note.contains("COMPRESS") && note.contains("回退原始字节"),
            "{note}"
        );

        // Corrupt zstd also falls back to the raw payload with a note.
        let bad_zstd = b"not-really-zstd";
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "zstd")],
            bad_zstd,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/bad-zstd"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_bytes, bad_zstd.to_vec());
        let note = res.encoding_note.expect("zstd failure note");
        assert!(note.contains("ZSTD") && note.contains("回退原始字节"), "{note}");

        // Corrupt gzip likewise falls back to the raw payload.
        let corrupt = b"not-really-gzip";
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[ct, ("Content-Encoding", "gzip")],
            corrupt,
        ));
        let res = send(&base_request(Method::Get, format!("{base}/bad"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.body_bytes, corrupt.to_vec());
        let note = res.encoding_note.expect("gzip failure note");
        assert!(note.contains("GZIP") && note.contains("回退原始字节"), "{note}");
    }

    #[test]
    fn manual_charset_override_and_decode_errors_are_reported() {
        let (gbk, _, _) = encoding_rs::GBK.encode("你好，Apilogue");
        let ct = "text/plain; charset=gbk";
        let (text, used, err) = decode_text(&gbk, ct, None);
        assert_eq!(text, "你好，Apilogue");
        assert!(used.eq_ignore_ascii_case("gbk"), "used={used}");
        assert!(!err);

        // Forcing UTF-8 on GBK bytes reports decode errors with replacement chars.
        let (text, used, err) = decode_text(&gbk, ct, Some("utf-8"));
        assert!(text.contains('\u{FFFD}'), "{text}");
        assert!(used.eq_ignore_ascii_case("utf-8"));
        assert!(err);

        let (text, used, err) = decode_text(&gbk, ct, Some("gb18030"));
        assert_eq!(text, "你好，Apilogue");
        assert!(used.eq_ignore_ascii_case("gb18030"));
        assert!(!err);

        let (_, used, _) = decode_text(&gbk, ct, Some("windows-1252"));
        assert!(used.eq_ignore_ascii_case("windows-1252"));

        // No charset in Content-Type → BOM sniffing then UTF-8 fallback.
        let mut bom_text = vec![0xEF, 0xBB, 0xBF];
        bom_text.extend_from_slice("ok".as_bytes());
        let (text, used, err) = decode_text(&bom_text, "text/plain", None);
        assert_eq!(text, "ok");
        assert!(used.eq_ignore_ascii_case("utf-8"));
        assert!(!err);
    }

    #[test]
    fn custom_tls_certificate_helpers_split_pem_and_report_errors() {
        // PEM splitting: certificate blocks + PKCS#8 key.
        let pem = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n\
-----BEGIN PRIVATE KEY-----\nMIIE\n-----END PRIVATE KEY-----\n";
        let (certs, key) = split_client_pem(pem).unwrap();
        assert!(certs.contains("BEGIN CERTIFICATE"));
        assert!(certs.ends_with('\n'));
        assert!(key.starts_with("-----BEGIN PRIVATE KEY-----"));
        assert!(key.ends_with("-----END PRIVATE KEY-----\n"));

        assert!(split_client_pem("no pem here").unwrap_err().contains("CERTIFICATE"));
        let legacy_key = "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n\
-----BEGIN RSA PRIVATE KEY-----\nB\n-----END RSA PRIVATE KEY-----\n";
        assert!(split_client_pem(legacy_key).unwrap_err().contains("PKCS#8"));
        let missing_end = "-----BEGIN CERTIFICATE-----\nA\n";
        assert!(split_client_pem(missing_end).unwrap_err().contains("未闭合"));
        let missing_key = "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n";
        assert!(split_client_pem(missing_key).unwrap_err().contains("PRIVATE KEY"));

        // CA loading errors.
        let missing_ca = std::env::temp_dir().join(format!(
            "apilogue-missing-ca-{}.pem",
            std::process::id()
        ));
        let err = load_ca_certificates(missing_ca.to_string_lossy().as_ref()).unwrap_err();
        assert!(err.to_string().contains("无法读取自定义 CA 证书文件"));

        let dir = std::env::temp_dir().join(format!("apilogue-tls-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty_ca = dir.join("empty-ca.pem");
        std::fs::write(&empty_ca, "not a cert").unwrap();
        let err = load_ca_certificates(empty_ca.to_string_lossy().as_ref()).unwrap_err();
        assert!(err.to_string().contains("未找到 CERTIFICATE PEM 块"));
        let broken_ca = dir.join("broken-ca.pem");
        std::fs::write(&broken_ca, "-----BEGIN CERTIFICATE-----\nAAAA\n").unwrap();
        let err = load_ca_certificates(broken_ca.to_string_lossy().as_ref()).unwrap_err();
        assert!(err.to_string().contains("未闭合"));

        // Client certificate errors (PKCS#12 + PEM).
        let p12 = dir.join("client.p12");
        std::fs::write(&p12, b"not-a-real-p12").unwrap();
        let err = load_client_identity(p12.to_string_lossy().as_ref(), "pw").unwrap_err();
        assert!(err.to_string().contains("PKCS#12"));
        let bad_pem = dir.join("client.pem");
        std::fs::write(&bad_pem, "-----BEGIN CERTIFICATE-----\nA\n-----END CERTIFICATE-----\n").unwrap();
        let err = load_client_identity(bad_pem.to_string_lossy().as_ref(), "").unwrap_err();
        assert!(err.to_string().contains("客户端 PEM 证书无效"));
        let err = load_client_identity(
            dir.join("missing.p12").to_string_lossy().as_ref(),
            "",
        )
        .unwrap_err();
        assert!(err.to_string().contains("无法读取客户端证书文件"));

        // client_for surfaces TLS errors through HttpError::RequestBuild.
        let mut req = base_request(Method::Get, "http://127.0.0.1:1/x".into());
        req.ca_cert_path = Some(missing_ca.to_string_lossy().to_string());
        assert!(has_custom_tls(&req));
        let err = client_for(&req).unwrap_err();
        assert!(err.to_string().contains("无法读取自定义 CA 证书文件"));
        req.ca_cert_path = Some("   ".into());
        assert!(!has_custom_tls(&req));
        req.client_cert_path = Some(p12.to_string_lossy().to_string());
        assert!(has_custom_tls(&req));
        let err = client_for(&req).unwrap_err();
        assert!(err.to_string().contains("PKCS#12"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn streaming_upload_streams_files_reports_progress_and_cancels() {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-http-req26-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("payload.bin");
        let payload: Vec<u8> = (0..180_000usize).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file_path, &payload).unwrap();
        let path_text = file_path.to_string_lossy().to_string();

        fn spawn_capture() -> (
            std::net::SocketAddr,
            std::sync::mpsc::Receiver<Vec<u8>>,
            std::thread::JoinHandle<()>,
        ) {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let addr = listener.local_addr().unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let handle = std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            if std::time::Instant::now() > deadline {
                                panic!("accept timed out: {e}");
                            }
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        Err(e) => panic!("accept failed: {e}"),
                    }
                };
                stream
                    .set_nonblocking(false)
                    .unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(8)))
                    .unwrap();
                let mut buf: Vec<u8> = Vec::new();
                let mut chunk = [0u8; 8192];
                let header_end = loop {
                    let n = stream.read(&mut chunk).unwrap();
                    assert!(n > 0, "connection closed before headers");
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break pos + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
                let content_length: usize = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .map(|v| v.trim().parse().unwrap())
                    .unwrap_or(0);
                let mut body = buf[header_end..].to_vec();
                while body.len() < content_length {
                    let n = stream.read(&mut chunk).unwrap();
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&chunk[..n]);
                }
                body.truncate(content_length);
                let _ = tx.send(body);
                let response = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
                let _ = stream.write_all(response);
                let _ = stream.flush();
            });
            (addr, rx, handle)
        }

        // Streaming binary upload: no in-memory body, live progress reaches 100%.
        let (addr, rx, handle) = spawn_capture();
        let mut spec = RequestSpec::new(Method::Post, format!("http://{addr}/upload"));
        spec.stream_files = true;
        spec.body = Some(Body::Binary {
            path: path_text.clone(),
            content_type: "application/octet-stream".into(),
        });
        let (prepared, warnings) =
            apilogue_core::prepare(&spec, &std::collections::BTreeMap::new()).unwrap();
        assert!(warnings.is_empty(), "warnings={warnings:?}");
        assert!(prepared.body.is_none(), "binary file must not be loaded into body");
        let stream = prepared.stream_body.as_ref().expect("stream body");
        assert_eq!(stream.total_len, payload.len() as u64);
        let control = UploadControl::new(stream.total_len);
        let resp = send_with_upload_control(&prepared, control.clone()).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(control.uploaded(), payload.len() as u64);
        assert_eq!(control.percent(), 100);
        let received = rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
        assert_eq!(received, payload, "server must receive the exact streamed bytes");
        handle.join().unwrap();

        // Streaming multipart: text + lazy file part with correct total size.
        let (addr, rx, handle) = spawn_capture();
        let mut form = RequestSpec::new(Method::Post, format!("http://{addr}/form"));
        form.stream_files = true;
        form.body = Some(Body::FormData {
            fields: vec![
                FormField::text("title", "报告"),
                FormField::file("attachments", &path_text),
            ],
        });
        let (prepared, _) =
            apilogue_core::prepare(&form, &std::collections::BTreeMap::new()).unwrap();
        assert!(prepared.body.is_none());
        let stream = prepared.stream_body.as_ref().expect("stream multipart");
        let control = UploadControl::new(stream.total_len);
        let resp = send_with_upload_control(&prepared, control.clone()).unwrap();
        assert_eq!(resp.status, 200);
        assert_eq!(control.uploaded(), stream.total_len);
        let received = rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
        assert_eq!(received.len() as u64, stream.total_len);
        let text = String::from_utf8_lossy(&received);
        assert!(text.contains("name=\"title\""), "body missing text part");
        assert!(text.contains("name=\"attachments\"; filename=\"payload.bin\""), "body missing file part");
        assert!(received.windows(payload.len()).any(|w| w == payload.as_slice()), "file bytes missing");
        handle.join().unwrap();

        // Pre-cancelled upload aborts before opening a connection.
        let control = UploadControl::new(payload.len() as u64);
        control.cancel();
        let err = send_with_upload_control(&prepared, control).unwrap_err();
        assert_eq!(err, HttpError::Cancelled);
        assert_eq!(err.to_string(), "上传已取消");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_heuristic_detects_magic_types_and_control_bytes() {
        assert!(looks_binary(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a], ""));
        assert!(looks_binary(b"%PDF-1.7", "application/pdf"));
        assert!(looks_binary(b"whatever", "application/octet-stream"));
        assert!(looks_binary(b"abc\x00def", ""));
        assert!(looks_binary(b"abc\x01def", ""));
        assert!(!looks_binary(b"", "application/octet-stream"));
        assert!(!looks_binary(br#"{"ok":true}"#, "application/json; charset=utf-8"));
        assert!(!looks_binary("中文文本".as_bytes(), "text/plain; charset=utf-8"));
        assert!(!looks_binary(b"a\tb\r\nc", ""));
    }

    #[test]
    fn redirect_hop_set_cookie_is_applied_to_the_next_hop() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let handle = std::thread::spawn(move || {
            // Hop 1: 302 with Set-Cookie.
            let (mut first, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = first.read(&mut buf);
            let response = b"HTTP/1.1 302 Found\r\nLocation: /next\r\nSet-Cookie: sid=hop-cookie; Path=/\r\nSet-Cookie: theme=dark; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = std::io::Write::write_all(&mut first, response);
            let _ = std::io::Write::flush(&mut first);
            drop(first);
            // Hop 2: capture request headers and finish.
            let (mut second, _) = listener.accept().unwrap();
            let n = second.read(&mut buf).unwrap_or(0);
            let captured = String::from_utf8_lossy(&buf[..n]).to_string();
            let _ = tx.send(captured);
            let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            let _ = std::io::Write::write_all(&mut second, response);
            let _ = std::io::Write::flush(&mut second);
        });
        let mut prepared = base_request(Method::Get, format!("http://{addr}/start"));
        prepared.headers.push(("Cookie".into(), "manual=keep".into()));
        let res = send(&prepared).unwrap();
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "ok");
        assert_eq!(res.redirects.len(), 1);
        assert_eq!(res.set_cookies.len(), 2);
        let captured = rx.recv_timeout(Duration::from_secs(5)).unwrap().to_ascii_lowercase();
        let cookie_line = captured
            .lines()
            .find(|line| line.starts_with("cookie:"))
            .unwrap_or("");
        assert!(cookie_line.contains("manual=keep"), "{cookie_line}");
        assert!(cookie_line.contains("sid=hop-cookie"), "{cookie_line}");
        assert!(cookie_line.contains("theme=dark"), "{cookie_line}");
        handle.join().unwrap();
    }

    #[test]
    fn timeline_probe_reports_dns_tcp_wait_and_download_segments() {
        // Direct probe against a local listener.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            drop(stream);
        });
        let probe = probe_connection(
            &format!("http://{addr}/timeline"),
            Duration::from_secs(2),
            true,
            None,
        );
        assert!(probe.dns_ms.is_some());
        assert!(probe.tcp_ms.is_some());
        assert!(probe.tls_ms.is_none());
        assert!(probe.note.is_none(), "{:?}", probe.note);
        let tl = probe.into_timeline(30, 4, 40, false);
        assert_eq!(tl.ttfb_ms, 30);
        assert_eq!(tl.download_ms, 4);
        assert_eq!(tl.total_ms, 40);
        assert_eq!(
            tl.wait_ms,
            30u64.saturating_sub(tl.dns_ms.unwrap() + tl.tcp_ms.unwrap())
        );
        assert!(tl.wait_ms <= 30);
        assert_eq!(tl.note, None);
        handle.join().unwrap();

        // Full request with timeline collection enabled.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let handle = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_nonblocking(false)
                            .unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_millis(500)))
                            .unwrap();
                        let mut buf = [0u8; 1024];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        if n > 0 {
                            let response = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello";
                            let _ = std::io::Write::write_all(&mut stream, response);
                            let _ = std::io::Write::flush(&mut stream);
                            return;
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return,
                }
            }
        });
        let mut prepared = base_request(Method::Get, format!("http://{addr}/timeline"));
        prepared.collect_timeline = true;
        let res = send(&prepared).unwrap();
        let tl = res.timeline.expect("timeline collected");
        assert_eq!(tl.ttfb_ms, res.ttfb_ms);
        assert_eq!(tl.download_ms, res.download_ms);
        assert_eq!(tl.total_ms, res.elapsed_ms as u64);
        assert_eq!(res.body_text, "hello");
        handle.join().unwrap();

        // Timeline stays off unless requested.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let response = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
            let _ = std::io::Write::write_all(&mut stream, response);
        });
        let prepared = base_request(Method::Get, format!("http://{addr}/"));
        let res = send(&prepared).unwrap();
        assert!(res.timeline.is_none());
        handle.join().unwrap();
    }
}
