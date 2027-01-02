//! PRO-04 / PRO-09: blocking RFC 6455 WebSocket client used by the desktop
//! WebSocket debugger.
//!
//! Features: `ws://` / `wss://` handshake, custom headers, subprotocol
//! negotiation, optional `permessage-deflate` compression (RFC 7692), masked
//! client frames, fragmented server messages, Ping / Pong and Close handling,
//! maximum message size enforcement and optional HTTP `CONNECT` / SOCKS5
//! proxy, custom CA and TLS verification control. The UI drives the blocking
//! client from a background thread with short read timeouts.

use base64::Engine as _;
use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use ring::rand::{SecureRandom, SystemRandom};
use sha1::{Digest, Sha1};
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use url::{Host, Url};

pub const WS_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_MAX_MESSAGE_BYTES: usize = 1024 * 1024;
pub const MAX_HEADER_BYTES: usize = 16 * 1024;

#[derive(Debug)]
pub enum WsError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    InvalidHeader(String),
    Io(io::Error),
    Tls(String),
    Proxy(String),
    HttpStatus { status: u16, detail: String },
    Handshake(String),
    Protocol(String),
    MessageTooLarge { limit: usize, actual: usize },
    Closed { code: Option<u16>, reason: String },
}

impl WsError {
    /// True when the error comes from a read timeout (used by the UI worker
    /// loop to keep polling control commands).
    pub fn is_timeout(&self) -> bool {
        match self {
            WsError::Io(err) => matches!(
                err.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ),
            _ => false,
        }
    }

    pub fn is_connection_lost(&self) -> bool {
        match self {
            WsError::Io(err) => !matches!(
                err.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ),
            WsError::Closed { .. } | WsError::Protocol(_) => true,
            _ => false,
        }
    }
}

impl fmt::Display for WsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WsError::InvalidUrl(msg) => write!(f, "WebSocket 地址无效：{msg}"),
            WsError::UnsupportedScheme(scheme) => {
                write!(f, "仅支持 ws:// 与 wss:// 地址（收到 `{scheme}`）")
            }
            WsError::InvalidHeader(msg) => write!(f, "请求头无效：{msg}"),
            WsError::Io(err) => write!(f, "网络读写失败：{err}"),
            WsError::Tls(msg) => write!(f, "TLS 错误：{msg}"),
            WsError::Proxy(msg) => write!(f, "代理连接失败：{msg}"),
            WsError::HttpStatus { status, detail } => {
                if detail.is_empty() {
                    write!(f, "WebSocket 握手失败：HTTP {status}")
                } else {
                    write!(f, "WebSocket 握手失败：HTTP {status}（{detail}）")
                }
            }
            WsError::Handshake(msg) => write!(f, "WebSocket 握手校验失败：{msg}"),
            WsError::Protocol(msg) => write!(f, "WebSocket 协议错误：{msg}"),
            WsError::MessageTooLarge { limit, actual } => {
                write!(f, "单条消息超过大小上限（上限 {limit} 字节，收到 {actual} 字节）")
            }
            WsError::Closed { code, reason } => match code {
                Some(code) => write!(f, "连接已关闭（{code} {reason}）"),
                None => {
                    if reason.is_empty() {
                        write!(f, "连接已关闭")
                    } else {
                        write!(f, "连接已关闭（{reason}）")
                    }
                }
            },
        }
    }
}

impl std::error::Error for WsError {}

impl From<io::Error> for WsError {
    fn from(err: io::Error) -> Self {
        WsError::Io(err)
    }
}

/// Connection parameters (PRO-04 / PRO-09).
#[derive(Clone, Debug)]
pub struct WsConnectOptions {
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// Comma separated subprotocol list, e.g. `chat, json`.
    pub subprotocols: String,
    pub connect_timeout_ms: u64,
    pub max_message_bytes: usize,
    /// Verify TLS certificates for wss:// (default true).
    pub verify_tls: bool,
    /// Optional PEM root CA bundle for wss://.
    pub ca_cert_path: Option<String>,
    /// Optional client certificate for mTLS (PKCS#12 `.p12`/`.pfx` or combined
    /// PEM with CERTIFICATE + PKCS#8 PRIVATE KEY blocks).
    pub client_cert_path: Option<String>,
    /// Password for the PKCS#12 client certificate (ignored for PEM).
    pub client_cert_password: Option<String>,
    /// Optional HTTP proxy URL (`http://host:port`, optional Basic auth).
    pub proxy: Option<String>,
    /// Force direct connections (bypass proxy / environment proxies).
    pub direct: bool,
    /// Periodic Ping interval in milliseconds (0 disables keepalive Pings).
    pub ping_interval_ms: u64,
    /// Reconnect automatically after network errors / server close.
    pub auto_reconnect: bool,
    /// Offer `permessage-deflate` compression (RFC 7692). The server may
    /// decline; `ConnectedWs::permessage_deflate_enabled` reports the result.
    pub permessage_deflate: bool,
}

impl Default for WsConnectOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            headers: Vec::new(),
            subprotocols: String::new(),
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            max_message_bytes: DEFAULT_MAX_MESSAGE_BYTES,
            verify_tls: true,
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            proxy: None,
            direct: false,
            ping_interval_ms: 0,
            auto_reconnect: false,
            permessage_deflate: true,
        }
    }
}

/// Messages yielded by [`ConnectedWs::read_message`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsMessage {
    Text(String),
    Binary(Vec<u8>),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close { code: Option<u16>, reason: String },
}

impl WsMessage {
    pub fn kind(&self) -> &'static str {
        match self {
            WsMessage::Text(_) => "TEXT",
            WsMessage::Binary(_) => "BINARY",
            WsMessage::Ping(_) => "PING",
            WsMessage::Pong(_) => "PONG",
            WsMessage::Close { .. } => "CLOSE",
        }
    }

    pub fn byte_len(&self) -> usize {
        match self {
            WsMessage::Text(text) => text.len(),
            WsMessage::Binary(bytes)
            | WsMessage::Ping(bytes)
            | WsMessage::Pong(bytes) => bytes.len(),
            WsMessage::Close { reason, .. } => reason.len(),
        }
    }
}

/// Compute `Sec-WebSocket-Accept` from the client key (RFC 6455 §4.2.2).
pub fn accept_key(client_key: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(client_key.as_bytes());
    hasher.update(WS_GUID.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(hasher.finalize())
}

enum WsStream {
    Plain(TcpStream),
    Tls(native_tls::TlsStream<TcpStream>),
}

impl WsStream {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        match self {
            WsStream::Plain(stream) => stream.set_read_timeout(timeout),
            WsStream::Tls(stream) => stream.get_ref().set_read_timeout(timeout),
        }
    }
}

impl Read for WsStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            WsStream::Plain(stream) => stream.read(buf),
            WsStream::Tls(stream) => stream.read(buf),
        }
    }
}

impl Write for WsStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            WsStream::Plain(stream) => stream.write(buf),
            WsStream::Tls(stream) => stream.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            WsStream::Plain(stream) => stream.flush(),
            WsStream::Tls(stream) => stream.flush(),
        }
    }
}

/// Connected WebSocket client (masked client frames, unmasked-tolerant reader).
pub struct ConnectedWs {
    stream: WsStream,
    url: String,
    pub selected_protocol: Option<String>,
    max_message_bytes: usize,
    deflate: Option<DeflateCodec>,
    /// First frame opcode, whether RSV1 marked it compressed, and bytes.
    fragment: Option<(u8, bool, Vec<u8>)>,
    closed: bool,
}

impl fmt::Debug for ConnectedWs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectedWs")
            .field("url", &self.url)
            .field("selected_protocol", &self.selected_protocol)
            .field("max_message_bytes", &self.max_message_bytes)
            .finish()
    }
}

fn connect_tcp(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, WsError> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| WsError::Io(io::Error::new(e.kind(), format!("无法解析主机 `{host}`：{e}"))))?
        .collect();
    let Some(addr) = addrs.first().copied() else {
        return Err(WsError::Io(io::Error::new(
            io::ErrorKind::NotFound,
            format!("主机 `{host}` 没有可用地址"),
        )));
    };
    let stream = TcpStream::connect_timeout(&addr, timeout)?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

fn strip_pem_certs(text: &str) -> Vec<&str> {
    let mut blocks = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let after = &rest[start..];
        let Some(end_rel) = after.find("-----END CERTIFICATE-----") else {
            break;
        };
        let end = end_rel + "-----END CERTIFICATE-----".len();
        blocks.push(&after[..end]);
        rest = &after[end..];
    }
    blocks
}

/// Split a combined PEM client bundle into certificate blocks (concatenated)
/// and one PKCS#8 private key block. Legacy RSA/EC key formats are rejected
/// with a readable Chinese error because native-tls requires PKCS#8.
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
fn load_client_identity(path: &str, password: &str) -> Result<native_tls::Identity, WsError> {
    let bytes = std::fs::read(path)
        .map_err(|e| WsError::Tls(format!("无法读取客户端证书 `{path}`：{e}")))?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "p12" || ext == "pfx" {
        return native_tls::Identity::from_pkcs12(&bytes, password).map_err(|e| {
            WsError::Tls(format!(
                "客户端 PKCS#12 证书加载失败（`{path}`）：{e}（请检查文件与密码）"
            ))
        });
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| WsError::Tls(format!("客户端 PEM 证书 `{path}` 不是有效 UTF-8 文本")))?;
    let (cert_pem, key_pem) = split_client_pem(&text)
        .map_err(|e| WsError::Tls(format!("客户端证书 `{path}` 无效：{e}")))?;
    native_tls::Identity::from_pkcs8(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|e| {
        WsError::Tls(format!(
            "客户端证书 `{path}` 解析失败（需 PKCS#8 私钥）：{e}"
        ))
    })
}

/// Open a plain TCP tunnel through an HTTP `CONNECT` or SOCKS5 proxy.
///
/// Used by the WebSocket transport and by other protocol clients (for example
/// MQTT) that need the same proxy / auth / timeout behavior.
pub fn open_proxy_tunnel(
    proxy_raw: &str,
    target_host: &str,
    target_port: u16,
    timeout: Duration,
) -> Result<TcpStream, WsError> {
    let proxy_url = Url::parse(proxy_raw)
        .map_err(|e| WsError::Proxy(format!("代理地址 `{proxy_raw}` 无效：{e}")))?;
    match proxy_url.scheme() {
        "http" | "https" => {}
        "socks5" | "socks5h" => {
            return open_socks5_tunnel(&proxy_url, target_host, target_port, timeout);
        }
        other => {
            return Err(WsError::Proxy(format!(
                "仅支持 http:// / https:// / socks5:// 代理（收到 `{other}://`）"
            )));
        }
    }
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| WsError::Proxy("代理地址缺少主机".into()))?;
    let proxy_port = proxy_url.port().unwrap_or(80);
    let mut stream = connect_tcp(proxy_host, proxy_port, timeout)?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let target = if target_host.contains(':') && !target_host.starts_with('[') {
        format!("[{target_host}]:{target_port}")
    } else {
        format!("{target_host}:{target_port}")
    };
    let mut request = format!(
        "CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: Keep-Alive\r\n"
    );
    if !proxy_url.username().is_empty() || proxy_url.password().is_some() {
        let user = proxy_url.username();
        let pass = proxy_url.password().unwrap_or("");
        let auth = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
        request.push_str(&format!("Proxy-Authorization: Basic {auth}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while buf.len() < MAX_HEADER_BYTES {
        stream.read_exact(&mut byte)?;
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let status_line = text.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(0);
    if !(200..300).contains(&status) {
        let detail: String = text.chars().take(160).collect();
        return Err(WsError::Proxy(format!(
            "代理 CONNECT 返回 HTTP {status}：{detail}"
        )));
    }
    let _ = stream.set_read_timeout(None);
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
) -> Result<TcpStream, WsError> {
    let proxy_host = proxy_url
        .host_str()
        .ok_or_else(|| WsError::Proxy("SOCKS5 代理缺少主机".into()))?;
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
        .map_err(|e| WsError::Proxy(format!("发送 SOCKS5 握手失败：{e}")))?;
    stream.flush().ok();
    let mut reply = [0u8; 2];
    stream
        .read_exact(&mut reply)
        .map_err(|e| WsError::Proxy(format!("读取 SOCKS5 握手响应失败：{e}")))?;
    if reply[0] != 0x05 {
        return Err(WsError::Proxy(format!(
            "SOCKS5 代理版本不匹配（收到 0x{:02x}）",
            reply[0]
        )));
    }
    match reply[1] {
        0x00 => {}
        0x02 => {
            if username.len() > 255 || password.len() > 255 {
                return Err(WsError::Proxy("SOCKS5 用户名或密码过长".into()));
            }
            let mut auth = vec![0x01u8, username.len() as u8];
            auth.extend_from_slice(username.as_bytes());
            auth.push(password.len() as u8);
            auth.extend_from_slice(password.as_bytes());
            stream
                .write_all(&auth)
                .map_err(|e| WsError::Proxy(format!("发送 SOCKS5 认证失败：{e}")))?;
            let mut auth_reply = [0u8; 2];
            stream
                .read_exact(&mut auth_reply)
                .map_err(|e| WsError::Proxy(format!("读取 SOCKS5 认证响应失败：{e}")))?;
            if auth_reply[1] != 0x00 {
                return Err(WsError::Proxy(
                    "SOCKS5 代理用户名 / 密码认证失败".into(),
                ));
            }
        }
        0xff => {
            return Err(WsError::Proxy(
                "SOCKS5 代理不接受任何提供的认证方式".into(),
            ));
        }
        other => {
            return Err(WsError::Proxy(format!(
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
            return Err(WsError::Proxy("SOCKS5 目标主机名长度无效".into()));
        }
        request.push(0x03);
        request.push(host_bytes.len() as u8);
        request.extend_from_slice(host_bytes);
    }
    request.extend_from_slice(&target_port.to_be_bytes());
    stream
        .write_all(&request)
        .map_err(|e| WsError::Proxy(format!("发送 SOCKS5 CONNECT 请求失败：{e}")))?;
    stream.flush().ok();
    let mut head = [0u8; 4];
    stream
        .read_exact(&mut head)
        .map_err(|e| WsError::Proxy(format!("读取 SOCKS5 CONNECT 响应失败：{e}")))?;
    if head[0] != 0x05 {
        return Err(WsError::Proxy("SOCKS5 CONNECT 响应版本无效".into()));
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
        return Err(WsError::Proxy(format!(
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
                .map_err(|e| WsError::Proxy(format!("读取 SOCKS5 绑定地址失败：{e}")))?;
            len[0] as usize
        }
        other => {
            return Err(WsError::Proxy(format!(
                "SOCKS5 响应地址类型无效（0x{other:02x}）"
            )));
        }
    };
    let mut discard = vec![0u8; addr_len + 2];
    stream
        .read_exact(&mut discard)
        .map_err(|e| WsError::Proxy(format!("读取 SOCKS5 绑定地址失败：{e}")))?;
    let _ = stream.set_read_timeout(None);
    Ok(stream)
}

fn validate_header_line(name: &str, value: &str) -> Result<(), WsError> {
    if name.is_empty() || name.bytes().any(|b| b <= 0x20 || b >= 0x7f || b == b':') {
        return Err(WsError::InvalidHeader(format!("请求头名称 `{name}` 无效")));
    }
    if value.contains('\r') || value.contains('\n') {
        return Err(WsError::InvalidHeader(format!(
            "请求头 `{name}` 的值不能包含换行"
        )));
    }
    Ok(())
}

fn is_reserved_handshake_header(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "host"
            | "upgrade"
            | "connection"
            | "sec-websocket-key"
            | "sec-websocket-version"
            | "sec-websocket-protocol"
            | "sec-websocket-extensions"
            | "content-length"
            | "transfer-encoding"
            | "proxy-connection"
            | "proxy-authorization"
    )
}

/// Negotiated `permessage-deflate` parameters (RFC 7692 §7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PermessageDeflateParams {
    server_no_context_takeover: bool,
    client_no_context_takeover: bool,
    server_max_window_bits: Option<u8>,
    client_max_window_bits: Option<u8>,
}

/// Parse the server's `Sec-WebSocket-Extensions` response. Only
/// `permessage-deflate` is supported; unknown or malformed extensions fail the
/// handshake as required by RFC 6455 §9.1.
fn parse_permessage_deflate_header(
    headers: &[(String, String)],
    offered: bool,
) -> Result<Option<PermessageDeflateParams>, WsError> {
    let mut result: Option<PermessageDeflateParams> = None;
    for (name, value) in headers {
        if name != "sec-websocket-extensions" {
            continue;
        }
        for entry in value.split(',') {
            let entry = entry.trim();
            if entry.is_empty() {
                continue;
            }
            let mut parts = entry.split(';');
            let ext = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            if ext != "permessage-deflate" {
                return Err(WsError::Handshake(format!(
                    "服务器选择了未请求的扩展 `{ext}`"
                )));
            }
            if !offered {
                return Err(WsError::Handshake(
                    "服务器启用了未协商的 permessage-deflate 扩展".into(),
                ));
            }
            if result.is_some() {
                return Err(WsError::Handshake(
                    "服务器重复返回 permessage-deflate 扩展".into(),
                ));
            }
            let mut params = PermessageDeflateParams {
                server_no_context_takeover: false,
                client_no_context_takeover: false,
                server_max_window_bits: None,
                client_max_window_bits: None,
            };
            let mut seen: Vec<String> = Vec::new();
            for part in parts {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                let (key, val) = match part.split_once('=') {
                    Some((k, v)) => (
                        k.trim().to_ascii_lowercase(),
                        Some(v.trim().trim_matches('"').to_string()),
                    ),
                    None => (part.to_ascii_lowercase(), None),
                };
                if seen.contains(&key) {
                    return Err(WsError::Handshake(format!(
                        "permessage-deflate 参数重复：`{key}`"
                    )));
                }
                seen.push(key.clone());
                match key.as_str() {
                    "server_no_context_takeover" => {
                        if val.is_some() {
                            return Err(WsError::Handshake(
                                "server_no_context_takeover 不能带参数值".into(),
                            ));
                        }
                        params.server_no_context_takeover = true;
                    }
                    "client_no_context_takeover" => {
                        if val.is_some() {
                            return Err(WsError::Handshake(
                                "client_no_context_takeover 不能带参数值".into(),
                            ));
                        }
                        params.client_no_context_takeover = true;
                    }
                    "server_max_window_bits" | "client_max_window_bits" => {
                        let Some(raw) = val else {
                            return Err(WsError::Handshake(format!(
                                "permessage-deflate 参数 `{key}` 缺少值"
                            )));
                        };
                        let bits: u8 = raw.parse().map_err(|_| {
                            WsError::Handshake(format!("permessage-deflate 参数 `{key}` 无效：`{raw}`"))
                        })?;
                        if !(8..=15).contains(&bits) {
                            return Err(WsError::Handshake(format!(
                                "permessage-deflate 参数 `{key}` 超出范围（8–15）：{bits}"
                            )));
                        }
                        if key == "server_max_window_bits" {
                            params.server_max_window_bits = Some(bits);
                        } else {
                            params.client_max_window_bits = Some(bits);
                        }
                    }
                    other => {
                        return Err(WsError::Handshake(format!(
                            "不支持的 permessage-deflate 参数：`{other}`"
                        )));
                    }
                }
            }
            result = Some(params);
        }
    }
    Ok(result)
}

struct DeflateCodec {
    compressor: Compress,
    decompressor: Decompress,
    client_no_context_takeover: bool,
    server_no_context_takeover: bool,
    /// When the server requests a client window smaller than 15 bits we emit
    /// stored (uncompressed) deflate blocks so no back-reference can exceed it.
    client_stored_blocks: bool,
}

impl DeflateCodec {
    fn new(params: PermessageDeflateParams) -> Self {
        let client_stored_blocks = params
            .client_max_window_bits
            .is_some_and(|bits| bits < 15);
        Self {
            compressor: new_deflate_compressor(client_stored_blocks),
            decompressor: Decompress::new(false),
            client_no_context_takeover: params.client_no_context_takeover,
            server_no_context_takeover: params.server_no_context_takeover,
            client_stored_blocks,
        }
    }

    fn compress_message(&mut self, data: &[u8]) -> Result<Vec<u8>, WsError> {
        if self.client_no_context_takeover {
            self.compressor = new_deflate_compressor(self.client_stored_blocks);
        }
        let base_in = self.compressor.total_in();
        let mut out = Vec::new();
        loop {
            let consumed = (self.compressor.total_in() - base_in) as usize;
            let remaining = &data[consumed.min(data.len())..];
            let before_out = self.compressor.total_out();
            out.reserve(remaining.len() + remaining.len() / 8 + 1024);
            let status = self
                .compressor
                .compress_vec(remaining, &mut out, FlushCompress::Sync)
                .map_err(|e| WsError::Protocol(format!("permessage-deflate 压缩失败：{e}")))?;
            let produced = (self.compressor.total_out() - before_out) as usize;
            let now_consumed = (self.compressor.total_in() - base_in) as usize;
            if now_consumed >= data.len() && out.ends_with(&[0x00, 0x00, 0xff, 0xff]) {
                break;
            }
            if status == Status::StreamEnd {
                break;
            }
            if produced == 0 && now_consumed <= consumed {
                if now_consumed >= data.len() {
                    return Err(WsError::Protocol(
                        "permessage-deflate 压缩输出未以 sync flush 结束".into(),
                    ));
                }
                out.reserve(4096);
            }
        }
        // RFC 7692 §7.2.1: remove the trailing empty stored block.
        if out.ends_with(&[0x00, 0x00, 0xff, 0xff]) {
            out.truncate(out.len() - 4);
        }
        Ok(out)
    }

    fn decompress_message(&mut self, data: &[u8], max_bytes: usize) -> Result<Vec<u8>, WsError> {
        if self.server_no_context_takeover {
            self.decompressor = Decompress::new(false);
        }
        let mut input = Vec::with_capacity(data.len() + 4);
        input.extend_from_slice(data);
        input.extend_from_slice(&[0x00, 0x00, 0xff, 0xff]);
        let base_in = self.decompressor.total_in();
        let mut out = Vec::new();
        loop {
            let consumed = (self.decompressor.total_in() - base_in) as usize;
            let remaining = &input[consumed.min(input.len())..];
            let before_out = self.decompressor.total_out();
            out.reserve(remaining.len().saturating_add(4096));
            let status = self
                .decompressor
                .decompress_vec(remaining, &mut out, FlushDecompress::Sync)
                .map_err(|e| WsError::Protocol(format!("permessage-deflate 解压失败：{e}")))?;
            let produced = (self.decompressor.total_out() - before_out) as usize;
            if out.len() > max_bytes {
                return Err(WsError::MessageTooLarge {
                    limit: max_bytes,
                    actual: out.len(),
                });
            }
            let now_consumed = (self.decompressor.total_in() - base_in) as usize;
            if now_consumed >= input.len() && produced == 0 {
                break;
            }
            if status == Status::StreamEnd {
                break;
            }
            if produced == 0 && now_consumed <= consumed {
                if remaining.is_empty() {
                    break;
                }
                out.reserve(4096);
            }
        }
        Ok(out)
    }
}

fn new_deflate_compressor(stored_blocks: bool) -> Compress {
    let level = if stored_blocks {
        Compression::none()
    } else {
        Compression::default()
    };
    Compress::new(level, false)
}

/// Connect and perform the WebSocket opening handshake (RFC 6455).
pub fn connect(options: &WsConnectOptions) -> Result<ConnectedWs, WsError> {
    // Validate custom headers before touching the network.
    for (name, value) in &options.headers {
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            continue;
        }
        validate_header_line(name, value)?;
    }
    let raw_url = options.url.trim();
    let url = Url::parse(raw_url).map_err(|e| WsError::InvalidUrl(format!("`{raw_url}`：{e}")))?;
    let scheme = url.scheme();
    if scheme != "ws" && scheme != "wss" {
        return Err(WsError::UnsupportedScheme(scheme.to_string()));
    }
    let secure = scheme == "wss";
    let host = url
        .host_str()
        .ok_or_else(|| WsError::InvalidUrl("缺少主机名".into()))?
        .to_string();
    let connect_host = host.trim_start_matches('[').trim_end_matches(']').to_string();
    let port = url.port().unwrap_or(if secure { 443 } else { 80 });
    let default_port = (secure && port == 443) || (!secure && port == 80);
    let host_header = if default_port {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    let mut path = url.path().to_string();
    if path.is_empty() {
        path.push('/');
    }
    if let Some(q) = url.query() {
        path.push('?');
        path.push_str(q);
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
    if let Err(err) = tcp.set_read_timeout(Some(timeout)) {
        return Err(WsError::Io(err));
    }
    let _ = tcp.set_write_timeout(Some(timeout));

    let mut stream = if secure {
        let mut builder = native_tls::TlsConnector::builder();
        if !options.verify_tls {
            builder.danger_accept_invalid_certs(true);
            builder.danger_accept_invalid_hostnames(true);
        }
        if let Some(path) = options
            .ca_cert_path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            let text = std::fs::read_to_string(path).map_err(|e| {
                WsError::Tls(format!("无法读取自定义 CA 证书 `{path}`：{e}"))
            })?;
            let blocks = strip_pem_certs(&text);
            if blocks.is_empty() {
                return Err(WsError::Tls(format!(
                    "自定义 CA 证书 `{path}` 中未找到 CERTIFICATE 块"
                )));
            }
            for block in blocks {
                let cert = native_tls::Certificate::from_pem(block.as_bytes()).map_err(|e| {
                    WsError::Tls(format!("自定义 CA 证书 `{path}` 解析失败：{e}"))
                })?;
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
            .map_err(|e| WsError::Tls(format!("初始化 TLS 失败：{e}")))?;
        let sni = match url.host() {
            Some(Host::Ipv6(addr)) => addr.to_string(),
            _ => connect_host.clone(),
        };
        let tls = connector
            .connect(&sni, tcp)
            .map_err(|e| WsError::Tls(format!("TLS 握手失败：{e}")))?;
        WsStream::Tls(tls)
    } else {
        WsStream::Plain(tcp)
    };

    let mut nonce = [0u8; 16];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| WsError::Handshake("无法生成 WebSocket 随机密钥".into()))?;
    let key = base64::engine::general_purpose::STANDARD.encode(nonce);

    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host_header}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
    );
    let subprotocols: Vec<&str> = options
        .subprotocols
        .split(|c| c == ',' || c == ' ' || c == ';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if !subprotocols.is_empty() {
        request.push_str(&format!(
            "Sec-WebSocket-Protocol: {}\r\n",
            subprotocols.join(", ")
        ));
    }
    if options.permessage_deflate {
        request.push_str(
            "Sec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n",
        );
    }
    if !url.username().is_empty() || url.password().is_some() {
        let auth = base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            url.username(),
            url.password().unwrap_or("")
        ));
        request.push_str(&format!("Authorization: Basic {auth}\r\n"));
    }
    for (name, value) in &options.headers {
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            continue;
        }
        validate_header_line(name, value)?;
        if is_reserved_handshake_header(name) {
            continue;
        }
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes())?;
    stream.flush()?;

    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while buf.len() < MAX_HEADER_BYTES {
        stream.read_exact(&mut byte).map_err(|e| {
            if e.kind() == io::ErrorKind::UnexpectedEof {
                WsError::Handshake("服务器在握手完成前关闭连接".into())
            } else {
                WsError::Io(e)
            }
        })?;
        buf.push(byte[0]);
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    if !buf.ends_with(b"\r\n\r\n") {
        return Err(WsError::Handshake("握手响应头超过 16 KB 上限".into()));
    }
    let response = String::from_utf8_lossy(&buf);
    let mut lines = response.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.split_whitespace();
    let _version = parts.next().unwrap_or("");
    let status: u16 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut headers = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    if status != 101 {
        let detail = format!("{} {}", parts.collect::<Vec<_>>().join(" "), {
            let body: String = response.chars().take(120).collect();
            body
        });
        return Err(WsError::HttpStatus {
            status,
            detail: detail.trim().to_string(),
        });
    }
    let accept = headers
        .iter()
        .find(|(name, _)| name == "sec-websocket-accept")
        .map(|(_, value)| value.as_str())
        .unwrap_or("");
    let expected = accept_key(&key);
    if accept != expected {
        return Err(WsError::Handshake(format!(
            "Sec-WebSocket-Accept 不匹配（期望 `{expected}`，实际 `{accept}`）"
        )));
    }
    let selected_protocol = headers
        .iter()
        .find(|(name, _)| name == "sec-websocket-protocol")
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Some(expected_proto) = selected_protocol.as_ref() {
        if !subprotocols.contains(&expected_proto.as_str()) {
            return Err(WsError::Handshake(format!(
                "服务器选择了未请求的子协议 `{expected_proto}`"
            )));
        }
    }
    let deflate = parse_permessage_deflate_header(&headers, options.permessage_deflate)?
        .map(DeflateCodec::new);
    // Clear the handshake timeout; the UI worker sets a short poll timeout.
    let _ = stream.set_timeout(None);
    Ok(ConnectedWs {
        stream,
        url: url.to_string(),
        selected_protocol,
        max_message_bytes: options.max_message_bytes.max(1),
        deflate,
        fragment: None,
        closed: false,
    })
}

impl ConnectedWs {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn max_message_bytes(&self) -> usize {
        self.max_message_bytes
    }

    /// True when `permessage-deflate` was negotiated with the server.
    pub fn permessage_deflate_enabled(&self) -> bool {
        self.deflate.is_some()
    }

    /// Set the read timeout on the underlying socket (short timeouts let the
    /// worker thread keep polling control commands and ping timers).
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), WsError> {
        self.stream.set_timeout(timeout).map_err(WsError::Io)
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        self.write_frame_rsv(opcode, false, payload)
    }

    fn write_frame_rsv(&mut self, opcode: u8, rsv1: bool, payload: &[u8]) -> Result<(), WsError> {
        let mut frame = Vec::with_capacity(14 + payload.len());
        frame.push(0x80 | if rsv1 { 0x40 } else { 0 } | opcode);
        let len = payload.len();
        if len <= 125 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        let mut mask = [0u8; 4];
        SystemRandom::new()
            .fill(&mut mask)
            .map_err(|_| WsError::Protocol("无法生成掩码".into()))?;
        frame.extend_from_slice(&mask);
        for (idx, byte) in payload.iter().enumerate() {
            frame.push(byte ^ mask[idx % 4]);
        }
        self.stream.write_all(&frame)?;
        self.stream.flush()?;
        Ok(())
    }

    fn send_data(&mut self, opcode: u8, payload: &[u8]) -> Result<(), WsError> {
        if let Some(codec) = self.deflate.as_mut() {
            let compressed = codec.compress_message(payload)?;
            self.write_frame_rsv(opcode, true, &compressed)
        } else {
            self.write_frame(opcode, payload)
        }
    }

    pub fn send_text(&mut self, text: &str) -> Result<(), WsError> {
        self.send_data(0x1, text.as_bytes())
    }

    pub fn send_binary(&mut self, bytes: &[u8]) -> Result<(), WsError> {
        self.send_data(0x2, bytes)
    }

    pub fn send_ping(&mut self, payload: &[u8]) -> Result<(), WsError> {
        if payload.len() > 125 {
            return Err(WsError::Protocol("Ping 负载不能超过 125 字节".into()));
        }
        self.write_frame(0x9, payload)
    }

    pub fn send_pong(&mut self, payload: &[u8]) -> Result<(), WsError> {
        if payload.len() > 125 {
            return Err(WsError::Protocol("Pong 负载不能超过 125 字节".into()));
        }
        self.write_frame(0xA, payload)
    }

    pub fn close(&mut self, code: u16, reason: &str) -> Result<(), WsError> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&code.to_be_bytes());
        let mut end = reason.len().min(123);
        while end > 0 && !reason.is_char_boundary(end) {
            end -= 1;
        }
        payload.extend_from_slice(&reason.as_bytes()[..end]);
        self.write_frame(0x8, &payload)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), WsError> {
        self.stream.read_exact(buf)?;
        Ok(())
    }

    /// Read one complete message (reassembling fragmented data frames and
    /// returning control frames as-is so the caller can answer Pings).
    pub fn read_message(&mut self) -> Result<WsMessage, WsError> {
        if self.closed {
            return Err(WsError::Closed {
                code: None,
                reason: String::new(),
            });
        }
        let mut header = [0u8; 2];
        self.read_exact(&mut header)?;
        let fin = header[0] & 0x80 != 0;
        let rsv1 = header[0] & 0x40 != 0;
        let rsv_other = header[0] & 0x30;
        if rsv_other != 0 {
            return Err(WsError::Protocol(format!(
                "保留位 RSV2/RSV3 非零（0x{rsv_other:02x}）"
            )));
        }
        if rsv1 && self.deflate.is_none() {
            return Err(WsError::Protocol(
                "未协商 permessage-deflate 但收到 RSV1 置位的帧".into(),
            ));
        }
        let opcode = header[0] & 0x0f;
        if rsv1 && (opcode == 0x0 || opcode >= 0x8) {
            return Err(WsError::Protocol(
                "RSV1 只能出现在数据帧的首帧（文本 / 二进制）".into(),
            ));
        }
        let masked = header[1] & 0x80 != 0;
        let len_code = header[1] & 0x7f;
        let payload_len: u64 = match len_code {
            0..=125 => len_code as u64,
            126 => {
                let mut b = [0u8; 2];
                self.read_exact(&mut b)?;
                u16::from_be_bytes(b) as u64
            }
            127 => {
                let mut b = [0u8; 8];
                self.read_exact(&mut b)?;
                let value = u64::from_be_bytes(b);
                if value & 0x8000_0000_0000_0000 != 0 {
                    return Err(WsError::Protocol("64 位负载长度最高位必须为 0".into()));
                }
                value
            }
            _ => unreachable!(),
        };
        let mask = if masked {
            let mut m = [0u8; 4];
            self.read_exact(&mut m)?;
            Some(m)
        } else {
            None
        };
        let is_control = opcode >= 0x8;
        if is_control {
            if !fin {
                return Err(WsError::Protocol("控制帧不允许分片".into()));
            }
            if payload_len > 125 {
                return Err(WsError::Protocol("控制帧负载不能超过 125 字节".into()));
            }
        }
        let compressed = rsv1 && (opcode == 0x1 || opcode == 0x2);
        if !is_control && !compressed && payload_len > self.max_message_bytes as u64 {
            return Err(WsError::MessageTooLarge {
                limit: self.max_message_bytes,
                actual: payload_len as usize,
            });
        }
        if payload_len > 64 * 1024 * 1024 {
            return Err(WsError::MessageTooLarge {
                limit: self.max_message_bytes,
                actual: payload_len as usize,
            });
        }
        let mut payload = vec![0u8; payload_len as usize];
        if payload_len > 0 {
            self.read_exact(&mut payload)?;
        }
        if let Some(mask) = mask {
            for (idx, byte) in payload.iter_mut().enumerate() {
                *byte ^= mask[idx % 4];
            }
        }
        match opcode {
            0x8 => {
                let (code, reason) = if payload.len() >= 2 {
                    let code = u16::from_be_bytes([payload[0], payload[1]]);
                    let reason = String::from_utf8_lossy(&payload[2..]).to_string();
                    (Some(code), reason)
                } else {
                    (None, String::new())
                };
                self.closed = true;
                Ok(WsMessage::Close { code, reason })
            }
            0x9 => Ok(WsMessage::Ping(payload)),
            0xA => Ok(WsMessage::Pong(payload)),
            0x1 | 0x2 | 0x0 => {
                let (data_opcode, compressed, mut data) = match opcode {
                    0x0 => {
                        let Some((first_opcode, compressed, accumulated)) = self.fragment.take()
                        else {
                            return Err(WsError::Protocol(
                                "收到没有起始帧的 Continuation 帧".into(),
                            ));
                        };
                        (first_opcode, compressed, accumulated)
                    }
                    first => {
                        if self.fragment.is_some() {
                            return Err(WsError::Protocol(
                                "上一分片消息尚未结束就收到新的数据帧".into(),
                            ));
                        }
                        (first, compressed, Vec::new())
                    }
                };
                let wire_limit = if compressed {
                    64 * 1024 * 1024
                } else {
                    self.max_message_bytes
                };
                if data.len().saturating_add(payload.len()) > wire_limit {
                    return Err(WsError::MessageTooLarge {
                        limit: wire_limit,
                        actual: data.len() + payload.len(),
                    });
                }
                data.extend_from_slice(&payload);
                if !fin {
                    self.fragment = Some((data_opcode, compressed, data));
                    // Read the next frame as part of the same message.
                    return self.read_message();
                }
                if compressed {
                    let max_bytes = self.max_message_bytes;
                    let Some(codec) = self.deflate.as_mut() else {
                        return Err(WsError::Protocol(
                            "未协商 permessage-deflate 但收到压缩消息".into(),
                        ));
                    };
                    data = codec.decompress_message(&data, max_bytes)?;
                }
                match data_opcode {
                    0x1 => String::from_utf8(data)
                        .map(WsMessage::Text)
                        .map_err(|_| WsError::Protocol("文本消息不是有效的 UTF-8".into())),
                    0x2 => Ok(WsMessage::Binary(data)),
                    _ => Err(WsError::Protocol(format!("未知操作码 0x{data_opcode:x}"))),
                }
            }
            other => Err(WsError::Protocol(format!("未知操作码 0x{other:x}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::thread;

    fn write_server_frame(out: &mut TcpStream, fin: bool, opcode: u8, payload: &[u8]) {
        write_server_frame_rsv(out, fin, false, opcode, payload);
    }

    fn write_server_frame_rsv(
        out: &mut TcpStream,
        fin: bool,
        rsv1: bool,
        opcode: u8,
        payload: &[u8],
    ) {
        let mut frame = Vec::new();
        frame.push(
            (if fin { 0x80 } else { 0 }) | (if rsv1 { 0x40 } else { 0 }) | opcode,
        );
        if payload.len() <= 125 {
            frame.push(payload.len() as u8);
        } else if payload.len() <= u16::MAX as usize {
            frame.push(126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(payload);
        out.write_all(&frame).unwrap();
        out.flush().unwrap();
    }

    fn read_client_frame_full(stream: &mut TcpStream) -> (bool, u8, Vec<u8>) {
        let mut h = [0u8; 2];
        stream.read_exact(&mut h).unwrap();
        let rsv1 = h[0] & 0x40 != 0;
        let opcode = h[0] & 0x0f;
        let masked = h[1] & 0x80 != 0;
        assert!(masked, "client frames must be masked");
        let mut len = (h[1] & 0x7f) as usize;
        if len == 126 {
            let mut b = [0u8; 2];
            stream.read_exact(&mut b).unwrap();
            len = u16::from_be_bytes(b) as usize;
        } else if len == 127 {
            let mut b = [0u8; 8];
            stream.read_exact(&mut b).unwrap();
            len = u64::from_be_bytes(b) as usize;
        }
        let mut mask = [0u8; 4];
        stream.read_exact(&mut mask).unwrap();
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).unwrap();
        for (idx, b) in payload.iter_mut().enumerate() {
            *b ^= mask[idx % 4];
        }
        (rsv1, opcode, payload)
    }

    fn read_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        let (_, opcode, payload) = read_client_frame_full(stream);
        (opcode, payload)
    }

    /// Independent RFC 7692 compressed payload helper used by the test server.
    fn deflate_payload_with(compressor: &mut Compress, input: &[u8]) -> Vec<u8> {
        let base_in = compressor.total_in();
        let mut out = Vec::new();
        loop {
            let consumed = (compressor.total_in() - base_in) as usize;
            let remaining = &input[consumed.min(input.len())..];
            let before_out = compressor.total_out();
            out.reserve(remaining.len() + 1024);
            let status = compressor
                .compress_vec(remaining, &mut out, FlushCompress::Sync)
                .unwrap();
            let produced = (compressor.total_out() - before_out) as usize;
            let now_consumed = (compressor.total_in() - base_in) as usize;
            if now_consumed >= input.len() && out.ends_with(&[0x00, 0x00, 0xff, 0xff]) {
                break;
            }
            if status == Status::StreamEnd {
                break;
            }
            if produced == 0 && now_consumed <= consumed {
                if now_consumed >= input.len() {
                    panic!("test compressor did not emit a sync flush marker");
                }
                out.reserve(4096);
            }
        }
        if out.ends_with(&[0x00, 0x00, 0xff, 0xff]) {
            out.truncate(out.len() - 4);
        }
        out
    }

    fn deflate_payload(input: &[u8]) -> Vec<u8> {
        let mut compressor = Compress::new(Compression::default(), false);
        deflate_payload_with(&mut compressor, input)
    }

    fn inflate_payload(compressor: &mut Decompress, input: &[u8]) -> Vec<u8> {
        let mut wire = input.to_vec();
        wire.extend_from_slice(&[0x00, 0x00, 0xff, 0xff]);
        let base_in = compressor.total_in();
        let mut out = Vec::new();
        loop {
            let consumed = (compressor.total_in() - base_in) as usize;
            let remaining = &wire[consumed.min(wire.len())..];
            let before_out = compressor.total_out();
            out.reserve(4096 + remaining.len());
            compressor
                .decompress_vec(remaining, &mut out, FlushDecompress::Sync)
                .unwrap();
            let produced = (compressor.total_out() - before_out) as usize;
            let now_consumed = (compressor.total_in() - base_in) as usize;
            if now_consumed >= wire.len() && produced == 0 {
                break;
            }
            if produced == 0 && now_consumed <= consumed {
                break;
            }
        }
        out
    }

    #[test]
    fn accept_key_matches_rfc6455_example() {
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn client_handshake_messages_fragments_ping_close_and_limits() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_text = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                request_text.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            assert!(request_text.starts_with("GET /chat?x=1 HTTP/1.1\r\n"));
            assert!(request_text.contains("Upgrade: websocket\r\n"));
            assert!(request_text.contains("Sec-WebSocket-Version: 13\r\n"));
            assert!(request_text.contains("Sec-WebSocket-Protocol: chat, json\r\n"));
            assert!(request_text.contains("X-Test: yes\r\n"));
            let key = request_text
                .lines()
                .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
                .unwrap()
                .trim()
                .to_string();
            let accept = accept_key(&key);
            let mut out = stream.try_clone().unwrap();
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: chat\r\n\r\n"
            );
            out.write_all(response.as_bytes()).unwrap();
            out.flush().unwrap();

            // Expect text "hello", reply with fragmented "frag" then echo.
            let (op, payload) = read_client_frame(&mut out);
            assert_eq!(op, 1);
            assert_eq!(payload, b"hello");
            write_server_frame(&mut out, false, 0x1, b"fr");
            write_server_frame(&mut out, true, 0x0, b"ag");
            write_server_frame(&mut out, true, 0x1, b"echo:hello");
            // Expect binary, echo it.
            let (op, payload) = read_client_frame(&mut out);
            assert_eq!(op, 2);
            assert_eq!(payload, vec![1, 2, 3]);
            write_server_frame(&mut out, true, 0x2, &payload);
            // Expect ping "p", send pong "p", then server ping "srv".
            let (op, payload) = read_client_frame(&mut out);
            assert_eq!(op, 9);
            assert_eq!(payload, b"p");
            write_server_frame(&mut out, true, 0xA, b"p");
            write_server_frame(&mut out, true, 0x9, b"srv");
            // Expect client pong "srv".
            let (op, payload) = read_client_frame(&mut out);
            assert_eq!(op, 10);
            assert_eq!(payload, b"srv");
            // Send close 1000 "bye".
            let mut close_payload = 1000u16.to_be_bytes().to_vec();
            close_payload.extend_from_slice(b"bye");
            write_server_frame(&mut out, true, 0x8, &close_payload);
        });

        let options = WsConnectOptions {
            url: format!("ws://{addr}/chat?x=1"),
            headers: vec![("X-Test".into(), "yes".into())],
            subprotocols: "chat, json".into(),
            max_message_bytes: 1024,
            ..Default::default()
        };
        let mut ws = connect(&options).unwrap();
        assert_eq!(ws.selected_protocol.as_deref(), Some("chat"));
        ws.send_text("hello").unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("frag".into())
        );
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("echo:hello".into())
        );
        ws.send_binary(&[1, 2, 3]).unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Binary(vec![1, 2, 3])
        );
        ws.send_ping(b"p").unwrap();
        assert_eq!(ws.read_message().unwrap(), WsMessage::Pong(b"p".to_vec()));
        assert_eq!(ws.read_message().unwrap(), WsMessage::Ping(b"srv".to_vec()));
        ws.send_pong(b"srv").unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Close {
                code: Some(1000),
                reason: "bye".into()
            }
        );
        assert!(matches!(
            ws.read_message().unwrap_err(),
            WsError::Closed { .. }
        ));
        server.join().unwrap();
    }

    #[test]
    fn client_tunnels_through_http_connect_proxy_with_basic_auth() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut connect_lines = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                connect_lines.push(line.trim().to_string());
            }
            assert_eq!(
                connect_lines.first().map(String::as_str),
                Some("CONNECT 127.0.0.1:9999 HTTP/1.1")
            );
            let expected_auth = format!(
                "Proxy-Authorization: Basic {}",
                base64::engine::general_purpose::STANDARD.encode("alice:s3cret")
            );
            assert!(connect_lines.iter().any(|l| l == &expected_auth));
            let mut out = stream.try_clone().unwrap();
            out.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .unwrap();
            out.flush().unwrap();
            // Complete the WebSocket handshake through the tunnel.
            let mut key = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
                if let Some(k) = line.trim().strip_prefix("Sec-WebSocket-Key: ") {
                    key = k.to_string();
                }
            }
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                accept_key(&key)
            );
            out.write_all(response.as_bytes()).unwrap();
            out.flush().unwrap();
            let (opcode, payload) = read_client_frame(&mut out);
            assert_eq!(opcode, 1);
            assert_eq!(payload, b"through-proxy");
            write_server_frame(&mut out, true, 0x1, b"proxied-echo");
        });

        let options = WsConnectOptions {
            url: "ws://127.0.0.1:9999/echo".into(),
            proxy: Some(format!("http://alice:s3cret@{proxy_addr}")),
            ..Default::default()
        };
        let mut ws = connect(&options).unwrap();
        ws.send_text("through-proxy").unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("proxied-echo".into())
        );
        server.join().unwrap();
    }

    #[test]
    fn validates_urls_headers_handshake_errors_and_message_size_limit() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            // First connection: 403 Forbidden.
            {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                let mut out = stream;
                out.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                    .unwrap();
            }
            // Second connection: correct handshake, then oversized message.
            {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut key = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some(k) = line.strip_prefix("Sec-WebSocket-Key: ") {
                        key = k.trim().to_string();
                    }
                }
                let mut out = stream;
                let response = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                    accept_key(&key)
                );
                out.write_all(response.as_bytes()).unwrap();
                out.flush().unwrap();
                write_server_frame(&mut out, true, 0x1, b"01234567890123456789");
                thread::sleep(Duration::from_millis(400));
            }
        });

        assert!(matches!(
            connect(&WsConnectOptions {
                url: "http://example.com/ws".into(),
                ..Default::default()
            })
            .unwrap_err(),
            WsError::UnsupportedScheme(_)
        ));
        assert!(matches!(
            connect(&WsConnectOptions {
                url: "not a url".into(),
                ..Default::default()
            })
            .unwrap_err(),
            WsError::InvalidUrl(_)
        ));
        assert!(matches!(
            connect(&WsConnectOptions {
                url: format!("ws://{addr}/ws"),
                headers: vec![("Bad".into(), "value\r\nInjected: 1".into())],
                ..Default::default()
            })
            .unwrap_err(),
            WsError::InvalidHeader(_)
        ));
        let err = connect(&WsConnectOptions {
            url: format!("ws://{addr}/denied"),
            ..Default::default()
        })
        .unwrap_err();
        assert!(matches!(err, WsError::HttpStatus { status: 403, .. }));

        let mut ws = connect(&WsConnectOptions {
            url: format!("ws://{addr}/big"),
            max_message_bytes: 16,
            ..Default::default()
        })
        .unwrap();
        let err = ws.read_message().unwrap_err();
        assert!(matches!(
            err,
            WsError::MessageTooLarge {
                limit: 16,
                actual: 20
            }
        ));
        server.join().unwrap();
    }

    #[test]
    fn client_certificate_loader_validates_pkcs12_and_pem_inputs() {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-ws-cert-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing.p12");
        let err = load_client_identity(&missing.to_string_lossy(), "pw").err().expect("expected error");
        assert!(matches!(&err, WsError::Tls(m) if m.contains("无法读取客户端证书")));
        let bad_p12 = dir.join("bad.p12");
        std::fs::write(&bad_p12, b"not a pkcs12 bundle").unwrap();
        let err = load_client_identity(&bad_p12.to_string_lossy(), "pw").err().expect("expected error");
        assert!(
            matches!(&err, WsError::Tls(m) if m.contains("PKCS#12")),
            "unexpected: {err}"
        );
        let legacy_pem = dir.join("legacy.pem");
        std::fs::write(
            &legacy_pem,
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n-----BEGIN RSA PRIVATE KEY-----\nBBBB\n-----END RSA PRIVATE KEY-----\n",
        )
        .unwrap();
        let err = load_client_identity(&legacy_pem.to_string_lossy(), "").err().expect("expected error");
        assert!(
            matches!(&err, WsError::Tls(m) if m.contains("PKCS#8")),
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
            matches!(&err, WsError::Tls(m) if m.contains("CERTIFICATE")),
            "unexpected: {err}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn socks5_proxy_with_auth_tunnels_websocket_connection() {
        let target = TcpListener::bind("127.0.0.1:0").unwrap();
        let target_addr = target.local_addr().unwrap();
        let target_thread = thread::spawn(move || {
            let (stream, _) = target.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut key = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 {
                    break;
                }
                if let Some(value) = line.strip_prefix("Sec-WebSocket-Key: ") {
                    key = value.trim().to_string();
                }
                if line == "\r\n" {
                    break;
                }
            }
            let accept = accept_key(&key);
            let mut out = stream;
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
            );
            out.write_all(response.as_bytes()).unwrap();
            out.flush().unwrap();
            write_server_frame(&mut out, true, 0x1, b"socks-ws");
            thread::sleep(Duration::from_millis(200));
        });

        let socks = TcpListener::bind("127.0.0.1:0").unwrap();
        let socks_addr = socks.local_addr().unwrap();
        let socks_thread = thread::spawn(move || {
            let (mut client, _) = socks.accept().unwrap();
            let mut greeting = [0u8; 4];
            client.read_exact(&mut greeting).unwrap();
            assert_eq!(greeting[0], 0x05);
            assert_eq!(greeting[1], 2);
            assert_eq!(greeting[2], 0x00);
            assert_eq!(greeting[3], 0x02);
            client.write_all(&[0x05, 0x02]).unwrap();
            let mut auth_head = [0u8; 2];
            client.read_exact(&mut auth_head).unwrap();
            let mut user = vec![0u8; auth_head[1] as usize];
            client.read_exact(&mut user).unwrap();
            let mut pass_len = [0u8; 1];
            client.read_exact(&mut pass_len).unwrap();
            let mut pass = vec![0u8; pass_len[0] as usize];
            client.read_exact(&mut pass).unwrap();
            assert_eq!(user, b"alice");
            assert_eq!(pass, b"p@ss");
            client.write_all(&[0x01, 0x00]).unwrap();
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

        let options = WsConnectOptions {
            url: format!("ws://127.0.0.1:{}/via-socks", target_addr.port()),
            proxy: Some(format!(
                "socks5://alice:p%40ss@127.0.0.1:{}",
                socks_addr.port()
            )),
            connect_timeout_ms: 3_000,
            ..Default::default()
        };
        let mut ws = connect(&options).unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("socks-ws".into())
        );
        drop(ws);
        target_thread.join().unwrap();
        socks_thread.join().unwrap();
    }

    #[test]
    fn permessage_deflate_roundtrips_and_reassembles_fragments() {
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
            assert!(
                request_text.contains("Sec-WebSocket-Extensions: permessage-deflate"),
                "client should offer permessage-deflate: {request_text}"
            );
            let key = request_text
                .lines()
                .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
                .unwrap()
                .trim()
                .to_string();
            let accept = accept_key(&key);
            let mut out = stream.try_clone().unwrap();
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Extensions: permessage-deflate; client_no_context_takeover; server_no_context_takeover\r\n\r\n"
            );
            out.write_all(response.as_bytes()).unwrap();
            out.flush().unwrap();

            let mut decompressor = Decompress::new(false);
            let (rsv1, opcode, payload) = read_client_frame_full(&mut out);
            assert!(rsv1, "client data frames should set RSV1");
            assert_eq!(opcode, 1);
            assert_eq!(
                inflate_payload(&mut decompressor, &payload),
                b"hello deflate"
            );
            let reply = deflate_payload(b"compressed reply");
            write_server_frame_rsv(&mut out, true, true, 0x1, &reply);

            let (rsv1, opcode, payload) = read_client_frame_full(&mut out);
            assert!(rsv1);
            assert_eq!(opcode, 2);
            assert_eq!(inflate_payload(&mut decompressor, &payload), [0, 1, 2, 3]);

            let fragmented = deflate_payload(b"fragmented-deflate-reply-payload");
            let mid = fragmented.len() / 2;
            write_server_frame_rsv(&mut out, false, true, 0x1, &fragmented[..mid]);
            write_server_frame_rsv(&mut out, true, false, 0x0, &fragmented[mid..]);
            write_server_frame(&mut out, true, 0x9, b"p");
            let (rsv1, opcode, payload) = read_client_frame_full(&mut out);
            assert!(!rsv1);
            assert_eq!(opcode, 10);
            assert_eq!(payload, b"p");
        });

        let options = WsConnectOptions {
            url: format!("ws://{addr}/deflate"),
            ..Default::default()
        };
        let mut ws = connect(&options).unwrap();
        assert!(ws.permessage_deflate_enabled());
        ws.send_text("hello deflate").unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("compressed reply".into())
        );
        ws.send_binary(&[0, 1, 2, 3]).unwrap();
        assert_eq!(
            ws.read_message().unwrap(),
            WsMessage::Text("fragmented-deflate-reply-payload".into())
        );
        assert_eq!(ws.read_message().unwrap(), WsMessage::Ping(b"p".to_vec()));
        ws.send_pong(b"p").unwrap();
        drop(ws);
        server.join().unwrap();
    }

    #[test]
    fn permessage_deflate_preserves_context_takeover_across_messages() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let first_msg = format!("context-one-{}", "a".repeat(600));
        let second_msg = format!("context-two-{}", "b".repeat(600));
        let first_reply = format!("reply-one-{}", "c".repeat(600));
        let second_reply = format!("reply-two-{}", "d".repeat(600));
        let expected_first = first_msg.clone();
        let expected_second = second_msg.clone();
        let reply_1 = first_reply.clone();
        let reply_2 = second_reply.clone();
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
            let key = request_text
                .lines()
                .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
                .unwrap()
                .trim()
                .to_string();
            let accept = accept_key(&key);
            let mut out = stream.try_clone().unwrap();
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Extensions: permessage-deflate\r\n\r\n"
            );
            out.write_all(response.as_bytes()).unwrap();
            out.flush().unwrap();

            let mut decompressor = Decompress::new(false);
            let mut compressor = Compress::new(Compression::default(), false);
            for (expected, reply) in [
                (&expected_first, &reply_1),
                (&expected_second, &reply_2),
            ] {
                let (rsv1, opcode, payload) = read_client_frame_full(&mut out);
                assert!(rsv1);
                assert_eq!(opcode, 1);
                assert_eq!(
                    inflate_payload(&mut decompressor, &payload),
                    expected.as_bytes()
                );
                let compressed = deflate_payload_with(&mut compressor, reply.as_bytes());
                write_server_frame_rsv(&mut out, true, true, 0x1, &compressed);
            }
        });

        let options = WsConnectOptions {
            url: format!("ws://{addr}/context"),
            ..Default::default()
        };
        let mut ws = connect(&options).unwrap();
        assert!(ws.permessage_deflate_enabled());
        ws.send_text(&first_msg).unwrap();
        assert_eq!(ws.read_message().unwrap(), WsMessage::Text(first_reply));
        ws.send_text(&second_msg).unwrap();
        assert_eq!(ws.read_message().unwrap(), WsMessage::Text(second_reply));
        drop(ws);
        server.join().unwrap();
    }

    #[test]
    fn permessage_deflate_rejects_unoffered_or_malformed_extensions() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let cases: [(&str, bool); 4] = [
            ("permessage-deflate; server_max_window_bits=7", true),
            ("x-custom-extension", true),
            ("permessage-deflate", false),
            ("permessage-deflate; server_no_context_takeover=1", true),
        ];
        let server = thread::spawn(move || {
            for (header, _) in cases {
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
                let key = request_text
                    .lines()
                    .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
                    .unwrap()
                    .trim()
                    .to_string();
                let accept = accept_key(&key);
                let mut out = stream.try_clone().unwrap();
                let response = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Extensions: {header}\r\n\r\n"
                );
                let _ = out.write_all(response.as_bytes());
                let _ = out.flush();
            }
        });
        for (_, offer) in cases {
            let options = WsConnectOptions {
                url: format!("ws://{addr}/bad"),
                permessage_deflate: offer,
                ..Default::default()
            };
            let err = connect(&options).err().expect("expected handshake error");
            assert!(
                matches!(err, WsError::Handshake(_)),
                "expected handshake error, got: {err}"
            );
        }
        server.join().unwrap();
    }
}
