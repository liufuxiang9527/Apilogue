//! PRO-11 GraphQL subscriptions over WebSocket.
//!
//! Blocking worker driven by the UI thread (mirrors the WebSocket debugger
//! worker): supports both the modern `graphql-transport-ws` protocol and the
//! legacy `graphql-ws` (subscriptions-transport-ws) protocol.

use apilogue_websocket::{ConnectedWs, WsConnectOptions, WsMessage};
use serde_json::{json, Value};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

pub const GRAPHQL_WS_SUBPROTOCOLS: &str = "graphql-transport-ws, graphql-ws";
pub const GRAPHQL_SUB_POLL_MS: u64 = 50;
pub const GRAPHQL_SUB_MAX_LOGS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphqlSubProtocol {
    Modern,
    Legacy,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GraphqlSubCommand {
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlSubLogEntry {
    pub kind: &'static str,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GraphqlSubEvent {
    Connected { protocol: String },
    Info(String),
    Data(String),
    Error(String),
    Complete,
    Closed(String),
    Failed(String),
}

/// Convert a GraphQL HTTP(S) endpoint into its WebSocket endpoint.
pub fn graphql_ws_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请先填写 GraphQL 端点 URL".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") {
        Ok(format!("wss://{}", &trimmed["https://".len()..]))
    } else if lower.starts_with("http://") {
        Ok(format!("ws://{}", &trimmed["http://".len()..]))
    } else if lower.starts_with("wss://") || lower.starts_with("ws://") {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "GraphQL 订阅仅支持 http:// / https:// / ws:// / wss:// 地址（收到 `{trimmed}`）"
        ))
    }
}

/// Resolve the server-selected subprotocol.
pub fn graphql_sub_protocol(selected: Option<&str>) -> Result<GraphqlSubProtocol, String> {
    match selected.map(str::trim) {
        Some("graphql-transport-ws") => Ok(GraphqlSubProtocol::Modern),
        Some("graphql-ws") => Ok(GraphqlSubProtocol::Legacy),
        Some(other) => Err(format!(
            "服务器选择了不支持的 GraphQL WebSocket 子协议 `{other}`（需要 graphql-transport-ws 或 graphql-ws）"
        )),
        None => Err(
            "服务器未选择 GraphQL WebSocket 子协议（需要 graphql-transport-ws 或 graphql-ws）".into(),
        ),
    }
}

/// Build the GraphQL request payload (`{query, variables?}`) for a subscription.
pub fn graphql_subscribe_payload(query: &str, variables: &str) -> Result<Value, String> {
    if query.trim().is_empty() {
        return Err("请先输入 GraphQL 订阅语句".into());
    }
    let text = apilogue_core::graphql_payload(query, variables)?;
    serde_json::from_str(&text).map_err(|err| format!("无法构建 GraphQL 订阅负载：{err}"))
}

pub fn build_graphql_subscribe_message(
    protocol: GraphqlSubProtocol,
    payload: &Value,
) -> String {
    let message_type = match protocol {
        GraphqlSubProtocol::Modern => "subscribe",
        GraphqlSubProtocol::Legacy => "start",
    };
    json!({
        "id": "1",
        "type": message_type,
        "payload": payload,
    })
    .to_string()
}

fn stop_requested(cmd_rx: &Receiver<GraphqlSubCommand>) -> bool {
    match cmd_rx.try_recv() {
        Ok(GraphqlSubCommand::Stop) | Err(TryRecvError::Disconnected) => true,
        Err(TryRecvError::Empty) => false,
    }
}

fn format_payload(payload: Option<&Value>) -> String {
    match payload {
        Some(Value::String(text)) => text.clone(),
        Some(value) => serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
        None => "（空负载）".into(),
    }
}

fn payload_text(value: &Value) -> String {
    match value.get("payload") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(_)) => format_payload(value.get("payload")),
        Some(other) => other.to_string(),
        None => format_payload(Some(value)),
    }
}

fn close_and_report(ws: &mut ConnectedWs, tx: &Sender<GraphqlSubEvent>, reason: impl Into<String>) {
    let _ = ws.close(1000, "订阅结束");
    let _ = tx.send(GraphqlSubEvent::Closed(reason.into()));
}

/// Worker thread main loop for one GraphQL subscription operation.
pub fn graphql_subscription_worker(
    options: WsConnectOptions,
    subscribe_payload: Value,
    cmd_rx: Receiver<GraphqlSubCommand>,
    tx: Sender<GraphqlSubEvent>,
) {
    let mut ws = match apilogue_websocket::connect(&options) {
        Ok(ws) => ws,
        Err(err) => {
            let _ = tx.send(GraphqlSubEvent::Failed(format!("订阅连接失败：{err}")));
            return;
        }
    };
    let protocol = match graphql_sub_protocol(ws.selected_protocol.as_deref()) {
        Ok(protocol) => protocol,
        Err(message) => {
            let _ = ws.close(1000, "不支持的子协议");
            let _ = tx.send(GraphqlSubEvent::Failed(message));
            return;
        }
    };
    let protocol_name = match protocol {
        GraphqlSubProtocol::Modern => "graphql-transport-ws",
        GraphqlSubProtocol::Legacy => "graphql-ws",
    };
    let _ = ws.set_read_timeout(Some(Duration::from_millis(GRAPHQL_SUB_POLL_MS)));
    let init = json!({ "type": "connection_init", "payload": {} }).to_string();
    if let Err(err) = ws.send_text(&init) {
        let _ = tx.send(GraphqlSubEvent::Failed(format!("发送 connection_init 失败：{err}")));
        return;
    }
    let _ = tx.send(GraphqlSubEvent::Connected {
        protocol: protocol_name.to_string(),
    });

    // Wait for connection_ack (handling server pings in between).
    loop {
        if stop_requested(&cmd_rx) {
            close_and_report(&mut ws, &tx, "订阅已停止");
            return;
        }
        match ws.read_message() {
            Ok(WsMessage::Ping(payload)) => {
                let _ = ws.send_pong(&payload);
            }
            Ok(WsMessage::Pong(_)) | Ok(WsMessage::Binary(_)) => {}
            Ok(WsMessage::Close { code, reason }) => {
                let detail = match code {
                    Some(code) => format!("连接已关闭（{code} {reason}）"),
                    None => format!("连接已关闭（{reason}）"),
                };
                let _ = tx.send(GraphqlSubEvent::Closed(detail));
                return;
            }
            Ok(WsMessage::Text(text)) => {
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(err) => {
                        let _ = tx.send(GraphqlSubEvent::Error(format!(
                            "无法解析服务器消息：{err}"
                        )));
                        continue;
                    }
                };
                let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "connection_ack" => {
                        let subscribe =
                            build_graphql_subscribe_message(protocol, &subscribe_payload);
                        if let Err(err) = ws.send_text(&subscribe) {
                            let _ = tx.send(GraphqlSubEvent::Failed(format!(
                                "发送订阅请求失败：{err}"
                            )));
                            return;
                        }
                        let _ = tx.send(GraphqlSubEvent::Info(
                            "已订阅，等待服务器推送事件…".into(),
                        ));
                        break;
                    }
                    "ping" => {
                        let pong = json!({ "type": "pong" }).to_string();
                        let _ = ws.send_text(&pong);
                    }
                    "connection_error" | "error" => {
                        let message = format!("启动订阅失败：{}", payload_text(&value));
                        let _ = tx.send(GraphqlSubEvent::Failed(message));
                        let _ = ws.close(1000, "订阅握手失败");
                        return;
                    }
                    "ka" | "pong" => {}
                    _ => {}
                }
            }
            Err(err) if err.is_timeout() => continue,
            Err(err) => {
                let _ = tx.send(GraphqlSubEvent::Failed(format!("订阅连接失败：{err}")));
                return;
            }
        }
    }

    // Receive subscription events.
    loop {
        if stop_requested(&cmd_rx) {
            close_and_report(&mut ws, &tx, "订阅已停止");
            return;
        }
        match ws.read_message() {
            Ok(WsMessage::Ping(payload)) => {
                let _ = ws.send_pong(&payload);
            }
            Ok(WsMessage::Pong(_)) | Ok(WsMessage::Binary(_)) => {}
            Ok(WsMessage::Close { code, reason }) => {
                let detail = match code {
                    Some(code) => format!("连接已关闭（{code} {reason}）"),
                    None => format!("连接已关闭（{reason}）"),
                };
                let _ = tx.send(GraphqlSubEvent::Closed(detail));
                return;
            }
            Ok(WsMessage::Text(text)) => {
                let value: Value = match serde_json::from_str(&text) {
                    Ok(value) => value,
                    Err(err) => {
                        let _ = tx.send(GraphqlSubEvent::Error(format!(
                            "无法解析服务器消息：{err}"
                        )));
                        continue;
                    }
                };
                let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                match (protocol, kind) {
                    (GraphqlSubProtocol::Modern, "next")
                    | (GraphqlSubProtocol::Legacy, "data") => {
                        let text = format_payload(value.get("payload"));
                        let _ = tx.send(GraphqlSubEvent::Data(text));
                    }
                    (GraphqlSubProtocol::Modern, "ping")
                    | (GraphqlSubProtocol::Legacy, "ping") => {
                        let pong = json!({ "type": "pong" }).to_string();
                        let _ = ws.send_text(&pong);
                    }
                    (GraphqlSubProtocol::Legacy, "ka") => {}
                    (GraphqlSubProtocol::Modern, "pong")
                    | (GraphqlSubProtocol::Legacy, "pong") => {}
                    (_, "complete") => {
                        let _ = tx.send(GraphqlSubEvent::Complete);
                        close_and_report(&mut ws, &tx, "订阅已完成");
                        return;
                    }
                    (_, "error") | (_, "connection_error") => {
                        let message = format!("订阅错误：{}", payload_text(&value));
                        let _ = tx.send(GraphqlSubEvent::Error(message));
                        close_and_report(&mut ws, &tx, "订阅因错误结束");
                        return;
                    }
                    (_, "connection_ack") => {}
                    _ => {}
                }
            }
            Err(err) if err.is_timeout() => continue,
            Err(err) => {
                let _ = tx.send(GraphqlSubEvent::Failed(format!("订阅连接失败：{err}")));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphql_ws_helpers_convert_urls_and_build_protocol_messages() {
        assert_eq!(
            graphql_ws_url("http://127.0.0.1:9000/graphql").unwrap(),
            "ws://127.0.0.1:9000/graphql"
        );
        assert_eq!(
            graphql_ws_url("https://example.com/graphql?x=1").unwrap(),
            "wss://example.com/graphql?x=1"
        );
        assert_eq!(
            graphql_ws_url("wss://example.com/graphql").unwrap(),
            "wss://example.com/graphql"
        );
        assert!(graphql_ws_url("ftp://example.com/graphql").is_err());
        assert!(graphql_ws_url("  ").is_err());

        assert_eq!(
            graphql_sub_protocol(Some("graphql-transport-ws")).unwrap(),
            GraphqlSubProtocol::Modern
        );
        assert_eq!(
            graphql_sub_protocol(Some("graphql-ws")).unwrap(),
            GraphqlSubProtocol::Legacy
        );
        assert!(graphql_sub_protocol(Some("chat")).is_err());
        assert!(graphql_sub_protocol(None).is_err());

        let payload =
            graphql_subscribe_payload("subscription { tick { count } }", "{\"room\":\"a\"}")
                .unwrap();
        assert_eq!(payload["query"], "subscription { tick { count } }");
        assert_eq!(payload["variables"]["room"], "a");
        let modern = build_graphql_subscribe_message(GraphqlSubProtocol::Modern, &payload);
        let modern_value: Value = serde_json::from_str(&modern).unwrap();
        assert_eq!(modern_value["type"], "subscribe");
        assert_eq!(modern_value["id"], "1");
        let legacy = build_graphql_subscribe_message(GraphqlSubProtocol::Legacy, &payload);
        let legacy_value: Value = serde_json::from_str(&legacy).unwrap();
        assert_eq!(legacy_value["type"], "start");
        assert_eq!(legacy_value["payload"]["variables"]["room"], "a");
        assert!(graphql_subscribe_payload("   ", "").is_err());
        assert!(graphql_subscribe_payload("subscription {", "").is_err());
        assert!(graphql_subscribe_payload("subscription { x }", "{bad").is_err());
    }
}
