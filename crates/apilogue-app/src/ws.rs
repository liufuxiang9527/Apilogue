//! PRO-04 / PRO-09 WebSocket debugger: worker thread + pure helpers shared
//! with the app state/UI.

use apilogue_websocket::{WsConnectOptions, WsMessage};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

pub const WS_MAX_LOGS: usize = 500;
pub const WS_DEFAULT_PING_MS: u64 = 30_000;
pub const WS_DEFAULT_MAX_MESSAGE: usize = 1024 * 1024;
pub const WS_MIN_MAX_MESSAGE: usize = 1024;
pub const WS_MAX_MAX_MESSAGE: usize = 16 * 1024 * 1024;
pub const WS_POLL_INTERVAL_MS: u64 = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WsSendFormat {
    Text,
    Json,
    BinaryHex,
}

impl WsSendFormat {
    pub const ALL: [WsSendFormat; 3] = [
        WsSendFormat::Text,
        WsSendFormat::Json,
        WsSendFormat::BinaryHex,
    ];

    pub fn id(self) -> &'static str {
        match self {
            WsSendFormat::Text => "text",
            WsSendFormat::Json => "json",
            WsSendFormat::BinaryHex => "binary",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            WsSendFormat::Text => "文本",
            WsSendFormat::Json => "JSON",
            WsSendFormat::BinaryHex => "二进制（Hex）",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WsDirection {
    Outgoing,
    Incoming,
    System,
}

impl WsDirection {
    pub fn label(self) -> &'static str {
        match self {
            WsDirection::Outgoing => "发送",
            WsDirection::Incoming => "接收",
            WsDirection::System => "系统",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WsStatus {
    Disconnected,
    Connecting,
    Connected { protocol: Option<String> },
    Reconnecting { attempt: u32, delay_ms: u64 },
}

impl WsStatus {
    pub fn label(&self) -> String {
        match self {
            WsStatus::Disconnected => "未连接".into(),
            WsStatus::Connecting => "连接中…".into(),
            WsStatus::Connected { protocol: Some(p) } => format!("已连接 · 子协议 {p}"),
            WsStatus::Connected { protocol: None } => "已连接".into(),
            WsStatus::Reconnecting {
                attempt,
                delay_ms,
            } => format!("重连中（第 {attempt} 次，{delay_ms} ms）"),
        }
    }

    pub fn is_connected(&self) -> bool {
        matches!(self, WsStatus::Connected { .. })
    }

    pub fn is_active(&self) -> bool {
        !matches!(self, WsStatus::Disconnected)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WsLogEntry {
    pub time: String,
    pub direction: WsDirection,
    pub kind: String,
    pub text: String,
    pub bytes: usize,
}

impl WsLogEntry {
    pub fn new(
        time: impl Into<String>,
        direction: WsDirection,
        kind: impl Into<String>,
        text: impl Into<String>,
        bytes: usize,
    ) -> Self {
        Self {
            time: time.into(),
            direction,
            kind: kind.into(),
            text: text.into(),
            bytes,
        }
    }
}

pub enum WsCommand {
    SendText(String),
    SendBinary(Vec<u8>),
    SendPing,
    Shutdown,
}

pub enum WsEvent {
    Connected {
        protocol: Option<String>,
        compression: bool,
    },
    Reconnecting {
        attempt: u32,
        delay_ms: u64,
    },
    Message(WsMessage),
    Sent {
        kind: &'static str,
        text: String,
        bytes: usize,
    },
    Error(String),
    Closed {
        code: Option<u16>,
        reason: String,
    },
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars).collect();
        out.push_str(&format!("…（截断，共 {count} 字符）"));
        out
    }
}

pub fn hex_preview(bytes: &[u8]) -> String {
    const SHOW: usize = 256;
    let shown = bytes.len().min(SHOW);
    let mut out = bytes[..shown]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > SHOW {
        out.push_str(&format!(" …（共 {} 字节）", bytes.len()));
    }
    out
}

/// Parse a hexadecimal message input: accepts contiguous hex digits or
/// whitespace / comma / colon / dash separated bytes, optional `0x` prefixes.
pub fn decode_hex_input(raw: &str) -> Result<Vec<u8>, String> {
    let mut normalized = String::new();
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() || matches!(ch, ',' | ':' | '-' | '_') {
            i += 1;
            continue;
        }
        if ch == '0' && i + 1 < chars.len() && matches!(chars[i + 1], 'x' | 'X') {
            i += 2;
            continue;
        }
        if !ch.is_ascii_hexdigit() {
            return Err(format!("十六进制格式无效：出现非十六进制字符 `{ch}`"));
        }
        normalized.push(ch);
        i += 1;
    }
    if normalized.is_empty() {
        return Ok(Vec::new());
    }
    if normalized.len() % 2 != 0 {
        return Err(format!(
            "十六进制格式无效：共 {} 个十六进制字符，需要偶数个",
            normalized.len()
        ));
    }
    let mut out = Vec::with_capacity(normalized.len() / 2);
    let bytes = normalized.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let pair = std::str::from_utf8(&bytes[i..i + 2]).unwrap_or("00");
        let value = u8::from_str_radix(pair, 16)
            .map_err(|_| format!("十六进制格式无效：`{pair}`"))?;
        out.push(value);
        i += 2;
    }
    Ok(out)
}

/// Parse the Ping interval input; empty or `0` disables periodic Ping.
pub fn parse_ws_ping_interval(raw: &str) -> (u64, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (0, None);
    }
    match trimmed.parse::<u64>() {
        Ok(value) => {
            let clamped = value.min(600_000);
            let warning = (clamped != value).then(|| {
                format!("Ping 间隔 `{trimmed}` 超过 600000 ms，已按 600000 处理")
            });
            (clamped, warning)
        }
        Err(_) => (
            WS_DEFAULT_PING_MS,
            Some(format!(
                "Ping 间隔 `{trimmed}` 不是有效数字，已回退为 {WS_DEFAULT_PING_MS} ms（0 表示关闭）"
            )),
        ),
    }
}

/// Parse the single-message size limit input (clamped to 1 KiB–16 MiB).
pub fn parse_ws_max_message(raw: &str) -> (usize, Option<String>) {
    let trimmed = raw.trim();
    match trimmed.parse::<usize>() {
        Ok(value) => {
            let clamped = value.clamp(WS_MIN_MAX_MESSAGE, WS_MAX_MAX_MESSAGE);
            let warning = (clamped != value).then(|| {
                format!(
                    "单条消息上限 `{trimmed}` 超出 {}–{} 字节，已按 {} 字节处理",
                    WS_MIN_MAX_MESSAGE, WS_MAX_MAX_MESSAGE, clamped
                )
            });
            (clamped, warning)
        }
        Err(_) => (
            WS_DEFAULT_MAX_MESSAGE,
            Some(format!(
                "单条消息上限 `{trimmed}` 不是有效数字，已回退为 {WS_DEFAULT_MAX_MESSAGE} 字节"
            )),
        ),
    }
}

/// Derive a readable saved-request name from a WebSocket URL.
pub fn ws_request_name(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return "未命名 WebSocket".into();
    }
    let without_scheme = trimmed
        .strip_prefix("ws://")
        .or_else(|| trimmed.strip_prefix("wss://"))
        .unwrap_or(trimmed);
    let no_query = without_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(without_scheme);
    let trimmed_slash = no_query.trim_end_matches('/');
    let name = if trimmed_slash.is_empty() {
        without_scheme.to_string()
    } else {
        trimmed_slash.to_string()
    };
    truncate_chars(&name, 48)
}

/// Filter log entries by a case-insensitive substring on direction / kind / text.
pub fn filter_ws_logs<'a>(logs: &'a [WsLogEntry], query: &str) -> Vec<&'a WsLogEntry> {
    let q = query.trim().to_lowercase();
    logs.iter()
        .filter(|entry| {
            if q.is_empty() {
                return true;
            }
            entry.text.to_lowercase().contains(&q)
                || entry.kind.to_lowercase().contains(&q)
                || entry.direction.label().to_lowercase().contains(&q)
        })
        .collect()
}

fn sleep_unless_shutdown(rx: &Receiver<WsCommand>, total_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(total_ms);
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(Duration::from_millis(WS_POLL_INTERVAL_MS)));
        match rx.try_recv() {
            Ok(WsCommand::Shutdown) | Err(TryRecvError::Disconnected) => return true,
            _ => {}
        }
    }
    false
}

fn log_message_event(tx: &Sender<WsEvent>, message: WsMessage) {
    let _ = tx.send(WsEvent::Message(message));
}

/// Worker thread main loop: owns the blocking connection, processes commands,
/// answers server Ping frames, sends periodic Ping frames, and optionally
/// reconnects with exponential backoff (1s → 8s) until shut down.
pub fn ws_worker_main(
    options: WsConnectOptions,
    rx: Receiver<WsCommand>,
    tx: Sender<WsEvent>,
) {
    let ping_interval = Duration::from_millis(options.ping_interval_ms.min(600_000));
    let mut attempt: u32 = 0;
    loop {
        let mut ws = match apilogue_websocket::connect(&options) {
            Ok(ws) => {
                attempt = 0;
                let _ = tx.send(WsEvent::Connected {
                    protocol: ws.selected_protocol.clone(),
                    compression: ws.permessage_deflate_enabled(),
                });
                ws
            }
            Err(err) => {
                if !options.auto_reconnect {
                    let message = err.to_string();
                    let _ = tx.send(WsEvent::Error(message.clone()));
                    let _ = tx.send(WsEvent::Closed {
                        code: None,
                        reason: message,
                    });
                    return;
                }
                attempt = attempt.saturating_add(1);
                let delay_ms = 1000u64
                    .saturating_mul(1u64 << attempt.saturating_sub(1).min(3))
                    .min(10_000);
                let _ = tx.send(WsEvent::Reconnecting { attempt, delay_ms });
                if sleep_unless_shutdown(&rx, delay_ms) {
                    let _ = tx.send(WsEvent::Closed {
                        code: None,
                        reason: "客户端断开".into(),
                    });
                    return;
                }
                continue;
            }
        };
        let _ = ws.set_read_timeout(Some(Duration::from_millis(WS_POLL_INTERVAL_MS)));
        let mut last_ping = Instant::now();
        let mut reconnect = false;

        'connected: loop {
            // Process outgoing commands.
            loop {
                match rx.try_recv() {
                    Ok(WsCommand::SendText(text)) => {
                        if let Err(err) = ws.send_text(&text) {
                            let message = err.to_string();
                            let _ = tx.send(WsEvent::Error(message.clone()));
                            if !options.auto_reconnect {
                                let _ = tx.send(WsEvent::Closed {
                                    code: None,
                                    reason: message,
                                });
                                return;
                            }
                            reconnect = true;
                            break;
                        }
                        let _ = tx.send(WsEvent::Sent {
                            kind: "TEXT",
                            text: truncate_chars(&text, 4000),
                            bytes: text.len(),
                        });
                    }
                    Ok(WsCommand::SendBinary(bytes)) => {
                        if let Err(err) = ws.send_binary(&bytes) {
                            let message = err.to_string();
                            let _ = tx.send(WsEvent::Error(message.clone()));
                            if !options.auto_reconnect {
                                let _ = tx.send(WsEvent::Closed {
                                    code: None,
                                    reason: message,
                                });
                                return;
                            }
                            reconnect = true;
                            break;
                        }
                        let _ = tx.send(WsEvent::Sent {
                            kind: "BINARY",
                            text: hex_preview(&bytes),
                            bytes: bytes.len(),
                        });
                    }
                    Ok(WsCommand::SendPing) => {
                        if let Err(err) = ws.send_ping(b"apilogue-ping") {
                            let message = err.to_string();
                            let _ = tx.send(WsEvent::Error(message.clone()));
                            if !options.auto_reconnect {
                                let _ = tx.send(WsEvent::Closed {
                                    code: None,
                                    reason: message,
                                });
                                return;
                            }
                            reconnect = true;
                            break;
                        }
                        last_ping = Instant::now();
                        let _ = tx.send(WsEvent::Sent {
                            kind: "PING",
                            text: "apilogue-ping".into(),
                            bytes: 14,
                        });
                    }
                    Ok(WsCommand::Shutdown) => {
                        let _ = ws.close(1000, "客户端断开");
                        let _ = tx.send(WsEvent::Closed {
                            code: Some(1000),
                            reason: "客户端断开".into(),
                        });
                        return;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        let _ = ws.close(1000, "客户端断开");
                        return;
                    }
                }
            }
            if reconnect {
                break 'connected;
            }
            // Periodic Ping.
            if !ping_interval.is_zero() && last_ping.elapsed() >= ping_interval {
                match ws.send_ping(b"apilogue-ping") {
                    Ok(()) => {
                        last_ping = Instant::now();
                        let _ = tx.send(WsEvent::Sent {
                            kind: "PING",
                            text: "apilogue-ping".into(),
                            bytes: 14,
                        });
                    }
                    Err(err) => {
                        let message = err.to_string();
                        let _ = tx.send(WsEvent::Error(message.clone()));
                        if !options.auto_reconnect {
                            let _ = tx.send(WsEvent::Closed {
                                code: None,
                                reason: message,
                            });
                            return;
                        }
                        break 'connected;
                    }
                }
            }
            match ws.read_message() {
                Ok(WsMessage::Ping(payload)) => {
                    let _ = ws.send_pong(&payload);
                    log_message_event(&tx, WsMessage::Ping(payload));
                }
                Ok(WsMessage::Close { code, reason }) => {
                    let _ = ws.close(1000, "");
                    log_message_event(
                        &tx,
                        WsMessage::Close {
                            code,
                            reason: reason.clone(),
                        },
                    );
                    if options.auto_reconnect {
                        break 'connected;
                    }
                    let _ = tx.send(WsEvent::Closed { code, reason });
                    return;
                }
                Ok(message) => log_message_event(&tx, message),
                Err(err) if err.is_timeout() => continue,
                Err(err) => {
                    let message = err.to_string();
                    let _ = tx.send(WsEvent::Error(message.clone()));
                    if options.auto_reconnect && err.is_connection_lost() {
                        break 'connected;
                    }
                    let _ = tx.send(WsEvent::Closed {
                        code: None,
                        reason: message,
                    });
                    return;
                }
            }
        }

        // Reconnect delay (1s → 2s → 4s → 8s cap).
        attempt = attempt.saturating_add(1);
        let delay_ms = 1000u64
            .saturating_mul(1u64 << attempt.saturating_sub(1).min(3))
            .min(10_000);
        let _ = tx.send(WsEvent::Reconnecting { attempt, delay_ms });
        if sleep_unless_shutdown(&rx, delay_ms) {
            let _ = tx.send(WsEvent::Closed {
                code: None,
                reason: "客户端断开".into(),
            });
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn websocket_helpers_decode_hex_parse_limits_names_and_filter_logs() {
        assert_eq!(decode_hex_input("48 65 6c 6c 6f").unwrap(), b"Hello");
        assert_eq!(decode_hex_input("0x48,0x69").unwrap(), b"Hi");
        assert_eq!(decode_hex_input("68:69-0a").unwrap(), vec![0x68, 0x69, 0x0a]);
        assert!(decode_hex_input("68 6").unwrap_err().contains("偶数"));
        assert!(decode_hex_input("zz").unwrap_err().contains("非十六进制"));

        assert_eq!(parse_ws_ping_interval(""), (0, None));
        assert_eq!(parse_ws_ping_interval("0"), (0, None));
        assert_eq!(parse_ws_ping_interval("15000"), (15_000, None));
        let (clamped, warning) = parse_ws_ping_interval("999999");
        assert_eq!(clamped, 600_000);
        assert!(warning.is_some());
        let (fallback, warning) = parse_ws_ping_interval("abc");
        assert_eq!(fallback, WS_DEFAULT_PING_MS);
        assert!(warning.is_some());

        assert_eq!(parse_ws_max_message("4096"), (4096, None));
        let (clamped, _) = parse_ws_max_message("100");
        assert_eq!(clamped, WS_MIN_MAX_MESSAGE);
        let (fallback, _) = parse_ws_max_message("nope");
        assert_eq!(fallback, WS_DEFAULT_MAX_MESSAGE);

        assert_eq!(ws_request_name("ws://127.0.0.1:9001/echo?x=1"), "127.0.0.1:9001/echo");
        assert_eq!(ws_request_name("wss://api.example.com/"), "api.example.com");
        assert_eq!(ws_request_name(""), "未命名 WebSocket");

        let logs = vec![
            WsLogEntry::new("12:00:00", WsDirection::Outgoing, "TEXT", "hello world", 11),
            WsLogEntry::new("12:00:01", WsDirection::Incoming, "BINARY", "01 02", 2),
            WsLogEntry::new("12:00:02", WsDirection::System, "CONNECTED", "子协议 chat", 0),
        ];
        assert_eq!(filter_ws_logs(&logs, "").len(), 3);
        assert_eq!(filter_ws_logs(&logs, "hello").len(), 1);
        assert_eq!(filter_ws_logs(&logs, "binary").len(), 1);
        assert_eq!(filter_ws_logs(&logs, "接收").len(), 1);
        assert_eq!(filter_ws_logs(&logs, "missing").len(), 0);
        assert_eq!(hex_preview(&[1, 2, 255]), "01 02 ff");
        assert!(truncate_chars("abcdef", 3).starts_with("abc…"));
        assert_eq!(WsStatus::Disconnected.label(), "未连接");
        assert!(WsStatus::Connecting.is_active());
        assert!(!WsStatus::Disconnected.is_active());
        assert!(WsStatus::Connected { protocol: None }.is_connected());
    }
}
