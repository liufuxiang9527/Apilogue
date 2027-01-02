//! PRO-05 / PRO-12: Server-Sent Events (SSE) client + incremental parser.
//!
//! The parser implements the WHATWG `text/event-stream` framing rules
//! (comments, `event`, `data` multi-line joining, persistent `id` / `last
//! event ID`, `retry`, BOM strip, CRLF / CR / LF), and [`SseConnection`] wraps
//! a blocking `reqwest` streaming response using a short read timeout so the
//! UI worker can poll cancellation / reconnect state.

use base64::Engine as _;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use url::{Host, Url};

pub const DEFAULT_MAX_EVENT_BYTES: usize = 1024 * 1024;
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_READ_TIMEOUT_MS: u64 = 250;
pub const DEFAULT_RETRY_MS: u64 = 3000;
pub const MAX_RETRY_MS: u64 = 600_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseError {
    InvalidUrl(String),
    InvalidHeader(String),
    Config(String),
    Network(String),
    HttpStatus { status: u16, detail: String },
    Closed(String),
    MessageTooLarge { limit: usize, actual: usize },
}

impl SseError {
    pub fn is_closed(&self) -> bool {
        matches!(self, SseError::Closed(_))
    }
}

impl fmt::Display for SseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SseError::InvalidUrl(msg) => write!(f, "SSE 地址无效：{msg}"),
            SseError::InvalidHeader(msg) => write!(f, "SSE 请求头无效：{msg}"),
            SseError::Config(msg) => write!(f, "SSE 网络配置错误：{msg}"),
            SseError::Network(msg) => write!(f, "SSE 网络错误：{msg}"),
            SseError::HttpStatus { status, detail } => {
                if detail.is_empty() {
                    write!(f, "SSE 请求失败：HTTP {status}")
                } else {
                    write!(f, "SSE 请求失败：HTTP {status}（{detail}）")
                }
            }
            SseError::Closed(msg) => write!(f, "SSE 连接已关闭：{msg}"),
            SseError::MessageTooLarge { limit, actual } => write!(
                f,
                "SSE 单条事件超过大小上限（上限 {limit} 字节，当前 {actual} 字节）"
            ),
        }
    }
}

impl std::error::Error for SseError {}

/// One dispatched Server-Sent Event.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SseEvent {
    /// Event type (`message` when the server did not specify `event:`).
    pub event: String,
    /// Joined `data:` lines (multiple lines joined with `\n`).
    pub data: String,
    /// Persistent last event ID at dispatch time (from `id:` fields).
    pub id: Option<String>,
    /// Latest `retry:` value announced by the server, if any.
    pub retry_ms: Option<u64>,
}

impl SseEvent {
    pub fn byte_len(&self) -> usize {
        self.data.len()
    }
}

/// Incremental `text/event-stream` parser.
pub struct SseParser {
    max_bytes: usize,
    pending: Vec<u8>,
    skip_lf: bool,
    first_line: bool,
    data: String,
    event_type: String,
    last_event_id: Option<String>,
    last_retry_ms: Option<u64>,
}

impl SseParser {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1),
            pending: Vec::new(),
            skip_lf: false,
            first_line: true,
            data: String::new(),
            event_type: String::new(),
            last_event_id: None,
            last_retry_ms: None,
        }
    }

    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }

    pub fn last_retry_ms(&self) -> Option<u64> {
        self.last_retry_ms
    }

    fn dispatch(&mut self, out: &mut Vec<SseEvent>) {
        if !self.data.is_empty() {
            let event = if self.event_type.is_empty() {
                "message".to_string()
            } else {
                std::mem::take(&mut self.event_type)
            };
            let data = std::mem::take(&mut self.data);
            out.push(SseEvent {
                event,
                data,
                id: self.last_event_id.clone(),
                retry_ms: self.last_retry_ms,
            });
        } else {
            self.data.clear();
        }
        self.event_type.clear();
    }

    fn process_line(&mut self, raw_line: &[u8], out: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let mut line = String::from_utf8_lossy(raw_line).to_string();
        if self.first_line {
            self.first_line = false;
            if let Some(stripped) = line.strip_prefix('\u{feff}') {
                line = stripped.to_string();
            }
        }
        if line.is_empty() {
            self.dispatch(out);
            return Ok(());
        }
        if line.starts_with(':') {
            return Ok(());
        }
        let (field, value) = match line.split_once(':') {
            Some((field, rest)) => (field, rest.strip_prefix(' ').unwrap_or(rest)),
            None => (line.as_str(), ""),
        };
        match field {
            "data" => {
                let needed = self.data.len()
                    + value.len()
                    + usize::from(!self.data.is_empty());
                if needed > self.max_bytes {
                    return Err(SseError::MessageTooLarge {
                        limit: self.max_bytes,
                        actual: needed,
                    });
                }
                if !self.data.is_empty() {
                    self.data.push('\n');
                }
                self.data.push_str(value);
            }
            "event" => self.event_type = value.to_string(),
            "id" => {
                if !value.contains('\0') {
                    self.last_event_id = if value.is_empty() {
                        None
                    } else {
                        Some(value.to_string())
                    };
                }
            }
            "retry" => {
                if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
                    if let Ok(ms) = value.parse::<u64>() {
                        self.last_retry_ms = Some(ms.min(MAX_RETRY_MS));
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Feed raw response bytes (may split lines / UTF-8 arbitrarily).
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<SseEvent>, SseError> {
        self.pending.extend_from_slice(bytes);
        if self.pending.len() > self.max_bytes.saturating_mul(2).max(self.max_bytes + 1) {
            return Err(SseError::MessageTooLarge {
                limit: self.max_bytes,
                actual: self.pending.len(),
            });
        }
        if self.skip_lf {
            if self.pending.first() == Some(&b'\n') {
                self.pending.remove(0);
            }
            self.skip_lf = false;
        }
        let mut out = Vec::new();
        loop {
            let mut terminator: Option<(usize, usize)> = None;
            for (idx, byte) in self.pending.iter().enumerate() {
                if *byte == b'\n' {
                    terminator = Some((idx, 1));
                    break;
                }
                if *byte == b'\r' {
                    let consume = if self.pending.get(idx + 1) == Some(&b'\n') {
                        2
                    } else {
                        1
                    };
                    terminator = Some((idx, consume));
                    break;
                }
            }
            let Some((idx, consume)) = terminator else {
                break;
            };
            let line: Vec<u8> = self.pending[..idx].to_vec();
            self.pending.drain(..idx + consume);
            self.process_line(&line, &mut out)?;
            if consume == 1
                && idx < self.pending.capacity()
                && self.pending.is_empty()
            {
                // A bare CR could be followed by LF in the next chunk.
                self.skip_lf = true;
            }
        }
        Ok(out)
    }

    /// Flush a trailing unterminated line and dispatch any pending event.
    pub fn finish(&mut self) -> Result<Vec<SseEvent>, SseError> {
        let mut out = Vec::new();
        if !self.pending.is_empty() {
            let line = std::mem::take(&mut self.pending);
            self.process_line(&line, &mut out)?;
        }
        self.dispatch(&mut out);
        Ok(out)
    }
}

/// Network settings mirroring the app's global proxy / TLS configuration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseConnectOptions {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub last_event_id: Option<String>,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub max_event_bytes: usize,
    pub verify_tls: bool,
    pub ca_cert_path: Option<String>,
    /// Optional client certificate for HTTPS mTLS (PKCS#12 `.p12`/`.pfx` or
    /// combined PEM with CERTIFICATE + PKCS#8 PRIVATE KEY blocks).
    pub client_cert_path: Option<String>,
    /// Password for the PKCS#12 client certificate (ignored for PEM).
    pub client_cert_password: Option<String>,
    pub proxy: Option<String>,
    pub direct: bool,
}

impl Default for SseConnectOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            headers: Vec::new(),
            last_event_id: None,
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            read_timeout_ms: DEFAULT_READ_TIMEOUT_MS,
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
            verify_tls: true,
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            proxy: None,
            direct: false,
        }
    }
}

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
                "客户端 PEM 私钥需为 PKCS#8 格式（-----BEGIN PRIVATE KEY-----），请先转换密钥格式"
                    .into(),
            );
        }
        return Err("客户端 PEM 中未找到 PKCS#8 私钥块（-----BEGIN PRIVATE KEY-----）".into());
    };
    let after = &text[start..];
    let Some(end_rel) = after.find(key_end) else {
        return Err("客户端 PEM 中 PRIVATE KEY 块未闭合".into());
    };
    Ok((
        certs,
        format!("{}\n", &after[..end_rel + key_end.len()]),
    ))
}

/// Load a client identity from PKCS#12 (`.p12` / `.pfx`) or a combined PEM file.
fn load_client_identity(path: &str, password: &str) -> Result<native_tls::Identity, SseError> {
    let bytes = std::fs::read(path)
        .map_err(|e| SseError::Config(format!("无法读取客户端证书 `{path}`：{e}")))?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "p12" || ext == "pfx" {
        return native_tls::Identity::from_pkcs12(&bytes, password).map_err(|e| {
            SseError::Config(format!(
                "客户端 PKCS#12 证书加载失败（`{path}`）：{e}（请检查文件与密码）"
            ))
        });
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| SseError::Config(format!("客户端 PEM 证书 `{path}` 不是有效 UTF-8 文本")))?;
    let (cert_pem, key_pem) = split_client_pem(&text)
        .map_err(|e| SseError::Config(format!("客户端证书 `{path}` 无效：{e}")))?;
    native_tls::Identity::from_pkcs8(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|e| {
        SseError::Config(format!(
            "客户端证书 `{path}` 解析失败（需 PKCS#8 私钥）：{e}"
        ))
    })
}

fn load_ca_certificates(path: &str) -> Result<Vec<native_tls::Certificate>, SseError> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| SseError::Config(format!("无法读取自定义 CA 证书 `{path}`：{err}")))?;
    let mut certs = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let after = &rest[start..];
        let Some(end_rel) = after.find("-----END CERTIFICATE-----") else {
            return Err(SseError::Config(format!(
                "自定义 CA 证书 `{path}` 含未闭合的 CERTIFICATE 块"
            )));
        };
        let end = end_rel + "-----END CERTIFICATE-----".len();
        let cert = native_tls::Certificate::from_pem(after[..end].as_bytes())
            .map_err(|err| SseError::Config(format!("自定义 CA 证书 `{path}` 解析失败：{err}")))?;
        certs.push(cert);
        rest = &after[end..];
    }
    if certs.is_empty() {
        return Err(SseError::Config(format!(
            "自定义 CA 证书 `{path}` 中未找到 CERTIFICATE 块"
        )));
    }
    Ok(certs)
}

fn connect_tcp(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, SseError> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|err| SseError::Network(format!("无法解析主机 `{host}`：{err}")))?
        .collect();
    let Some(addr) = addrs.first().copied() else {
        return Err(SseError::Network(format!("主机 `{host}` 没有可用地址")));
    };
    let stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| SseError::Network(format!("连接 `{host}:{port}` 失败：{err}")))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

fn percent_decode_proxy_part(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            };
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// RFC 1928 SOCKS5 CONNECT tunnel (no-auth or username/password auth).
fn open_socks5_tunnel(
    proxy_url: &Url,
    target_host: &str,
    target_port: u16,
    timeout: Duration,
) -> Result<TcpStream, SseError> {
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| SseError::Config("SOCKS5 代理缺少主机".into()))?;
    let proxy_port = proxy_url.port().unwrap_or(1080);
    let mut stream = connect_tcp(proxy_host, proxy_port, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let username = percent_decode_proxy_part(proxy_url.username());
    let password = percent_decode_proxy_part(proxy_url.password().unwrap_or(""));
    let has_auth = !username.is_empty() || !password.is_empty();
    let mut greeting = vec![0x05u8];
    if has_auth {
        greeting.extend_from_slice(&[0x02, 0x00, 0x02]);
    } else {
        greeting.extend_from_slice(&[0x01, 0x00]);
    }
    stream
        .write_all(&greeting)
        .map_err(|e| SseError::Network(format!("发送 SOCKS5 握手失败：{e}")))?;
    stream.flush().ok();
    let mut reply = [0u8; 2];
    stream
        .read_exact(&mut reply)
        .map_err(|e| SseError::Network(format!("读取 SOCKS5 握手响应失败：{e}")))?;
    if reply[0] != 0x05 {
        return Err(SseError::Config(format!(
            "SOCKS5 代理版本不匹配（收到 0x{:02x}）",
            reply[0]
        )));
    }
    match reply[1] {
        0x00 => {}
        0x02 => {
            if username.len() > 255 || password.len() > 255 {
                return Err(SseError::Config("SOCKS5 用户名或密码过长".into()));
            }
            let mut auth = vec![0x01u8, username.len() as u8];
            auth.extend_from_slice(username.as_bytes());
            auth.push(password.len() as u8);
            auth.extend_from_slice(password.as_bytes());
            stream
                .write_all(&auth)
                .map_err(|e| SseError::Network(format!("发送 SOCKS5 认证失败：{e}")))?;
            let mut auth_reply = [0u8; 2];
            stream
                .read_exact(&mut auth_reply)
                .map_err(|e| SseError::Network(format!("读取 SOCKS5 认证响应失败：{e}")))?;
            if auth_reply[1] != 0x00 {
                return Err(SseError::Config(
                    "SOCKS5 代理用户名 / 密码认证失败".into(),
                ));
            }
        }
        0xff => {
            return Err(SseError::Config(
                "SOCKS5 代理不接受任何提供的认证方式".into(),
            ));
        }
        other => {
            return Err(SseError::Config(format!(
                "SOCKS5 代理选择了不支持的认证方式 0x{other:02x}"
            )));
        }
    }
    let mut request = vec![0x05u8, 0x01, 0x00];
    if let Ok(ip) = target_host.parse::<std::net::IpAddr>() {
        match ip {
            std::net::IpAddr::V4(v4) => {
                request.push(0x01);
                request.extend_from_slice(&v4.octets());
            }
            std::net::IpAddr::V6(v6) => {
                request.push(0x04);
                request.extend_from_slice(&v6.octets());
            }
        }
    } else {
        let host_bytes = target_host.as_bytes();
        if host_bytes.is_empty() || host_bytes.len() > 255 {
            return Err(SseError::Config("SOCKS5 目标主机名长度无效".into()));
        }
        request.push(0x03);
        request.push(host_bytes.len() as u8);
        request.extend_from_slice(host_bytes);
    }
    request.extend_from_slice(&target_port.to_be_bytes());
    stream
        .write_all(&request)
        .map_err(|e| SseError::Network(format!("发送 SOCKS5 CONNECT 请求失败：{e}")))?;
    stream.flush().ok();
    let mut head = [0u8; 4];
    stream
        .read_exact(&mut head)
        .map_err(|e| SseError::Network(format!("读取 SOCKS5 CONNECT 响应失败：{e}")))?;
    if head[0] != 0x05 {
        return Err(SseError::Config("SOCKS5 CONNECT 响应版本无效".into()));
    }
    if head[1] != 0x00 {
        let reason = match head[1] {
            1 => "一般性失败",
            2 => "代理规则不允许连接",
            3 => "网络不可达",
            4 => "主机不可达",
            5 => "连接被拒绝",
            6 => "TTL 过期",
            7 => "不支持的命令",
            8 => "不支持的地址类型",
            _ => "未知错误",
        };
        return Err(SseError::Config(format!(
            "SOCKS5 CONNECT 失败（0x{:02x}：{reason}）",
            head[1]
        )));
    }
    let addr_len = match head[3] {
        0x01 => 4,
        0x04 => 16,
        0x03 => {
            let mut len = [0u8; 1];
            stream
                .read_exact(&mut len)
                .map_err(|e| SseError::Network(format!("读取 SOCKS5 绑定地址失败：{e}")))?;
            len[0] as usize
        }
        other => {
            return Err(SseError::Config(format!(
                "SOCKS5 响应地址类型无效（0x{other:02x}）"
            )));
        }
    };
    let mut discard = vec![0u8; addr_len + 2];
    stream
        .read_exact(&mut discard)
        .map_err(|e| SseError::Network(format!("读取 SOCKS5 绑定地址失败：{e}")))?;
    let _ = stream.set_read_timeout(None);
    Ok(stream)
}

fn open_proxy_tunnel(
    proxy_raw: &str,
    target_host: &str,
    target_port: u16,
    timeout: Duration,
) -> Result<TcpStream, SseError> {
    let proxy_url = Url::parse(proxy_raw)
        .map_err(|err| SseError::Config(format!("代理地址 `{proxy_raw}` 无效：{err}")))?;
    match proxy_url.scheme() {
        "http" => {}
        "socks5" | "socks5h" => {
            return open_socks5_tunnel(&proxy_url, target_host, target_port, timeout);
        }
        other => {
            return Err(SseError::Config(format!(
                "SSE 代理仅支持 http:// / socks5://（收到 `{other}://`）"
            )));
        }
    }
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| SseError::Config("代理地址缺少主机".into()))?;
    let proxy_port = proxy_url.port().unwrap_or(80);
    let mut stream = connect_tcp(proxy_host, proxy_port, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let target = if target_host.contains(':') && !target_host.starts_with('[') {
        format!("[{target_host}]:{target_port}")
    } else {
        format!("{target_host}:{target_port}")
    };
    let mut request =
        format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: Keep-Alive\r\n");
    if !proxy_url.username().is_empty() || proxy_url.password().is_some() {
        let auth = base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            proxy_url.username(),
            proxy_url.password().unwrap_or("")
        ));
        request.push_str(&format!("Proxy-Authorization: Basic {auth}\r\n"));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|err| SseError::Network(format!("代理 CONNECT 发送失败：{err}")))?;
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while buf.len() < 16 * 1024 {
        stream
            .read_exact(&mut byte)
            .map_err(|err| SseError::Network(format!("代理 CONNECT 响应读取失败：{err}")))?;
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let status = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(SseError::Config(format!(
            "代理 CONNECT 返回 HTTP {status}：{}",
            text.chars().take(160).collect::<String>()
        )));
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(stream)
}

enum SseStream {
    Plain(TcpStream),
    Tls(native_tls::TlsStream<TcpStream>),
}

impl SseStream {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        match self {
            SseStream::Plain(stream) => stream.set_read_timeout(timeout),
            SseStream::Tls(stream) => stream.get_ref().set_read_timeout(timeout),
        }
    }
}

impl Read for SseStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            SseStream::Plain(stream) => stream.read(buf),
            SseStream::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for SseStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            SseStream::Plain(stream) => stream.write(buf),
            SseStream::Tls(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            SseStream::Plain(stream) => stream.flush(),
            SseStream::Tls(stream) => stream.flush(),
        }
    }
}

fn validate_header_line(name: &str, value: &str) -> Result<(), SseError> {
    if name.is_empty() || name.bytes().any(|b| b <= 0x20 || b >= 0x7f || b == b':') {
        return Err(SseError::InvalidHeader(format!("名称 `{name}` 无效")));
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(SseError::InvalidHeader(format!("`{name}` 的值不能包含换行")));
    }
    Ok(())
}

enum ChunkState {
    Size,
    Data(usize),
    Crlf,
    Done,
}

struct ChunkedDecoder {
    buf: Vec<u8>,
    state: ChunkState,
}

impl ChunkedDecoder {
    fn new() -> Self {
        Self {
            buf: Vec::new(),
            state: ChunkState::Size,
        }
    }

    fn feed(&mut self, input: &[u8]) -> Result<Vec<u8>, SseError> {
        if matches!(self.state, ChunkState::Done) {
            return Ok(Vec::new());
        }
        self.buf.extend_from_slice(input);
        let mut out = Vec::new();
        loop {
            match self.state {
                ChunkState::Size => {
                    let Some(pos) = self.buf.windows(2).position(|w| w == b"\r\n") else {
                        if self.buf.len() > 4096 {
                            return Err(SseError::Network("分块长度行过长".into()));
                        }
                        break;
                    };
                    let line = String::from_utf8_lossy(&self.buf[..pos]).to_string();
                    self.buf.drain(..pos + 2);
                    let hex = line.split(';').next().unwrap_or("").trim();
                    let size = usize::from_str_radix(hex, 16)
                        .map_err(|_| SseError::Network(format!("无效的分块长度 `{line}`")))?;
                    if size == 0 {
                        self.state = ChunkState::Done;
                        break;
                    }
                    self.state = ChunkState::Data(size);
                }
                ChunkState::Data(remaining) => {
                    if remaining == 0 {
                        self.state = ChunkState::Crlf;
                        continue;
                    }
                    if self.buf.is_empty() {
                        break;
                    }
                    let take = remaining.min(self.buf.len());
                    out.extend_from_slice(&self.buf[..take]);
                    self.buf.drain(..take);
                    self.state = ChunkState::Data(remaining - take);
                }
                ChunkState::Crlf => {
                    if self.buf.len() < 2 {
                        break;
                    }
                    if &self.buf[..2] == b"\r\n" {
                        self.buf.drain(..2);
                    } else {
                        // Tolerate servers that omit CRLF after the chunk body.
                        if self.buf[0] == b'\n' {
                            self.buf.drain(..1);
                        }
                    }
                    self.state = ChunkState::Size;
                }
                ChunkState::Done => break,
            }
        }
        Ok(out)
    }
}

struct SharedSink(Arc<Mutex<Vec<u8>>>);

impl Write for SharedSink {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut out = self
            .0
            .lock()
            .map_err(|_| io::Error::new(io::ErrorKind::Other, "解压输出缓冲不可用"))?;
        out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

enum DecoderKind {
    Gzip(flate2::write::GzDecoder<SharedSink>),
    Deflate(flate2::write::ZlibDecoder<SharedSink>),
    Brotli(brotli::DecompressorWriter<SharedSink>),
    Zstd(zstd::stream::write::Decoder<'static, SharedSink>),
}

struct ContentDecoder {
    sink: Arc<Mutex<Vec<u8>>>,
    kind: DecoderKind,
}

impl ContentDecoder {
    fn new(encoding: &str) -> Result<Self, SseError> {
        let sink = Arc::new(Mutex::new(Vec::new()));
        let shared = SharedSink(sink.clone());
        let kind = match encoding {
            "gzip" | "x-gzip" => DecoderKind::Gzip(flate2::write::GzDecoder::new(shared)),
            "deflate" => DecoderKind::Deflate(flate2::write::ZlibDecoder::new(shared)),
            "br" => DecoderKind::Brotli(brotli::DecompressorWriter::new(shared, 4096)),
            "zstd" => DecoderKind::Zstd(
                zstd::stream::write::Decoder::new(shared)
                    .map_err(|err| SseError::Config(format!("初始化 zstd 解压器失败：{err}")))?,
            ),
            other => {
                return Err(SseError::Config(format!(
                    "不支持的 SSE 响应压缩编码 `{other}`（支持 gzip / deflate / br / zstd）"
                )))
            }
        };
        Ok(Self { sink, kind })
    }

    fn feed(&mut self, input: &[u8]) -> Result<Vec<u8>, SseError> {
        let result = match &mut self.kind {
            DecoderKind::Gzip(decoder) => decoder.write_all(input),
            DecoderKind::Deflate(decoder) => decoder.write_all(input),
            DecoderKind::Brotli(decoder) => decoder.write_all(input),
            DecoderKind::Zstd(decoder) => decoder.write_all(input),
        };
        if let Err(err) = result {
            return Err(SseError::Network(format!("解压 SSE 事件流失败：{err}")));
        }
        let flush_result = match &mut self.kind {
            DecoderKind::Gzip(decoder) => decoder.flush(),
            DecoderKind::Deflate(decoder) => decoder.flush(),
            DecoderKind::Brotli(decoder) => decoder.flush(),
            DecoderKind::Zstd(decoder) => decoder.flush(),
        };
        if let Err(err) = flush_result {
            return Err(SseError::Network(format!("刷新 SSE 解压流失败：{err}")));
        }
        let mut out = self
            .sink
            .lock()
            .map_err(|_| SseError::Network("SSE 解压输出缓冲不可用".into()))?;
        Ok(std::mem::take(&mut *out))
    }
}

/// A connected streaming SSE response.
pub struct SseConnection {
    stream: SseStream,
    parser: SseParser,
    url: String,
    content_type: Option<String>,
    chunked: Option<ChunkedDecoder>,
    content_length_remaining: Option<u64>,
    decoders: Vec<ContentDecoder>,
    eof: bool,
}

impl fmt::Debug for SseConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SseConnection")
            .field("url", &self.url)
            .field("content_type", &self.content_type)
            .finish()
    }
}

impl SseConnection {
    pub fn connect(options: &SseConnectOptions) -> Result<Self, SseError> {
        let mut header_names = Vec::new();
        for (name, value) in &options.headers {
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() {
                continue;
            }
            validate_header_line(name, value)?;
            header_names.push(name.to_ascii_lowercase());
        }
        let has_header = |target: &str| header_names.iter().any(|name| name == target);
        let raw_url = options.url.trim();
        let parsed_url = Url::parse(raw_url)
            .map_err(|err| SseError::InvalidUrl(format!("`{raw_url}`：{err}")))?;
        if !matches!(parsed_url.scheme(), "http" | "https") {
            return Err(SseError::InvalidUrl(format!(
                "仅支持 http:// 与 https://（收到 `{}`）",
                parsed_url.scheme()
            )));
        }
        let secure = parsed_url.scheme() == "https";
        let host = parsed_url
            .host_str()
            .ok_or_else(|| SseError::InvalidUrl("缺少主机名".into()))?
            .to_string();
        let connect_host = host.trim_start_matches('[').trim_end_matches(']').to_string();
        let port = parsed_url.port().unwrap_or(if secure { 443 } else { 80 });
        let default_port = (secure && port == 443) || (!secure && port == 80);
        let host_header = if default_port {
            host.clone()
        } else {
            format!("{host}:{port}")
        };
        let mut path = parsed_url.path().to_string();
        if path.is_empty() {
            path.push('/');
        }
        if let Some(query) = parsed_url.query() {
            path.push('?');
            path.push_str(query);
        }
        let timeout = Duration::from_millis(options.connect_timeout_ms.max(500));
        let proxy = if options.direct {
            None
        } else {
            options
                .proxy
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
        };
        let tcp = match proxy {
            Some(proxy_url) => open_proxy_tunnel(proxy_url, &connect_host, port, timeout)?,
            None => connect_tcp(&connect_host, port, timeout)?,
        };
        let _ = tcp.set_read_timeout(Some(timeout));
        let _ = tcp.set_write_timeout(Some(timeout));
        let mut stream = if secure {
            let mut builder = native_tls::TlsConnector::builder();
            if !options.verify_tls {
                builder.danger_accept_invalid_certs(true);
                builder.danger_accept_invalid_hostnames(true);
            }
            if let Some(ca_path) = options
                .ca_cert_path
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                for cert in load_ca_certificates(ca_path)? {
                    builder.add_root_certificate(cert);
                }
            }
            if let Some(path) = options
                .client_cert_path
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
            {
                let password = options.client_cert_password.as_deref().unwrap_or("");
                builder.identity(load_client_identity(path, password)?);
            }
            let connector = builder
                .build()
                .map_err(|err| SseError::Config(format!("初始化 TLS 失败：{err}")))?;
            let sni = match parsed_url.host() {
                Some(Host::Ipv6(addr)) => addr.to_string(),
                _ => connect_host.clone(),
            };
            let tls = connector
                .connect(&sni, tcp)
                .map_err(|err| SseError::Config(format!("TLS 握手失败：{err}")))?;
            SseStream::Tls(tls)
        } else {
            SseStream::Plain(tcp)
        };

        let mut request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\nAccept-Encoding: gzip, deflate, br, zstd\r\n"
        );
        if !has_header("accept") {
            request.push_str("Accept: text/event-stream\r\n");
        }
        if !has_header("cache-control") {
            request.push_str("Cache-Control: no-cache\r\n");
        }
        if !has_header("last-event-id") {
            if let Some(last_id) = options
                .last_event_id
                .as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
            {
                request.push_str(&format!("Last-Event-ID: {last_id}\r\n"));
            }
        }
        if (!parsed_url.username().is_empty() || parsed_url.password().is_some())
            && !has_header("authorization")
        {
            let auth = base64::engine::general_purpose::STANDARD.encode(format!(
                "{}:{}",
                parsed_url.username(),
                parsed_url.password().unwrap_or("")
            ));
            request.push_str(&format!("Authorization: Basic {auth}\r\n"));
        }
        for (name, value) in &options.headers {
            let name = name.trim();
            let value = value.trim();
            if name.is_empty() {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "host"
                    | "connection"
                    | "content-length"
                    | "transfer-encoding"
                    | "accept-encoding"
                    | "proxy-connection"
                    | "proxy-authorization"
            ) {
                continue;
            }
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str("\r\n");
        stream
            .write_all(request.as_bytes())
            .and_then(|_| stream.flush())
            .map_err(|err| SseError::Network(format!("发送 SSE 请求失败：{err}")))?;

        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while head.len() < 32 * 1024 {
            stream
                .read_exact(&mut byte)
                .map_err(|err| SseError::Network(format!("读取 SSE 响应头失败：{err}")))?;
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        if !head.ends_with(b"\r\n\r\n") {
            return Err(SseError::Network("SSE 响应头超过 32 KB 上限".into()));
        }
        let head_text = String::from_utf8_lossy(&head);
        let mut lines = head_text.split("\r\n");
        let status_line = lines.next().unwrap_or("");
        let mut parts = status_line.split_whitespace();
        let _version = parts.next().unwrap_or("");
        let status: u16 = parts.next().and_then(|value| value.parse().ok()).unwrap_or(0);
        let mut content_type = None;
        let mut chunked = false;
        let mut content_length = None;
        let mut content_encodings: Vec<String> = Vec::new();
        for line in lines {
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                let name = name.trim().to_ascii_lowercase();
                let value = value.trim();
                match name.as_str() {
                    "content-type" => content_type = Some(value.to_string()),
                    "transfer-encoding" => {
                        chunked = value.to_ascii_lowercase().contains("chunked");
                    }
                    "content-length" => {
                        content_length = value.parse::<u64>().ok();
                    }
                    "content-encoding" => {
                        for token in value.split(',') {
                            let token = token.trim().to_ascii_lowercase();
                            if !token.is_empty() && token != "identity" {
                                content_encodings.push(token);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if !(200..300).contains(&status) {
            let mut body = Vec::new();
            let mut buf = [0u8; 512];
            if let Ok(n) = stream.read(&mut buf) {
                body.extend_from_slice(&buf[..n]);
            }
            let detail = String::from_utf8_lossy(&body).chars().take(200).collect();
            return Err(SseError::HttpStatus { status, detail });
        }
        let decoders = content_encodings
            .iter()
            .map(|encoding| ContentDecoder::new(encoding))
            .collect::<Result<Vec<_>, _>>()?;
        let _ = stream.set_timeout(Some(Duration::from_millis(
            options.read_timeout_ms.max(50),
        )));
        Ok(Self {
            stream,
            parser: SseParser::new(options.max_event_bytes),
            url: parsed_url.to_string(),
            content_type,
            chunked: chunked.then(ChunkedDecoder::new),
            content_length_remaining: content_length,
            decoders,
            eof: false,
        })
    }

    fn decode_stream_bytes(&mut self, bytes: &[u8]) -> Result<Vec<u8>, SseError> {
        let mut data = bytes.to_vec();
        for decoder in self.decoders.iter_mut().rev() {
            data = decoder.feed(&data)?;
        }
        Ok(data)
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn content_type(&self) -> Option<&str> {
        self.content_type.as_deref()
    }

    pub fn last_event_id(&self) -> Option<&str> {
        self.parser.last_event_id()
    }

    pub fn last_retry_ms(&self) -> Option<u64> {
        self.parser.last_retry_ms()
    }

    /// Read the next chunk and return any dispatched events. Returns `Ok(empty)`
    /// on short read timeouts (no data yet), and `Err(Closed)` on EOF so the
    /// worker can reconnect or finish.
    pub fn read_events(&mut self) -> Result<Vec<SseEvent>, SseError> {
        if self.eof {
            return Err(SseError::Closed("服务器关闭事件流".into()));
        }
        let mut buf = [0u8; 8192];
        match self.stream.read(&mut buf) {
            Ok(0) => {
                self.eof = true;
                let mut events = Vec::new();
                if !self.decoders.is_empty() {
                    let tail = self.decode_stream_bytes(&[])?;
                    if !tail.is_empty() {
                        events.extend(self.parser.feed(&tail)?);
                    }
                }
                events.extend(self.parser.finish()?);
                if events.is_empty() {
                    Err(SseError::Closed("服务器关闭事件流".into()))
                } else {
                    Ok(events)
                }
            }
            Ok(n) => {
                let decoded = if let Some(decoder) = self.chunked.as_mut() {
                    decoder.feed(&buf[..n])?
                } else if let Some(remaining) = self.content_length_remaining.as_mut() {
                    let take = (*remaining as usize).min(n);
                    *remaining -= take as u64;
                    if take == 0 {
                        self.eof = true;
                        return Err(SseError::Closed("事件流已达到 Content-Length".into()));
                    }
                    if *remaining == 0 {
                        self.eof = true;
                    }
                    buf[..take].to_vec()
                } else {
                    buf[..n].to_vec()
                };
                let decoded = if decoded.is_empty() || self.decoders.is_empty() {
                    decoded
                } else {
                    self.decode_stream_bytes(&decoded)?
                };
                if decoded.is_empty() {
                    Ok(Vec::new())
                } else {
                    self.parser.feed(&decoded)
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(Vec::new())
            }
            Err(err) => Err(SseError::Network(format!("读取事件流失败：{err}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn parser_handles_comments_crlf_bom_multiline_data_ids_and_retry() {
        let mut parser = SseParser::new(1024);
        let bytes = b"\xEF\xBB\xBF: keep-alive\r\n\r\nid: 1\r\nevent: update\r\ndata: hello\r\ndata: world\r\n\r\nretry: 1500\r\ndata: second\r\n\r\nid: 2\r\n\r\ndata: third\n\n";
        let events = parser.feed(bytes).unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event, "update");
        assert_eq!(events[0].data, "hello\nworld");
        assert_eq!(events[0].id.as_deref(), Some("1"));
        assert_eq!(events[1].event, "message");
        assert_eq!(events[1].data, "second");
        assert_eq!(events[1].retry_ms, Some(1500));
        assert_eq!(events[2].data, "third");
        assert_eq!(events[2].id.as_deref(), Some("2"));
        assert_eq!(events[2].retry_ms, Some(1500));
        assert_eq!(parser.last_event_id(), Some("2"));
        assert_eq!(parser.last_retry_ms(), Some(1500));
    }

    #[test]
    fn parser_handles_arbitrary_chunk_splits_cr_and_empty_fields() {
        let mut parser = SseParser::new(64);
        let mut out = Vec::new();
        for chunk in [
            "da".as_bytes(),
            b"ta: one\r",
            b"\ndata", // field without colon -> empty data line
            b":\n\n",
        ] {
            out.extend(parser.feed(chunk).unwrap());
        }
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].data, "one\n");

        // Empty event name resets to message; id empty resets last id.
        let mut parser = SseParser::new(64);
        let events = parser
            .feed(b"id: 7\nevent: ping\ndata: a\n\nid:\nevent:\ndata: b\n\n")
            .unwrap();
        assert_eq!(events[0].event, "ping");
        assert_eq!(events[0].id.as_deref(), Some("7"));
        assert_eq!(events[1].event, "message");
        assert_eq!(events[1].id, None);

        // Invalid retry lines are ignored; trailing line flushes on finish.
        let mut parser = SseParser::new(64);
        let events = parser.feed(b"retry: abc\nretry: 999999999\ndata: tail").unwrap();
        assert!(events.is_empty());
        let tail = parser.finish().unwrap();
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].data, "tail");
        assert_eq!(tail[0].retry_ms, Some(MAX_RETRY_MS));

        // Oversized event fails with MessageTooLarge.
        let mut parser = SseParser::new(4);
        let err = parser.feed(b"data: 12345\n\n").unwrap_err();
        assert!(matches!(err, SseError::MessageTooLarge { limit: 4, .. }));
    }

    #[test]
    fn connection_streams_events_over_local_http() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_text = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                request_text.push_str(&line);
            }
            assert!(request_text.starts_with("GET /events HTTP/1.1\r\n"));
            assert!(request_text.contains("Accept: text/event-stream\r\n"));
            assert!(request_text.contains("Cache-Control: no-cache\r\n"));
            assert!(request_text.contains("Authorization: Bearer demo\r\n"));
            assert!(request_text.contains("Last-Event-ID: prev-1\r\n"));
            assert!(request_text.contains("X-Trace: abc\r\n"));
            let mut out = stream;
            out.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
            out.flush().unwrap();
            for chunk in [
                ": comment\n\n",
                "id: 1\nevent: update\ndata: hello\ndata: world\n\n",
                "retry: 1500\ndata: second\n\n",
                "id: 2\n\ndata: third\n\n",
            ] {
                thread::sleep(Duration::from_millis(20));
                out.write_all(chunk.as_bytes()).unwrap();
                out.flush().unwrap();
            }
            thread::sleep(Duration::from_millis(200));
        });

        let options = SseConnectOptions {
            url: format!("http://{addr}/events"),
            headers: vec![
                ("Authorization".into(), "Bearer demo".into()),
                ("X-Trace".into(), "abc".into()),
            ],
            last_event_id: Some("prev-1".into()),
            read_timeout_ms: 60,
            max_event_bytes: 1024,
            ..Default::default()
        };
        let mut conn = SseConnection::connect(&options).unwrap();
        assert_eq!(conn.content_type(), Some("text/event-stream; charset=utf-8"));
        let mut events = Vec::new();
        let cancel = Arc::new(AtomicBool::new(false));
        for _ in 0..200 {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            match conn.read_events() {
                Ok(mut batch) => events.append(&mut batch),
                Err(SseError::Closed(_)) => break,
                Err(err) => panic!("unexpected SSE error: {err}"),
            }
            if events.len() >= 3 {
                break;
            }
        }
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].event, "update");
        assert_eq!(events[0].data, "hello\nworld");
        assert_eq!(events[0].id.as_deref(), Some("1"));
        assert_eq!(events[1].data, "second");
        assert_eq!(events[1].retry_ms, Some(1500));
        assert_eq!(events[2].data, "third");
        assert_eq!(events[2].id.as_deref(), Some("2"));
        assert_eq!(conn.last_event_id(), Some("2"));
        assert_eq!(conn.last_retry_ms(), Some(1500));
        server.join().unwrap();
    }

    #[test]
    fn connection_validates_urls_headers_and_http_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let mut out = stream;
            out.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 7\r\n\r\nfailure")
                .unwrap();
        });
        assert!(matches!(
            SseConnection::connect(&SseConnectOptions {
                url: "ftp://example.com/events".into(),
                ..Default::default()
            })
            .unwrap_err(),
            SseError::InvalidUrl(_)
        ));
        assert!(matches!(
            SseConnection::connect(&SseConnectOptions {
                url: format!("http://{addr}/events"),
                headers: vec![("X-Test".into(), "bad\r\nInjected: 1".into())],
                ..Default::default()
            })
            .unwrap_err(),
            SseError::InvalidHeader(_)
        ));
        let err = SseConnection::connect(&SseConnectOptions {
            url: format!("http://{addr}/events"),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(
            err,
            SseError::HttpStatus { status: 500, .. }
        ));
        server.join().unwrap();
        assert_eq!(DEFAULT_RETRY_MS, 3000);
    }

    #[test]
    fn client_certificate_loader_validates_pkcs12_and_pem_inputs() {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-sse-cert-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing.p12");
        let err = load_client_identity(&missing.to_string_lossy(), "pw").err().expect("expected error");
        assert!(matches!(&err, SseError::Config(m) if m.contains("无法读取客户端证书")));
        let bad_p12 = dir.join("bad.p12");
        std::fs::write(&bad_p12, b"not a pkcs12 bundle").unwrap();
        let err = load_client_identity(&bad_p12.to_string_lossy(), "pw").err().expect("expected error");
        assert!(
            matches!(&err, SseError::Config(m) if m.contains("PKCS#12")),
            "unexpected: {err}"
        );
        let legacy_pem = dir.join("legacy.pem");
        std::fs::write(
            &legacy_pem,
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n-----BEGIN EC PRIVATE KEY-----\nBBBB\n-----END EC PRIVATE KEY-----\n",
        )
        .unwrap();
        let err = load_client_identity(&legacy_pem.to_string_lossy(), "").err().expect("expected error");
        assert!(
            matches!(&err, SseError::Config(m) if m.contains("PKCS#8")),
            "unexpected: {err}"
        );
        let no_cert = dir.join("nocert.pem");
        std::fs::write(
            &no_cert,
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
        )
        .unwrap();
        let err = load_client_identity(&no_cert.to_string_lossy(), "").err().expect("expected error");
        assert!(
            matches!(&err, SseError::Config(m) if m.contains("CERTIFICATE")),
            "unexpected: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn socks5_proxy_tunnels_sse_connection() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_addr = target.local_addr().unwrap();
        let target_thread = thread::spawn(move || {
            let (stream, _) = target.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            assert!(request_line.starts_with("GET /events HTTP/1.1"), "{request_line}");
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let mut out = stream;
            out.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\nid: s1\nevent: hello\ndata: via-socks\n\n",
            )
            .unwrap();
            out.flush().unwrap();
            thread::sleep(Duration::from_millis(120));
        });
        let socks = TcpListener::bind("127.0.0.1:0").unwrap();
        let socks_addr = socks.local_addr().unwrap();
        let socks_thread = thread::spawn(move || {
            let (mut client, _) = socks.accept().unwrap();
            let mut greeting = [0u8; 3];
            client.read_exact(&mut greeting).unwrap();
            assert_eq!(greeting, [0x05, 0x01, 0x00]);
            client.write_all(&[0x05, 0x00]).unwrap();
            let mut req = [0u8; 4];
            client.read_exact(&mut req).unwrap();
            assert_eq!(req, [0x05, 0x01, 0x00, 0x01]);
            let mut addr = [0u8; 6];
            client.read_exact(&mut addr).unwrap();
            let port = u16::from_be_bytes([addr[4], addr[5]]);
            assert_eq!(port, target_addr.port());
            let upstream = TcpStream::connect(target_addr).unwrap();
            client
                .write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0])
                .unwrap();
            let mut up_read = upstream.try_clone().unwrap();
            let mut up_write = upstream;
            let mut client_write = client.try_clone().unwrap();
            let c2s = thread::spawn(move || {
                let mut buf = [0u8; 1024];
                loop {
                    match client.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if up_write.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
            let mut buf = [0u8; 1024];
            loop {
                match up_read.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if client_write.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = c2s.join();
        });
        let options = SseConnectOptions {
            url: format!("http://127.0.0.1:{}/events", target_addr.port()),
            proxy: Some(format!("socks5://127.0.0.1:{}", socks_addr.port())),
            connect_timeout_ms: 3_000,
            read_timeout_ms: 60,
            ..Default::default()
        };
        let mut conn = SseConnection::connect(&options).unwrap();
        let mut events = Vec::new();
        for _ in 0..100 {
            match conn.read_events() {
                Ok(mut batch) => events.append(&mut batch),
                Err(SseError::Closed(_)) => break,
                Err(err) => panic!("unexpected SSE error: {err}"),
            }
            if !events.is_empty() {
                break;
            }
        }
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event, "hello");
        assert_eq!(events[0].data, "via-socks");
        assert_eq!(events[0].id.as_deref(), Some("s1"));
        drop(conn);
        target_thread.join().unwrap();
        socks_thread.join().unwrap();
    }

    fn compress_sse_body(encoding: &str, raw: &[u8]) -> Vec<u8> {
        match encoding {
            "gzip" => {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(raw).unwrap();
                encoder.finish().unwrap()
            }
            "deflate" => {
                let mut encoder =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                encoder.write_all(raw).unwrap();
                encoder.finish().unwrap()
            }
            "br" => {
                let mut out = Vec::new();
                {
                    let mut encoder =
                        brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
                    encoder.write_all(raw).unwrap();
                }
                out
            }
            "zstd" => zstd::stream::encode_all(raw, 3).unwrap(),
            other => panic!("unsupported encoding {other}"),
        }
    }

    #[test]
    fn connection_decompresses_gzip_deflate_brotli_and_zstd_chunked_streams() {
        for encoding in ["gzip", "deflate", "br", "zstd"] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let raw = format!(
                ": comment\n\nevent: update\nid: 1\ndata: compressed-{encoding}\n\ndata: second\n\n"
            );
            let compressed = compress_sse_body(encoding, raw.as_bytes());
            let server = thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with("GET /events HTTP/1.1"), "{line}");
                let mut accept_encoding = String::new();
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                        break;
                    }
                    if header.to_ascii_lowercase().starts_with("accept-encoding:") {
                        accept_encoding = header.to_ascii_lowercase();
                    }
                }
                assert!(accept_encoding.contains("gzip"), "{accept_encoding}");
                assert!(accept_encoding.contains("br"), "{accept_encoding}");
                assert!(accept_encoding.contains("zstd"), "{accept_encoding}");
                let mut out = stream;
                out.write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nContent-Encoding: {encoding}\r\n\r\n"
                    )
                    .as_bytes(),
                )
                .unwrap();
                let midpoint = compressed.len() / 2;
                for part in [&compressed[..midpoint], &compressed[midpoint..]] {
                    if part.is_empty() {
                        continue;
                    }
                    out.write_all(format!("{:x}\r\n", part.len()).as_bytes())
                        .unwrap();
                    out.write_all(part).unwrap();
                    out.write_all(b"\r\n").unwrap();
                    out.flush().unwrap();
                    thread::sleep(Duration::from_millis(10));
                }
                out.write_all(b"0\r\n\r\n").unwrap();
                out.flush().unwrap();
                thread::sleep(Duration::from_millis(150));
            });
            let options = SseConnectOptions {
                url: format!("http://{addr}/events"),
                read_timeout_ms: 60,
                ..Default::default()
            };
            let mut conn = SseConnection::connect(&options).unwrap();
            let mut events = Vec::new();
            for _ in 0..200 {
                match conn.read_events() {
                    Ok(mut batch) => events.append(&mut batch),
                    Err(SseError::Closed(_)) => break,
                    Err(err) => panic!("{encoding}: unexpected SSE error: {err}"),
                }
                if events.len() >= 2 {
                    break;
                }
            }
            assert_eq!(events.len(), 2, "{encoding}: {events:?}");
            assert_eq!(events[0].event, "update");
            assert_eq!(events[0].data, format!("compressed-{encoding}"));
            assert_eq!(events[0].id.as_deref(), Some("1"));
            assert_eq!(events[1].data, "second");
            server.join().unwrap();
        }

        // Unsupported content encoding is rejected with a clear config error.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" {
                    break;
                }
            }
            let mut out = stream;
            out.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Encoding: snappy\r\n\r\n",
            )
            .unwrap();
            out.flush().unwrap();
        });
        let err = SseConnection::connect(&SseConnectOptions {
            url: format!("http://{addr}/events"),
            ..Default::default()
        })
        .unwrap_err();
        assert!(
            matches!(&err, SseError::Config(message) if message.contains("不支持的 SSE 响应压缩编码")),
            "unexpected: {err}"
        );
        server.join().unwrap();
    }
}
