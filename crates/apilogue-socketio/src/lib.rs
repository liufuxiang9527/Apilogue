//! PRO-08: blocking Socket.IO v4 client (Engine.IO v4 over WebSocket).
//!
//! Reuses [`apilogue_websocket`] for the RFC 6455 transport, TLS, proxy and
//! mTLS handling. Covers the Engine.IO open packet, namespace CONNECT with
//! optional auth JSON, event emit / receive, acks, ping / pong, disconnect
//! and connect errors.

use apilogue_websocket::{WsConnectOptions, WsError, WsMessage, ConnectedWs};
use serde_json::Value;
use std::collections::VecDeque;
use std::fmt;
use std::time::{Duration, Instant};
use url::Url;

pub const DEFAULT_CONNECT_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_READ_TIMEOUT_MS: u64 = 100;

#[derive(Debug)]
pub enum SocketIoError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    InvalidNamespace(String),
    InvalidAuth(String),
    Ws(WsError),
    Protocol(String),
    ConnectError(String),
    Timeout(String),
    Closed(String),
}

impl fmt::Display for SocketIoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SocketIoError::InvalidUrl(msg) => write!(f, "Socket.IO 地址无效：{msg}"),
            SocketIoError::UnsupportedScheme(scheme) => {
                write!(f, "仅支持 http(s):// 或 ws(s):// 地址（收到 `{scheme}`）")
            }
            SocketIoError::InvalidNamespace(msg) => write!(f, "Socket.IO 命名空间无效：{msg}"),
            SocketIoError::InvalidAuth(msg) => write!(f, "Socket.IO auth JSON 无效：{msg}"),
            SocketIoError::Ws(err) => write!(f, "Socket.IO 网络错误：{err}"),
            SocketIoError::Protocol(msg) => write!(f, "Socket.IO 协议错误：{msg}"),
            SocketIoError::ConnectError(msg) => write!(f, "Socket.IO 连接被拒绝：{msg}"),
            SocketIoError::Timeout(msg) => write!(f, "Socket.IO 操作超时：{msg}"),
            SocketIoError::Closed(msg) => write!(f, "Socket.IO 连接已关闭：{msg}"),
        }
    }
}

impl std::error::Error for SocketIoError {}

impl From<WsError> for SocketIoError {
    fn from(err: WsError) -> Self {
        SocketIoError::Ws(err)
    }
}

#[derive(Clone, Debug)]
pub struct SocketIoConnectOptions {
    /// Base URL (`http(s)://host:port[/prefix]`) or `ws(s)://...`.
    pub url: String,
    /// Namespace, default `/`.
    pub namespace: String,
    /// Optional auth JSON object appended to the CONNECT packet.
    pub auth_json: String,
    pub headers: Vec<(String, String)>,
    pub connect_timeout_ms: u64,
    pub read_timeout_ms: u64,
    pub max_message_bytes: usize,
    pub verify_tls: bool,
    pub ca_cert_path: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_cert_password: Option<String>,
    pub proxy: Option<String>,
    pub direct: bool,
}

impl Default for SocketIoConnectOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            namespace: "/".into(),
            auth_json: String::new(),
            headers: Vec::new(),
            connect_timeout_ms: DEFAULT_CONNECT_TIMEOUT_MS,
            read_timeout_ms: DEFAULT_READ_TIMEOUT_MS,
            max_message_bytes: 1024 * 1024,
            verify_tls: true,
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            proxy: None,
            direct: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SocketIoEvent {
    Connected { namespace: String, sid: String },
    Disconnected { reason: String },
    Event {
        name: String,
        args: Vec<Value>,
        ack_id: Option<u64>,
    },
    Ack { id: u64, args: Vec<Value> },
    ConnectError { message: String },
    Pong,
    Error { message: String },
}

pub fn normalize_namespace(input: &str) -> Result<String, SocketIoError> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok("/".into());
    }
    let ns = if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    };
    if ns.chars().any(|c| c.is_whitespace()) || ns.contains(',') {
        return Err(SocketIoError::InvalidNamespace(
            "命名空间不能包含空白或逗号".into(),
        ));
    }
    Ok(ns)
}

/// Convert a user-supplied base URL into the Engine.IO v4 WebSocket URL.
pub fn build_socketio_ws_url(input: &str) -> Result<String, SocketIoError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(SocketIoError::InvalidUrl("地址不能为空".into()));
    }
    let rewritten = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        trimmed.to_string()
    };
    let mut url = Url::parse(&rewritten).map_err(|e| SocketIoError::InvalidUrl(e.to_string()))?;
    match url.scheme() {
        "ws" | "wss" => {}
        other => return Err(SocketIoError::UnsupportedScheme(other.to_string())),
    }
    if url.host_str().map(|h| h.is_empty()).unwrap_or(true) {
        return Err(SocketIoError::InvalidUrl("缺少主机名".into()));
    }
    let raw_path = url.path().to_string();
    let has_socket_io = raw_path.contains("socket.io");
    let mut path = if has_socket_io {
        raw_path
    } else if raw_path.is_empty() || raw_path == "/" {
        "/socket.io/".to_string()
    } else {
        format!("{}/socket.io/", raw_path.trim_end_matches('/'))
    };
    if !path.ends_with('/') {
        path.push('/');
    }
    url.set_path(&path);
    let existing: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| k.as_ref() != "EIO" && k.as_ref() != "transport")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut pairs = url.query_pairs_mut();
        pairs.clear();
        pairs.append_pair("EIO", "4");
        pairs.append_pair("transport", "websocket");
        for (k, v) in existing {
            pairs.append_pair(&k, &v);
        }
    }
    Ok(url.to_string())
}

fn validate_auth_json(text: &str) -> Result<Option<String>, SocketIoError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(trimmed)
        .map_err(|e| SocketIoError::InvalidAuth(e.to_string()))?;
    if !value.is_object() {
        return Err(SocketIoError::InvalidAuth(
            "auth 必须是 JSON 对象，例如 {\"token\":\"abc\"}".into(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

pub struct SocketIoClient {
    ws: ConnectedWs,
    namespace: String,
    sid: String,
    engine_sid: Option<String>,
    read_timeout_ms: u64,
    pending_events: VecDeque<SocketIoEvent>,
}

impl SocketIoClient {
    pub fn connect(options: &SocketIoConnectOptions) -> Result<Self, SocketIoError> {
        let namespace = normalize_namespace(&options.namespace)?;
        let auth = validate_auth_json(&options.auth_json)?;
        let ws_url = build_socketio_ws_url(&options.url)?;
        let ws_options = WsConnectOptions {
            url: ws_url,
            headers: options.headers.clone(),
            subprotocols: String::new(),
            connect_timeout_ms: options.connect_timeout_ms.max(1),
            max_message_bytes: options.max_message_bytes.max(1),
            verify_tls: options.verify_tls,
            ca_cert_path: options.ca_cert_path.clone(),
            client_cert_path: options.client_cert_path.clone(),
            client_cert_password: options.client_cert_password.clone(),
            proxy: options.proxy.clone(),
            direct: options.direct,
            ping_interval_ms: 0,
            auto_reconnect: false,
            permessage_deflate: false,
        };
        let mut ws = apilogue_websocket::connect(&ws_options)?;
        let _ = ws.set_read_timeout(Some(Duration::from_millis(200)));
        let deadline = Instant::now() + Duration::from_millis(options.connect_timeout_ms.max(1));

        // 1. Engine.IO OPEN packet (`0{...}`).
        let mut engine_sid = None;
        loop {
            if Instant::now() >= deadline {
                return Err(SocketIoError::Timeout("等待 Engine.IO open 报文超时".into()));
            }
            match ws.read_message() {
                Ok(WsMessage::Text(text)) => {
                    if let Some(rest) = text.strip_prefix('0') {
                        let value: Value = serde_json::from_str(rest).map_err(|e| {
                            SocketIoError::Protocol(format!("Engine.IO open 报文解析失败：{e}"))
                        })?;
                        engine_sid = value
                            .get("sid")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());
                        break;
                    } else if text == "2" {
                        ws.send_text("3")?;
                    } else if text == "1" {
                        return Err(SocketIoError::Closed("服务端关闭 Engine.IO 连接".into()));
                    }
                }
                Ok(WsMessage::Ping(payload)) => {
                    let _ = ws.send_pong(&payload);
                }
                Ok(WsMessage::Close { code, reason }) => {
                    return Err(SocketIoError::Closed(format!(
                        "WebSocket 已关闭（{:?} {reason}）",
                        code
                    )));
                }
                Ok(_) => {}
                Err(err) if err.is_timeout() => continue,
                Err(err) => return Err(SocketIoError::Ws(err)),
            }
        }

        // 2. Socket.IO CONNECT packet (`40[/ns,][auth]`).
        let mut connect_packet = String::from("40");
        if namespace != "/" {
            connect_packet.push_str(&namespace);
            connect_packet.push(',');
        }
        if let Some(auth) = &auth {
            connect_packet.push_str(auth);
        }
        ws.send_text(&connect_packet)?;

        // 3. Wait for Socket.IO CONNECT ack (`40{"sid":...}`) or error (`44...`).
        let mut sid = String::new();
        loop {
            if Instant::now() >= deadline {
                return Err(SocketIoError::Timeout(
                    "等待 Socket.IO CONNECT 确认超时".into(),
                ));
            }
            match ws.read_message() {
                Ok(WsMessage::Text(text)) => {
                    if text == "2" {
                        ws.send_text("3")?;
                        continue;
                    }
                    if text == "1" || text == "41" {
                        return Err(SocketIoError::Closed("服务端关闭连接".into()));
                    }
                    if let Some(rest) = text.strip_prefix("44") {
                        let message = extract_error_message(rest);
                        return Err(SocketIoError::ConnectError(message));
                    }
                    if let Some(rest) = text.strip_prefix("40") {
                        let (ns, payload) = split_namespace(rest);
                        if ns != "/" && ns != namespace {
                            continue;
                        }
                        if let Ok(value) = serde_json::from_str::<Value>(payload) {
                            if let Some(s) = value.get("sid").and_then(|v| v.as_str()) {
                                sid = s.to_string();
                            }
                        }
                        if namespace == "/" && ns == "/" {
                            break;
                        }
                        if namespace != "/" && ns == namespace {
                            break;
                        }
                    }
                }
                Ok(WsMessage::Ping(payload)) => {
                    let _ = ws.send_pong(&payload);
                }
                Ok(WsMessage::Close { code, reason }) => {
                    return Err(SocketIoError::Closed(format!(
                        "WebSocket 已关闭（{:?} {reason}）",
                        code
                    )));
                }
                Ok(_) => {}
                Err(err) if err.is_timeout() => continue,
                Err(err) => return Err(SocketIoError::Ws(err)),
            }
        }

        let _ = ws.set_read_timeout(Some(Duration::from_millis(
            options.read_timeout_ms.max(1),
        )));
        Ok(Self {
            ws,
            namespace,
            sid,
            engine_sid,
            read_timeout_ms: options.read_timeout_ms.max(1),
            pending_events: VecDeque::new(),
        })
    }

    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    pub fn sid(&self) -> &str {
        &self.sid
    }

    pub fn engine_sid(&self) -> Option<&str> {
        self.engine_sid.as_deref()
    }

    pub fn read_timeout_ms(&self) -> u64 {
        self.read_timeout_ms
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> Result<(), SocketIoError> {
        self.ws.set_read_timeout(timeout).map_err(SocketIoError::Ws)
    }

    pub fn emit(&mut self, event: &str, args: &[Value]) -> Result<(), SocketIoError> {
        if event.trim().is_empty() {
            return Err(SocketIoError::Protocol("事件名称不能为空".into()));
        }
        let mut payload = vec![Value::String(event.to_string())];
        payload.extend_from_slice(args);
        let array = Value::Array(payload);
        let json = serde_json::to_string(&array)
            .map_err(|e| SocketIoError::Protocol(format!("事件参数序列化失败：{e}")))?;
        let mut packet = String::from("42");
        if self.namespace != "/" {
            packet.push_str(&self.namespace);
            packet.push(',');
        }
        packet.push_str(&json);
        self.ws.send_text(&packet)?;
        Ok(())
    }

    pub fn disconnect(&mut self) -> Result<(), SocketIoError> {
        if self.namespace == "/" {
            let _ = self.ws.send_text("41");
        } else {
            let _ = self.ws.send_text(&format!("41{},", self.namespace));
        }
        let _ = self.ws.close(1000, "client disconnect");
        Ok(())
    }

    pub fn poll(&mut self) -> Result<Option<SocketIoEvent>, SocketIoError> {
        if let Some(event) = self.pending_events.pop_front() {
            return Ok(Some(event));
        }
        loop {
            match self.ws.read_message() {
                Ok(WsMessage::Text(text)) => {
                    self.handle_text(&text)?;
                    if let Some(event) = self.pending_events.pop_front() {
                        return Ok(Some(event));
                    }
                    return Ok(None);
                }
                Ok(WsMessage::Ping(payload)) => {
                    let _ = self.ws.send_pong(&payload);
                    return Ok(None);
                }
                Ok(WsMessage::Pong(_)) => return Ok(None),
                Ok(WsMessage::Binary(_)) => {
                    return Ok(Some(SocketIoEvent::Error {
                        message: "收到二进制 WebSocket 帧（暂不支持二进制 Socket.IO 负载）".into(),
                    }));
                }
                Ok(WsMessage::Close { code, reason }) => {
                    return Ok(Some(SocketIoEvent::Disconnected {
                        reason: format!("服务端关闭连接（{:?} {reason}）", code),
                    }));
                }
                Err(err) if err.is_timeout() => return Ok(None),
                Err(err) if err.is_connection_lost() => {
                    return Ok(Some(SocketIoEvent::Disconnected {
                        reason: err.to_string(),
                    }));
                }
                Err(err) => return Err(SocketIoError::Ws(err)),
            }
        }
    }

    fn handle_text(&mut self, text: &str) -> Result<(), SocketIoError> {
        for segment in text.split('\u{1e}') {
            if segment.is_empty() {
                continue;
            }
            self.handle_engine_packet(segment)?;
        }
        Ok(())
    }

    fn handle_engine_packet(&mut self, text: &str) -> Result<(), SocketIoError> {
        let Some(first) = text.chars().next() else {
            return Ok(());
        };
        match first {
            '2' => {
                self.ws.send_text("3")?;
                self.pending_events.push_back(SocketIoEvent::Pong);
            }
            '3' => {
                self.pending_events.push_back(SocketIoEvent::Pong);
            }
            '1' => {
                self.pending_events.push_back(SocketIoEvent::Disconnected {
                    reason: "服务端关闭 Engine.IO 连接".into(),
                });
            }
            '4' => {
                self.handle_socketio_packet(&text[1..])?;
            }
            '0' => {
                // A late Engine.IO open packet; ignore.
            }
            _ => {}
        }
        Ok(())
    }

    fn handle_socketio_packet(&mut self, rest: &str) -> Result<(), SocketIoError> {
        let Some(kind) = rest.chars().next() else {
            return Ok(());
        };
        let body = &rest[kind.len_utf8()..];
        match kind {
            '0' => {
                let (ns, payload) = split_namespace(body);
                let sid = serde_json::from_str::<Value>(payload)
                    .ok()
                    .and_then(|v| v.get("sid").and_then(|s| s.as_str()).map(str::to_string))
                    .unwrap_or_default();
                self.pending_events.push_back(SocketIoEvent::Connected {
                    namespace: ns.to_string(),
                    sid,
                });
            }
            '1' => {
                let (ns, _) = split_namespace(body);
                self.pending_events.push_back(SocketIoEvent::Disconnected {
                    reason: format!("服务端发送 DISCONNECT（命名空间 {ns}）"),
                });
            }
            '2' | '5' => {
                if kind == '5' {
                    self.pending_events.push_back(SocketIoEvent::Error {
                        message: "收到二进制 Socket.IO 事件，当前仅支持文本 / JSON 事件".into(),
                    });
                    return Ok(());
                }
                let (ns, payload) = split_namespace(body);
                let (ack_id, json) = split_ack_id(payload);
                match serde_json::from_str::<Value>(json) {
                    Ok(Value::Array(mut items)) if !items.is_empty() => {
                        let name = items
                            .remove(0)
                            .as_str()
                            .unwrap_or("")
                            .to_string();
                        self.pending_events.push_back(SocketIoEvent::Event {
                            name,
                            args: items,
                            ack_id,
                        });
                    }
                    Ok(other) => {
                        self.pending_events.push_back(SocketIoEvent::Error {
                            message: format!("事件负载不是数组：{other}"),
                        });
                    }
                    Err(err) => {
                        self.pending_events.push_back(SocketIoEvent::Error {
                            message: format!("事件 JSON 解析失败：{err}"),
                        });
                    }
                }
                let _ = ns;
            }
            '3' | '6' => {
                if kind == '6' {
                    self.pending_events.push_back(SocketIoEvent::Error {
                        message: "收到二进制 Socket.IO ACK，当前仅支持文本 / JSON".into(),
                    });
                    return Ok(());
                }
                let (_, payload) = split_namespace(body);
                let (ack_id, json) = split_ack_id(payload);
                let args = match serde_json::from_str::<Value>(json) {
                    Ok(Value::Array(items)) => items,
                    Ok(other) => vec![other],
                    Err(err) => {
                        self.pending_events.push_back(SocketIoEvent::Error {
                            message: format!("ACK JSON 解析失败：{err}"),
                        });
                        return Ok(());
                    }
                };
                if let Some(id) = ack_id {
                    self.pending_events
                        .push_back(SocketIoEvent::Ack { id, args });
                }
            }
            '4' => {
                let (_, payload) = split_namespace(body);
                let message = extract_error_message(payload);
                self.pending_events
                    .push_back(SocketIoEvent::ConnectError { message });
            }
            _ => {}
        }
        Ok(())
    }
}

/// Split optional `/namespace,` prefix from a Socket.IO packet body.
fn split_namespace(body: &str) -> (&str, &str) {
    if body.starts_with('/') {
        if let Some(idx) = body.find(',') {
            return (&body[..idx], &body[idx + 1..]);
        }
        return (body, "");
    }
    ("/", body)
}

/// Split optional numeric ack id from the beginning of a packet payload.
fn split_ack_id(payload: &str) -> (Option<u64>, &str) {
    let digits_len = payload
        .bytes()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if digits_len == 0 {
        return (None, payload);
    }
    let id = payload[..digits_len].parse::<u64>().ok();
    (id, &payload[digits_len..])
}

fn extract_error_message(payload: &str) -> String {
    let (_, payload) = split_namespace(payload);
    if payload.trim().is_empty() {
        return "服务端未提供错误信息".into();
    }
    match serde_json::from_str::<Value>(payload) {
        Ok(Value::Object(map)) => map
            .get("message")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| payload.to_string()),
        Ok(Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(_) => payload.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_engineio_websocket_urls_and_normalizes_namespaces() {
        assert_eq!(
            build_socketio_ws_url("http://127.0.0.1:3000").unwrap(),
            "ws://127.0.0.1:3000/socket.io/?EIO=4&transport=websocket"
        );
        assert_eq!(
            build_socketio_ws_url("https://example.com/api").unwrap(),
            "wss://example.com/api/socket.io/?EIO=4&transport=websocket"
        );
        assert_eq!(
            build_socketio_ws_url("ws://127.0.0.1:3000/socket.io/?token=abc&EIO=3").unwrap(),
            "ws://127.0.0.1:3000/socket.io/?EIO=4&transport=websocket&token=abc"
        );
        assert!(build_socketio_ws_url("ftp://example.com").is_err());
        assert!(build_socketio_ws_url("").is_err());
        assert_eq!(normalize_namespace("").unwrap(), "/");
        assert_eq!(normalize_namespace("admin").unwrap(), "/admin");
        assert_eq!(normalize_namespace("/chat").unwrap(), "/chat");
        assert!(normalize_namespace("bad ns").is_err());
        assert!(validate_auth_json("{\"token\":\"x\"}").unwrap().is_some());
        assert!(validate_auth_json("[1,2]").is_err());
        assert!(validate_auth_json("not-json").is_err());
        let (id, rest) = split_ack_id("12[\"ok\"]");
        assert_eq!(id, Some(12));
        assert_eq!(rest, "[\"ok\"]");
        let (ns, body) = split_namespace("/admin,{\"sid\":\"1\"}");
        assert_eq!(ns, "/admin");
        assert_eq!(body, "{\"sid\":\"1\"}");
    }
}
