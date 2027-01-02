//! PRO-08 messaging debugger state types, parsing helpers and worker threads
//! for MQTT 3.1.1 and Socket.IO v4.

use apilogue_mqtt::{MqttClient, MqttConnectOptions, MqttEvent};
use apilogue_socketio::{SocketIoClient, SocketIoConnectOptions, SocketIoEvent};
use serde_json::Value;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub const MESSAGING_MAX_LOGS: usize = 200;
pub const MQTT_DEFAULT_KEEP_ALIVE: u16 = 60;
pub const MQTT_KEEP_ALIVE_MIN: u16 = 5;
pub const MQTT_KEEP_ALIVE_MAX: u16 = 3600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagingProtocol {
    Mqtt,
    SocketIo,
}

impl MessagingProtocol {
    pub fn id(self) -> &'static str {
        match self {
            MessagingProtocol::Mqtt => "mqtt",
            MessagingProtocol::SocketIo => "socketio",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "socketio" => MessagingProtocol::SocketIo,
            _ => MessagingProtocol::Mqtt,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MessagingProtocol::Mqtt => "MQTT",
            MessagingProtocol::SocketIo => "Socket.IO",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagingStatus {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

impl MessagingStatus {
    pub fn label(self) -> &'static str {
        match self {
            MessagingStatus::Disconnected => "未连接",
            MessagingStatus::Connecting => "连接中…",
            MessagingStatus::Connected => "已连接",
            MessagingStatus::Error => "连接失败",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagingLogDirection {
    System,
    Outgoing,
    Incoming,
}

impl MessagingLogDirection {
    pub fn label(self) -> &'static str {
        match self {
            MessagingLogDirection::System => "SYS",
            MessagingLogDirection::Outgoing => "SEND",
            MessagingLogDirection::Incoming => "RECV",
        }
    }
}

#[derive(Clone, Debug)]
pub struct MessagingLogEntry {
    pub time: String,
    pub direction: MessagingLogDirection,
    pub label: String,
    pub text: String,
    pub bytes: usize,
}

impl MessagingLogEntry {
    pub fn new(
        time: String,
        direction: MessagingLogDirection,
        label: impl Into<String>,
        text: impl Into<String>,
        bytes: usize,
    ) -> Self {
        Self {
            time,
            direction,
            label: label.into(),
            text: text.into(),
            bytes,
        }
    }
}

pub fn parse_mqtt_keep_alive(raw: &str, fallback: u16) -> (u16, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (fallback, None);
    }
    match trimmed.parse::<u32>() {
        Ok(v) => {
            let clamped = v
                .clamp(MQTT_KEEP_ALIVE_MIN as u32, MQTT_KEEP_ALIVE_MAX as u32)
                as u16;
            let warn = if clamped as u32 != v {
                Some(format!(
                    "Keep Alive 超出范围（5–3600 秒），已调整为 {clamped} 秒"
                ))
            } else {
                None
            };
            (clamped, warn)
        }
        Err(_) => (
            fallback,
            Some(format!(
                "Keep Alive 无效（需 5–3600 秒），已使用 {fallback} 秒"
            )),
        ),
    }
}

pub fn parse_mqtt_qos(raw: u8, max: u8) -> u8 {
    raw.min(max)
}

pub fn parse_socketio_headers(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }
        let Some((name, value)) = trimmed.split_once(':') else {
            return Err(format!(
                "请求头第 {} 行格式无效（需要 `Name: Value`）：{trimmed}",
                index + 1
            ));
        };
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() {
            return Err(format!("请求头第 {} 行缺少名称", index + 1));
        }
        if name
            .chars()
            .any(|c| c.is_control() || c == ':' || c.is_whitespace())
            || value.chars().any(|c| c.is_control())
        {
            return Err(format!(
                "请求头第 {} 行 `{name}` 含非法字符",
                index + 1
            ));
        }
        out.push((name.to_string(), value.to_string()));
    }
    Ok(out)
}

pub fn parse_socketio_args(text: &str) -> Result<Vec<Value>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Array(items)) => Ok(items),
        Ok(other) => Ok(vec![other]),
        Err(err) => Err(format!("事件参数必须是合法 JSON（数组或单个值）：{err}")),
    }
}

pub fn payload_preview(bytes: &[u8], limit: usize) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            if text.chars().count() > limit {
                let truncated: String = text.chars().take(limit).collect();
                format!("{truncated}…")
            } else {
                text.to_string()
            }
        }
        Err(_) => {
            let hex: Vec<String> = bytes
                .iter()
                .take(limit)
                .map(|b| format!("{b:02x}"))
                .collect();
            let suffix = if bytes.len() > limit { "…" } else { "" };
            format!("[二进制 {} B] {}{suffix}", bytes.len(), hex.join(" "))
        }
    }
}

/* ---------------------------------- MQTT worker ---------------------------------- */

#[derive(Clone, Debug)]
pub enum MqttCommand {
    Subscribe { topic: String, qos: u8 },
    Unsubscribe { topic: String },
    Publish {
        topic: String,
        payload: Vec<u8>,
        qos: u8,
        retain: bool,
    },
    Disconnect,
}

#[derive(Clone, Debug)]
pub enum MqttWorkerEvent {
    Connected { url: String, client_id: String },
    Error(String),
    Message {
        topic: String,
        payload: Vec<u8>,
        qos: u8,
        retain: bool,
        packet_id: Option<u16>,
    },
    SubAck { packet_id: u16, granted: Vec<u8> },
    UnsubAck { packet_id: u16 },
    PubAck { packet_id: u16 },
    PubRec { packet_id: u16 },
    PubComp { packet_id: u16 },
    Closed(String),
}

pub fn mqtt_worker_main(
    options: MqttConnectOptions,
    cmd_rx: Receiver<MqttCommand>,
    event_tx: Sender<MqttWorkerEvent>,
) {
    let url = options.url.clone();
    let client_id = options.client_id.clone();
    let keep_alive_secs = options.keep_alive_secs.max(MQTT_KEEP_ALIVE_MIN);
    let mut client = match MqttClient::connect(&options) {
        Ok(client) => client,
        Err(err) => {
            let _ = event_tx.send(MqttWorkerEvent::Error(err.to_string()));
            return;
        }
    };
    let _ = event_tx.send(MqttWorkerEvent::Connected { url, client_id });
    let mut last_ping = Instant::now();
    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(40)) {
            Ok(MqttCommand::Subscribe { topic, qos }) => {
                if let Err(err) = client.subscribe(&[(topic, qos)]) {
                    let _ = event_tx.send(MqttWorkerEvent::Error(err.to_string()));
                }
            }
            Ok(MqttCommand::Unsubscribe { topic }) => {
                if let Err(err) = client.unsubscribe(&topic) {
                    let _ = event_tx.send(MqttWorkerEvent::Error(err.to_string()));
                }
            }
            Ok(MqttCommand::Publish {
                topic,
                payload,
                qos,
                retain,
            }) => {
                if let Err(err) = client.publish(&topic, &payload, qos, retain) {
                    let _ = event_tx.send(MqttWorkerEvent::Error(err.to_string()));
                }
            }
            Ok(MqttCommand::Disconnect) => {
                let _ = client.disconnect();
                let _ = event_tx.send(MqttWorkerEvent::Closed("已断开连接".into()));
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = client.disconnect();
                return;
            }
        }
        if last_ping.elapsed() >= Duration::from_secs(keep_alive_secs as u64) {
            let _ = client.ping();
            last_ping = Instant::now();
        }
        loop {
            match client.poll() {
                Ok(Some(MqttEvent::Message(msg))) => {
                    let _ = event_tx.send(MqttWorkerEvent::Message {
                        topic: msg.topic,
                        payload: msg.payload,
                        qos: msg.qos,
                        retain: msg.retain,
                        packet_id: msg.packet_id,
                    });
                }
                Ok(Some(MqttEvent::SubAck {
                    packet_id,
                    granted,
                })) => {
                    let _ = event_tx.send(MqttWorkerEvent::SubAck {
                        packet_id,
                        granted,
                    });
                }
                Ok(Some(MqttEvent::UnsubAck { packet_id })) => {
                    let _ = event_tx.send(MqttWorkerEvent::UnsubAck { packet_id });
                }
                Ok(Some(MqttEvent::PubAck { packet_id })) => {
                    let _ = event_tx.send(MqttWorkerEvent::PubAck { packet_id });
                }
                Ok(Some(MqttEvent::PubRec { packet_id })) => {
                    let _ = event_tx.send(MqttWorkerEvent::PubRec { packet_id });
                }
                Ok(Some(MqttEvent::PubComp { packet_id })) => {
                    let _ = event_tx.send(MqttWorkerEvent::PubComp { packet_id });
                }
                Ok(Some(MqttEvent::PingResp)) | Ok(None) => break,
                Ok(Some(MqttEvent::Disconnected)) => {
                    let _ = event_tx.send(MqttWorkerEvent::Closed("服务端关闭连接".into()));
                    return;
                }
                Err(err) => {
                    let _ = event_tx.send(MqttWorkerEvent::Error(err.to_string()));
                    let _ = event_tx.send(MqttWorkerEvent::Closed("连接已断开".into()));
                    return;
                }
            }
        }
    }
}

/* -------------------------------- Socket.IO worker ------------------------------- */

#[derive(Clone, Debug)]
pub enum SocketIoCommand {
    Emit { event: String, args: Vec<Value> },
    Ack { id: u64, args: Vec<Value> },
    Disconnect,
}

#[derive(Clone, Debug)]
pub enum SocketIoWorkerEvent {
    Connected {
        url: String,
        namespace: String,
        sid: String,
        engine_sid: Option<String>,
    },
    Error(String),
    Event {
        name: String,
        args: Vec<Value>,
        ack_id: Option<u64>,
    },
    Ack {
        id: u64,
        args: Vec<Value>,
    },
    Pong,
    Disconnected(String),
}

pub fn socketio_worker_main(
    options: SocketIoConnectOptions,
    cmd_rx: Receiver<SocketIoCommand>,
    event_tx: Sender<SocketIoWorkerEvent>,
) {
    let url = options.url.clone();
    let namespace = options.namespace.clone();
    let mut client = match SocketIoClient::connect(&options) {
        Ok(client) => client,
        Err(err) => {
            let _ = event_tx.send(SocketIoWorkerEvent::Error(err.to_string()));
            return;
        }
    };
    let _ = event_tx.send(SocketIoWorkerEvent::Connected {
        url,
        namespace,
        sid: client.sid().to_string(),
        engine_sid: client.engine_sid().map(str::to_string),
    });
    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(40)) {
            Ok(SocketIoCommand::Emit { event, args }) => {
                if let Err(err) = client.emit(&event, &args) {
                    let _ = event_tx.send(SocketIoWorkerEvent::Error(err.to_string()));
                }
            }
            Ok(SocketIoCommand::Ack { id, args }) => {
                if let Err(err) = client.ack(id, &args) {
                    let _ = event_tx.send(SocketIoWorkerEvent::Error(err.to_string()));
                }
            }
            Ok(SocketIoCommand::Disconnect) => {
                let _ = client.disconnect();
                let _ = event_tx.send(SocketIoWorkerEvent::Disconnected(
                    "已断开连接".into(),
                ));
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = client.disconnect();
                return;
            }
        }
        loop {
            match client.poll() {
                Ok(Some(SocketIoEvent::Connected { namespace, sid })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Connected {
                        url: String::new(),
                        namespace,
                        sid,
                        engine_sid: None,
                    });
                }
                Ok(Some(SocketIoEvent::Disconnected { reason })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Disconnected(reason));
                    return;
                }
                Ok(Some(SocketIoEvent::Event {
                    name,
                    args,
                    ack_id,
                })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Event {
                        name,
                        args,
                        ack_id,
                    });
                }
                Ok(Some(SocketIoEvent::Ack { id, args })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Ack { id, args });
                }
                Ok(Some(SocketIoEvent::Pong)) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Pong);
                }
                Ok(Some(SocketIoEvent::ConnectError { message })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Error(message));
                }
                Ok(Some(SocketIoEvent::Error { message })) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Error(message));
                }
                Ok(None) => break,
                Err(err) => {
                    let _ = event_tx.send(SocketIoWorkerEvent::Error(err.to_string()));
                    let _ = event_tx.send(SocketIoWorkerEvent::Disconnected(
                        "连接已断开".into(),
                    ));
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messaging_helpers_parse_keep_alive_qos_headers_args_and_preview() {
        assert_eq!(parse_mqtt_keep_alive("60", 60), (60, None));
        let (v, warn) = parse_mqtt_keep_alive("1", 60);
        assert_eq!(v, 5);
        assert!(warn.is_some());
        let (v, warn) = parse_mqtt_keep_alive("9999", 60);
        assert_eq!(v, 3600);
        assert!(warn.is_some());
        let (v, warn) = parse_mqtt_keep_alive("abc", 60);
        assert_eq!(v, 60);
        assert!(warn.is_some());
        assert_eq!(parse_mqtt_qos(5, 2), 2);
        assert_eq!(
            parse_socketio_headers("X-Test: yes\n# comment\nAuthorization: Bearer {{token}}")
                .unwrap(),
            vec![
                ("X-Test".to_string(), "yes".to_string()),
                ("Authorization".to_string(), "Bearer {{token}}".to_string()),
            ]
        );
        assert!(parse_socketio_headers("bad-line").is_err());
        assert_eq!(parse_socketio_args("").unwrap(), Vec::<Value>::new());
        assert_eq!(
            parse_socketio_args("[\"hello\",1]").unwrap(),
            vec![Value::String("hello".into()), Value::from(1)]
        );
        assert_eq!(
            parse_socketio_args("\"hello\"").unwrap(),
            vec![Value::String("hello".into())]
        );
        assert!(parse_socketio_args("[1,").is_err());
        assert_eq!(payload_preview(b"hello", 10), "hello");
        assert!(payload_preview(&[0xff, 0x00], 10).starts_with("[二进制 2 B]"));
        assert_eq!(MessagingProtocol::from_id("socketio"), MessagingProtocol::SocketIo);
        assert_eq!(MessagingProtocol::from_id("unknown"), MessagingProtocol::Mqtt);
    }
}
