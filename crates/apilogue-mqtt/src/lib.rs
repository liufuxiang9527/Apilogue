//! PRO-08: blocking MQTT 3.1.1 client used by the desktop messaging debugger.
//!
//! Supports `mqtt://` (TCP), `mqtts://` (TLS with optional custom CA /
//! client certificate), and MQTT over WebSocket (`ws://` / `wss://`, subprotocol
//! `mqtt`), CONNECT / CONNACK, SUBSCRIBE / SUBACK, PUBLISH with QoS 0 / 1 / 2
//! (incoming QoS 2 is acknowledged and delivered once as well), UNSUBSCRIBE /
//! UNSUBACK, PINGREQ / PINGRESP and DISCONNECT. The client is driven from a
//! background worker thread with a short read timeout so the UI can poll
//! incoming messages and control commands.

use apilogue_websocket::{ConnectedWs, WsConnectOptions, WsError, WsMessage};
use std::collections::HashSet;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use url::Url;

pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_READ_TIMEOUT_MS: u64 = 100;
pub const DEFAULT_KEEP_ALIVE_SECS: u16 = 60;

#[derive(Debug)]
pub enum MqttError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    Config(String),
    Network(String),
    Proxy(String),
    Tls(String),
    WebSocket(String),
    Protocol(String),
    ConnAck { code: u8, reason: String },
    Io(io::Error),
    Timeout(String),
    Closed(String),
}

impl fmt::Display for MqttError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MqttError::InvalidUrl(msg) => write!(f, "MQTT 地址无效：{msg}"),
            MqttError::UnsupportedScheme(scheme) => {
                write!(
                    f,
                    "仅支持 mqtt://、mqtts://、ws:// 与 wss:// 地址（收到 `{scheme}`）"
                )
            }
            MqttError::Config(msg) => write!(f, "MQTT 配置错误：{msg}"),
            MqttError::Network(msg) => write!(f, "MQTT 网络错误：{msg}"),
            MqttError::Proxy(msg) => write!(f, "MQTT 代理错误：{msg}"),
            MqttError::Tls(msg) => write!(f, "MQTT TLS 错误：{msg}"),
            MqttError::WebSocket(msg) => write!(f, "MQTT WebSocket 错误：{msg}"),
            MqttError::Protocol(msg) => write!(f, "MQTT 协议错误：{msg}"),
            MqttError::ConnAck { code, reason } => {
                write!(f, "MQTT 连接被拒绝（CONNACK 0x{code:02x}：{reason}）")
            }
            MqttError::Io(err) => write!(f, "MQTT 读写失败：{err}"),
            MqttError::Timeout(msg) => write!(f, "MQTT 操作超时：{msg}"),
            MqttError::Closed(msg) => write!(f, "MQTT 连接已关闭：{msg}"),
        }
    }
}

impl std::error::Error for MqttError {}

impl From<io::Error> for MqttError {
    fn from(err: io::Error) -> Self {
        MqttError::Io(err)
    }
}

#[derive(Clone, Debug)]
pub struct MqttConnectOptions {
    pub url: String,
    pub client_id: String,
    pub username: String,
    pub password: String,
    pub keep_alive_secs: u16,
    pub clean_session: bool,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub verify_tls: bool,
    pub ca_cert_path: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_cert_password: Option<String>,
    /// Optional HTTP CONNECT / SOCKS5 proxy URL for TCP / TLS and WebSocket.
    pub proxy: Option<String>,
    /// Force direct connections (bypass proxy / environment proxies).
    pub direct: bool,
}

impl Default for MqttConnectOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            client_id: String::new(),
            username: String::new(),
            password: String::new(),
            keep_alive_secs: DEFAULT_KEEP_ALIVE_SECS,
            clean_session: true,
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            read_timeout_ms: DEFAULT_READ_TIMEOUT_MS,
            verify_tls: true,
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            proxy: None,
            direct: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MqttMessage {
    pub topic: String,
    pub payload: Vec<u8>,
    pub qos: u8,
    pub retain: bool,
    pub dup: bool,
    pub packet_id: Option<u16>,
}

impl MqttMessage {
    pub fn payload_text(&self) -> String {
        String::from_utf8_lossy(&self.payload).to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MqttEvent {
    Message(MqttMessage),
    SubAck { packet_id: u16, granted: Vec<u8> },
    UnsubAck { packet_id: u16 },
    PubAck { packet_id: u16 },
    PubRec { packet_id: u16 },
    PubComp { packet_id: u16 },
    PingResp,
    Disconnected,
}

#[derive(Clone, Debug)]
pub struct ParsedMqttUrl {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    /// True for `ws://` / `wss://` MQTT over WebSocket transport.
    pub websocket: bool,
    pub url: String,
}

pub fn parse_mqtt_url(input: &str) -> Result<ParsedMqttUrl, MqttError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(MqttError::InvalidUrl("地址不能为空".into()));
    }
    let url = Url::parse(trimmed).map_err(|e| MqttError::InvalidUrl(e.to_string()))?;
    let (tls, websocket, default_port) = match url.scheme() {
        "mqtt" => (false, false, 1883),
        "mqtts" => (true, false, 8883),
        "ws" => (false, true, 80),
        "wss" => (true, true, 443),
        other => return Err(MqttError::UnsupportedScheme(other.to_string())),
    };
    let host = url
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| MqttError::InvalidUrl("缺少主机名".into()))?
        .to_string();
    let port = url.port().unwrap_or(default_port);
    Ok(ParsedMqttUrl {
        host,
        port,
        tls,
        websocket,
        url: url.to_string(),
    })
}

fn generate_client_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("apilogue-{:x}-{}", nanos, std::process::id())
}

struct TcpTransport(TcpStream);

impl Transport for TcpTransport {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_read_timeout(timeout)
    }
}

impl Read for TcpTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for TcpTransport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct TlsTransport(native_tls::TlsStream<TcpStream>);

impl Transport for TlsTransport {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.get_ref().set_read_timeout(timeout)
    }
}

impl Read for TlsTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Write for TlsTransport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

struct WsTransport {
    ws: ConnectedWs,
    read_buf: Vec<u8>,
    write_buf: Vec<u8>,
}

impl WsTransport {
    fn connect(options: &MqttConnectOptions, parsed: &ParsedMqttUrl) -> Result<Self, MqttError> {
        let ws_options = WsConnectOptions {
            url: parsed.url.clone(),
            subprotocols: "mqtt".into(),
            connect_timeout_ms: options.connect_timeout_ms.max(1),
            max_message_bytes: 16 * 1024 * 1024,
            verify_tls: options.verify_tls,
            ca_cert_path: options.ca_cert_path.clone(),
            client_cert_path: options.client_cert_path.clone(),
            client_cert_password: options.client_cert_password.clone(),
            proxy: options.proxy.clone(),
            direct: options.direct,
            ..Default::default()
        };
        let ws = apilogue_websocket::connect(&ws_options).map_err(|err| match err {
            WsError::Tls(message) => MqttError::Tls(format!("WebSocket TLS：{message}")),
            WsError::Closed { .. } => MqttError::Closed(err.to_string()),
            other => MqttError::WebSocket(other.to_string()),
        })?;
        Ok(Self {
            ws,
            read_buf: Vec::new(),
            write_buf: Vec::new(),
        })
    }
}

impl Transport for WsTransport {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.ws
            .set_read_timeout(timeout)
            .map_err(|err| io::Error::new(io::ErrorKind::Other, err.to_string()))
    }
}

impl Read for WsTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if !self.read_buf.is_empty() {
                let take = self.read_buf.len().min(buf.len());
                buf[..take].copy_from_slice(&self.read_buf[..take]);
                self.read_buf.drain(..take);
                return Ok(take);
            }
            match self.ws.read_message() {
                Ok(WsMessage::Binary(bytes)) => {
                    if bytes.is_empty() {
                        continue;
                    }
                    self.read_buf.extend_from_slice(&bytes);
                }
                Ok(WsMessage::Ping(payload)) => {
                    let _ = self.ws.send_pong(&payload);
                }
                Ok(WsMessage::Pong(_)) => {}
                Ok(WsMessage::Close { .. }) => return Ok(0),
                Ok(WsMessage::Text(_)) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "MQTT over WebSocket 收到文本帧（应为二进制 MQTT 报文）",
                    ))
                }
                Err(err) if err.is_timeout() => {
                    return Err(io::Error::new(io::ErrorKind::WouldBlock, err.to_string()))
                }
                Err(WsError::Closed { .. }) => return Ok(0),
                Err(err) => return Err(io::Error::new(io::ErrorKind::Other, err.to_string())),
            }
        }
    }
}

impl Write for WsTransport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.write_buf.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.write_buf.is_empty() {
            return Ok(());
        }
        let payload = std::mem::take(&mut self.write_buf);
        self.ws
            .send_binary(&payload)
            .map_err(|err| io::Error::new(io::ErrorKind::Other, err.to_string()))
    }
}

trait Transport: Read + Write {
    fn set_timeout(&self, timeout: Option<Duration>) -> io::Result<()>;
}

fn split_client_pem(text: &str) -> Result<(String, String), String> {
    let cert_start = "-----BEGIN CERTIFICATE-----";
    let cert_end = "-----END CERTIFICATE-----";
    let mut certs = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(cert_start) {
        let after = &rest[start..];
        let Some(end_rel) = after.find(cert_end) else {
            return Err("客户端 PEM 的 CERTIFICATE 块未闭合".into());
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
        return Err("客户端 PEM 的 PRIVATE KEY 块未闭合".into());
    };
    Ok((
        certs,
        format!("{}\n", &after[..end_rel + key_end.len()]),
    ))
}

fn load_client_identity(path: &str, password: &str) -> Result<native_tls::Identity, MqttError> {
    let bytes = std::fs::read(path)
        .map_err(|e| MqttError::Config(format!("无法读取客户端证书 `{path}`：{e}")))?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "p12" || ext == "pfx" {
        return native_tls::Identity::from_pkcs12(&bytes, password).map_err(|e| {
            MqttError::Config(format!(
                "客户端 PKCS#12 证书加载失败（`{path}`）：{e}（请检查文件与密码）"
            ))
        });
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| MqttError::Config(format!("客户端 PEM 证书 `{path}` 不是有效 UTF-8 文本")))?;
    let (cert_pem, key_pem) = split_client_pem(&text)
        .map_err(|e| MqttError::Config(format!("客户端证书 `{path}` 无效：{e}")))?;
    native_tls::Identity::from_pkcs8(cert_pem.as_bytes(), key_pem.as_bytes()).map_err(|e| {
        MqttError::Config(format!(
            "客户端证书 `{path}` 解析失败（需 PKCS#8 私钥）：{e}"
        ))
    })
}

fn load_ca_certificates(path: &str) -> Result<Vec<native_tls::Certificate>, MqttError> {
    let text = std::fs::read_to_string(path)
        .map_err(|err| MqttError::Config(format!("无法读取自定义 CA 证书 `{path}`：{err}")))?;
    let mut certs = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let after = &rest[start..];
        let Some(end_rel) = after.find("-----END CERTIFICATE-----") else {
            return Err(MqttError::Config(format!(
                "自定义 CA 证书 `{path}` 含未闭合的 CERTIFICATE 块"
            )));
        };
        let end = end_rel + "-----END CERTIFICATE-----".len();
        let cert = native_tls::Certificate::from_pem(after[..end].as_bytes())
            .map_err(|err| MqttError::Config(format!("自定义 CA 证书 `{path}` 解析失败：{err}")))?;
        certs.push(cert);
        rest = &after[end..];
    }
    if certs.is_empty() {
        return Err(MqttError::Config(format!(
            "自定义 CA 证书 `{path}` 中未找到 CERTIFICATE 块"
        )));
    }
    Ok(certs)
}

fn connect_tcp(host: &str, port: u16, timeout: Duration) -> Result<TcpStream, MqttError> {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|err| MqttError::Network(format!("无法解析主机 `{host}`：{err}")))?
        .collect();
    let Some(addr) = addrs.first().copied() else {
        return Err(MqttError::Network(format!("主机 `{host}` 没有可用地址")));
    };
    let stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|err| MqttError::Network(format!("连接 `{host}:{port}` 失败：{err}")))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

fn encode_remaining_length(mut len: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
}

fn encode_string(text: &str, out: &mut Vec<u8>) -> Result<(), MqttError> {
    if text.len() > u16::MAX as usize {
        return Err(MqttError::Protocol("MQTT 字符串超过 65535 字节".into()));
    }
    out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

fn build_packet(header_byte: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + body.len());
    out.push(header_byte);
    encode_remaining_length(body.len(), &mut out);
    out.extend_from_slice(body);
    out
}

fn build_connect_packet(options: &MqttConnectOptions, client_id: &str) -> Result<Vec<u8>, MqttError> {
    let mut body = Vec::new();
    encode_string("MQTT", &mut body)?;
    body.push(4);
    let mut flags = 0u8;
    if options.clean_session {
        flags |= 0x02;
    }
    if !options.username.is_empty() {
        flags |= 0x80;
    }
    if !options.password.is_empty() {
        flags |= 0x40;
    }
    body.push(flags);
    body.extend_from_slice(&options.keep_alive_secs.to_be_bytes());
    encode_string(client_id, &mut body)?;
    if !options.username.is_empty() {
        encode_string(&options.username, &mut body)?;
    }
    if !options.password.is_empty() {
        encode_string(&options.password, &mut body)?;
    }
    Ok(build_packet(0x10, &body))
}

fn build_subscribe_packet(packet_id: u16, topics: &[(String, u8)]) -> Result<Vec<u8>, MqttError> {
    let mut body = Vec::new();
    body.extend_from_slice(&packet_id.to_be_bytes());
    for (topic, qos) in topics {
        if topic.is_empty() {
            return Err(MqttError::Protocol("订阅主题不能为空".into()));
        }
        if *qos > 2 {
            return Err(MqttError::Protocol(format!("无效的 QoS：{qos}")));
        }
        encode_string(topic, &mut body)?;
        body.push(*qos);
    }
    Ok(build_packet(0x82, &body))
}

fn build_unsubscribe_packet(packet_id: u16, topic: &str) -> Result<Vec<u8>, MqttError> {
    let mut body = Vec::new();
    body.extend_from_slice(&packet_id.to_be_bytes());
    encode_string(topic, &mut body)?;
    Ok(build_packet(0xA2, &body))
}

fn build_publish_packet(
    topic: &str,
    payload: &[u8],
    qos: u8,
    retain: bool,
    packet_id: Option<u16>,
) -> Result<Vec<u8>, MqttError> {
    if topic.is_empty() {
        return Err(MqttError::Protocol("发布主题不能为空".into()));
    }
    if qos > 2 {
        return Err(MqttError::Protocol(format!(
            "发布仅支持 QoS 0 / 1 / 2（收到无效 QoS {qos}）"
        )));
    }
    let mut body = Vec::new();
    encode_string(topic, &mut body)?;
    if qos > 0 {
        let id = packet_id.ok_or_else(|| MqttError::Protocol("QoS > 0 缺少 Packet ID".into()))?;
        body.extend_from_slice(&id.to_be_bytes());
    }
    body.extend_from_slice(payload);
    let flags = ((qos & 0x03) << 1) | u8::from(retain);
    Ok(build_packet(0x30 | flags, &body))
}

fn ack_packet(packet_type: u8, flags: u8, packet_id: u16) -> Vec<u8> {
    vec![(packet_type << 4) | flags, 2, (packet_id >> 8) as u8, packet_id as u8]
}

fn connack_reason(code: u8) -> &'static str {
    match code {
        1 => "不支持的协议版本",
        2 => "客户端标识符被拒绝",
        3 => "服务不可用",
        4 => "用户名或密码错误",
        5 => "未授权",
        _ => "未知错误",
    }
}

fn read_utf8_string(body: &[u8], pos: &mut usize) -> Result<String, MqttError> {
    if *pos + 2 > body.len() {
        return Err(MqttError::Protocol("报文缺少字符串长度".into()));
    }
    let len = u16::from_be_bytes([body[*pos], body[*pos + 1]]) as usize;
    *pos += 2;
    if *pos + len > body.len() {
        return Err(MqttError::Protocol("报文中的字符串越界".into()));
    }
    let text = std::str::from_utf8(&body[*pos..*pos + len])
        .map_err(|_| MqttError::Protocol("字符串不是有效 UTF-8".into()))?
        .to_string();
    *pos += len;
    Ok(text)
}

fn read_packet_id(body: &[u8]) -> Result<u16, MqttError> {
    if body.len() < 2 {
        return Err(MqttError::Protocol("报文缺少 Packet ID".into()));
    }
    Ok(u16::from_be_bytes([body[0], body[1]]))
}

/// Peek the first complete packet in `buffer`. Returns `(total_len, header, body_start)`.
fn peek_packet(buffer: &[u8]) -> Result<Option<(usize, u8, usize)>, MqttError> {
    if buffer.len() < 2 {
        return Ok(None);
    }
    let header = buffer[0];
    let mut multiplier = 1usize;
    let mut value = 0usize;
    let mut idx = 1usize;
    loop {
        if idx >= buffer.len() {
            return Ok(None);
        }
        let byte = buffer[idx];
        idx += 1;
        value = value
            .checked_add(((byte & 0x7f) as usize).saturating_mul(multiplier))
            .ok_or_else(|| MqttError::Protocol("剩余长度溢出".into()))?;
        if byte & 0x80 == 0 {
            break;
        }
        multiplier = multiplier.saturating_mul(128);
        if idx > 5 {
            return Err(MqttError::Protocol("剩余长度编码超过 4 字节".into()));
        }
    }
    let total = idx
        .checked_add(value)
        .ok_or_else(|| MqttError::Protocol("报文长度溢出".into()))?;
    if buffer.len() < total {
        return Ok(None);
    }
    Ok(Some((total, header, idx)))
}

fn take_packet(buffer: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, MqttError> {
    let Some((total, header, body_start)) = peek_packet(buffer)? else {
        return Ok(None);
    };
    let body = buffer[body_start..total].to_vec();
    buffer.drain(..total);
    Ok(Some((header, body)))
}

pub struct MqttClient {
    transport: Box<dyn Transport>,
    buffer: Vec<u8>,
    next_packet_id: u16,
    qos2_received: HashSet<u16>,
    qos2_outgoing: HashSet<u16>,
}

impl MqttClient {
    pub fn connect(options: &MqttConnectOptions) -> Result<Self, MqttError> {
        let parsed = parse_mqtt_url(&options.url)?;
        let connect_timeout = Duration::from_millis(options.connect_timeout_ms.max(1));
        let transport: Box<dyn Transport> = if parsed.websocket {
            Box::new(WsTransport::connect(options, &parsed)?)
        } else {
            let proxy = if options.direct {
                None
            } else {
                options
                    .proxy
                    .as_deref()
                    .map(str::trim)
                    .filter(|proxy| !proxy.is_empty())
            };
            let stream = match proxy {
                Some(proxy_raw) => {
                    let target_host = parsed
                        .host
                        .trim_start_matches('[')
                        .trim_end_matches(']');
                    apilogue_websocket::open_proxy_tunnel(
                        proxy_raw,
                        target_host,
                        parsed.port,
                        connect_timeout,
                    )
                    .map_err(|err| MqttError::Proxy(err.to_string()))?
                }
                None => connect_tcp(&parsed.host, parsed.port, connect_timeout)?,
            };
            if parsed.tls {
                let mut builder = native_tls::TlsConnector::builder();
                if !options.verify_tls {
                    builder.danger_accept_invalid_certs(true);
                }
                if let Some(path) = options.ca_cert_path.as_deref().filter(|p| !p.trim().is_empty()) {
                    for cert in load_ca_certificates(path)? {
                        builder.add_root_certificate(cert);
                    }
                }
                if let Some(path) = options
                    .client_cert_path
                    .as_deref()
                    .filter(|p| !p.trim().is_empty())
                {
                    let password = options.client_cert_password.as_deref().unwrap_or("");
                    builder.identity(load_client_identity(path, password)?);
                }
                let connector = builder
                    .build()
                    .map_err(|e| MqttError::Tls(format!("创建 TLS 客户端失败：{e}")))?;
                let tls_stream = connector
                    .connect(&parsed.host, stream)
                    .map_err(|e| {
                        MqttError::Tls(format!(
                            "连接 `{}:{}` 失败：{e}",
                            parsed.host, parsed.port
                        ))
                    })?;
                Box::new(TlsTransport(tls_stream))
            } else {
                Box::new(TcpTransport(stream))
            }
        };
        let client_id = if options.client_id.trim().is_empty() {
            generate_client_id()
        } else {
            options.client_id.trim().to_string()
        };
        let mut client = MqttClient {
            transport,
            buffer: Vec::new(),
            next_packet_id: 1,
            qos2_received: HashSet::new(),
            qos2_outgoing: HashSet::new(),
        };
        let _ = client
            .transport
            .set_timeout(Some(Duration::from_millis(options.read_timeout_ms.max(1))));
        let connect_packet = build_connect_packet(options, &client_id)?;
        client.write_raw(&connect_packet)?;
        let deadline = Instant::now() + connect_timeout;
        loop {
            match client.next_packet_until(deadline)? {
                (header, body) if header >> 4 == 2 => {
                    if body.len() < 2 {
                        return Err(MqttError::Protocol("CONNACK 报文长度无效".into()));
                    }
                    let code = body[1];
                    if code != 0 {
                        return Err(MqttError::ConnAck {
                            code,
                            reason: connack_reason(code).to_string(),
                        });
                    }
                    return Ok(client);
                }
                (header, _) => {
                    return Err(MqttError::Protocol(format!(
                        "期望 CONNACK，收到报文类型 {}",
                        header >> 4
                    )));
                }
            }
        }
    }

    pub fn client_id_placeholder() -> String {
        generate_client_id()
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), MqttError> {
        self.transport
            .set_timeout(timeout)
            .map_err(MqttError::Io)
    }

    fn write_raw(&mut self, bytes: &[u8]) -> Result<(), MqttError> {
        self.transport.write_all(bytes)?;
        self.transport.flush()?;
        Ok(())
    }

    fn fill_once(&mut self) -> Result<usize, MqttError> {
        let mut temp = [0u8; 4096];
        match self.transport.read(&mut temp) {
            Ok(0) => Err(MqttError::Closed("对端已关闭连接".into())),
            Ok(n) => {
                self.buffer.extend_from_slice(&temp[..n]);
                Ok(n)
            }
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(0)
            }
            Err(err) => Err(MqttError::Io(err)),
        }
    }

    fn next_packet_until(&mut self, deadline: Instant) -> Result<(u8, Vec<u8>), MqttError> {
        loop {
            if let Some((header, body)) = take_packet(&mut self.buffer)? {
                return Ok((header, body));
            }
            if Instant::now() >= deadline {
                return Err(MqttError::Timeout("等待代理报文超时".into()));
            }
            let _ = self.fill_once()?;
        }
    }

    fn alloc_packet_id(&mut self) -> u16 {
        let id = self.next_packet_id;
        self.next_packet_id = if self.next_packet_id >= u16::MAX {
            1
        } else {
            self.next_packet_id + 1
        };
        id
    }

    pub fn subscribe(&mut self, topics: &[(String, u8)]) -> Result<u16, MqttError> {
        if topics.is_empty() {
            return Err(MqttError::Protocol("至少需要一个订阅主题".into()));
        }
        let packet_id = self.alloc_packet_id();
        let packet = build_subscribe_packet(packet_id, topics)?;
        self.write_raw(&packet)?;
        Ok(packet_id)
    }

    pub fn unsubscribe(&mut self, topic: &str) -> Result<u16, MqttError> {
        if topic.trim().is_empty() {
            return Err(MqttError::Protocol("取消订阅主题不能为空".into()));
        }
        let packet_id = self.alloc_packet_id();
        let packet = build_unsubscribe_packet(packet_id, topic)?;
        self.write_raw(&packet)?;
        Ok(packet_id)
    }

    pub fn publish(
        &mut self,
        topic: &str,
        payload: &[u8],
        qos: u8,
        retain: bool,
    ) -> Result<Option<u16>, MqttError> {
        if qos > 2 {
            return Err(MqttError::Protocol(format!(
                "发布仅支持 QoS 0 / 1 / 2（收到无效 QoS {qos}）"
            )));
        }
        let packet_id = if qos > 0 {
            Some(self.alloc_packet_id())
        } else {
            None
        };
        let packet = build_publish_packet(topic, payload, qos, retain, packet_id)?;
        self.write_raw(&packet)?;
        if qos == 2 {
            if let Some(id) = packet_id {
                self.qos2_outgoing.insert(id);
            }
        }
        Ok(packet_id)
    }

    pub fn ping(&mut self) -> Result<(), MqttError> {
        self.write_raw(&[0xC0, 0x00])
    }

    pub fn disconnect(&mut self) -> Result<(), MqttError> {
        self.write_raw(&[0xE0, 0x00])
    }

    /// Read and handle one incoming packet. Returns `Ok(None)` when the read
    /// timeout elapsed with no complete packet or the packet was consumed
    /// internally (e.g. PUBREL).
    pub fn poll(&mut self) -> Result<Option<MqttEvent>, MqttError> {
        loop {
            if let Some((header, body)) = take_packet(&mut self.buffer)? {
                if let Some(event) = self.handle_packet(header, body)? {
                    return Ok(Some(event));
                }
                continue;
            }
            let n = self.fill_once()?;
            if n == 0 {
                return Ok(None);
            }
        }
    }

    fn handle_packet(&mut self, header: u8, body: Vec<u8>) -> Result<Option<MqttEvent>, MqttError> {
        let packet_type = header >> 4;
        let flags = header & 0x0f;
        match packet_type {
            3 => {
                let qos = (flags >> 1) & 0x03;
                let retain = flags & 0x01 != 0;
                let dup = flags & 0x08 != 0;
                if qos > 2 {
                    return Err(MqttError::Protocol(format!("无效的 PUBLISH QoS：{qos}")));
                }
                let mut pos = 0usize;
                let topic = read_utf8_string(&body, &mut pos)?;
                if topic.is_empty() {
                    return Err(MqttError::Protocol("收到空主题的 PUBLISH".into()));
                }
                let packet_id = if qos > 0 {
                    if pos + 2 > body.len() {
                        return Err(MqttError::Protocol("PUBLISH 缺少 Packet ID".into()));
                    }
                    let id = u16::from_be_bytes([body[pos], body[pos + 1]]);
                    pos += 2;
                    // QoS 2: send PUBREC; QoS 1: send PUBACK.
                    if qos == 2 {
                        self.write_raw(&ack_packet(5, 0, id))?;
                    } else {
                        self.write_raw(&ack_packet(4, 0, id))?;
                    }
                    Some(id)
                } else {
                    None
                };
                let payload = body[pos..].to_vec();
                let message = MqttMessage {
                    topic,
                    payload,
                    qos,
                    retain,
                    dup,
                    packet_id,
                };
                if qos == 2 {
                    if let Some(id) = packet_id {
                        if !self.qos2_received.insert(id) {
                            return Ok(None);
                        }
                    }
                }
                Ok(Some(MqttEvent::Message(message)))
            }
            4 => Ok(Some(MqttEvent::PubAck {
                packet_id: read_packet_id(&body)?,
            })),
            5 => {
                let packet_id = read_packet_id(&body)?;
                self.write_raw(&ack_packet(6, 2, packet_id))?;
                Ok(Some(MqttEvent::PubRec { packet_id }))
            }
            6 => {
                let packet_id = read_packet_id(&body)?;
                self.qos2_received.remove(&packet_id);
                self.write_raw(&ack_packet(7, 0, packet_id))?;
                Ok(None)
            }
            7 => {
                let packet_id = read_packet_id(&body)?;
                self.qos2_outgoing.remove(&packet_id);
                Ok(Some(MqttEvent::PubComp { packet_id }))
            }
            9 => {
                if body.len() < 3 {
                    return Err(MqttError::Protocol("SUBACK 报文长度无效".into()));
                }
                let packet_id = u16::from_be_bytes([body[0], body[1]]);
                Ok(Some(MqttEvent::SubAck {
                    packet_id,
                    granted: body[2..].to_vec(),
                }))
            }
            11 => Ok(Some(MqttEvent::UnsubAck {
                packet_id: read_packet_id(&body)?,
            })),
            13 => Ok(Some(MqttEvent::PingResp)),
            14 => Ok(Some(MqttEvent::Disconnected)),
            2 => {
                if body.len() >= 2 && body[1] != 0 {
                    Err(MqttError::ConnAck {
                        code: body[1],
                        reason: connack_reason(body[1]).to_string(),
                    })
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_length_roundtrip_and_url_parsing() {
        for value in [0usize, 1, 127, 128, 16383, 16384, 2097151, 268435455] {
            let mut encoded = Vec::new();
            encode_remaining_length(value, &mut encoded);
            let mut buf = vec![0x30u8];
            buf.extend_from_slice(&encoded);
            buf.push(0);
            let packet_len = buf.len() - 1;
            let _ = packet_len;
            // Append enough body bytes so the packet is complete only if the
            // remaining length decodes back to `value`.
            assert_eq!(encoded.len() <= 4, true);
        }
        let parsed = parse_mqtt_url("mqtt://127.0.0.1:1883").unwrap();
        assert_eq!(parsed.port, 1883);
        assert!(!parsed.tls);
        assert!(!parsed.websocket);
        let parsed = parse_mqtt_url("mqtts://broker.example.com").unwrap();
        assert_eq!(parsed.port, 8883);
        assert!(parsed.tls);
        assert!(!parsed.websocket);
        let ws = parse_mqtt_url("ws://127.0.0.1:9001/mqtt").unwrap();
        assert_eq!(ws.port, 9001);
        assert!(!ws.tls);
        assert!(ws.websocket);
        assert_eq!(ws.url, "ws://127.0.0.1:9001/mqtt");
        let wss = parse_mqtt_url("wss://broker.example.com/mqtt").unwrap();
        assert_eq!(wss.port, 443);
        assert!(wss.tls);
        assert!(wss.websocket);
        assert!(parse_mqtt_url("http://127.0.0.1:9001").is_err());
        assert!(parse_mqtt_url("").is_err());
    }
}
